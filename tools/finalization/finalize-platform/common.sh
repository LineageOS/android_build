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

export TARGET_PRODUCT=sdk
export TARGET_RELEASE=$RELEASE_CONFIG
export TARGET_BUILD_VARIANT=userdebug

# Print a debug message
function info() {
    local timestamp="$(date +'%Y-%m-%d %H:%M:%S')"
    if [[ -t 1 ]]; then
        echo -e "\e[90m${timestamp} \e[33mINFO\e[0m $1"
    else
        echo -e "${timestamp} INFO $1"
    fi
}

# Print an error message
function error() {
    local timestamp="$(date +'%Y-%m-%d %H:%M:%S')"
    if [[ -t 1 ]]; then
        echo -e "\e[90m${timestamp} \e[31mERROR\e[0m $1"
    else
        echo -e "${timestamp} ERROR $1"
    fi
}

# Calculate the top of the android source tree
TOP="${ANDROID_BUILD_TOP:-$(readlink -f $(dirname "${BASH_SOURCE[0]}")/../../../../..)}"
export ANDROID_BUILD_TOP="$TOP"

# The build server sets DIST_DIR, use a sane default for local builds
export DIST_DIR=${DIST_DIR:-$TOP/out/dist}

# Directory that holds the static patches that are included in this script (in
# contrast to the user supplied --patch-dir directory that is used to
# dynamically create or apply patches)
BUNDLED_PATCHES="$(readlink -f $(dirname "${BASH_SOURCE[0]}")/patches)"

# Add the soong and host bin directories to the PATH so that tools can be found by CI
export PATH="$TOP/build/soong/bin:$PATH"
export PATH="$TOP/${OUT_DIR:-out}/host/linux-x86/bin:$PATH"

# This is only set if running on the build server
RUNNING_ON_BUILD_SERVER=${BUILD_NUMBER:=}

# The current build ID (set if running on a build server)
BUILD_NUMBER=${BUILD_NUMBER:=local-build}

# Paths to all projects that this tool (potentially) modifies
declare -a PROJECTS
PROJECTS+=(build/release)
PROJECTS+=(build/soong)
PROJECTS+=(cts)
PROJECTS+=(development)
PROJECTS+=(frameworks/base)
PROJECTS+=(frameworks/libs/modules-utils)
PROJECTS+=(frameworks/opt/net/wifi)
PROJECTS+=(libcore)
PROJECTS+=(packages/apps/Settings)
PROJECTS+=(packages/modules/Permission)
PROJECTS+=(packages/modules/SdkExtensions)
PROJECTS+=(packages/modules/common)
PROJECTS+=(platform_testing)
PROJECTS+=(prebuilts/abi-dumps/ndk)
PROJECTS+=(prebuilts/abi-dumps/platform)
PROJECTS+=(prebuilts/sdk)
PROJECTS+=(tools/platform-compat)
PROJECTS+=(vendor/google/release)
PROJECTS+=(vendor/google_shared/build/release)
PROJECTS+=($(cd $TOP && find -L prebuilts/module_sdk -mindepth 1 -maxdepth 1 -type d))

for project in $(cd $BUNDLED_PATCHES && find -L * -type f | xargs dirname | sort -u); do
    if [[ ! " ${PROJECTS[*]} " =~ " ${project} " ]]; then
        error "$project has bundled patches but is not part of PROJECTS"
        exit 1
    fi
done

# Define the m function to run the build.
function m() {
    "$TOP/build/soong/soong_ui.bash" --make-mode \
        "TARGET_PRODUCT=$TARGET_PRODUCT" \
        "TARGET_RELEASE=$TARGET_RELEASE" \
        "TARGET_BUILD_VARIANT=$TARGET_BUILD_VARIANT" \
        "$@"
}

function git() {
    if [[ $RUNNING_ON_BUILD_SERVER ]]; then
        $(which git) \
            -c init.defaultBranch=main \
            -c user.email=buildbot@google.com \
            -c user.name=BuildBot \
            "$@"
    else
        $(which git) "$@"
    fi
}

# Create a git commit.
#
# Will create the topic $BRANCH and add all modified files in a given project
# before committing the changes.
#
# $1: project path relative to $TOP
# stdin: commit message
function git_commit() {
    local project="$1"
    if [[ -z "$(git -C $project status --short)" ]]; then
        echo "git_commit: repository $project clean, exit early"
        return
    fi

    pushd "$TOP/$project"
    if [[ "$(git branch --show-current)" != "$BRANCH" ]]; then
        git checkout -b "$BRANCH" goog/main
    fi
    git add .
    git commit -F -
    popd
}

# Fetch patches from a completed job on the build server
#
# $1: path to directory in which to store the patch files
# $2: build target on the build server, e.g. finalize-ndk
# $3: (optional) build server job ID; if not provided defaults to the latest
#     known good build
function download_patches_to_patchdir() {
    local patch_dir="$1"
    local build_server_target="$2"
    local build_server_id="$3"

    if [[ -z "$build_server_id" ]]; then
        build_server_id="$(/google/bin/releases/android/ab/ab.par \
            green_cl \
            --branch git_main-sdk_finalization-release \
            --target $build_server_target \
            --custom_raw_format='{o[buildId]}')"
    fi

    mkdir -p $patch_dir
    pushd "$patch_dir"
    /google/bin/releases/android/fetch_artifact/fetch_artifact.par \
        --parallelism 8 \
        --preserve_directory_structure \
        --bid $build_server_id \
        --target $build_server_target \
        'patches/**/*'
    popd
}

# Traverse the Android tree and create patch files for all commits on the topic
# $BRANCH.
#
# $1: path to directory in which to store the patch files
function format_patches_into_patchdir() {
    local patch_dir="$1"
    mkdir -p $patch_dir

    for project in "${PROJECTS[@]}"; do
        pushd "$TOP/$project"
        if [[ "$(git branch --show-current)" == "$BRANCH" ]]; then
            mkdir -p "$patch_dir/$project"
            git format-patch -o "$patch_dir/$project" "$BRANCH" ^goog/main
        fi
        popd
    done
}

# Create the topic $BRANCH and apply patches to a given project
#
# $1: project path relative to $TOP
# $2, ...: paths to patch files to apply
function apply_patches() {
    local project="$1"
    shift

    pushd "$TOP/$project"
    if [[ "$(git branch --show-current)" != "$BRANCH" ]]; then
        if [[ $RUNNING_ON_BUILD_SERVER ]]; then
            git checkout -b "$BRANCH"
        else
            git checkout -b "$BRANCH" goog/main
        fi
    fi
    git am --whitespace=nowarn $*
    if [[ ! $RUNNING_ON_BUILD_SERVER ]]; then
        # the CLs were presumably downloaded from the build server; claim
        # ownership of them to be able to upload them to gerrit
        git rebase --exec 'git commit --amend --reset-author -C HEAD' goog/main
    fi
    popd
}

# Create the topic $BRANCH and apply patches to the Android tree
#
# The patches are expected to have been created by
# format_patches_into_patchdir.
#
# $1: path to directory of patches
function apply_patches_from_patchdir() {
    local patch_dir="$1"
    if [[ ! -d "$patch_dir" ]]; then
        info "nothing to do: patch directory does not exist: $patch_dir"
        return
    fi

    if [[ $(find -L "$patch_dir" -type f | wc -l) -eq 0 ]]; then
        info "nothing to do: no patches found in $patch_dir"
        return
    fi

    for absolute_project_path in $(find -L "$patch_dir" -type f | xargs dirname | sort -u); do
        relative_project_path="${absolute_project_path#$patch_dir/}"
        # Hack to remove stray patches/ folder. NOOP if there isn't one
        project="${relative_project_path#patches/}"
        apply_patches \
            "$project" \
            $(find -L "$absolute_project_path" -name "*.patch" | sort)
    done
}

# Prepare the Android tree for git write operations (needed if running on the
# build server)
#
# The build servers use read-only git worktrees. Replace these with local git
# repositories to allow the creation of git commits.
function setup_build_server() {
    if [[ ! $RUNNING_ON_BUILD_SERVER ]]; then
        error "setup_build_server should only be called when running on a build server"
        exit 1
    fi

    echo "== Build server debug info start =="

    # Temporary debug info
    find --version

    local prebuilt_cached="$TOP/out/prebuilt_cached"
    if [[ -d "${prebuilt_cached}" ]]; then
      pushd ${prebuilt_cached}
      echo "These are the files passed in from previous builds:"
      find -L $(pwd) -type f
      popd
    else
      echo "No prebuilt_cached directory found at: ${prebuilt_cached}"
    fi

    # Might as well dump this
    env

    echo "== Build server debug info end =="

    for project in "${PROJECTS[@]}"; do
        pushd "$TOP/$project"
        rm .git # regular file when using git worktrees
        git init
        git add .
        git commit --quiet --allow-empty -m "base commit"
        git tag goog/main
        popd
    done
}

# Global array to hold files modified by temp flag overrides
declare -a TEMP_OVERRIDE_FILES

function add_temp_override_cleanup() {
    TEMP_OVERRIDE_FILES+=("$1")
}

function cleanup_temp_overrides() {
    info "Cleaning up temporary flag overrides..."
    # Execute in reverse order of addition (LIFO)
    for (( i=${#TEMP_OVERRIDE_FILES[@]}-1; i>=0; i-- )); do
        local file="${TEMP_OVERRIDE_FILES[i]}"
        if [[ -n "$file" ]]; then
            info "Reverting changes to $file"
            if git -C "$(dirname "$file")" ls-files --error-unmatch "$(basename "$file")" >/dev/null 2>&1; then
                git -C "$(dirname "$file")" checkout -- "$(basename "$file")"
            else
                rm -f "$file"
            fi
        fi
    done
    TEMP_OVERRIDE_FILES=()
}

# Helper to execute build-flag set and return modified files.
#
# $1: the release config
# $2, ...: KEY=VALUE pairs of build flags and the value to assign them
function set_build_flag() {
    local release_config="$1"
    shift

    info "Setting flags $@ for release $release_config" >&2

    # Run build-flag and capture output
    local output
    output=$(build-flag --quiet --release=$release_config set $@ 2>&1)

    # Parse output to find modified files
    # Strip 'm' ANSI codes (text styling like bold) as observed in tool output.
    local last_line
    last_line=$(echo "$output" | grep -v "^$" | tail -n 1 | sed -E 's/\x1B\[[0-9;]*m//g')

    local modified_files=""
    if [[ "$last_line" == Added/Updated:* ]]; then
        modified_files="${last_line#Added/Updated: }"
    else
        error "Failed to extract modified files from build-flag output"
        exit 1
    fi

    echo "$modified_files"
}

# Set build flags for the given release config and commit changes.
#
# $1: the release config
# $2, ...: KEY=VALUE pairs of build flags and the value to assign them
function set_build_flag_and_commit() {
    local release_config="$1"
    local modified_files=$(set_build_flag "$@")

    # Find projects for files and commit using git command to find root
    local modified_projects=()
    for file in $modified_files; do
        local abs_root=$(git -C "$(dirname "$file")" rev-parse --show-toplevel)
        local rel_root="${abs_root#$TOP/}"
        modified_projects+=("$rel_root")
    done

    local unique_projects=($(echo "${modified_projects[@]}" | tr ' ' '\n' | sort -u))

    for p in "${unique_projects[@]}"; do
        git_commit "$p" <<EOF
$release_config: update SDK related build flag(s)

Bug: $BUG
Test: N/A
Flag: NONE platform SDK finalization
EOF
    done
}

# Helper to set flag values in textproto files temporarily.
# Must be manually cleaned up by calling cleanup_temp_overrides.
#
# $1, ...: KEY=VALUE pairs of build flags and the value to assign them
function temp_set_flag_value() {
    local modified_files=$(set_build_flag "$TARGET_RELEASE" "$@")
    for file in $modified_files; do
        add_temp_override_cleanup "$file"
    done
}

# Temporarily set RELEASE_PLATFORM_PROSPECTIVE_SDK_VERSION_FULL.
# Must be manually cleaned up by calling cleanup_temp_overrides.
#
# $1: value to assign to the flag
function temp_set_prospective_sdk_version_full() {
    local value="$1"
    temp_set_flag_value "RELEASE_PLATFORM_PROSPECTIVE_SDK_VERSION_FULL=$value"
}

function temp_set_sdk_ext_version() {
    local value="$1"
    temp_set_flag_value "RELEASE_PLATFORM_SDK_EXTENSION_VERSION=$value"
}

# Temporarily set RELEASE_PLATFORM_SDK_VERSION_FULL and RELEASE_PLATFORM_SDK_VERSION.
# Must be manually cleaned up by calling cleanup_temp_overrides.
#
# $1: major part of the SDK version
# $2: minor part of the SDK version
function temp_set_sdk_version_full() {
    local major="$1"
    local minor="$2"

    if [[ -z "$major" || -z "$minor" ]]; then
        error "temp_set_sdk_version_full requires major and minor"
        exit 1
    fi

    temp_set_flag_value "RELEASE_PLATFORM_SDK_VERSION_FULL=$major.$minor" "RELEASE_PLATFORM_SDK_VERSION=$major"
}

# Generate a report of finalized flags and API changes.
function generate_report() {
    report="$DIST_DIR/logs/finalization-report.txt"
    rm -f "$report"
    mkdir -p "$DIST_DIR/logs"

    pushd "$TOP/prebuilts/sdk"

    local tmp_dir
    tmp_dir=$(mktemp -d)

    # Extract files from goog/main:latest
    local previous_latest
    previous_latest=$(git show goog/main:latest)

    local previous_finalized_flags="$tmp_dir/finalized-flags.txt"
    git show "goog/main:$previous_latest/finalized-flags.txt" > "$previous_finalized_flags"

    echo "### flag(s) added ###" >> "$report"
    diff "$previous_finalized_flags" latest/finalized-flags.txt | grep -e '^> ' | cut -c3- >> "$report"
    echo >> "$report"

    echo "### flag(s) removed ###" >> "$report"
    diff "$previous_finalized_flags" latest/finalized-flags.txt | grep -e '^< ' | cut -c3- >> "$report"
    echo >> "$report"

    for surface in public system system-server module-lib; do
        echo "### $surface/data/api-versions.xml diff ###" >> "$report"

        local previous_api_versions="$tmp_dir/${surface}_api-versions.xml"
        git show "goog/main:$previous_latest/$surface/data/api-versions.xml" > "$previous_api_versions"

        # diff returns non-zero if a diff was found, which clashes with set -e,
        # use "diff ... || true" to discard the non-zero return value
        diff "$previous_api_versions" "latest/$surface/data/api-versions.xml" >> "$report" || true
        echo >> "$report"
    done

    # Clean up temp directory
    rm -rf "$tmp_dir"
    popd
}
