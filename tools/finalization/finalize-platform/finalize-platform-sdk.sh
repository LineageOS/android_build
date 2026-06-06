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

# build the SDK
temp_set_prospective_sdk_version_full "$MAJOR.$MINOR"
temp_set_sdk_ext_version "$SDK_EXT_VERSION"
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
