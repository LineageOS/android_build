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
use std::collections::HashMap;
use std::path::PathBuf;
use tinytemplate::TinyTemplate;

use aconfig_protos::{
    ParsedFlagExt, ProtoFlagPermission, ProtoFlagPurpose, ProtoFlagState, ProtoFlagStorageBackend,
    ProtoFlagType, ProtoParsedFlag,
};

use crate::codegen::{self, CodegenMode, get_flag_offset_in_storage_file};
use crate::commands::OutputFile;

pub fn generate_cpp_code(
    package: &str,
    parsed_flags: &[ProtoParsedFlag],
    codegen_mode: CodegenMode,
    flag_ids: HashMap<String, u16>,
    package_fingerprint: Option<u64>,
    lazy_init: bool,
) -> Result<Vec<OutputFile>> {
    let mut readwrite_bool_count = 0;
    let mut readwrite_int_count = 0;

    let member_flags: Vec<&ProtoParsedFlag> = parsed_flags
        .iter()
        .filter(|pf| {
            pf.package() == package && pf.metadata.purpose() != ProtoFlagPurpose::PURPOSE_FLAG_GROUP
        })
        .collect();

    let class_elements = member_flags
        .iter()
        .map(|pf| {
            create_class_element(
                package,
                pf,
                parsed_flags,
                flag_ids.clone(),
                &mut readwrite_bool_count,
                &mut readwrite_int_count,
            )
        })
        .collect::<Result<Vec<ClassElement>>>()?;
    let readwrite = readwrite_bool_count > 0 || readwrite_int_count > 0;
    let has_readwrite_bool = readwrite_bool_count > 0;
    let has_readwrite_int = readwrite_int_count > 0;
    let has_fixed_read_only = class_elements.iter().any(|item| item.is_fixed_read_only);
    let header = package.replace('.', "_");
    let package_macro = header.to_uppercase();
    let cpp_namespace = package.replace('.', "::");
    let container = parsed_flags
        .iter()
        .find(|pf| pf.package() == package)
        .map(|pf| pf.container().to_string())
        .unwrap_or_else(|| "system".to_string());
    ensure!(codegen::is_valid_name_ident(&header));
    let use_package_fingerprint = package_fingerprint.is_some();
    let group_packages = create_group_packages(&class_elements);

    let context = Context {
        header: &header,
        package_macro: &package_macro,
        cpp_namespace: &cpp_namespace,
        package,
        has_fixed_read_only,
        readwrite,
        readwrite_bool_count,
        readwrite_int_count,
        has_readwrite_bool,
        has_readwrite_int,
        is_test_mode: codegen_mode == CodegenMode::Test,
        is_lazy_init: lazy_init,
        class_elements,
        container,
        use_package_fingerprint,
        package_fingerprint: package_fingerprint.unwrap_or_default(),
        group_packages,
    };

    let source_template = match codegen_mode {
        CodegenMode::Test => include_str!("../../templates/cpp_test_source_file.template"),
        _ => include_str!("../../templates/cpp_source_file.template"),
    };

    let files = [
        FileSpec {
            name: &format!("{header}.h"),
            template: include_str!("../../templates/cpp_exported_header.template"),
            dir: "include",
        },
        FileSpec { name: &format!("{header}.cc"), template: source_template, dir: "" },
    ];
    files.iter().map(|file| generate_file(file, &context)).collect()
}

fn create_group_packages(class_elements: &[ClassElement]) -> Vec<GroupPackageElement> {
    let mut group_packages_map = HashMap::new();
    for item in class_elements {
        if item.is_grouped && !group_packages_map.contains_key(&item.group_package) {
            let ident = item.group_package.replace('.', "_");
            let package_macro = ident.to_uppercase();
            group_packages_map.insert(
                item.group_package.clone(),
                GroupPackageElement {
                    package: item.group_package.clone(),
                    package_ident: ident,
                    package_macro,
                    fingerprint: item.group_package_fingerprint.clone(),
                },
            );
        }
    }
    let mut group_packages: Vec<GroupPackageElement> = group_packages_map.into_values().collect();
    group_packages.sort_by(|a, b| a.package.cmp(&b.package));
    group_packages
}

pub fn generate_file(file: &FileSpec, context: &Context) -> Result<OutputFile> {
    let mut template = TinyTemplate::new();
    template.add_template(file.name, file.template)?;
    let contents = template.render(file.name, &context)?;
    let path: PathBuf = [&file.dir, &file.name].iter().collect();
    Ok(OutputFile { contents: contents.into(), path })
}

#[derive(Serialize)]
pub struct FileSpec<'a> {
    pub name: &'a str,
    pub template: &'a str,
    pub dir: &'a str,
}

#[derive(Serialize)]
pub struct GroupPackageElement {
    pub package: String,
    pub package_ident: String,
    pub package_macro: String,
    pub fingerprint: String,
}

#[derive(Serialize)]
pub struct Context<'a> {
    pub header: &'a str,
    pub package_macro: &'a str,
    pub cpp_namespace: &'a str,
    pub package: &'a str,
    pub has_fixed_read_only: bool,
    pub readwrite: bool,
    pub readwrite_bool_count: i32,
    pub readwrite_int_count: i32,
    pub has_readwrite_bool: bool,
    pub has_readwrite_int: bool,
    pub is_test_mode: bool,
    pub is_lazy_init: bool,
    pub class_elements: Vec<ClassElement>,
    pub container: String,
    pub use_package_fingerprint: bool,
    pub package_fingerprint: u64,
    pub group_packages: Vec<GroupPackageElement>,
}

// Encapsulates type-specific information required for cpp code generation.
// This allows the template to uniformly handle different flag types (e.g., boolean vs. integer)
// by providing the specific C++ types, API functions, and struct field names needed for each type.
// Note that the string values in this struct are not arbitrary. They are injected into the C++
// templates and must correspond to identifiers (variable names, function names, etc.) that are
// expected by the template logic.
// When modifying an identifier in a C++ template that is sourced from this struct, corresponding
// string literal also needs to be updated.
#[derive(Serialize)]
pub struct CppFlagTypeInfo {
    pub cpp_type: &'static str,
    pub get_value_fn: &'static str,
    pub cache_type: &'static str,
    pub cache_default_value: &'static str,
    pub cache_name: &'static str,
    pub start_index_field: &'static str,
    pub override_map: &'static str,
}

static BOOL_TYPE_INFO: CppFlagTypeInfo = CppFlagTypeInfo {
    cpp_type: "bool",
    get_value_fn: "get_boolean_flag_value",
    cache_type: "std::atomic_int8_t",
    cache_default_value: "-1",
    cache_name: "boolean_cache_",
    start_index_field: "boolean_start_index_",
    override_map: "bool_overrides_",
};

static INT_TYPE_INFO: CppFlagTypeInfo = CppFlagTypeInfo {
    cpp_type: "int64_t",
    get_value_fn: "get_int64_flag_value",
    cache_type: "std::atomic_int64_t",
    cache_default_value: "INT64_MIN",
    cache_name: "int64_cache_",
    start_index_field: "int_start_index_",
    override_map: "i64_overrides_",
};

#[derive(Serialize)]
pub struct ClassElement {
    pub readwrite_idx: i32,
    pub readwrite: bool,
    pub is_fixed_read_only: bool,
    pub default_value: String,
    pub flag_name: String,
    pub flag_macro: String,
    pub flag_offset: u16,
    pub device_config_namespace: String,
    pub device_config_flag: String,
    pub container: String,
    pub type_info: &'static CppFlagTypeInfo,
    pub is_grouped: bool,
    pub group_package: String,
    pub group_package_ident: String,
    pub group_name: String,
    pub group_offset: u16,
    pub group_package_fingerprint: String,
    pub group_default_value: String,
}

fn create_class_element(
    package: &str,
    pf: &ProtoParsedFlag,
    parsed_flags: &[ProtoParsedFlag],
    flag_ids: HashMap<String, u16>,
    rw_bool_count: &mut i32,
    rw_int_count: &mut i32,
) -> Result<ClassElement> {
    ensure!(
        pf.metadata.storage() != ProtoFlagStorageBackend::DEVICE_CONFIG,
        "device config storage backend cannot be used in native codegen for flag {}",
        pf.fully_qualified_name()
    );

    let mut is_grouped = false;
    let mut group_package = String::new();
    let mut group_package_ident = String::new();
    let mut group_name = String::new();
    let mut group_offset = 0_u16;
    let mut group_package_fingerprint = "0ULL".to_string();
    let mut group_default_value = String::new();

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
                group_package_fingerprint = format!("0x{:X}ULL", fp);

                if let Some(group_flag) =
                    codegen::find_flag_in_cache(parsed_flags, &group_package, &group_name)
                {
                    group_default_value = if group_flag.state() == ProtoFlagState::ENABLED {
                        "true".to_string()
                    } else {
                        "false".to_string()
                    };
                } else {
                    anyhow::bail!("group flag {}.{} not found in cache", group_package, group_name);
                }
            }
        }
    }

    let (type_info, default_value, readwrite_idx) = match pf.type_() {
        ProtoFlagType::FLAG_TYPE_BOOLEAN | ProtoFlagType::FLAG_TYPE_UNSPECIFIED => {
            let default_value = if pf.state() == ProtoFlagState::ENABLED {
                "true".to_string()
            } else {
                "false".to_string()
            };
            let readwrite_idx = if pf.permission() == ProtoFlagPermission::READ_WRITE {
                let index = *rw_bool_count;
                *rw_bool_count += 1;
                index
            } else {
                -1
            };
            (&BOOL_TYPE_INFO, default_value, readwrite_idx)
        }
        ProtoFlagType::FLAG_TYPE_INTEGER => {
            let default_value = pf.value_int().to_string();
            let readwrite_idx = if pf.permission() == ProtoFlagPermission::READ_WRITE {
                let index = *rw_int_count;
                *rw_int_count += 1;
                index
            } else {
                -1
            };
            (&INT_TYPE_INFO, default_value, readwrite_idx)
        }
    };

    Ok(ClassElement {
        readwrite_idx,
        readwrite: pf.permission() == ProtoFlagPermission::READ_WRITE,
        is_fixed_read_only: pf.is_fixed_read_only(),
        default_value,
        flag_name: pf.name().to_string(),
        flag_macro: pf.name().to_uppercase(),
        flag_offset: get_flag_offset_in_storage_file(&flag_ids, pf)?,
        device_config_namespace: pf.namespace().to_string(),
        device_config_flag: codegen::create_device_config_ident(package, pf.name())
            .expect("values checked at flag parse time"),
        container: pf.container().to_string(),
        type_info,
        is_grouped,
        group_package,
        group_package_ident,
        group_name,
        group_offset,
        group_package_fingerprint,
        group_default_value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconfig_protos::{ProtoFlagMetadata, ProtoParsedFlags};
    use std::collections::HashMap;

    use crate::commands::assign_flag_ids;
    use std::collections::HashSet;
    use std::fs;
    use std::path::{Path, PathBuf};
    use walkdir::WalkDir;

    const GOLDEN_SUFFIX: &str = ".golden";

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
        let golden_root = find_golden_root("tests/golden/cpp");
        let golden_dir = golden_root.join(test_name);
        let update_guidance = format!(
            "Set ACONFIG_UPDATE_CPP_GOLDENS_PATH=${{ANDROID_BUILD_TOP}}/build/make/tools/aconfig/aconfig/{} to update goldens.",
            golden_root.display()
        );

        if let Ok(update_path) = std::env::var("ACONFIG_UPDATE_CPP_GOLDENS_PATH") {
            let update_dir = PathBuf::from(update_path).join(test_name);
            if update_dir.exists() {
                fs::remove_dir_all(&update_dir).unwrap();
            }
            fs::create_dir_all(&update_dir).unwrap();
            for file in &generated_files {
                let output_path = update_dir.join(&file.path);
                let golden_path = PathBuf::from(format!("{}.golden", output_path.display()));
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
            let expected_golden_path =
                PathBuf::from(format!("{}.golden", golden_file_abs_path.display()));
            let expected_content = fs::read_to_string(&expected_golden_path).unwrap_or_else(|e| {
                panic!(
                    "Failed to read golden file {:?}: {}\n{}",
                    expected_golden_path, e, update_guidance
                );
            });
            let generated_content = generated_file_map.get(golden_file_rel_path).unwrap();
            crate::test::assert_no_significant_code_diff(&expected_content, generated_content);
        }
    }

    fn test_generate_cpp_code(
        test_name: &str,
        parsed_flags: ProtoParsedFlags,
        mode: CodegenMode,
        with_fingerprint: bool,
        lazy_init: bool,
    ) {
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let package_fingerprint = if with_fingerprint { Some(5801144784618221668) } else { None };
        let generated = generate_cpp_code(
            crate::test::TEST_PACKAGE,
            &modified_parsed_flags,
            mode,
            flag_ids,
            package_fingerprint,
            lazy_init,
        )
        .unwrap();

        compare_with_goldens(test_name, generated);
    }

    #[test]
    fn test_generate_cpp_code_for_prod() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            "test_generate_cpp_code_for_prod",
            parsed_flags,
            CodegenMode::Production,
            false,
            false,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_prod_with_fingerprint() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            "test_generate_cpp_code_for_prod_with_fingerprint",
            parsed_flags,
            CodegenMode::Production,
            true,
            false,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_production_lazy() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            "test_generate_cpp_code_for_production_lazy",
            parsed_flags,
            CodegenMode::Production,
            false,
            true,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_production_lazy_with_fingerprint() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            "test_generate_cpp_code_for_production_lazy_with_fingerprint",
            parsed_flags,
            CodegenMode::Production,
            true,
            true,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_test() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            "test_generate_cpp_code_for_test",
            parsed_flags,
            CodegenMode::Test,
            false,
            false,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_force_read_only() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            "test_generate_cpp_code_for_force_read_only",
            parsed_flags,
            CodegenMode::ForceReadOnly,
            false,
            false,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_read_only_prod() {
        let parsed_flags = crate::test::parse_read_only_test_flags();
        test_generate_cpp_code(
            "test_generate_cpp_code_for_read_only_prod",
            parsed_flags,
            CodegenMode::Production,
            false,
            false,
        );
    }

    #[test]
    fn test_generate_cpp_code_grouped_flag() {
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
        let generated = generate_cpp_code(
            crate::test::TEST_PACKAGE,
            &modified_parsed_flags,
            CodegenMode::Production,
            flag_ids,
            None,
            false,
        )
        .unwrap();

        compare_with_goldens("test_generate_cpp_code_grouped_flag", generated);
    }

    #[test]
    fn test_generate_cpp_code_read_only_grouped_flag() {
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
        let generated = generate_cpp_code(
            crate::test::TEST_PACKAGE,
            &modified_parsed_flags,
            CodegenMode::Production,
            flag_ids,
            None,
            false,
        )
        .unwrap();

        compare_with_goldens("test_generate_cpp_code_read_only_grouped_flag", generated);
    }

    #[test]
    fn test_generate_cpp_code_mixed_rw_ro_grouped_flag() {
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
        let generated = generate_cpp_code(
            crate::test::TEST_PACKAGE,
            &modified_parsed_flags,
            CodegenMode::Production,
            flag_ids,
            None,
            false,
        )
        .unwrap();

        compare_with_goldens("test_generate_cpp_code_mixed_rw_ro_grouped_flag", generated);
    }

    #[test]
    fn test_generate_cpp_code_multi_group_package() {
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
        let generated = generate_cpp_code(
            crate::test::TEST_PACKAGE,
            &modified_parsed_flags,
            CodegenMode::Production,
            flag_ids,
            None,
            false,
        )
        .unwrap();

        compare_with_goldens("test_generate_cpp_code_multi_group_package", generated);
    }

    #[test]
    fn test_generate_cpp_code_read_only_grouped_flag_test_mode() {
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

        let generated = generate_cpp_code(
            crate::test::TEST_PACKAGE,
            &modified_parsed_flags,
            CodegenMode::Test,
            flag_ids,
            None,
            false,
        )
        .unwrap();

        compare_with_goldens("test_generate_cpp_code_read_only_grouped_flag_test_mode", generated);
    }

    #[test]
    fn test_generate_cpp_code_mixed_rw_ro_grouped_flag_test_mode() {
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

        let generated = generate_cpp_code(
            crate::test::TEST_PACKAGE,
            &modified_parsed_flags,
            CodegenMode::Test,
            flag_ids,
            None,
            false,
        )
        .unwrap();

        compare_with_goldens(
            "test_generate_cpp_code_mixed_rw_ro_grouped_flag_test_mode",
            generated,
        );
    }

    #[test]
    fn test_generate_cpp_code_multi_group_package_test_mode() {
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

        let generated = generate_cpp_code(
            crate::test::TEST_PACKAGE,
            &modified_parsed_flags,
            CodegenMode::Test,
            flag_ids,
            None,
            false,
        )
        .unwrap();

        compare_with_goldens("test_generate_cpp_code_multi_group_package_test_mode", generated);
    }

    #[test]
    fn test_generate_cpp_code_omit_group_flags() {
        let mut group_flag = ProtoParsedFlag::new();
        group_flag.set_package("com.example.package".to_string());
        group_flag.set_name("my_group_flag".to_string());
        group_flag.set_namespace("namespace".to_string());
        group_flag.set_container("system".to_string());
        let mut metadata = ProtoFlagMetadata::new();
        metadata.set_purpose(ProtoFlagPurpose::PURPOSE_FLAG_GROUP);
        group_flag.metadata = Some(metadata).into();

        let mut member_flag = ProtoParsedFlag::new();
        member_flag.set_package("com.example.package".to_string());
        member_flag.set_name("my_member_flag".to_string());
        member_flag.set_namespace("namespace".to_string());
        member_flag.set_container("system".to_string());

        let parsed_flags = vec![group_flag, member_flag];
        let flag_ids = HashMap::from([
            ("my_group_flag".to_string(), 0_u16),
            ("my_member_flag".to_string(), 1_u16),
        ]);

        let generated_files = generate_cpp_code(
            "com.example.package",
            &parsed_flags,
            CodegenMode::Production,
            flag_ids,
            None,
            false,
        )
        .unwrap();
        let header_file = generated_files
            .iter()
            .find(|f| f.path.to_str().unwrap().contains("com_example_package.h"))
            .unwrap();
        let contents = std::str::from_utf8(&header_file.contents).unwrap();

        assert!(contents.contains("my_member_flag"));
        assert!(!contents.contains("my_group_flag"));
    }
}
