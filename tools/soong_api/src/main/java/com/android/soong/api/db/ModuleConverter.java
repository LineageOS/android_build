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

package com.android.soong.api.db;

import com.android.soong.api.proto.CcInfo;
import com.android.soong.api.proto.CipdPackageInfo;
import com.android.soong.api.proto.ClassOwner;
import com.android.soong.api.proto.Config;
import com.android.soong.api.proto.Config.Value;
import com.android.soong.api.proto.JavaInfo;
import com.android.soong.api.proto.LicenseInfo;
import com.android.soong.api.proto.Module;
import com.android.soong.api.proto.OverrideInfo;
import com.android.soong.api.proto.PackageInfo;
import com.android.soong.api.proto.RustInfo;
import com.android.soong.api.proto.SourceInfo;
import com.android.soong.api.proto.TeamInfo;
import com.android.soong.api.proto.TestConfig;
import com.android.soong.api.proto.TestExecutionPlan;
import com.android.soong.api.proto.TestModulePlan;
import com.android.soong.api.proto.TestOwnershipInfo;
import com.android.soong.api.proto.TestSchedulingPlan;
import com.android.soong.api.proto.TestTrigger;
import com.android.soong.api.proto.TestWorkflow;
import com.android.soong.api.proto.VariantInfo;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import java.util.List;
import java.util.function.Consumer;
import java.util.function.Supplier;

/**
 * Converter utility to explicitly map raw Soong JSON output into structured
 * Protobuf Module objects. This provides type-safe, explicit transformations
 * and completely avoids reflection-based auto-conversion.
 */
public class ModuleConverter {

    private ModuleConverter() {}

    // Core Identity Constants
    private static final String KEY_NAME = "name";
    private static final String KEY_TYPE = "type";
    private static final String KEY_PATH = "path";
    private static final String KEY_NAMESPACE = "namespace";
    private static final String KEY_BASE_TYPE = "base_type";
    private static final String KEY_OVERRIDES_MODULE = "overrides_module";
    private static final String KEY_OVERRIDDEN_BY = "overridden_by";
    private static final String KEY_DISABLED = "disabled";
    private static final String KEY_TEST_ONLY = "test_only";
    private static final String KEY_TOP_LEVEL_TARGET = "top_level_target";
    private static final String KEY_TEAM = "team";
    private static final String KEY_LICENSES = "licenses";
    private static final String KEY_INSTALL_FILES = "install_files";
    private static final String KEY_BUILT_FILES = "built_files";
    private static final String KEY_IS_MAKE_MODULE = "is_make_module";
    private static final String KEY_IS_PREBUILT = "is_prebuilt";
    private static final String KEY_NOTICE_FILES = "notice_files";
    private static final String KEY_SRC_FILES = "src_files";
    private static final String KEY_SRC_MODULE_DEPS = "src_module_deps";
    private static final String KEY_KOTLIN_COMMON_SRC_FILES = "kotlin_common_src_files";
    private static final String KEY_LANGUAGE = "language";
    private static final String KEY_LIBS = "libs";
    private static final String KEY_LIB_FILES = "lib_files";
    private static final String KEY_STATIC_LIBS = "static_libs";
    private static final String KEY_STATIC_LIB_FILES = "static_lib_files";
    private static final String KEY_WHOLE_STATIC_LIBS = "whole_static_libs";
    private static final String KEY_WHOLE_STATIC_LIB_FILES = "whole_static_lib_files";
    private static final String KEY_HEADER_LIBS = "header_libs";
    private static final String KEY_CRT_LIBS = "crt_libs";
    private static final String KEY_CRT_LIB_FILES = "crt_lib_files";
    private static final String KEY_CRATE_ROOT = "crate_root";

    // Variant Info Constants
    private static final String KEY_OS = "os";
    private static final String KEY_ARCH = "arch";
    private static final String KEY_VARIANT = "variant";

    // Properties for module type: team
    private static final String KEY_TRENDY_TEAM_ID = "trendy_team_id";

    // Properties for module type: package
    private static final String KEY_PACKAGE_DEFAULT_APPLICABLE_LICENSES = "package_default_applicable_licenses";

    // Properties for module type: license
    private static final String KEY_LICENSE_TEXT = "license_text";
    private static final String KEY_LICENSE_KINDS = "license_kinds";

    // Properties for module type: cipd_package
    private static final String KEY_CIPD_VERSION = "cipd_version";
    private static final String KEY_CIPD_PACKAGE_NAME = "cipd_package_name";

    // Module Types
    private static final String TYPE_PACKAGE = "package";
    private static final String TYPE_LICENSE = "license";
    private static final String TYPE_TEAM = "team";
    private static final String TYPE_CIPD_PACKAGE = "cipd_package";
    private static final String TYPE_TEST_OWNERSHIP = "test_ownership";

    private static final String KEY_TEST_OWNERSHIP = "test_ownership";
    private static final String KEY_TEST_MODULE = "test_module";
    private static final String KEY_COMPONENT_ID = "component_id";
    private static final String KEY_CLASS_OWNERS = "class_owners";
    private static final String KEY_CLASS_PATTERN = "class_pattern";

    // Test Config Constants
    private static final String TYPE_TEST_TRIGGER = "test_trigger";
    private static final String TYPE_TEST_WORKFLOW = "test_workflow";
    private static final String TYPE_TEST_EXECUTION_PLAN = "test_execution_plan";
    private static final String TYPE_TEST_SCHEDULING_PLAN = "test_scheduling_plan";

    private static final String KEY_TEST_IMPORTS = "test_imports";
    private static final String KEY_TEST_FILE_PATTERNS = "test_file_patterns";
    private static final String KEY_TEST_WORKFLOWS = "test_workflows";
    private static final String KEY_EXECUTION_PLAN = "execution_plan";
    private static final String KEY_SCHEDULING_PLAN = "scheduling_plan";
    private static final String KEY_TEST_ARGS = "test_args";
    private static final String KEY_TEST_CODE_UNDER_TEST = "test_code_under_test";
    private static final String KEY_TEST_MODULES = "test_modules";
    private static final String KEY_MODULE = "module";
    private static final String KEY_INCLUDE = "include";
    private static final String KEY_EXCLUDE = "exclude";
    private static final String KEY_MODULE_ARGS = "module_args";
    private static final String KEY_TEST_RELATED_PLANS = "test_related_plans";

    /**
     * Converts a raw JSON string into a Protobuf Module object explicitly.
     */
    public static Module convertToProto(final String rawJson) {
        final JsonObject obj;
        try {
            obj = JsonParser.parseString(rawJson).getAsJsonObject();
        } catch (Exception e) {
            throw new IllegalArgumentException("Failed to parse JSON into JsonObject: " + e.getMessage(), e);
        }
        return convertToProto(obj);
    }


    /**
     * Converts a JsonObject into a Protobuf Module object explicitly.
     */
    public static Module convertToProto(final JsonObject obj) {
        final Module.Builder builder = Module.newBuilder();

        // 1. Core Identity & Status
        setStringIfPresent(obj, KEY_NAME, builder::setName);
        setStringIfPresent(obj, KEY_TYPE, builder::setType);
        setStringIfPresent(obj, KEY_PATH, builder::setPath);
        setStringIfPresent(obj, KEY_NAMESPACE, builder::setSoongNamespace);
        setStringIfPresent(obj, KEY_BASE_TYPE, builder::setBaseType);
        setStringIfPresent(obj, KEY_OVERRIDES_MODULE, val -> builder.getOverrideInfoBuilder().setOverridesModule(val));
        setStringIfPresent(obj, KEY_OVERRIDDEN_BY, val -> builder.getOverrideInfoBuilder().setOverriddenBy(val));
        setBooleanIfPresent(obj, KEY_DISABLED, builder::setDisabled);
        setBooleanIfPresent(obj, KEY_TEST_ONLY, builder::setTestOnly);
        setBooleanIfPresent(obj, KEY_TOP_LEVEL_TARGET, builder::setTopLevelTarget);
        setStringIfPresent(obj, KEY_TEAM, builder::setTeam);
        setBooleanIfPresent(obj, KEY_IS_MAKE_MODULE, builder::setIsMakeModule);
        setBooleanIfPresent(obj, KEY_IS_PREBUILT, builder::setIsPrebuilt);

        populateRepeatedString(obj, KEY_INSTALL_FILES, builder::addInstallFiles);
        populateRepeatedString(obj, KEY_BUILT_FILES, builder::addBuiltFiles);
        populateRepeatedString(obj, KEY_NOTICE_FILES, builder::addNoticeFiles);

        // Source Info (src_files, src_module_deps, kotlin_common_src_files)
        populateRepeatedString(obj, KEY_SRC_FILES, val -> builder.getSourceInfoBuilder().addSrcFiles(val));
        populateRepeatedString(obj, KEY_SRC_MODULE_DEPS, val -> builder.getSourceInfoBuilder().addSrcModuleDeps(val));
        populateRepeatedString(obj, KEY_KOTLIN_COMMON_SRC_FILES, val -> builder.getSourceInfoBuilder().addKotlinCommonSrcFiles(val));

        // 2. Variant Info
        final VariantInfo.Builder variantBuilder = builder.getVariantInfoBuilder();
        setStringIfPresent(obj, KEY_OS, variantBuilder::setOs);
        setStringIfPresent(obj, KEY_ARCH, variantBuilder::setArch);
        setStringIfPresent(obj, KEY_VARIANT, variantBuilder::setVariant);

        // Map defined licenses
        if (obj.has(KEY_LICENSES)) {
            populateRepeatedString(obj, KEY_LICENSES, builder::addLicenses);
        }

        // 3. Extended Info Parsing based on module Type
        final String moduleType = getModuleType(builder.getType(), builder.getBaseType());
        switch (moduleType) {
            case TYPE_PACKAGE -> {
                final PackageInfo.Builder pkgBuilder = builder.getPackageInfoBuilder();
                populateRepeatedString(obj, KEY_PACKAGE_DEFAULT_APPLICABLE_LICENSES, pkgBuilder::addDefaultApplicableLicenses);
            }
            case TYPE_LICENSE -> {
                final LicenseInfo.Builder licBuilder = builder.getLicenseInfoBuilder();
                populateRepeatedString(obj, KEY_LICENSE_KINDS, licBuilder::addLicenseKinds);
                populateRepeatedString(obj, KEY_LICENSE_TEXT, licBuilder::addLicenseTexts);
            }
            case TYPE_TEAM -> {
                final TeamInfo.Builder teamBuilder = builder.getTeamInfoBuilder();
                setStringIfPresent(obj, KEY_TRENDY_TEAM_ID, teamBuilder::setTrendyTeamId);
            }
            case TYPE_CIPD_PACKAGE -> {
                final CipdPackageInfo.Builder cipdBuilder = builder.getCipdPackageInfoBuilder();
                setStringIfPresent(obj, KEY_CIPD_VERSION, cipdBuilder::setVersion);
                setStringIfPresent(obj, KEY_CIPD_PACKAGE_NAME, cipdBuilder::setPackageName);
            }
            case TYPE_TEST_TRIGGER,
                 TYPE_TEST_WORKFLOW,
                 TYPE_TEST_EXECUTION_PLAN,
                 TYPE_TEST_SCHEDULING_PLAN ->
                buildTestConfig(obj, moduleType, builder.getTestConfigBuilder());
            case TYPE_TEST_OWNERSHIP -> {
                if (obj.has(KEY_TEST_OWNERSHIP)) {
                    final JsonObject toObj = obj.getAsJsonObject(KEY_TEST_OWNERSHIP);
                    final TestOwnershipInfo.Builder toBuilder = builder.getTestOwnershipInfoBuilder();
                    setStringIfPresent(toObj, KEY_TEST_MODULE, toBuilder::setTestModule);
                    setLongIfPresent(toObj, KEY_COMPONENT_ID, toBuilder::setComponentId);
                    setStringIfPresent(toObj, KEY_TEAM, toBuilder::setTeam);

                    if (toObj.has(KEY_CLASS_OWNERS)) {
                        if (!toObj.get(KEY_CLASS_OWNERS).isJsonArray()) {
                            throw new IllegalArgumentException("Expected JSON array for key: " + KEY_CLASS_OWNERS);
                        }
                        final JsonArray classOwners = toObj.getAsJsonArray(KEY_CLASS_OWNERS);
                        for (final JsonElement e : classOwners) {
                            final JsonObject coObj = e.getAsJsonObject();
                            final ClassOwner.Builder coBuilder = toBuilder.addClassOwnersBuilder();
                            setStringIfPresent(coObj, KEY_CLASS_PATTERN, coBuilder::setClassPattern);
                            setStringIfPresent(coObj, KEY_TEAM, coBuilder::setTeam);
                            setLongIfPresent(coObj, KEY_COMPONENT_ID, coBuilder::setComponentId);
                        }
                    }
                }
            }
            default -> {}
        }

        // 4. Language-specific info
        if (obj.has(KEY_LANGUAGE)) {
            String language = obj.get(KEY_LANGUAGE).getAsString();
            switch (language) {
                case "cc":
                    CcInfo.Builder ccBuilder = builder.getCcInfoBuilder();
                    populateRepeatedString(obj, KEY_LIBS, ccBuilder::addLibs);
                    populateRepeatedString(obj, KEY_LIB_FILES, ccBuilder::addLibFiles);
                    populateRepeatedString(obj, KEY_STATIC_LIBS, ccBuilder::addStaticLibs);
                    populateRepeatedString(obj, KEY_STATIC_LIB_FILES, ccBuilder::addStaticLibFiles);
                    populateRepeatedString(obj, KEY_WHOLE_STATIC_LIBS, ccBuilder::addWholeStaticLibs);
                    populateRepeatedString(obj, KEY_WHOLE_STATIC_LIB_FILES, ccBuilder::addWholeStaticLibFiles);
                    populateRepeatedString(obj, KEY_HEADER_LIBS, ccBuilder::addHeaderLibs);
                    populateRepeatedString(obj, KEY_CRT_LIBS, ccBuilder::addCrtLibs);
                    populateRepeatedString(obj, KEY_CRT_LIB_FILES, ccBuilder::addCrtLibFiles);
                    break;
                case "java":
                    JavaInfo.Builder javaBuilder = builder.getJavaInfoBuilder();
                    populateRepeatedString(obj, KEY_LIBS, javaBuilder::addLibs);
                    populateRepeatedString(obj, KEY_LIB_FILES, javaBuilder::addLibFiles);
                    populateRepeatedString(obj, KEY_STATIC_LIBS, javaBuilder::addStaticLibs);
                    populateRepeatedString(obj, KEY_STATIC_LIB_FILES, javaBuilder::addStaticLibFiles);
                    break;
                case "rust":
                    RustInfo.Builder rustBuilder = builder.getRustInfoBuilder();
                    populateRepeatedString(obj, KEY_STATIC_LIBS, rustBuilder::addStaticLibs);
                    populateRepeatedString(obj, KEY_STATIC_LIB_FILES, rustBuilder::addStaticLibFiles);
                    populateRepeatedString(obj, KEY_WHOLE_STATIC_LIBS, rustBuilder::addWholeStaticLibs);
                    populateRepeatedString(obj, KEY_WHOLE_STATIC_LIB_FILES, rustBuilder::addWholeStaticLibFiles);
                    setStringIfPresent(obj, KEY_CRATE_ROOT, rustBuilder::setCrateRoot);
                    break;
                case "python":
                    break;
            }

        }
        return builder.build();
    }

    /**
     * Returns the effective module type.
     */
    private static String getModuleType(String type, String baseType) {
        if (baseType != null && !baseType.isEmpty()) {
            return baseType;
        }
        return type;
    }

    /**
     * Parses the test config directly into the provided TestConfig.Builder.
     */
    private static void buildTestConfig(final JsonObject obj, final String type, final TestConfig.Builder configBuilder) {
        switch (type) {
            case TYPE_TEST_TRIGGER -> {
                final TestTrigger.Builder triggerBuilder = configBuilder.getTriggerBuilder();
                populateRepeatedString(obj, KEY_TEST_IMPORTS, triggerBuilder::addImportPaths);
                populateRepeatedString(obj, KEY_TEST_FILE_PATTERNS, triggerBuilder::addFilePatterns);

                if (obj.has(KEY_TEST_WORKFLOWS)) {
                    populateRepeatedString(obj, KEY_TEST_WORKFLOWS,
                            triggerBuilder.getWorkflowReferencesBuilder()::addWorkflowNames);
                }

                final boolean hasInline = obj.has(KEY_TEST_MODULES) || obj.has(KEY_SCHEDULING_PLAN)
                        || obj.has(KEY_TEST_CODE_UNDER_TEST);
                if (hasInline) {
                    final TestTrigger.InlineWorkflow.Builder inlineBuilder = triggerBuilder.getInlineWorkflowBuilder();
                    populateRepeatedString(obj, KEY_TEST_CODE_UNDER_TEST, inlineBuilder::addCodeUnderTest);

                    // Uses Supplier to directly append new builders to the repeated field list
                    parseTestModules(obj, inlineBuilder::addTestsBuilder);

                    if (obj.has(KEY_SCHEDULING_PLAN)) {
                        final JsonObject spObj = obj.getAsJsonObject(KEY_SCHEDULING_PLAN);
                        final TestWorkflow.InlineSchedulingPlan.Builder inlineSp = inlineBuilder.getSchedulingPlanBuilder();
                        setStringIfPresent(spObj, KEY_NAME, inlineSp::setName);
                        parseTestSchedulingPlan(spObj, inlineSp.getPlanBuilder());
                    }
                }
            }
            case TYPE_TEST_WORKFLOW -> {
                final TestWorkflow.Builder workflowBuilder = configBuilder.getWorkflowBuilder();
                if (obj.has(KEY_EXECUTION_PLAN)) {
                    final JsonObject epObj = obj.getAsJsonObject(KEY_EXECUTION_PLAN);
                    final TestWorkflow.InlineExecutionPlan.Builder inlineEp = workflowBuilder.getExecutionPlanBuilder();
                    setStringIfPresent(epObj, KEY_NAME, inlineEp::setName);
                    parseTestExecutionPlan(epObj, inlineEp.getPlanBuilder());
                }
                if (obj.has(KEY_SCHEDULING_PLAN)) {
                    final JsonObject spObj = obj.getAsJsonObject(KEY_SCHEDULING_PLAN);
                    final TestWorkflow.InlineSchedulingPlan.Builder inlineSp = workflowBuilder.getSchedulingPlanBuilder();
                    setStringIfPresent(spObj, KEY_NAME, inlineSp::setName);
                    parseTestSchedulingPlan(spObj, inlineSp.getPlanBuilder());
                }
            }
            case TYPE_TEST_EXECUTION_PLAN -> parseTestExecutionPlan(obj, configBuilder.getExecutionPlanBuilder());
            case TYPE_TEST_SCHEDULING_PLAN -> parseTestSchedulingPlan(obj, configBuilder.getSchedulingPlanBuilder());
            default -> {}
        }
    }

    // --- Explicit Parsing Helpers with Protobuf Builders ---

    private static void parseTestExecutionPlan(JsonObject obj, TestExecutionPlan.Builder epBuilder) {
        populateRepeatedString(obj, KEY_TEST_ARGS, epBuilder::addArgs);
        populateRepeatedString(obj, KEY_TEST_CODE_UNDER_TEST, epBuilder::addCodeUnderTest);
        parseTestModules(obj, epBuilder::addTestsBuilder);
    }

    private static void parseTestSchedulingPlan(JsonObject obj, TestSchedulingPlan.Builder spBuilder) {
        populateRepeatedString(obj, KEY_TEST_RELATED_PLANS, spBuilder::addRelatedPlans);
    }

    /**
     * Parses test_modules and uses a Supplier to directly instantiate Builders into
     * the parent list.
     */
    private static void parseTestModules(final JsonObject obj, final Supplier<TestModulePlan.Builder> builderSupplier) {
        if (obj.has(KEY_TEST_MODULES)) {
            if (!obj.get(KEY_TEST_MODULES).isJsonArray()) {
                throw new IllegalArgumentException("Expected JSON array for key: " + KEY_TEST_MODULES);
            }
            final JsonArray modules = obj.getAsJsonArray(KEY_TEST_MODULES);
            for (final JsonElement e : modules) {
                final JsonObject modObj = e.getAsJsonObject();

                // Gets the nested builder directly from the parent (e.g.
                // epBuilder.addTestBuilder())
                final TestModulePlan.Builder modBuilder = builderSupplier.get();

                setStringIfPresent(modObj, KEY_MODULE, modBuilder::setTestModule);
                populateRepeatedString(modObj, KEY_INCLUDE, modBuilder::addIncludes);
                populateRepeatedString(modObj, KEY_EXCLUDE, modBuilder::addExcludes);
                populateRepeatedString(modObj, KEY_MODULE_ARGS, modBuilder::addModuleArgs);
            }
        }
    }

    /**
     * Helper to safely extract JSON arrays and populate Protobuf repeated fields.
     */
    private static void populateRepeatedString(final JsonObject obj, final String key, final Consumer<String> setter) {
        if (obj.has(key) && !obj.get(key).isJsonNull()) {
            if (!obj.get(key).isJsonArray()) {
                throw new IllegalArgumentException(
                        "Expected JSON array for key: " + key + ", but got: " + obj.get(key).toString());
            }
            final JsonArray array = obj.getAsJsonArray(key);
            for (final JsonElement e : array) {
                if (e.isJsonNull()) {
                    throw new IllegalArgumentException("Null element found in JSON array for key: " + key);
                }
                setter.accept(e.getAsString());
            }
        }
    }

    static Config convertToConfig(List<String> jsonConfigs) {
        // Merge into one JSON object
        JsonObject jsonConfig = new JsonObject();
        for (String json : jsonConfigs) {
            JsonObject jsonObject = JsonParser.parseString(json).getAsJsonObject();
            for (String name : jsonObject.keySet()) {
                if (jsonConfig.has(name)) {
                    throw new IllegalArgumentException(String.format("Properties group [%s] is already in the configuration", name));
                }
                jsonConfig.add(name, jsonObject.get(name));
            }
        }

        // Convert to proto
        Config.Builder configBuilder = Config.newBuilder();
        for (String groupName : jsonConfig.keySet()) {
            Config.Properties.Builder groupPropertiesBuilder = configBuilder.putGroupsBuilderIfAbsent(groupName);
            JsonObject jsonGroup = jsonConfig.getAsJsonObject(groupName);
            for (String prop : jsonGroup.keySet()) {
                if (jsonGroup.get(prop).isJsonArray()) {
                    JsonArray array = jsonGroup.getAsJsonArray(prop);
                    Value.Builder valueBuilder = Value.newBuilder();
                    for (JsonElement e : array) {
                        valueBuilder.getListValueBuilder().addValues(e.getAsString());
                    }
                    groupPropertiesBuilder.putProperties(prop, valueBuilder.build());
                } else {
                    groupPropertiesBuilder.putProperties(prop, Value.newBuilder().setSingleValue(jsonGroup.get(prop).getAsString()).build());
                }
            }
        }

        return configBuilder.build();
    }

    /**
     * Extracts a string field from a JsonObject and applies it via a setter if present.
     */
    private static void setStringIfPresent(JsonObject obj, String key, Consumer<String> setter) {
        if (obj.has(key) && !obj.get(key).isJsonNull()) {
            setter.accept(obj.get(key).getAsString());
        }
    }

    /**
     * Extracts a boolean field from a JsonObject and applies it via a setter if present.
     */
    private static void setBooleanIfPresent(JsonObject obj, String key, Consumer<Boolean> setter) {
        if (obj.has(key) && !obj.get(key).isJsonNull()) {
            setter.accept(obj.get(key).getAsBoolean());
        }
    }

    /**
     * Extracts a long field from a JsonObject and applies it via a setter if present.
     */
    private static void setLongIfPresent(JsonObject obj, String key, Consumer<Long> setter) {
        if (obj.has(key) && !obj.get(key).isJsonNull()) {
            setter.accept(obj.get(key).getAsLong());
        }
    }
}
