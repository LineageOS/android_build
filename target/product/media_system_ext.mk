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

# This makefile contains the system_ext partition contents for
# media-capable devices (non-wearables). Only add something here
# if it definitely doesn't belong on wearables. Otherwise, choose
# base_system_ext.mk.
$(call inherit-product, $(SRC_TARGET_DIR)/product/base_system_ext.mk)

# When adding a module to this block, you must also add it to the deps of the
# `system_ext_image_defaults` module in target/product/generic/Android.bp.
# See tools/filelistdiff/README.md for more details.
#
# LINT.IfChange
PRODUCT_PACKAGES += \
    StatementService \
    preinstalled-packages-media-system-ext.xml \

# Window Extensions
ifneq ($(PRODUCT_IS_ATV),true)
    $(call inherit-product, $(SRC_TARGET_DIR)/product/window_extensions_base.mk)
endif

# Computer Control Extensions
ifeq ($(RELEASE_PACKAGE_COMPUTER_CONTROL),true)
    ifneq ($(PRODUCT_IS_ATV),true)
        PRODUCT_PACKAGES += \
            com.android.extensions.computercontrol \

    endif
endif
# LINT.ThenChange(/target/product/generic/Android.bp)
