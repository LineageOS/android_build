/*
* Copyright (C) 2023 The Android Open Source Project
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

use anyhow::{Result, ensure};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use tinytemplate::TinyTemplate;

use crate::codegen::{self, CodegenMode, get_flag_offset_in_storage_file};
use crate::commands::OutputFile;
use aconfig_protos::{
    ProtoFlagPermission, ProtoFlagState, ProtoFlagStorageBackend, ProtoFlagType, ProtoParsedFlag,
};
use convert_finalized_flags::{ApiLevel, FinalizedFlag, FinalizedFlagMap};
use std::collections::HashMap;

// Arguments to configure codegen for generate_java_code.
#[derive(Default)]
pub struct JavaCodegenConfig {
    pub codegen_mode: CodegenMode,
    pub flag_ids: HashMap<String, u16>,
    pub package_fingerprint: u64,
    pub single_exported_file: bool,
    pub finalized_flags: FinalizedFlagMap,
    // Whether to optimize read-only flag reads by short-circuiting test override support.
    pub optimize_read_only_getter: bool,
    // Whether to allow streamlining and/or omission of the internal impl interface for
    // supported read-only scenarios.
    pub allow_impl_interface_removal: bool,
}

pub fn generate_java_code(
    package: &str,
    parsed_flags: &[ProtoParsedFlag],
    config: JavaCodegenConfig,
) -> Result<Vec<OutputFile>> {
    let mut use_device_config = false;
    let mut use_aconfigd = false;

    let member_flags: Vec<&ProtoParsedFlag> =
        parsed_flags.iter().filter(|pf| pf.package() == package).collect();

    let flag_elements: Vec<FlagElement> = member_flags
        .iter()
        .map(|pf| {
            use_device_config |= pf.metadata.storage() == ProtoFlagStorageBackend::DEVICE_CONFIG;
            use_aconfigd |= pf.metadata.storage() == ProtoFlagStorageBackend::ACONFIGD;
            ensure!(
                !(use_device_config && use_aconfigd),
                "Package {} cannot contain both device_config and new storage stored flags",
                package
            );

            create_flag_element(
                package,
                pf,
                config.flag_ids.clone(),
                &config.finalized_flags,
                config.codegen_mode,
                parsed_flags,
            )
        })
        .collect::<Result<Vec<FlagElement>>>()?;
    let namespace_flags = gen_flags_by_namespace(&flag_elements);
    let properties_set: BTreeSet<String> =
        flag_elements.iter().map(|fe| format_property_name(&fe.device_config_namespace)).collect();
    let is_test_mode = config.codegen_mode == CodegenMode::Test;
    let library_exported = config.codegen_mode == CodegenMode::Exported;
    let runtime_lookup_required =
        flag_elements.iter().any(|elem| elem.is_read_write) || library_exported;
    let container = (flag_elements.first().expect("zero template flags").container).to_string();
    let is_platform_container =
        matches!(container.as_str(), "system" | "system_ext" | "product" | "vendor");
    let preserve_impl_interface = !config.allow_impl_interface_removal
        || use_device_config
        || library_exported
        || is_test_mode;
    // Flags that are overridable and should be preserved in the FeatureFlags API.
    // In practice, we omit read-only flags from the interface when:
    //      1) the flag is read-only, and
    //      2) the impl interface is not explicitly preserved for the current target
    //         (i.e., allow_impl_interface_removal = true).
    let overridable_flag_elements: Vec<FlagElement> = flag_elements
        .iter()
        .filter(|fe| {
            fe.is_read_write || !config.optimize_read_only_getter || preserve_impl_interface
        })
        .cloned()
        .collect();
    let is_read_only_optimized = overridable_flag_elements.is_empty() && !preserve_impl_interface;

    let group_packages = create_group_packages(&flag_elements);
    let has_group_packages = !group_packages.is_empty();

    let context = Context {
        flag_elements,
        overridable_flag_elements,
        namespace_flags,
        is_test_mode,
        runtime_lookup_required,
        properties_set,
        package_name: package.to_string(),
        library_exported,
        container,
        is_platform_container,
        package_fingerprint: format!("0x{:X}L", config.package_fingerprint),
        single_exported_file: config.single_exported_file,
        preserve_impl_interface,
        use_device_config,
        optimize_read_only_getter: config.optimize_read_only_getter,
        group_packages,
        has_group_packages,
    };

    let mut template = TinyTemplate::new();
    if !is_read_only_optimized {
        if library_exported && config.single_exported_file {
            template.add_template(
                "ExportedFlags.java",
                include_str!("../../templates/ExportedFlags.java.template"),
            )?;
        } else {
            template.add_template(
                "CustomFeatureFlags.java",
                include_str!("../../templates/CustomFeatureFlags.java.template"),
            )?;
            template.add_template(
                "FakeFeatureFlagsImpl.java",
                include_str!("../../templates/FakeFeatureFlagsImpl.java.template"),
            )?;
        }
        add_feature_flags_impl_template(&context, &mut template)?;
        template.add_template(
            "FeatureFlags.java",
            include_str!("../../templates/FeatureFlags.java.template"),
        )?;
    }
    template.add_template("Flags.java", include_str!("../../templates/Flags.java.template"))?;

    let path: PathBuf = package.split('.').collect();
    let mut files = vec![];
    // Do not generate Flags.java if the library is exported. Google3 imports only expect
    // ExportedFlags.java in this mode, and including Flags.java causes compilation errors.
    if !(library_exported && config.single_exported_file) {
        files.push("Flags.java");
    }
    if !is_read_only_optimized {
        files.extend(vec!["FeatureFlags.java", "FeatureFlagsImpl.java"]);
        if library_exported && config.single_exported_file {
            files.push("ExportedFlags.java");
        } else {
            files.push("CustomFeatureFlags.java");
            files.push("FakeFeatureFlagsImpl.java");
        }
    }
    files
        .iter()
        .map(|file| {
            Ok(OutputFile {
                contents: template.render(file, &context)?.into(),
                path: path.join(file),
            })
        })
        .collect::<Result<Vec<OutputFile>>>()
}

fn gen_flags_by_namespace(flags: &[FlagElement]) -> Vec<NamespaceFlags> {
    let mut namespace_to_flag: BTreeMap<String, Vec<FlagElement>> = BTreeMap::new();

    for flag in flags {
        match namespace_to_flag.get_mut(&flag.device_config_namespace) {
            Some(flag_list) => flag_list.push(flag.clone()),
            None => {
                namespace_to_flag.insert(flag.device_config_namespace.clone(), vec![flag.clone()]);
            }
        }
    }

    namespace_to_flag
        .iter()
        .map(|(namespace, flags)| NamespaceFlags {
            namespace: namespace.to_string(),
            flags: flags.clone(),
        })
        .collect()
}

#[derive(Serialize)]
struct Context {
    pub flag_elements: Vec<FlagElement>,
    pub overridable_flag_elements: Vec<FlagElement>,
    pub namespace_flags: Vec<NamespaceFlags>,
    pub is_test_mode: bool,
    pub runtime_lookup_required: bool,
    pub properties_set: BTreeSet<String>,
    pub package_name: String,
    pub library_exported: bool,
    pub container: String,
    pub is_platform_container: bool,
    pub package_fingerprint: String,
    pub single_exported_file: bool,
    pub preserve_impl_interface: bool,
    pub use_device_config: bool,
    pub optimize_read_only_getter: bool,
    pub group_packages: Vec<GroupPackageElement>,
    pub has_group_packages: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GroupPackageElement {
    pub package: String,
    pub package_ident: String,
    pub fingerprint: String,
}

fn create_group_packages(flag_elements: &[FlagElement]) -> Vec<GroupPackageElement> {
    let mut group_packages_map = BTreeMap::new();
    for fe in flag_elements {
        if fe.is_grouped {
            group_packages_map.insert(
                fe.group_package.clone(),
                GroupPackageElement {
                    package: fe.group_package.clone(),
                    package_ident: fe.group_package_ident.clone(),
                    fingerprint: fe.group_package_fingerprint.clone(),
                },
            );
        }
    }
    group_packages_map.into_values().collect()
}

// Encapsulates type-specific information required for java code generation.
// This allows the template to uniformly handle different flag types (e.g., boolean vs. integer)
// by providing the specific Java types, API functions, and struct field names needed for each type.
// Note that the string values in this struct are not arbitrary. They are injected into the java
// templates and must correspond to identifiers (java type names, function names, etc.) that are
// expected by the template logic.
// {@code get_value_method} is defined in android.os.flagging.AconfigPackage.
// {@code device_config_get_method} is defined in android.provider.DeviceConfig.
// When modifying the method name, corresponding string literal also needs to be updated.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct JavaFlagTypeInfo {
    pub type_name: &'static str,
    pub boxed_type_name: &'static str,
    pub get_value_method: &'static str,
    pub device_config_get_method: &'static str,
    pub is_boolean: bool,
}

pub static BOOL_TYPE_INFO: JavaFlagTypeInfo = JavaFlagTypeInfo {
    type_name: "boolean",
    boxed_type_name: "Boolean",
    get_value_method: "getBooleanFlagValue",
    device_config_get_method: "getBoolean",
    is_boolean: true,
};

pub static INT_TYPE_INFO: JavaFlagTypeInfo = JavaFlagTypeInfo {
    type_name: "long",
    boxed_type_name: "Long",
    get_value_method: "getInt64FlagValue",
    device_config_get_method: "getLong",
    is_boolean: false,
};

#[derive(Serialize, Debug)]
struct NamespaceFlags {
    pub namespace: String,
    pub flags: Vec<FlagElement>,
}

#[derive(Serialize, Clone, Debug)]
struct FlagElement {
    pub container: String,
    pub default_value: serde_json::Value,
    pub device_config_namespace: String,
    pub device_config_flag: String,
    pub flag_name: String,
    pub flag_name_constant_suffix: String,
    pub flag_offset: u16,
    pub is_read_write: bool,
    pub method_name: String,
    pub properties: String,
    pub finalized_sdk_present: bool,
    pub finalized_sdk_check: String,
    pub finalized_in_sdk: u32,
    pub type_info: &'static JavaFlagTypeInfo,
    pub is_grouped: bool,
    pub group_package: String,
    pub group_package_ident: String,
    pub group_name: String,
    pub group_offset: u16,
    pub group_package_fingerprint: String,
    pub group_default_value: serde_json::Value,
    pub group_flag_device_config_namespace: String,
    pub group_flag_device_config_flag: String,
}

fn create_flag_element(
    package: &str,
    pf: &ProtoParsedFlag,
    flag_ids: HashMap<String, u16>,
    finalized_flags: &FinalizedFlagMap,
    codegen_mode: CodegenMode,
    parsed_flags: &[ProtoParsedFlag],
) -> Result<FlagElement> {
    let device_config_flag = codegen::create_device_config_ident(package, pf.name())
        .expect("values checked at flag parse time");

    let mut is_grouped = false;
    let mut group_package = String::new();
    let mut group_package_ident = String::new();
    let mut group_name = String::new();
    let mut group_offset = 0_u16;
    let mut group_package_fingerprint = "0L".to_string();
    let mut group_default_value = serde_json::Value::Null;
    let mut group_flag_device_config_namespace = String::new();
    let mut group_flag_device_config_flag = String::new();

    if let Some(gi) = pf.group_info.as_ref() {
        if gi.is_group_activated() {
            if let Some(group) = gi.group.as_ref() {
                is_grouped = true;
                group_package = group.package().to_string();
                group_package_ident = group_package.replace('.', "_");
                group_name = group.name().to_string();
                group_offset =
                    codegen::get_group_flag_offset(parsed_flags, &group_package, &group_name)?;
                let fp = codegen::get_group_package_fingerprint(parsed_flags, &group_package);
                group_package_fingerprint = format!("0x{:X}L", fp);

                if let Some(group_flag) =
                    codegen::find_flag_in_cache(parsed_flags, &group_package, &group_name)
                {
                    group_default_value =
                        serde_json::Value::Bool(group_flag.state() == ProtoFlagState::ENABLED);
                    group_flag_device_config_namespace = group_flag.namespace().to_string();
                    group_flag_device_config_flag =
                        codegen::create_device_config_ident(&group_package, group_flag.name())
                            .expect("values checked at flag parse time");
                } else {
                    anyhow::bail!("group flag {}.{} not found in cache", group_package, group_name);
                }
            }
        }
    }

    // An empty map is provided if check_api_level is disabled.
    let (finalized_sdk_present, finalized_sdk_value) = if !finalized_flags.is_empty() {
        let finalized_sdk = finalized_flags.get_finalized_level(&FinalizedFlag {
            flag_name: pf.name().to_string(),
            package_name: package.to_string(),
        });
        (finalized_sdk.is_some(), finalized_sdk.unwrap_or(ApiLevel(0)))
    } else {
        (false, ApiLevel(0))
    };
    let finalized_sdk_check = finalized_sdk_value.conditional();
    let ApiLevel(finalized_in_sdk) = finalized_sdk_value;

    let (type_info, default_value) = match pf.type_() {
        ProtoFlagType::FLAG_TYPE_INTEGER => {
            (&INT_TYPE_INFO, serde_json::Value::String(format!("{}L", pf.value_int())))
        }
        ProtoFlagType::FLAG_TYPE_BOOLEAN | ProtoFlagType::FLAG_TYPE_UNSPECIFIED => {
            (&BOOL_TYPE_INFO, serde_json::Value::Bool(pf.state() == ProtoFlagState::ENABLED))
        }
    };

    ensure!(
        !finalized_sdk_present || type_info.is_boolean,
        "flag {} has both non-boolean type and finalized SDK, which currently is not supported.",
        pf.name()
    );

    // Force all finalized flags to enabled and READ_ONLY for internal
    // ("production") codegen mode.
    let (default_value, is_read_write) = if cfg!(finalize_internal_mode)
        && finalized_sdk_present
        && type_info.is_boolean
        && codegen_mode == CodegenMode::Production
    {
        // Log a warning if a finalized flag is disabled.
        // TODO: b/507870455 - Either set up an automated alert for this
        // failure, or make it a build failure with a workaround for
        // refinalization.
        if pf.state() != ProtoFlagState::ENABLED {
            println!(
                "VERIFY-FINALIZED: Flag {}.{} disabled but finalized in {:?}!",
                package,
                pf.name(),
                finalized_sdk_value
            );
        };

        // Force the value to true and permission to read-only (i.e.,
        // read_write = false)
        (serde_json::Value::Bool(true), false)
    } else {
        // Otherwise, use the release config settings as normal.
        (default_value, pf.permission() == ProtoFlagPermission::READ_WRITE)
    };

    Ok(FlagElement {
        container: pf.container().to_string(),
        default_value,
        device_config_namespace: pf.namespace().to_string(),
        device_config_flag,
        flag_name: pf.name().to_string(),
        flag_name_constant_suffix: pf.name().to_ascii_uppercase(),
        flag_offset: get_flag_offset_in_storage_file(&flag_ids, pf)?,
        is_read_write,
        method_name: format_java_method_name(pf.name()),
        properties: format_property_name(pf.namespace()),
        finalized_sdk_present,
        finalized_sdk_check,
        finalized_in_sdk,
        type_info,
        is_grouped,
        group_package,
        group_package_ident,
        group_name,
        group_offset,
        group_package_fingerprint,
        group_default_value,
        group_flag_device_config_namespace,
        group_flag_device_config_flag,
    })
}

fn format_java_method_name(flag_name: &str) -> String {
    let splits: Vec<&str> = flag_name.split('_').filter(|&word| !word.is_empty()).collect();
    if splits.len() == 1 {
        let name = splits[0];
        name[0..1].to_ascii_lowercase() + &name[1..]
    } else {
        splits
            .iter()
            .enumerate()
            .map(|(index, word)| {
                if index == 0 {
                    word.to_ascii_lowercase()
                } else {
                    word[0..1].to_ascii_uppercase() + &word[1..].to_ascii_lowercase()
                }
            })
            .collect::<Vec<String>>()
            .join("")
    }
}

fn format_property_name(property_name: &str) -> String {
    let name = format_java_method_name(property_name);
    format!("mProperties{}{}", &name[0..1].to_ascii_uppercase(), &name[1..])
}

fn add_feature_flags_impl_template(context: &Context, template: &mut TinyTemplate) -> Result<()> {
    if context.is_test_mode {
        // Test mode has its own template, so use regardless of any other settings.
        template.add_template(
            "FeatureFlagsImpl.java",
            include_str!("../../templates/FeatureFlagsImpl.test_mode.java.template"),
        )?;
        return Ok(());
    }

    match context.library_exported {
        // Exported library with new_exported enabled, use new storage exported template.
        true => {
            ensure!(
                !context.use_device_config,
                "All exported mode codegen should rely on new storage for safety"
            );
            template.add_template(
                "FeatureFlagsImpl.java",
                include_str!("../../templates/FeatureFlagsImpl.exported.java.template"),
            )?;
        }
        // New storage internal mode.
        false => match context.use_device_config {
            true => {
                template.add_template(
                    "FeatureFlagsImpl.java",
                    include_str!(
                        "../../templates/FeatureFlagsImpl.legacy_flag.internal.java.template"
                    ),
                )?;
            }
            false => {
                template.add_template(
                    "FeatureFlagsImpl.java",
                    include_str!("../../templates/FeatureFlagsImpl.new_storage.java.template"),
                )?;
            }
        },
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::assign_flag_ids;
    use crate::test::first_significant_code_diff;
    use convert_finalized_flags::ApiLevel;
    use std::collections::{HashMap, HashSet};
    use std::fs;
    use std::path::{Path, PathBuf};
    use walkdir::WalkDir;

    const GOLDEN_SUFFIX: &str = ".golden";

    // Finds all `.golden` files in a dir, returning their relative paths stripped of the `.golden` suffix.
    fn find_golden_files(base_dir: &Path) -> Result<HashSet<PathBuf>, std::io::Error> {
        let mut files = HashSet::new();
        for entry in WalkDir::new(base_dir).into_iter().filter_map(Result::ok) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }

            let relative_path = match path.strip_prefix(base_dir) {
                Ok(p) => p.to_path_buf(),
                Err(_) => continue,
            };

            if let Some(relative_str) = relative_path.to_str() {
                if relative_str.starts_with('.') || !relative_str.ends_with(GOLDEN_SUFFIX) {
                    continue;
                }

                if let Some(stripped) = relative_str.strip_suffix(GOLDEN_SUFFIX) {
                    files.insert(PathBuf::from(stripped));
                }
            }
        }
        Ok(files)
    }

    fn find_golden_root(sub_path: &str) -> PathBuf {
        let rel = PathBuf::from(sub_path);
        if rel.exists() {
            return rel;
        }
        let repo_rel = PathBuf::from("build/make/tools/aconfig/aconfig").join(sub_path);
        if repo_rel.exists() {
            return repo_rel;
        }
        if let Ok(top) = std::env::var("ANDROID_BUILD_TOP") {
            let path = PathBuf::from(top).join("build/make/tools/aconfig/aconfig").join(sub_path);
            if path.exists() {
                return path;
            }
        }
        if let Ok(mut exe) = std::env::current_exe() {
            while exe.pop() {
                let candidate = exe.join("build/make/tools/aconfig/aconfig").join(sub_path);
                if candidate.exists() {
                    return candidate;
                }
                let candidate_direct = exe.join(sub_path);
                if candidate_direct.exists() {
                    return candidate_direct;
                }
            }
        }
        rel
    }

    fn compare_with_goldens(test_name: &str, generated_files: Vec<OutputFile>) {
        let golden_root = find_golden_root("tests/golden/java");
        let golden_dir = golden_root.join(test_name);
        let update_guidance = format!(
            "Run atest with ACONFIG_UPDATE_JAVA_GOLDENS_PATH=${{ANDROID_BUILD_TOP}}/build/make/tools/aconfig/aconfig/{} to update goldens.",
            golden_root.display()
        );

        if let Ok(update_path) = std::env::var("ACONFIG_UPDATE_JAVA_GOLDENS_PATH") {
            let update_dir = PathBuf::from(update_path).join(test_name);
            if update_dir.exists() {
                fs::remove_dir_all(&update_dir).unwrap();
            }
            fs::create_dir_all(&update_dir).unwrap();
            for file in &generated_files {
                let output_path = update_dir.join(&file.path);
                let golden_path = output_path.with_extension(format!(
                    "{}.{}",
                    output_path.extension().unwrap_or_default().to_str().unwrap_or(""),
                    GOLDEN_SUFFIX.trim_start_matches('.')
                ));
                fs::create_dir_all(golden_path.parent().unwrap()).unwrap();
                fs::write(golden_path, &file.contents).unwrap();
            }
            println!("Golden files for {} written to {:?}.", test_name, update_dir);
            return;
        }

        assert!(
            golden_dir.exists(),
            "Golden directory not found: {:?}\n{}",
            golden_dir,
            update_guidance
        );

        let golden_files = find_golden_files(&golden_dir).unwrap_or_else(|e| {
            panic!("Failed to read golden directory {:?}: {}\n{}", golden_dir, e, update_guidance);
        });

        let generated_file_map: HashMap<PathBuf, String> = generated_files
            .into_iter()
            .map(|f| (f.path, String::from_utf8(f.contents).unwrap()))
            .collect();

        let golden_keys: HashSet<_> = golden_files.iter().cloned().collect();
        let generated_keys: HashSet<_> = generated_file_map.keys().cloned().collect();

        let missing_in_generated: Vec<_> = golden_keys.difference(&generated_keys).collect();
        assert!(
            missing_in_generated.is_empty(),
            "Golden files found that were not generated: {:?}\n{}",
            missing_in_generated,
            update_guidance
        );

        let extra_in_generated: Vec<_> = generated_keys.difference(&golden_keys).collect();
        assert!(
            extra_in_generated.is_empty(),
            "Generated files found that have no corresponding golden file: {:?}\n{}",
            extra_in_generated,
            update_guidance
        );

        for golden_file_rel_path in &golden_files {
            let golden_file_abs_path = golden_dir.join(golden_file_rel_path);
            let expected_golden_path = golden_file_abs_path.with_extension(format!(
                "{}.{}",
                golden_file_abs_path.extension().unwrap_or_default().to_str().unwrap_or(""),
                GOLDEN_SUFFIX.trim_start_matches('.')
            ));
            let expected_content = fs::read_to_string(&expected_golden_path).unwrap_or_else(|e| {
                panic!(
                    "Failed to read golden file {:?}: {}\n{}",
                    expected_golden_path, e, update_guidance
                );
            });

            let generated_content = generated_file_map.get(golden_file_rel_path).unwrap();
            if let Some(diff) = first_significant_code_diff(&expected_content, generated_content) {
                panic!(
                    "Golden file content mismatch for {:?}\nDiff: {}\n{}",
                    golden_file_rel_path, diff, update_guidance
                );
            }
        }
    }

    fn run_generate_java_code_production_test(
        test_name: &str,
        optimize_read_only_getter: bool,
        allow_impl_interface_removal: bool,
    ) {
        let parsed_flags = crate::test::parse_test_flags();
        let mode = CodegenMode::Production;
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let config = JavaCodegenConfig {
            codegen_mode: mode,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            optimize_read_only_getter,
            allow_impl_interface_removal,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens(test_name, generated_files);
    }

    #[test]
    fn test_generate_java_code_production() {
        let optimize_read_only_getter = false;
        let allow_impl_interface_removal = false;
        run_generate_java_code_production_test(
            "test_generate_java_code_production",
            optimize_read_only_getter,
            allow_impl_interface_removal,
        );
    }

    #[test]
    fn test_generate_java_code_production_allow_impl_removal() {
        let optimize_read_only_getter = false;
        let allow_impl_interface_removal = true;
        run_generate_java_code_production_test(
            "test_generate_java_code_production_allow_impl_removal",
            optimize_read_only_getter,
            allow_impl_interface_removal,
        );
    }

    #[test]
    fn test_generate_java_code_production_optimize_ro() {
        let optimize_read_only_getter = true;
        let allow_impl_interface_removal = false;
        run_generate_java_code_production_test(
            "test_generate_java_code_production_optimize_ro",
            optimize_read_only_getter,
            allow_impl_interface_removal,
        );
    }

    #[test]
    fn test_generate_java_code_production_optimize_ro_allow_impl_removal() {
        let optimize_read_only_getter = true;
        let allow_impl_interface_removal = true;
        run_generate_java_code_production_test(
            "test_generate_java_code_production_optimize_ro_allow_impl_removal",
            optimize_read_only_getter,
            allow_impl_interface_removal,
        );
    }

    #[test]
    fn test_generate_java_code_mainline_beta_production() {
        let parsed_flags = crate::test::parse_test_flags();
        let mode = CodegenMode::Production;
        let modified_parsed_flags: Vec<_> =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode)
                .unwrap()
                .into_iter()
                .map(|mut pf| {
                    if pf.metadata.storage() == ProtoFlagStorageBackend::ACONFIGD {
                        let m = pf.metadata.as_mut().unwrap();
                        m.set_storage(ProtoFlagStorageBackend::DEVICE_CONFIG);
                    }
                    pf
                })
                .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let config = JavaCodegenConfig {
            codegen_mode: mode,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens("test_generate_java_code_mainline_beta_production", generated_files);
    }

    #[test]
    fn test_generate_java_code_new_exported() {
        let parsed_flags = crate::test::parse_test_flags();
        let mode = CodegenMode::Exported;
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let config = JavaCodegenConfig {
            codegen_mode: mode,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();

        compare_with_goldens("test_generate_java_code_new_exported", generated_files);
    }

    #[test]
    fn test_generate_java_code_new_exported_with_sdk_check() {
        let parsed_flags = crate::test::parse_test_flags();
        let mode = CodegenMode::Exported;
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let mut finalized_flags = FinalizedFlagMap::new();
        finalized_flags.insert_if_new(
            ApiLevel::from_sdk_int(36),
            FinalizedFlag {
                flag_name: "disabled_rw_exported".to_string(),
                package_name: "com.android.aconfig.test".to_string(),
            },
        );
        let config = JavaCodegenConfig {
            codegen_mode: mode,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            finalized_flags,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();

        compare_with_goldens(
            "test_generate_java_code_new_exported_with_sdk_check",
            generated_files,
        );
    }

    // Test that the SDK check isn't added unless the library is exported (even
    // if the flag is present in finalized_flags).
    #[cfg(finalize_internal_mode)] // Since we updated the golden, only run the
    // test when the flag is enabled.
    #[test]
    fn test_generate_java_code_flags_with_sdk_check() {
        let parsed_flags = crate::test::parse_test_flags();
        let mode = CodegenMode::Production;
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let mut finalized_flags = FinalizedFlagMap::new();
        finalized_flags.insert_if_new(
            ApiLevel::from_sdk_int(36),
            FinalizedFlag {
                flag_name: "disabled_rw".to_string(),
                package_name: "com.android.aconfig.test".to_string(),
            },
        );
        let config = JavaCodegenConfig {
            codegen_mode: mode,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            finalized_flags,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();

        let test_name = "test_generate_java_code_flags_with_sdk_check";
        let file = generated_files.iter().find(|f| f.path.ends_with("Flags.java")).unwrap();
        compare_with_goldens(test_name, vec![(*file).clone()]);
    }

    #[test]
    fn test_generate_java_code_test() {
        let parsed_flags = crate::test::parse_test_flags();
        let mode = CodegenMode::Test;
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let config = JavaCodegenConfig {
            codegen_mode: mode,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();

        compare_with_goldens("test_generate_java_code_test", generated_files);
    }

    #[test]
    fn test_generate_java_code_force_read_only() {
        let parsed_flags = crate::test::parse_test_flags();
        let mode = CodegenMode::ForceReadOnly;
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let config = JavaCodegenConfig {
            codegen_mode: mode,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens("test_generate_java_code_force_read_only", generated_files);
    }

    #[test]
    fn test_generate_java_code_exported_flags() {
        let golden_test_name: String = String::from("test_generate_java_code_exported_flags");
        let parsed_flags = crate::test::parse_test_flags();
        let mode = CodegenMode::Exported;
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let mut finalized_flags = FinalizedFlagMap::new();
        finalized_flags.insert_if_new(
            ApiLevel::from_sdk_int(36),
            FinalizedFlag {
                flag_name: "disabled_rw_exported".to_string(),
                package_name: "com.android.aconfig.test".to_string(),
            },
        );

        let config = JavaCodegenConfig {
            codegen_mode: mode,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            single_exported_file: true,
            finalized_flags,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();

        compare_with_goldens(&golden_test_name, generated_files);
    }

    #[test]
    fn test_mix_device_config_and_new_storage_flags() {
        let mut parsed_flags = crate::test::parse_test_flags();
        parsed_flags.parsed_flag[0].set_permission(ProtoFlagPermission::READ_WRITE);
        let m = parsed_flags.parsed_flag[0].metadata.as_mut().unwrap();
        m.set_storage(ProtoFlagStorageBackend::DEVICE_CONFIG);
        parsed_flags.parsed_flag[1].set_permission(ProtoFlagPermission::READ_WRITE);
        let m = parsed_flags.parsed_flag[1].metadata.as_mut().unwrap();
        m.set_storage(ProtoFlagStorageBackend::ACONFIGD);

        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, parsed_flags.parsed_flag.iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Production,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let error =
            generate_java_code(crate::test::TEST_PACKAGE, &parsed_flags.parsed_flag, config)
                .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Package com.android.aconfig.test cannot contain both device_config and new storage stored flags",
        );
    }

    #[test]
    fn test_generate_java_code_force_read_only_optimized() {
        let parsed_flags = crate::test::parse_test_flags();
        let mode = CodegenMode::ForceReadOnly;
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let config = JavaCodegenConfig {
            codegen_mode: mode,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            optimize_read_only_getter: true,
            allow_impl_interface_removal: true,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();

        assert_eq!(generated_files.len(), 1);
        assert_eq!(
            generated_files[0].path.to_str().unwrap(),
            "com/android/aconfig/test/Flags.java"
        );

        compare_with_goldens("test_generate_java_code_force_read_only_optimized", generated_files);
    }

    #[test]
    fn test_generate_java_code_int_flags() {
        let mut parsed_flags = aconfig_protos::ProtoParsedFlags::new();
        let mut flag = aconfig_protos::ProtoParsedFlag::new();
        flag.set_package("com.android.aconfig.test".to_string());
        flag.set_name("rw_int_flag".to_string());
        flag.set_namespace("aconfig_test".to_string());
        flag.set_description("This is an int flag".to_string());
        flag.set_state(aconfig_protos::ProtoFlagState::DISABLED);
        flag.set_permission(aconfig_protos::ProtoFlagPermission::READ_WRITE);
        flag.set_type(aconfig_protos::ProtoFlagType::FLAG_TYPE_INTEGER);
        flag.set_value_int(44);
        flag.set_container("system".to_string());
        parsed_flags.parsed_flag.push(flag);

        let flag_ids =
            assign_flag_ids("com.android.aconfig.test", parsed_flags.parsed_flag.iter()).unwrap();
        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Production,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code("com.android.aconfig.test", &parsed_flags.parsed_flag, config)
                .unwrap();

        let feature_flags_impl =
            generated_files.iter().find(|f| f.path.ends_with("FeatureFlagsImpl.java")).unwrap();
        let content = String::from_utf8_lossy(&feature_flags_impl.contents);
        assert!(content.contains("private static long rwIntFlag = 44L;"));
        assert!(content.contains("rwIntFlag = reader.getInt64FlagValue(0);"));
        assert!(content.contains("public long rwIntFlag() {"));
    }

    #[test]
    fn test_finalized_non_boolean_flag_fails() {
        let mut parsed_flags = aconfig_protos::ProtoParsedFlags::new();
        let mut flag = aconfig_protos::ProtoParsedFlag::new();
        flag.set_package("com.android.aconfig.test".to_string());
        flag.set_name("rw_int_flag".to_string());
        flag.set_namespace("aconfig_test".to_string());
        flag.set_description("This is an int flag".to_string());
        flag.set_state(aconfig_protos::ProtoFlagState::DISABLED);
        flag.set_permission(aconfig_protos::ProtoFlagPermission::READ_WRITE);
        flag.set_type(aconfig_protos::ProtoFlagType::FLAG_TYPE_INTEGER);
        flag.set_value_int(44);
        flag.set_container("system".to_string());
        parsed_flags.parsed_flag.push(flag);

        let flag_ids =
            assign_flag_ids("com.android.aconfig.test", parsed_flags.parsed_flag.iter()).unwrap();

        let mut finalized_flags = FinalizedFlagMap::new();
        finalized_flags.insert_if_new(
            ApiLevel::from_sdk_int(36),
            FinalizedFlag {
                flag_name: "rw_int_flag".to_string(),
                package_name: "com.android.aconfig.test".to_string(),
            },
        );

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Production,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            finalized_flags,
            ..Default::default()
        };
        let error =
            generate_java_code("com.android.aconfig.test", &parsed_flags.parsed_flag, config)
                .unwrap_err();
        assert_eq!(
            error.to_string(),
            "flag rw_int_flag has both non-boolean type and finalized SDK, which currently is not supported."
        );
    }

    #[test]
    fn test_format_java_method_name() {
        let expected = "someSnakeName";
        let input = "____some_snake___name____";
        let formatted_name = format_java_method_name(input);
        assert_eq!(expected, formatted_name);

        let input = "someSnakeName";
        let formatted_name = format_java_method_name(input);
        assert_eq!(expected, formatted_name);

        let input = "SomeSnakeName";
        let formatted_name = format_java_method_name(input);
        assert_eq!(expected, formatted_name);

        let input = "SomeSnakeName_";
        let formatted_name = format_java_method_name(input);
        assert_eq!(expected, formatted_name);

        let input = "_SomeSnakeName";
        let formatted_name = format_java_method_name(input);
        assert_eq!(expected, formatted_name);
    }

    #[test]
    fn test_format_property_name() {
        let expected = "mPropertiesSomeSnakeName";
        let input = "____some_snake___name____";
        let formatted_name = format_property_name(input);
        assert_eq!(expected, formatted_name);

        let input = "someSnakeName";
        let formatted_name = format_property_name(input);
        assert_eq!(expected, formatted_name);

        let input = "SomeSnakeName";
        let formatted_name = format_property_name(input);
        assert_eq!(expected, formatted_name);

        let input = "SomeSnakeName_";
        let formatted_name = format_property_name(input);
        assert_eq!(expected, formatted_name);
    }

    #[test]
    fn test_generate_java_code_grouped_flag_production() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "a_flag"
  namespace: "aconfig_test"
  description: "Other flag in group package"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag"
  namespace: "aconfig_test"
  description: "Group flag"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag"
  namespace: "aconfig_test"
  description: "Member flag"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "non_grouped_flag"
  namespace: "aconfig_test"
  description: "Non-grouped flag"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/test.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags = crate::commands::modify_parsed_flags_based_on_mode(
            parsed_flags,
            CodegenMode::Production,
        )
        .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Production,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens("test_generate_java_code_grouped_flag_production", generated_files);
    }

    #[test]
    fn test_generate_java_code_grouped_flag_exported() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "a_flag"
  namespace: "aconfig_test"
  description: "Other flag in group package"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag"
  namespace: "aconfig_test"
  description: "Group flag"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag"
  namespace: "aconfig_test"
  description: "Member flag"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "non_grouped_flag"
  namespace: "aconfig_test"
  description: "Non-grouped flag"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  trace {
    source: "tests/test.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, CodegenMode::Exported)
                .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Exported,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens("test_generate_java_code_grouped_flag_exported", generated_files);
    }

    #[test]
    fn test_generate_java_code_grouped_flag_test_mode() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "a_flag"
  namespace: "aconfig_test"
  description: "Other flag in group package"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag"
  namespace: "aconfig_test"
  description: "Group flag"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag"
  namespace: "aconfig_test"
  description: "Member flag"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "non_grouped_flag"
  namespace: "aconfig_test"
  description: "Non-grouped flag"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/test.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, CodegenMode::Test)
                .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Test,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens("test_generate_java_code_grouped_flag_test_mode", generated_files);
    }

    #[test]
    fn test_generate_java_code_read_only_grouped_flag() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag"
  namespace: "aconfig_test"
  description: "Group flag"
  bug: "123"
  state: ENABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "ro_grouped_flag"
  namespace: "aconfig_test"
  description: "Read-only grouped flag"
  bug: "123"
  state: DISABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "ro_non_grouped_flag"
  namespace: "aconfig_test"
  description: "Read-only non-grouped flag"
  bug: "123"
  state: ENABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/test.aconfig"
    state: ENABLED
    permission: READ_ONLY
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags = crate::commands::modify_parsed_flags_based_on_mode(
            parsed_flags,
            CodegenMode::Production,
        )
        .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Production,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens("test_generate_java_code_read_only_grouped_flag", generated_files);
    }

    #[test]
    fn test_generate_java_code_read_only_grouped_flag_test_mode() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag"
  namespace: "aconfig_test"
  description: "Group flag"
  bug: "123"
  state: ENABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "ro_grouped_flag"
  namespace: "aconfig_test"
  description: "Read-only grouped flag"
  bug: "123"
  state: DISABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "ro_non_grouped_flag"
  namespace: "aconfig_test"
  description: "Read-only non-grouped flag"
  bug: "123"
  state: ENABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/test.aconfig"
    state: ENABLED
    permission: READ_ONLY
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, CodegenMode::Test)
                .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Test,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens(
            "test_generate_java_code_read_only_grouped_flag_test_mode",
            generated_files,
        );
    }

    #[test]
    fn test_generate_java_code_read_only_grouped_flag_exported() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag"
  namespace: "aconfig_test"
  description: "Group flag"
  bug: "123"
  state: ENABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "ro_grouped_flag"
  namespace: "aconfig_test"
  description: "Read-only grouped flag"
  bug: "123"
  state: DISABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "ro_non_grouped_flag"
  namespace: "aconfig_test"
  description: "Read-only non-grouped flag"
  bug: "123"
  state: ENABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  trace {
    source: "tests/test.aconfig"
    state: ENABLED
    permission: READ_ONLY
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, CodegenMode::Exported)
                .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Exported,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens(
            "test_generate_java_code_read_only_grouped_flag_exported",
            generated_files,
        );
    }

    #[test]
    fn test_generate_java_code_mixed_rw_ro_grouped_flag() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag_1"
  namespace: "aconfig_test"
  description: "Group flag 1"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag_2"
  namespace: "aconfig_test"
  description: "Group flag 2"
  bug: "123"
  state: ENABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "ro_grouped_flag"
  namespace: "aconfig_test"
  description: "RO grouped flag"
  bug: "123"
  state: DISABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag_2"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "rw_grouped_flag"
  namespace: "aconfig_test"
  description: "RW grouped flag"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag_1"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags = crate::commands::modify_parsed_flags_based_on_mode(
            parsed_flags,
            CodegenMode::Production,
        )
        .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Production,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens("test_generate_java_code_mixed_rw_ro_grouped_flag", generated_files);
    }

    #[test]
    fn test_generate_java_code_mixed_rw_ro_grouped_flag_test_mode() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag_1"
  namespace: "aconfig_test"
  description: "Group flag 1"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag_2"
  namespace: "aconfig_test"
  description: "Group flag 2"
  bug: "123"
  state: ENABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "ro_grouped_flag"
  namespace: "aconfig_test"
  description: "RO grouped flag"
  bug: "123"
  state: DISABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag_2"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "rw_grouped_flag"
  namespace: "aconfig_test"
  description: "RW grouped flag"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag_1"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, CodegenMode::Test)
                .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Test,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens(
            "test_generate_java_code_mixed_rw_ro_grouped_flag_test_mode",
            generated_files,
        );
    }

    #[test]
    fn test_generate_java_code_mixed_rw_ro_grouped_flag_exported() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag_1"
  namespace: "aconfig_test"
  description: "Group flag 1"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group"
  name: "group_flag_2"
  namespace: "aconfig_test"
  description: "Group flag 2"
  bug: "123"
  state: ENABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  trace {
    source: "tests/group.aconfig"
    state: ENABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "ro_grouped_flag"
  namespace: "aconfig_test"
  description: "RO grouped flag"
  bug: "123"
  state: DISABLED
  permission: READ_ONLY
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: NONE
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag_2"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_ONLY
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "rw_grouped_flag"
  namespace: "aconfig_test"
  description: "RW grouped flag"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group"
      name: "group_flag_1"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, CodegenMode::Exported)
                .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Exported,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens(
            "test_generate_java_code_mixed_rw_ro_grouped_flag_exported",
            generated_files,
        );
    }

    #[test]
    fn test_generate_java_code_multi_group_package() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group_a"
  name: "group_flag_a"
  namespace: "aconfig_test"
  description: "Group flag A"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group_a.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group_b"
  name: "group_flag_b"
  namespace: "aconfig_test"
  description: "Group flag B"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group_b.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag_1"
  namespace: "aconfig_test"
  description: "Member flag 1"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group_a"
      name: "group_flag_a"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag_2"
  namespace: "aconfig_test"
  description: "Member flag 2"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group_b"
      name: "group_flag_b"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags = crate::commands::modify_parsed_flags_based_on_mode(
            parsed_flags,
            CodegenMode::Production,
        )
        .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Production,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens("test_generate_java_code_multi_group_package", generated_files);
    }

    #[test]
    fn test_generate_java_code_multi_group_package_allow_impl_removal() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group_a"
  name: "group_flag_a"
  namespace: "aconfig_test"
  description: "Group flag A"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group_a.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group_b"
  name: "group_flag_b"
  namespace: "aconfig_test"
  description: "Group flag B"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group_b.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag_1"
  namespace: "aconfig_test"
  description: "Member flag 1"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group_a"
      name: "group_flag_a"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag_2"
  namespace: "aconfig_test"
  description: "Member flag 2"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group_b"
      name: "group_flag_b"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags = crate::commands::modify_parsed_flags_based_on_mode(
            parsed_flags,
            CodegenMode::Production,
        )
        .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Production,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            allow_impl_interface_removal: true,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens(
            "test_generate_java_code_multi_group_package_allow_impl_removal",
            generated_files,
        );
    }

    #[test]
    fn test_generate_java_code_multi_group_package_test_mode() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group_a"
  name: "group_flag_a"
  namespace: "aconfig_test"
  description: "Group flag A"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group_a.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group_b"
  name: "group_flag_b"
  namespace: "aconfig_test"
  description: "Group flag B"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  trace {
    source: "tests/group_b.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag_1"
  namespace: "aconfig_test"
  description: "Member flag 1"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group_a"
      name: "group_flag_a"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag_2"
  namespace: "aconfig_test"
  description: "Member flag 2"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group_b"
      name: "group_flag_b"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, CodegenMode::Test)
                .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Test,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens(
            "test_generate_java_code_multi_group_package_test_mode",
            generated_files,
        );
    }

    #[test]
    fn test_generate_java_code_multi_group_package_exported() {
        let textproto = r#"
parsed_flag {
  package: "com.android.aconfig.test.group_a"
  name: "group_flag_a"
  namespace: "aconfig_test"
  description: "Group flag A"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  trace {
    source: "tests/group_a.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test.group_b"
  name: "group_flag_b"
  namespace: "aconfig_test"
  description: "Group flag B"
  bug: "123"
  state: ENABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_FLAG_GROUP
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  trace {
    source: "tests/group_b.aconfig"
    state: ENABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag_1"
  namespace: "aconfig_test"
  description: "Member flag 1"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group_a"
      name: "group_flag_a"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
parsed_flag {
  package: "com.android.aconfig.test"
  name: "member_flag_2"
  namespace: "aconfig_test"
  description: "Member flag 2"
  bug: "123"
  state: DISABLED
  permission: READ_WRITE
  container: "system"
  metadata {
    purpose: PURPOSE_UNSPECIFIED
    storage: ACONFIGD
  }
  type: FLAG_TYPE_BOOLEAN
  is_exported: true
  group_info {
    is_group_activated: true
    group {
      package: "com.android.aconfig.test.group_b"
      name: "group_flag_b"
    }
  }
  trace {
    source: "tests/test.aconfig"
    state: DISABLED
    permission: READ_WRITE
  }
}
"#;
        let mut parsed_flags =
            aconfig_protos::parsed_flags::try_from_text_proto(textproto).unwrap();
        aconfig_protos::parsed_flags::sort_parsed_flags(&mut parsed_flags);

        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, CodegenMode::Exported)
                .unwrap();

        let member_flags: Vec<&ProtoParsedFlag> = modified_parsed_flags
            .iter()
            .filter(|pf| pf.package() == crate::test::TEST_PACKAGE)
            .collect();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, member_flags.into_iter()).unwrap();

        let config = JavaCodegenConfig {
            codegen_mode: CodegenMode::Exported,
            flag_ids,
            package_fingerprint: 5801144784618221668,
            ..Default::default()
        };
        let generated_files =
            generate_java_code(crate::test::TEST_PACKAGE, &modified_parsed_flags, config).unwrap();
        compare_with_goldens(
            "test_generate_java_code_multi_group_package_exported",
            generated_files,
        );
    }
}
