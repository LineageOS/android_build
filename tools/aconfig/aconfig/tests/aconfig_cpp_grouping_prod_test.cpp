/*
 * Copyright (C) 2024 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

#include <gtest/gtest.h>
#include <android-base/file.h>
#include <sys/stat.h>
#include <string>

#include "com_android_aconfig_test_cpp_member.h"

using namespace com::android::aconfig::test::cpp::member;

namespace {

std::string find_storage_dir() {
    std::string base_dir = android::base::GetExecutableDirectory();
    std::string dummy;
    if (android::base::Realpath(base_dir + "/maps/system.package.map", &dummy)) {
        return base_dir;
    }
    if (android::base::Realpath("maps/system.package.map", &dummy)) {
        return ".";
    }
    if (android::base::Realpath(base_dir + "/aconfig_test_cpp_grouping_storage_files/maps/system.package.map", &dummy)) {
        return base_dir + "/aconfig_test_cpp_grouping_storage_files";
    }
    return base_dir;
}

void setup_custom_storage(const std::string& target_dir, const std::string& src_dir) {
    mkdir((target_dir + "/maps").c_str(), 0775);
    mkdir((target_dir + "/boot").c_str(), 0775);
    std::string content;
    android::base::ReadFileToString(src_dir + "/maps/system.package.map", &content);
    android::base::WriteStringToFile(content, target_dir + "/maps/system.package.map");
    android::base::ReadFileToString(src_dir + "/maps/system.flag.map", &content);
    android::base::WriteStringToFile(content, target_dir + "/maps/system.flag.map");
    android::base::ReadFileToString(src_dir + "/boot/system.val", &content);
    android::base::WriteStringToFile(content, target_dir + "/boot/system.val");
}

} // namespace

class AconfigCppGroupingProdTest : public ::testing::Test {
protected:
    void SetUp() override {
        src_storage_dir_ = find_storage_dir();
        setup_custom_storage(temp_dir_.path, src_storage_dir_);
    }

    TemporaryDir temp_dir_;
    std::string src_storage_dir_;
};

// Case 1: RW member flag evaluating group A storage
TEST_F(AconfigCppGroupingProdTest, TestRwGroupedFlagA) {
    auto provider = get_flag_provider_for_internal_testing(temp_dir_.path);
    ASSERT_TRUE(provider->rw_grouped_flag_a());
}

// Case 2: Fixed RO member flag
TEST_F(AconfigCppGroupingProdTest, TestRoGroupedFlagA) {
    auto provider = get_flag_provider_for_internal_testing(temp_dir_.path);
    ASSERT_TRUE(provider->ro_grouped_flag_a());
    ASSERT_TRUE(ro_grouped_flag_a());
}

// Case 3: RW member flag evaluating multi-group B storage
TEST_F(AconfigCppGroupingProdTest, TestRwGroupedFlagB) {
    auto provider = get_flag_provider_for_internal_testing(temp_dir_.path);
    ASSERT_TRUE(provider->rw_grouped_flag_b());
}

// Case 4: Member flag with inactive group flag fallback
TEST_F(AconfigCppGroupingProdTest, TestInactiveGroupedFlag) {
    auto provider = get_flag_provider_for_internal_testing(temp_dir_.path);
    ASSERT_FALSE(provider->inactive_grouped_flag());
}

// Case 5: Custom storage directory injection
TEST_F(AconfigCppGroupingProdTest, TestCustomStorageInjection) {
    auto provider = get_flag_provider_for_internal_testing(temp_dir_.path);
    ASSERT_TRUE(provider->rw_grouped_flag_a());
    ASSERT_TRUE(provider->rw_grouped_flag_b());
}

// Case 6: Fallback for nonexistent storage directory
TEST_F(AconfigCppGroupingProdTest, TestNonexistentStorageFallback) {
    auto provider = get_flag_provider_for_internal_testing("/nonexistent_dir_12345");
    // When storage files are absent, flags gracefully fallback to group default values
    ASSERT_TRUE(provider->rw_grouped_flag_a());
    ASSERT_TRUE(provider->ro_grouped_flag_a());
    ASSERT_TRUE(provider->rw_grouped_flag_b());
    ASSERT_FALSE(provider->inactive_grouped_flag());
}

// Case 7: Default constructor fallback
TEST_F(AconfigCppGroupingProdTest, TestDefaultConstructorFallback) {
    auto provider = get_flag_provider_for_internal_testing();
    // Default constructor uses /metadata/aconfig/maps/system.package.map which doesn't exist on host, falling back to group defaults
    ASSERT_TRUE(provider->rw_grouped_flag_a());
    ASSERT_TRUE(provider->ro_grouped_flag_a());
    ASSERT_TRUE(provider->rw_grouped_flag_b());
    ASSERT_FALSE(provider->inactive_grouped_flag());
}
