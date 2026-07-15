# Copyright (C) 2026 The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

# High-level flow of build-time dexopt with incremental builds support:
#  1. Common Context: Generates common_art_context.zip containing artifacts
#     (boot images, classpaths) shared across all dex2oat invocations.
#  2. Bucketing: Scans partitions and groups apps into buckets. Each bucket
#     gets a dependency zip containing its APKs and a commands.json manifest.
#  3. Parallel Compilation: Each bucket is compiled independently in a sandboxed
#     action using dexopt_compile_bucket, producing a zip of .odex/.vdex files.
#  4. Staging & Imaging: Compilation results are merged into a staging directory
#     to build the final system_other.img or prepared for merging into other partitions.
#
# All intermediate tools (dexopt_generate_common_context, dexopt_generate_bucket_context,
# and dexopt_compile_bucket) use restat. This ensures that changes to a single APK
# only trigger recompilation of its specific bucket, rather than the entire APKs.
ifeq ($(USE_BUILD_TIME_DEXOPT),true)

dexopt_app_patterns := app/%.apk priv-app/%.apk
dexopt_app_patterns_with_prefix := system/app/%.apk system/priv-app/%.apk \
                                    system_ext/app/%.apk system_ext/priv-app/%.apk \
                                    product/app/%.apk product/priv-app/%.apk \
                                    vendor/app/%.apk vendor/priv-app/%.apk \
                                    odm/app/%.apk odm/priv-app/%.apk

# Build a map from path to module name
# module_for_path.$(path) := $(module_name)
$(foreach m,$(ALL_MODULES),\
  $(foreach f,$(filter $(dexopt_app_patterns_with_prefix),$(patsubst $(PRODUCT_OUT)/%,%,$(ALL_MODULES.$(m).INSTALLED))),\
    $(eval module_for_path.$(f) := $(m))\
  )\
)

# get relative paths of files to include in dexopt source zip, e.g. "app/*.apk", "etc/build.prop"
# $(1): partition mount point (e.g., $(TARGET_OUT))
# $(2): list of absolute file paths for the partition (e.g., $(INTERNAL_SYSTEMIMAGE_FILES))
define get-dexopt-source-relative-files
$(filter app/%.apk priv-app/%.apk %.jar %.prof %.vdex %.oat %.art %.prop apex/%.apex apex/%.capex etc/permissions/%.xml etc/sysconfig/%.xml etc/classpaths/%.pb,$(patsubst $(1)/%,%,$(sort $(2) $(filter $(1)/%,$(ALL_INSTALLED_BUILD_PROP_FILES)))))
endef

# create dexopt_source.zip and etc/dexpreopt_config.json for a partition
# $(1): partition name (e.g., system)
# $(2): partition mount point (e.g., $(TARGET_OUT))
define generate-dexopt-source-zip
$(1)_dexopt_intermediates := $(call intermediates-dir-for,PACKAGING,dexopt_source_$(1))
$(1)_dexopt_source_zip := $$($(1)_dexopt_intermediates)/dexopt_source.zip
$(1)_dexopt_arg_file := $$($(1)_dexopt_intermediates)/dexopt_source_args.lst
$(1)_dexopt_config_json := $$($(1)_dexopt_intermediates)/dexpreopt_config.json

$(1)_installed_file_list := $$(filter $(2)/%,$$(ALL_DEFAULT_INSTALLED_MODULES))
$(1)_dexopt_source_zip_files := $$(call get-dexopt-source-relative-files,$(2),$$($(1)_installed_file_list))

$$($(1)_dexopt_arg_file): PRIVATE_SOURCE_RELATIVE_FILES := $$($(1)_dexopt_source_zip_files)
$$($(1)_dexopt_arg_file): $$(foreach f,$$($(1)_dexopt_source_zip_files),$(2)/$$(f))
	@mkdir -p $$(dir $$@)
	@rm -f $$@.tmp
	$$(foreach f,$$(PRIVATE_SOURCE_RELATIVE_FILES),\
	  if [ -L "$(2)/$$(f)" ]; then \
	    target=$$$$(readlink "$(2)/$$(f)"); \
	    if [[ $$$$target == /* ]]; then \
	      echo "WARNING: skipping absolute symlink $(2)/$$(f) -> $$$$target"; \
	    else \
	      echo "-e $$(f) -f $(2)/$$(f)" >> $$@.tmp; \
	    fi; \
	  else \
	    echo "-e $$(f) -f $(2)/$$(f)" >> $$@.tmp; \
	  fi;)
	@echo "-e etc/dexpreopt_config.json -f $$($(1)_dexopt_config_json)" >> $$@.tmp
	@if ! cmp -s $$@.tmp $$@; then mv $$@.tmp $$@; else rm -f $$@.tmp; fi

$(1)_dexopt_files := $$(filter $$(dexopt_app_patterns),$$(call get-dexopt-source-relative-files,$(2),$$($(1)_installed_file_list)))

$(1)_dexopt_excluded :=
$(1)_dexopt_stay_in_partition :=
$(1)_dexopt_speed_apps :=

$$(foreach f,$$($(1)_dexopt_files),\
  $$(eval m := $$(module_for_path.$$(patsubst $$(PRODUCT_OUT)/%,%,$(2))/$$(f)))\
  $$(if $$(m),\
    $$(if $$(strip $$(filter true,$$(ALL_MODULES.$$(m).DEXPREOPT_DISABLED)) $$(filter $$(m),$$(DEXPREOPT_DISABLED_MODULES))),\
      $$(eval $(1)_dexopt_excluded += $$(f)),\
      $$(eval _stay_in_partition := false)\
      $$(if $$(filter true,$$(BOARD_USES_SYSTEM_OTHER_ODEX)),\
        $$(eval _match_system_other := false)\
        $$(foreach p,$$(SYSTEM_OTHER_ODEX_FILTER),\
          $$(if $$(filter $$(p),$$(patsubst $$(PRODUCT_OUT)/%,%,$(2))/$$(f)),$$(eval _match_system_other := true))\
          $$(if $$(filter system/$$(p),$$(patsubst $$(PRODUCT_OUT)/%,%,$(2))/$$(f)),$$(eval _match_system_other := true))\
        )\
        $$(if $$(filter false,$$(_match_system_other)),$$(eval _stay_in_partition := true))\
      ,\
        $$(eval _stay_in_partition := true)\
      )\
      $$(if $$(SANITIZE_LITE),$$(eval _stay_in_partition := true))\
      $$(if $$(filter $$(m),$$(PRODUCT_SYSTEM_SERVER_APPS)),$$(eval _stay_in_partition := true))\
      $$(if $$(filter true,$$(_stay_in_partition)),$$(eval $(1)_dexopt_stay_in_partition += $$(f)))\
      $$(if $$(filter $$(m),$$(PRODUCT_DEXPREOPT_SPEED_APPS) $$(PRODUCT_SYSTEM_SERVER_APPS)),\
        $$(eval $(1)_dexopt_speed_apps += $$(f))\
      )\
    )\
  )\
)

$$(call json_start)
$$(call add_json_list,excluded,$$($(1)_dexopt_excluded))
$$(call add_json_list,stay_in_partition,$$($(1)_dexopt_stay_in_partition))
$$(call add_json_list,speed_apps,$$($(1)_dexopt_speed_apps))
$$(call json_end)

$$($(1)_dexopt_config_json): PRIVATE_JSON_CONTENTS := $$(json_contents)
$$($(1)_dexopt_config_json):
	@mkdir -p $$(dir $$@)
	$$(hide) echo -e '$$(subst $$(newline),\n,$$(PRIVATE_JSON_CONTENTS))' > $$@

$(2)/etc/dexpreopt_config.json: $$($(1)_dexopt_config_json)
	@echo "Installing dexpreopt_config.json for $(1): $$@"
	@mkdir -p $$(dir $$@)
	cp $$< $$@

ALL_DEFAULT_INSTALLED_MODULES += $(2)/etc/dexpreopt_config.json

$$($(1)_dexopt_source_zip): PRIVATE_ARG_FILE := $$($(1)_dexopt_arg_file)
$$($(1)_dexopt_source_zip): $(SOONG_ZIP) $$($(1)_dexopt_intermediates)/dexpreopt_config.json $(call intermediates-dir-for,PACKAGING,$(1))/staging_dir.stamp $$($(1)_dexopt_arg_file)
	@echo "Creating dexopt source zip for $(1): $$@"
	@mkdir -p $$(dir $$@)
	$(SOONG_ZIP) -write_if_changed -o $$@ -symlinks=false @$$(PRIVATE_ARG_FILE)

dexopt_source_zip_$(1) := $$($(1)_dexopt_source_zip)
.KATI_RESTAT: $$($(1)_dexopt_source_zip)
endef

# Generate zips for each partition if building the image
ifdef BUILDING_SYSTEM_IMAGE
$(eval $(call generate-dexopt-source-zip,system,$(TARGET_OUT)))
endif

ifdef BUILDING_SYSTEM_EXT_IMAGE
$(eval $(call generate-dexopt-source-zip,system_ext,$(TARGET_OUT_SYSTEM_EXT)))
endif

ifdef BUILDING_PRODUCT_IMAGE
$(eval $(call generate-dexopt-source-zip,product,$(TARGET_OUT_PRODUCT)))
endif

ifdef BUILDING_VENDOR_IMAGE
$(eval $(call generate-dexopt-source-zip,vendor,$(TARGET_OUT_VENDOR)))
endif

ifdef BUILDING_ODM_IMAGE
$(eval $(call generate-dexopt-source-zip,odm,$(TARGET_OUT_ODM)))
endif

dexopt_common_intermediates := $(call intermediates-dir-for,PACKAGING,dexopt_common)
dexopt_common_zip := $(dexopt_common_intermediates)/common_art_context.zip

$(dexopt_common_zip): PRIVATE_SYSTEM_IMG := $(dexopt_source_zip_system)
$(dexopt_common_zip): PRIVATE_SYSTEM_EXT_IMG := $(dexopt_source_zip_system_ext)
$(dexopt_common_zip): PRIVATE_PRODUCT_IMG := $(dexopt_source_zip_product)
$(dexopt_common_zip): PRIVATE_VENDOR_IMG := $(dexopt_source_zip_vendor)
$(dexopt_common_zip): PRIVATE_ODM_IMG := $(dexopt_source_zip_odm)
$(dexopt_common_zip): PRIVATE_BOOTCONFIG := $(INTERNAL_BOOTCONFIG)
$(dexopt_common_zip): PRIVATE_BOOTCONFIG_FILE := $(INTERNAL_BOOTCONFIG_FILE)

$(dexopt_common_zip): $(dexopt_source_zip_system) \
                      $(dexopt_source_zip_system_ext) \
                      $(dexopt_source_zip_product) \
                      $(dexopt_source_zip_vendor) \
                      $(dexopt_source_zip_odm) \
                      $(HOST_OUT_EXECUTABLES)/dexopt_generate_common_context \
                      $(HOST_OUT_EXECUTABLES)/dex2oatd \
                      $(HOST_OUT_EXECUTABLES)/fsck.erofs \
                      $(HOST_OUT_EXECUTABLES)/debugfs \
                      $(HOST_OUT_EXECUTABLES)/derive_classpath \
                      $(HOST_OUT_EXECUTABLES)/aprotoc \
                      $(HOST_OUT_EXECUTABLES)/profman \
                      system/apex/proto/apex_manifest.proto \
                      $(INTERNAL_BOOTCONFIG_FILE)
	@echo "Generating common ART context: $@"
	@mkdir -p $(dir $@)
	$(HOST_OUT_EXECUTABLES)/dexopt_generate_common_context \
		--system-img $(PRIVATE_SYSTEM_IMG) \
		$(if $(PRIVATE_SYSTEM_EXT_IMG),--system-ext-img $(PRIVATE_SYSTEM_EXT_IMG)) \
		$(if $(PRIVATE_PRODUCT_IMG),--product-img $(PRIVATE_PRODUCT_IMG)) \
		$(if $(PRIVATE_VENDOR_IMG),--vendor-img $(PRIVATE_VENDOR_IMG)) \
		$(if $(PRIVATE_ODM_IMG),--odm-img $(PRIVATE_ODM_IMG)) \
		--fsck-erofs-path $(HOST_OUT_EXECUTABLES)/fsck.erofs \
		--debugfs-path $(HOST_OUT_EXECUTABLES)/debugfs \
		--dex2oat-path $(HOST_OUT_EXECUTABLES)/dex2oatd \
		--derive-classpath-path $(HOST_OUT_EXECUTABLES)/derive_classpath \
		--aprotoc-path $(HOST_OUT_EXECUTABLES)/aprotoc \
		--profman-path $(HOST_OUT_EXECUTABLES)/profman \
		--apex-manifest-proto-path system/apex/proto/apex_manifest.proto \
		--bootconfig "$(PRIVATE_BOOTCONFIG)" \
		$(if $(PRIVATE_BOOTCONFIG_FILE),--bootconfig-file $(PRIVATE_BOOTCONFIG_FILE)) \
		--out-zip $@
.KATI_RESTAT: $(dexopt_common_zip)

# generate dexopt buckets for a partition (17 zips: 0-15 hashed and "dexopt" bucket)
# $(1): partition name (e.g., system)
# $(2): dexopt source zip for this partition (e.g., $(dexopt_source_zip_system))
# $(3): extra flags (e.g., --is-prebuilt)
define generate-buckets
$(1)_dexopt_buckets_intermediates := $(call intermediates-dir-for,PACKAGING,dexopt_buckets_$(1))
$(1)_dexopt_buckets_stamp := $$($(1)_dexopt_buckets_intermediates)/buckets.stamp
$(1)_dexopt_buckets_dir := $$($(1)_dexopt_buckets_intermediates)/buckets
$$($(1)_dexopt_buckets_stamp): .KATI_IMPLICIT_OUTPUTS := $$(foreach bid,$$(DEXOPT_BUCKET_IDS) dexopt,$$($(1)_dexopt_buckets_dir)/dependencies_and_metadata_$(1)_$$(bid).zip)
.KATI_RESTAT: $$(foreach bid,$$(DEXOPT_BUCKET_IDS) dexopt,$$($(1)_dexopt_buckets_dir)/dependencies_and_metadata_$(1)_$$(bid).zip)

$$($(1)_dexopt_buckets_stamp): PRIVATE_PARTITION := $(1)
$$($(1)_dexopt_buckets_stamp): PRIVATE_OUT_DIR := $$($(1)_dexopt_buckets_dir)
$$($(1)_dexopt_buckets_stamp): PRIVATE_EXTRA_FLAGS := $(3)
$$($(1)_dexopt_buckets_stamp): PRIVATE_SYSTEM_IMG := $$(dexopt_source_zip_system)
$$($(1)_dexopt_buckets_stamp): PRIVATE_SYSTEM_EXT_IMG := $$(dexopt_source_zip_system_ext)
$$($(1)_dexopt_buckets_stamp): PRIVATE_PRODUCT_IMG := $$(dexopt_source_zip_product)
$$($(1)_dexopt_buckets_stamp): PRIVATE_VENDOR_IMG := $$(dexopt_source_zip_vendor)
$$($(1)_dexopt_buckets_stamp): PRIVATE_ODM_IMG := $$(dexopt_source_zip_odm)
$$($(1)_dexopt_buckets_stamp): PRIVATE_BOOTCONFIG := $$(INTERNAL_BOOTCONFIG)
$$($(1)_dexopt_buckets_stamp): PRIVATE_BOOTCONFIG_FILE := $$(INTERNAL_BOOTCONFIG_FILE)

$$($(1)_dexopt_buckets_stamp): $$(dexopt_source_zip_system) \
          $$(dexopt_source_zip_system_ext) \
          $$(dexopt_source_zip_product) \
          $$(dexopt_source_zip_vendor) \
          $$(dexopt_source_zip_odm) \
          $$(HOST_OUT_EXECUTABLES)/dexopt_generate_bucket_context \
          $$(HOST_OUT_EXECUTABLES)/fsck.erofs \
          $$(HOST_OUT_EXECUTABLES)/debugfs \
          $$(HOST_OUT_EXECUTABLES)/aapt2 \
          $$(HOST_OUT_EXECUTABLES)/aprotoc \
          $$(HOST_OUT_EXECUTABLES)/derive_classpath \
          system/apex/proto/apex_manifest.proto \
          $$(INTERNAL_BOOTCONFIG_FILE)
	@echo "Generating buckets for $(1): $$@"
	@mkdir -p $$(PRIVATE_OUT_DIR)
	$$(HOST_OUT_EXECUTABLES)/dexopt_generate_bucket_context \
		--system-img $$(PRIVATE_SYSTEM_IMG) \
		--partition $$(PRIVATE_PARTITION) \
		--num-buckets 16 \
		--out-dir $$(PRIVATE_OUT_DIR) \
		$$(PRIVATE_EXTRA_FLAGS) \
		$$(if $$(PRIVATE_SYSTEM_EXT_IMG),--system-ext-img $$(PRIVATE_SYSTEM_EXT_IMG)) \
		$$(if $$(PRIVATE_PRODUCT_IMG),--product-img $$(PRIVATE_PRODUCT_IMG)) \
		$$(if $$(PRIVATE_VENDOR_IMG),--vendor-img $$(PRIVATE_VENDOR_IMG)) \
		$$(if $$(PRIVATE_ODM_IMG),--odm-img $$(PRIVATE_ODM_IMG)) \
		--fsck-erofs-path $$(HOST_OUT_EXECUTABLES)/fsck.erofs \
		--debugfs-path $$(HOST_OUT_EXECUTABLES)/debugfs \
		--aapt2-path $$(HOST_OUT_EXECUTABLES)/aapt2 \
		--aprotoc-path $$(HOST_OUT_EXECUTABLES)/aprotoc \
		--derive-classpath-path $$(HOST_OUT_EXECUTABLES)/derive_classpath \
		--apex-manifest-proto-path system/apex/proto/apex_manifest.proto \
		--bootconfig "$$(PRIVATE_BOOTCONFIG)" \
		$$(if $$(PRIVATE_BOOTCONFIG_FILE),--bootconfig-file $$(PRIVATE_BOOTCONFIG_FILE)) \
		$$(if $$(PRODUCT_DEX_PREOPT_DEFAULT_COMPILER_FILTER),--default-compiler-filter $$(PRODUCT_DEX_PREOPT_DEFAULT_COMPILER_FILTER))
	touch $$@

dexopt_buckets_stamp_$(1) := $$($(1)_dexopt_buckets_stamp)
dexopt_buckets_dir_$(1) := $$($(1)_dexopt_buckets_dir)
endef

# compile a dexopt bucket to produce .odex/.vdex files
# $(1): partition name (e.g., system)
# $(2): bucket ID (e.g., 0, 1, ..., 15, dexopt)
define compile-bucket
$(eval $(1)_dexopt_compile_intermediates_$(2) := $(call intermediates-dir-for,PACKAGING,dexopt_compile_$(1)_$(2))) \
$(eval $(1)_dexopt_compiled_zip_$(2) := $($(1)_dexopt_compile_intermediates_$(2))/dex2oat_$(1)_$(2).zip) \
$(eval $(1)_dexopt_symbols_zip_$(2) := $($(1)_dexopt_compile_intermediates_$(2))/symbols_$(1)_$(2).zip) \
$(eval $(1)_dexopt_bucket_zip_$(2) := $(dexopt_buckets_dir_$(1))/dependencies_and_metadata_$(1)_$(2).zip) \
$(eval $($(1)_dexopt_compiled_zip_$(2)): PRIVATE_BUCKET_ZIP := $($(1)_dexopt_bucket_zip_$(2))) \
$(eval $($(1)_dexopt_compiled_zip_$(2)): PRIVATE_SYMBOLS_ZIP := $($(1)_dexopt_symbols_zip_$(2))) \
$(eval $($(1)_dexopt_compiled_zip_$(2)): PRIVATE_COMMON_ZIP := $(dexopt_common_zip)) \
$(eval $($(1)_dexopt_compiled_zip_$(2)): .KATI_IMPLICIT_OUTPUTS := $($(1)_dexopt_symbols_zip_$(2))) \
$(eval $($(1)_dexopt_compiled_zip_$(2)): $($(1)_dexopt_bucket_zip_$(2)) $(dexopt_common_zip) $(HOST_OUT_EXECUTABLES)/dexopt_compile_bucket $(HOST_OUT_EXECUTABLES)/dex2oatd) \
$(eval $($(1)_dexopt_compiled_zip_$(2)): ; @echo "Compiling bucket $(2) for $(1): $$@"; mkdir -p $$(dir $$@); $$(HOST_OUT_EXECUTABLES)/dexopt_compile_bucket --common-zip $$(PRIVATE_COMMON_ZIP) --bucket-zip $$(PRIVATE_BUCKET_ZIP) --out-zip $$@ --symbols-zip $$(PRIVATE_SYMBOLS_ZIP) --dex2oat-path $$(HOST_OUT_EXECUTABLES)/dex2oatd) \
$(eval dexopt_compiled_zip_$(1)_$(2) := $($(1)_dexopt_compiled_zip_$(2))) \
$(eval dexopt_symbols_zip_$(1)_$(2) := $($(1)_dexopt_symbols_zip_$(2))) \
$(eval .KATI_RESTAT: $($(1)_dexopt_compiled_zip_$(2)) $($(1)_dexopt_symbols_zip_$(2))) \
$($(1)_dexopt_compiled_zip_$(2))
endef

# Generate buckets and compilation rules for each partition

# Helper list of bucket IDs
DEXOPT_BUCKET_IDS := 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15

DEXOPT_SYSTEM_OTHER_COMPILED_ZIPS :=

$(eval $(call generate-buckets,system,$(dexopt_source_zip_system),))
DEXOPT_SYSTEM_COMPILED_ZIP := $(strip $(call compile-bucket,system,dexopt))
DEXOPT_SYSTEM_OTHER_COMPILED_ZIPS += $(foreach bid,$(DEXOPT_BUCKET_IDS),$(strip $(call compile-bucket,system,$(bid))))

ifdef BUILDING_SYSTEM_EXT_IMAGE
$(eval $(call generate-buckets,system_ext,$(dexopt_source_zip_system_ext),$(if $(BOARD_PREBUILT_SYSTEM_EXTIMAGE),--is-prebuilt)))
DEXOPT_SYSTEM_EXT_COMPILED_ZIP := $(if $(BOARD_PREBUILT_SYSTEM_EXTIMAGE),,$(strip $(call compile-bucket,system_ext,dexopt)))
DEXOPT_SYSTEM_OTHER_COMPILED_ZIPS += $(foreach bid,$(DEXOPT_BUCKET_IDS),$(strip $(call compile-bucket,system_ext,$(bid))))
endif

ifdef BUILDING_PRODUCT_IMAGE
$(eval $(call generate-buckets,product,$(dexopt_source_zip_product),$(if $(BOARD_PREBUILT_PRODUCTIMAGE),--is-prebuilt)))
DEXOPT_PRODUCT_COMPILED_ZIP := $(if $(BOARD_PREBUILT_PRODUCTIMAGE),,$(strip $(call compile-bucket,product,dexopt)))
DEXOPT_SYSTEM_OTHER_COMPILED_ZIPS += $(foreach bid,$(DEXOPT_BUCKET_IDS),$(strip $(call compile-bucket,product,$(bid))))
endif

ifdef BUILDING_VENDOR_IMAGE
$(eval $(call generate-buckets,vendor,$(dexopt_source_zip_vendor),$(if $(BOARD_PREBUILT_VENDORIMAGE),--is-prebuilt)))
DEXOPT_VENDOR_COMPILED_ZIP := $(if $(BOARD_PREBUILT_VENDORIMAGE),,$(strip $(call compile-bucket,vendor,dexopt)))
DEXOPT_SYSTEM_OTHER_COMPILED_ZIPS += $(foreach bid,$(DEXOPT_BUCKET_IDS),$(strip $(call compile-bucket,vendor,$(bid))))
endif

ifdef BUILDING_ODM_IMAGE
$(eval $(call generate-buckets,odm,$(dexopt_source_zip_odm),$(if $(BOARD_PREBUILT_ODMIMAGE),--is-prebuilt)))
DEXOPT_ODM_COMPILED_ZIP := $(if $(BOARD_PREBUILT_ODMIMAGE),,$(strip $(call compile-bucket,odm,dexopt)))
DEXOPT_SYSTEM_OTHER_COMPILED_ZIPS += $(foreach bid,$(DEXOPT_BUCKET_IDS),$(strip $(call compile-bucket,odm,$(bid))))
endif

_system_other_odex_marker_zip := $(dexopt_common_intermediates)/system-other-odex-marker.zip
$(_system_other_odex_marker_zip): $(HOST_OUT_EXECUTABLES)/soong_zip
	@rm -rf $@
	@mkdir -p $(dir $@)
	@touch $@.tmp
	$(hide) $< -o $@ -e system-other-odex-marker -f $@.tmp
DEXOPT_SYSTEM_OTHER_COMPILED_ZIPS += $(_system_other_odex_marker_zip)
_system_other_odex_marker_zip :=

all_dexopt_symbols_zips := $(strip $(foreach p,system system_ext product vendor odm,$(foreach bid,$(DEXOPT_BUCKET_IDS) dexopt,$(dexopt_symbols_zip_$(p)_$(bid)))))

my_legacy_dexopt_symbols := $(strip $(foreach m,$(ALL_MODULES),\
  $(if $(filter $(ALL_MODULES.$(m).INSTALLED),$(ALL_DEFAULT_INSTALLED_MODULES)),\
    $(ALL_MODULES.$(m).LEGACY_DEXOPT_SYMBOLS))))

dexopt_symbols_unzip_stamp := $(call intermediates-dir-for,PACKAGING,unzip_dexopt_symbols)/unzip.stamp

$(dexopt_symbols_unzip_stamp): PRIVATE_LEGACY_DEXOPT_SYMBOLS := $(my_legacy_dexopt_symbols)
$(dexopt_symbols_unzip_stamp): $(all_dexopt_symbols_zips) $(HOST_OUT_EXECUTABLES)/zipsync $(foreach pair,$(my_legacy_dexopt_symbols),$(call word-colon,1,$(pair)))
	@echo "Extracting dexopt symbols"
	$(hide) $(HOST_OUT_EXECUTABLES)/zipsync -d $(PRODUCT_OUT)/symbols/dexopt $(all_dexopt_symbols_zips)
	$(foreach pair,$(PRIVATE_LEGACY_DEXOPT_SYMBOLS),\
	  mkdir -p $(dir $(PRODUCT_OUT)$(call word-colon,2,$(pair))) && \
	  cp $(call word-colon,1,$(pair)) $(PRODUCT_OUT)$(call word-colon,2,$(pair)) &&) true
	$(hide) mkdir -p $(dir $@) && touch $@

my_legacy_dexopt_symbols :=

droidcore-unbundled: $(dexopt_symbols_unzip_stamp)

endif # USE_BUILD_TIME_DEXOPT
