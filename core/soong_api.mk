# Config for Soong API
_sv_var_names := $(sort \
$(_product_single_value_vars) \
TARGET_ARCH \
TARGET_ARCH_VARIANT \
TARGET_2ND_ARCH \
TARGET_2ND_ARCH_VARIANT \
)

_lv_var_names := \
$(sort $(filter \
PRODUCT_COPY_FILES \
PRODUCT_PACKAGES \
PRODUCT_PACKAGES_DEBUG \
PRODUCT_PACKAGES_ENG \
PRODUCT_SOONG_NAMESPACES,$(_product_list_vars)))

$(call json_start)
  $(call add_json_map,product)
    $(foreach v,$(_sv_var_names), \
      $(call add_json_str, $v, $(subst ",\",$($v))) \
    )
    $(foreach v,$(_lv_var_names), \
      $(call add_json_str_array, $v, $($v)) \
    )
  $(call end_json_map)
  $(call add_json_map,flags)
    $(foreach flag,$(_ALL_RELEASE_FLAGS),\
      $(call add_json_str,$(flag),$(_ALL_RELEASE_FLAGS.$(flag).VALUE)))
  $(call end_json_map)
$(call json_end)

_CONFIG_1_JSON := $(SOONG_OUT_DIR)/soong_api/$(TARGET_PRODUCT)/config-1.json

$(shell mkdir -p $(dir $(_CONFIG_1_JSON)))
$(file >$(_CONFIG_1_JSON).tmp,$(json_contents))

$(shell if ! cmp -s $(_CONFIG_1_JSON).tmp $(_CONFIG_1_JSON); then \
    mv $(_CONFIG_1_JSON).tmp $(_CONFIG_1_JSON); \
  else \
    rm $(_CONFIG_1_JSON).tmp; \
  fi)
