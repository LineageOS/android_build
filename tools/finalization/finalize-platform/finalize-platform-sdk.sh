#!/bin/bash
#
# Copyright (C) 2026 The Android Open Source Project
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

if [[ "$(readlink $TOP/prebuilts/sdk/latest)" == "$MAJOR.$MINOR" ]]; then
    info "finalize-platform-sdk: already done, exit early"
    return
fi

# add Build.VERSION_CODES_FULL.CINNAMON_BUN_1
apply_patches \
    frameworks/base \
    "$BUNDLED_PATCHES"/frameworks/base/0001-Add-Build.VERSION_CODES_FULL.CINNAMON_BUN_1.patch

# Update SdkExtensions database (must be done in conjunction with updating
# RELEASE_PLATFORM_SDK_EXTENSION_VERSION)
m gen_sdk
gen_sdk --database \
    "$TOP/packages/modules/SdkExtensions/gen_sdk/extensions_db.textpb" \
    --action new_sdk \
    --sdk $SDK_EXT_VERSION
git_commit \
    packages/modules/SdkExtensions \
<<EOF
Add new SDK extension version $SDK_EXT_VERSION

Bug: $BUG
Test: N/A
Flag: NONE platform SDK finalization
EOF

# set SDK extension versions (or $SDK_EXT_VERSION won't appear in api-versions.xml)
for release_config in $RELEASE_CONFIG trunk trunk_staging; do
    set_build_flag_and_commit $release_config RELEASE_PLATFORM_SDK_EXTENSION_VERSION=$SDK_EXT_VERSION
done

# build the SDK
temp_set_prospective_sdk_version_full "$MAJOR.$MINOR"
m sdk sdk_repo dist
cleanup_temp_overrides

# populate prebuilts/sdk
#
# Will update these files under prebuilts/sdk/$MAJOR.$MINOR, and
# prebuilts/sdk/{Android.bp,latest}
m unpack-platform-sdk
unpack-platform-sdk \
    --dist-dir "$DIST_DIR" \
    --android-top "$TOP" \
    --version "$MAJOR.$MINOR"
git_commit \
    prebuilts/sdk \
<<EOF
Finalize platform SDK for Android $MAJOR.$MINOR

Files imported from ab/$BUILD_NUMBER.

Bug: $BUG
Test: N/A
Flag: NONE platform SDK finalization
EOF
