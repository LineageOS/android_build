/*
 * Copyright (C) 2026 The Android Open Source Project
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

package com.android.soong.api.common;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import com.android.soong.api.proto.Config;
import com.android.soong.api.proto.Module;
import com.android.soong.api.proto.TestConfig;
import com.android.soong.api.proto.TestOwnershipInfo;
import com.android.soong.api.proto.ClassOwner;
import java.util.List;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.JUnit4;

@RunWith(JUnit4.class)
public class ModuleConverterTest {

    @Test
    public void testConvertToProto_baseModuleAttributes() {
        String json = """
                {
                  "name": "libc",
                  "type": "cc_library",
                  "namespace": "my_namespace",
                  "install_files": ["/system/lib/libc.so"],
                  "built_files": ["out/libc.so"],
                  "team": "my_team"
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertEquals("libc", module.getName());
        assertEquals("cc_library", module.getType());
        assertEquals("my_namespace", module.getSoongNamespace());
        assertEquals(1, module.getInstallFilesList().size());
        assertEquals("/system/lib/libc.so", module.getInstallFiles(0));
        assertEquals(1, module.getBuiltFilesList().size());
        assertEquals("out/libc.so", module.getBuiltFiles(0));
        assertEquals("my_team", module.getTeam());
    }

    @Test
    public void testConvertToProto_TeamModuleAttributes() {
        String json = """
                {
                  "name": "team1",
                  "type": "team",
                  "trendy_team_id": "my_team_id"
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertEquals("team1", module.getName());
        assertEquals("team", module.getType());
        assertEquals("my_team_id", module.getTeamInfo().getTrendyTeamId());
    }

    @Test
    public void testConvertToProto_testTriggerMapping() {
        String json = """
                {
                  "name": "my_test_trigger",
                  "type": "test_trigger",
                  "test_imports": ["path/to/import/A"],
                  "test_workflows": ["wf_desktop_postsubmit"]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertTrue(module.hasTestConfig());
        TestConfig config = module.getTestConfig();
        assertTrue(config.hasTrigger());

        assertEquals("path/to/import/A", config.getTrigger().getImportPaths(0));
        assertEquals("wf_desktop_postsubmit", config.getTrigger().getWorkflowReferences().getWorkflowNames(0));
    }

    @Test
    public void testConvertToProto_testExecutionPlanMapping() {
        String json = """
                {
                  "name": "my_ep",
                  "type": "test_execution_plan",
                  "test_modules": [
                    {
                      "module": "mod1",
                      "module_args": ["--flag"]
                    }
                  ],
                  "test_args": ["--global-arg"]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        TestConfig config = module.getTestConfig();
        assertTrue(config.hasExecutionPlan());

        assertEquals("--global-arg", config.getExecutionPlan().getArgs(0));
        assertEquals("mod1", config.getExecutionPlan().getTests(0).getTestModule());
        assertEquals("--flag", config.getExecutionPlan().getTests(0).getModuleArgs(0));
    }

    @Test
    public void testConvertToProto_licenseMapping() {
        // Verify that a module of logical type 'license' is correctly mapped to LicenseInfo.
        String json = """
                {
                  "name": "art_license",
                  "type": "license",
                  "license_kinds": ["SPDX-license-identifier-Apache-2.0"],
                  "license_text": ["art/NOTICE"]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertTrue(module.hasLicenseInfo());
        assertEquals("SPDX-license-identifier-Apache-2.0", module.getLicenseInfo().getLicenseKinds(0));
        assertEquals("art/NOTICE", module.getLicenseInfo().getLicenseTexts(0));
    }

    @Test
    public void testConvertToProto_packageMapping() {
        // Verify that a module of logical type 'package' is correctly mapped to PackageInfo.
        String json = """
                {
                  "name": "art",
                  "type": "package",
                  "package_default_applicable_licenses": ["art_license"]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertTrue(module.hasPackageInfo());
        assertEquals("art_license", module.getPackageInfo().getDefaultApplicableLicenses(0));
    }

    @Test
    public void testConvertToProto_wrappedModuleMapping() {
        // Verify that a custom soong config module type is resolved to its underlying built-in type via base_type.
        String json = """
                {
                  "name": "my_wrapped_package",
                  "type": "soong_custom_package",
                  "base_type": "package",
                  "package_default_applicable_licenses": ["my_license"]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertTrue(module.hasPackageInfo());
        assertEquals("my_license", module.getPackageInfo().getDefaultApplicableLicenses(0));
    }

    @Test
    public void testConvertToProto_cipdMapping() {
        String json = """
                {
                  "name": "my_cipd_module",
                  "type": "cipd_package",
                  "cipd_version": "version:1.0.0",
                  "cipd_package_name": "prebuilts/my_pkg"
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertTrue(module.hasCipdPackageInfo());
        assertEquals("version:1.0.0", module.getCipdPackageInfo().getVersion());
        assertEquals("prebuilts/my_pkg", module.getCipdPackageInfo().getPackageName());
    }

    @Test
    public void testConvertToProto_nullAndMissingFields() {
        // Verify that null values and missing properties in raw JSON do not break parsing.
        String json = """
                {
                  "name": "safe_module",
                  "type": "cc_library",
                  "base_type": null,
                  "disabled": null,
                  "team": null
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertEquals("safe_module", module.getName());
        assertEquals("cc_library", module.getType());
        assertEquals("", module.getBaseType());
        assertEquals(false, module.getDisabled());
        assertEquals("", module.getTeam());
        assertFalse(module.hasSourceInfo());
    }

    @Test
    public void testConvertToProto_overrideModuleFields() {
        String json = """
                {
                  "name": "BrowserGoogle",
                  "type": "override_android_app",
                  "overrides_module": "Browser2",
                  "overridden_by": "SomeOtherOverride"
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertEquals("BrowserGoogle", module.getName());
        assertEquals("override_android_app", module.getType());
        assertTrue(module.hasOverrideInfo());
        assertEquals("Browser2", module.getOverrideInfo().getOverridesModule());
        assertEquals("SomeOtherOverride", module.getOverrideInfo().getOverriddenBy());
    }

    @Test
    public void testConvertToProto_makeModule() {
        String json = """
                {
                  "name": "my_make_module",
                  "type": "EXECUTABLE",
                  "is_make_module": true,
                  "is_prebuilt": true,
                  "notice_files": ["my_notice.txt"]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertEquals("my_make_module", module.getName());
        assertEquals("EXECUTABLE", module.getType());
        assertEquals(true, module.getIsMakeModule());
        assertEquals(true, module.getIsPrebuilt());
        assertEquals(1, module.getNoticeFilesList().size());
        assertEquals("my_notice.txt", module.getNoticeFiles(0));
    }

    @Test
    public void testConvertToProto_sourceInfoMapping() {
        String json = """
                {
                  "name": "my_src_module",
                  "type": "java_library",
                  "src_files": ["src/Foo.java"],
                  "src_module_deps": [":filegroup1"],
                  "kotlin_common_src_files": ["src/Common.kt"]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertTrue(module.hasSourceInfo());
        assertEquals(1, module.getSourceInfo().getSrcFilesList().size());
        assertEquals("src/Foo.java", module.getSourceInfo().getSrcFiles(0));
        assertEquals(1, module.getSourceInfo().getSrcModuleDepsList().size());
        assertEquals(":filegroup1", module.getSourceInfo().getSrcModuleDeps(0));
        assertEquals(1, module.getSourceInfo().getKotlinCommonSrcFilesList().size());
        assertEquals("src/Common.kt", module.getSourceInfo().getKotlinCommonSrcFiles(0));
    }

    @Test
    public void testConvertToProto_testOwnershipMapping() {
        String json = """
                {
                  "name": "my_test_ownership",
                  "type": "test_ownership",
                  "test_ownership": {
                    "test_module": "MyTestModule",
                    "component_id": 12345,
                    "team": "my_team",
                    "class_owners": [
                      {
                        "class_pattern": "com.example.TestClass",
                        "team": "class_team",
                        "component_id": 67890
                      }
                    ]
                  }
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertEquals("my_test_ownership", module.getName());
        assertEquals("test_ownership", module.getType());
        assertTrue(module.hasTestOwnershipInfo());
        assertEquals("MyTestModule", module.getTestOwnershipInfo().getTestModule());
        assertEquals(12345L, module.getTestOwnershipInfo().getComponentId());
        assertEquals("my_team", module.getTestOwnershipInfo().getTeam());

        assertEquals(1, module.getTestOwnershipInfo().getClassOwnersList().size());
        ClassOwner co = module.getTestOwnershipInfo().getClassOwners(0);
        assertEquals("com.example.TestClass", co.getClassPattern());
        assertEquals("class_team", co.getTeam());
        assertEquals(67890L, co.getComponentId());
    }

    @Test
    public void testConvertToProto_aconfigDeclarations() {
        String json = """
                {
                  "name": "my_aconfig_decl",
                  "type": "aconfig_declarations",
                  "aconfig_declaration_package": "com.android.my.flags",
                  "aconfig_declaration_container": "system"
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertEquals("my_aconfig_decl", module.getName());
        assertEquals("aconfig_declarations", module.getType());
        assertTrue(module.hasAconfigDeclarationsInfo());
        assertEquals("com.android.my.flags", module.getAconfigDeclarationsInfo().getPackageName());
        assertEquals("system", module.getAconfigDeclarationsInfo().getContainer());
    }

    @Test
    public void testConvertToProto_aconfigLibrary() {
        String json = """
                {
                  "name": "my_java_aconfig_lib",
                  "type": "java_aconfig_library",
                  "aconfig_declarations": "my_aconfig_decl"
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertEquals("my_java_aconfig_lib", module.getName());
        assertEquals("java_aconfig_library", module.getType());
        assertTrue(module.hasAconfigLibraryInfo());
        assertEquals("my_aconfig_decl", module.getAconfigLibraryInfo().getAconfigDeclarations());
    }

    @Test
    public void testConvertToProto_deviceInfo() {
        // Verifies mapping of Android device properties into DeviceInfo.
        String json = """
                {
                  "name": "my_android_device",
                  "type": "android_device",
                  "main_device": true,
                  "super_partition_name": "super",
                  "filesystems": ["system", "vendor"]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertTrue(module.hasDeviceInfo());
        assertTrue(module.getDeviceInfo().getMainDevice());
        assertEquals("super", module.getDeviceInfo().getSuperPartitionName());
        assertEquals(2, module.getDeviceInfo().getFilesystemsCount());
        assertEquals("system", module.getDeviceInfo().getFilesystems(0));
        assertEquals("vendor", module.getDeviceInfo().getFilesystems(1));
    }

    @Test
    public void testConvertToProto_superPartitionInfo() {
        // Verifies mapping of super partition image properties into SuperPartitionInfo.
        String json = """
                {
                  "name": "my_super_image",
                  "type": "super_image",
                  "sub_filesystems": ["system", "product", "system_ext"]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertTrue(module.hasSuperPartitionInfo());
        assertEquals(3, module.getSuperPartitionInfo().getFilesystemsCount());
        assertEquals("system", module.getSuperPartitionInfo().getFilesystems(0));
        assertEquals("product", module.getSuperPartitionInfo().getFilesystems(1));
        assertEquals("system_ext", module.getSuperPartitionInfo().getFilesystems(2));
    }

    @Test
    public void testConvertToProto_filesystemInfo() {
        // Verifies mapping of Android filesystem properties and parsed install pairs.
        String json = """
                {
                  "name": "my_filesystem",
                  "type": "android_filesystem",
                  "platform_generated_files": ["etc/build.prop"],
                  "install_pairs": [
                    "bin/sh:system/bin/sh::false",
                    "system/bin/sh:system/bin/sh_link:bin/sh:true"
                  ]
                }
                """;

        Module module = ModuleConverter.convertToProto(json);

        assertNotNull(module);
        assertTrue(module.hasFilesystemInfo());
        assertEquals(1, module.getFilesystemInfo().getPlatformGeneratedFilesCount());
        assertEquals("etc/build.prop", module.getFilesystemInfo().getPlatformGeneratedFiles(0));

        assertEquals(2, module.getFilesystemInfo().getInstallPairsCount());

        var pair1 = module.getFilesystemInfo().getInstallPairs(0);
        assertEquals("bin/sh", pair1.getSource());
        assertEquals("system/bin/sh", pair1.getInstalledFile());
        assertEquals("", pair1.getSymlinkTarget());
        assertFalse(pair1.getIsDirectory());

        var pair2 = module.getFilesystemInfo().getInstallPairs(1);
        assertEquals("system/bin/sh", pair2.getSource());
        assertEquals("system/bin/sh_link", pair2.getInstalledFile());
        assertEquals("bin/sh", pair2.getSymlinkTarget());
        assertTrue(pair2.getIsDirectory());
    }

    @Test
    public void testConvertToConfig_withFlags() {
        String jsonConfig1 = """
                {
                  "product": {
                    "PRODUCT_NAME": "cf_x86_64_phone",
                    "PRODUCT_DEVICE": "vsoc_x86_64"
                  },
                  "flags": {
                    "RELEASE_PLATFORM_VERSION": "AP2A",
                    "RELEASE_PIXEL_TC_SERVICE_ENABLED": "false"
                  }
                }
                """;
        String jsonConfig2 = """
                {
                  "build": {
                    "PRODUCT_OUT": "out/target/product/vsoc_x86_64",
                    "SOONG_OUT_DIR": "out/soong"
                  }
                }
                """;

        Config config = ModuleConverter.convertToConfig(List.of(jsonConfig1, jsonConfig2));

        assertNotNull(config);
        assertEquals(3, config.getGroupsCount());

        assertTrue(config.containsGroups("product"));
        assertEquals("cf_x86_64_phone", config.getGroupsOrThrow("product").getPropertiesOrThrow("PRODUCT_NAME").getSingleValue());
        assertEquals("vsoc_x86_64", config.getGroupsOrThrow("product").getPropertiesOrThrow("PRODUCT_DEVICE").getSingleValue());

        assertTrue(config.containsGroups("flags"));
        assertEquals("AP2A", config.getGroupsOrThrow("flags").getPropertiesOrThrow("RELEASE_PLATFORM_VERSION").getSingleValue());
        assertEquals("false", config.getGroupsOrThrow("flags").getPropertiesOrThrow("RELEASE_PIXEL_TC_SERVICE_ENABLED").getSingleValue());

        assertTrue(config.containsGroups("build"));
        assertEquals("out/target/product/vsoc_x86_64", config.getGroupsOrThrow("build").getPropertiesOrThrow("PRODUCT_OUT").getSingleValue());
        assertEquals("out/soong", config.getGroupsOrThrow("build").getPropertiesOrThrow("SOONG_OUT_DIR").getSingleValue());
    }
}

