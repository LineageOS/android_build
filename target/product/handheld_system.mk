#
# Copyright (C) 2018 The Android Open Source Project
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

# This makefile contains the system partition contents for
# a generic phone or tablet device. Only add something here if
# it definitely doesn't belong on other types of devices (if it
# does, use base_system.mk).
$(call inherit-product, $(SRC_TARGET_DIR)/product/media_system.mk)
$(call inherit-product-if-exists, frameworks/base/data/fonts/fonts.mk)
$(call inherit-product-if-exists, external/gf-fonts/dancingscript/fonts.mk)
$(call inherit-product-if-exists, external/gf-fonts/carroisgothicsc/fonts.mk)
$(call inherit-product-if-exists, external/gf-fonts/comingsoon/fonts.mk)
$(call inherit-product-if-exists, external/gf-fonts/cutivemono/fonts.mk)
$(call inherit-product-if-exists, external/gf-fonts/sourcesanspro/fonts.mk)
$(call inherit-product-if-exists, external/noto-fonts/fonts.mk)
$(call inherit-product-if-exists, external/roboto-fonts/fonts.mk)
$(call inherit-product-if-exists, external/roboto-flex-fonts/fonts.mk)
$(call inherit-product-if-exists, external/roboto-mono/fonts.mk)
$(call inherit-product-if-exists, external/hyphenation-patterns/patterns.mk)
$(call inherit-product-if-exists, frameworks/base/data/keyboards/keyboards.mk)
$(call inherit-product-if-exists, frameworks/webview/chromium/chromium.mk)

# When adding a module to this block, you must also add it to the deps of the
# `system_image_defaults` module in target/product/generic/Android.bp.
# See tools/filelistdiff/README.md for more details.
#
# LINT.IfChange
PRODUCT_PACKAGES += \
    android.software.window_magnification.prebuilt.xml \
    BasicDreams \
    BlockedNumberProvider \
    BluetoothMidiService \
    BookmarkProvider \
    BuiltInPrintService \
    CalendarProvider \
    cameraserver \
    CameraExtensionsProxy \
    CaptivePortalLogin \
    CertInstaller \
    CredentialManager \
    DeviceAsWebcam \
    DeviceDiagnostics \
    DownloadProviderUi \
    EasterEgg \
    ExternalStorageProvider \
    FusedLocation \
    InputDevices \
    KeyChain \
    librs_jni \
    ManagedProvisioning \
    MmsService \
    MtpService \
    MusicFX \
    PacProcessor \
    preinstalled-packages-platform-handheld-system.xml \
    PrintRecommendationService \
    PrintSpooler \
    PrivateSpace \
    ProxyHandler \
    screenrecord \
    SharedStorageBackup \
    SimAppDialog \
    TeleService \
    UserDictionaryProvider \
    VpnDialogs \
    vr \

ifneq ($(RELEASE_NATIVE_OMAPI),true)
ifneq ($(RELEASE_NATIVE_OMAPI_CUTTLEFISH),true)
PRODUCT_PACKAGES += SecureElement
endif
endif

ifeq ($(RELEASE_ACONFIG_INCLUDE_CONTACTS_PICKER_APP),true)
  PRODUCT_PACKAGES += ContactsPicker
endif

ifeq ($(RELEASE_ACONFIG_INCLUDE_EYE_DROPPER_APP),true)
  PRODUCT_PACKAGES += EyeDropper
endif

# DocumentsUI is the legacy file manager, but it should not be added
# if the Files apex is part of this release.
# Its either com.android.files apex, or DocumentsUI, never both.
ifneq ($(RELEASE_FILES_MODULE),true)
 PRODUCT_PACKAGES += DocumentsUI
endif

# Choose the correct products based on HSUM status
ifeq ($(PRODUCT_USE_HSUM),true)
  PRODUCT_PACKAGES += TelephonyProviderHsum
else
  PRODUCT_PACKAGES += TelephonyProvider
endif

PRODUCT_PACKAGES += $(RELEASE_PACKAGE_VIRTUAL_CAMERA)
# Set virtual_camera_service_enabled soong config variable based on the
# RELEASE_PACKAGE_VIRTUAL_CAMERA build. virtual_camera_service_enabled soong config
# variable is used to prevent accessing the service when it's not present in the build.
$(call soong_config_set,vdm,virtual_camera_service_enabled,$(if $(RELEASE_PACKAGE_VIRTUAL_CAMERA),true,false))

PRODUCT_SYSTEM_SERVER_APPS += \
    FusedLocation \
    InputDevices \
    KeyChain \

ifeq ($(RELEASE_TELECOM_MAINLINE_MODULE),true)
    PRODUCT_PACKAGES += \
        TelecomShim \

    PRODUCT_SYSTEM_SERVER_APPS += \
        TelecomShim \

else
  PRODUCT_PACKAGES += \
      Telecom \
      TelecomUi \
      TelecomServiceResources \

  PRODUCT_SYSTEM_SERVER_APPS += \
      Telecom \
      TelecomUi \
      TelecomServiceResources \

endif

PRODUCT_PACKAGES += framework-audio_effects.xml

# Traceur for debug only
PRODUCT_PACKAGES_ENG += \
    Traceur

# LINT.ThenChange(/target/product/generic/Android.bp)
