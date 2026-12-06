#
# Copyright (C) 2019 The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#      http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
#

# Base modules and settings for the system_ext partition.
#
# When adding a module to this block, you must also add it to the deps of the
# `system_ext_image_defaults` module in target/product/generic/Android.bp.
# See tools/filelistdiff/README.md for more details.
#
# LINT.IfChange
PRODUCT_PACKAGES += \
    build_flag_system_ext \
    fs_config_dirs_system_ext \
    fs_config_files_system_ext \
    group_system_ext \
    passwd_system_ext \
    SatelliteClient \
    selinux_policy_system_ext \
    system_ext_manifest.xml \
    system_ext-build.prop \

# AppFunction Extensions
ifeq (,$(RELEASE_REMOVE_APPFUNCTION_SIDECAR))
    $(call inherit-product, $(SRC_TARGET_DIR)/product/app_function_extensions.mk)
endif

# Safety Evaluator System Extension
ifeq ($(RELEASE_SAFETY_EVALUATOR_EXTENSION),true)
    $(call inherit-product, $(SRC_TARGET_DIR)/product/safety_evaluator_extensions.mk)
endif

ifeq ($(RELEASE_DISABLE_WIFICOND),true)
    # Devices shipping API Level 33 and below may rely on wificond to
    # implement libwifikeystorehal
    PRODUCT_PACKAGES_SHIPPING_API_LEVEL_33 += wificond
else
    # Include wificond if the RELEASE_DISABLE_WIFICOND build flag is false
    PRODUCT_PACKAGES += wificond
endif
# LINT.ThenChange(/target/product/generic/Android.bp)

# Base modules when shipping api level is less than or equal to 34
PRODUCT_PACKAGES_SHIPPING_API_LEVEL_34 += \
    hwservicemanager \
    android.hidl.allocator@1.0-service \
    android.hidl.memory@1.0-impl \
