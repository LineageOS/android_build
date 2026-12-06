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
use tinytemplate::TinyTemplate;

use aconfig_protos::{
    ParsedFlagExt, ProtoFlagPermission, ProtoFlagPurpose, ProtoFlagState, ProtoFlagStorageBackend,
    ProtoFlagType, ProtoParsedFlag,
};

use std::collections::HashMap;

use crate::codegen::{self, CodegenMode, get_flag_offset_in_storage_file};
use crate::commands::OutputFile;

pub fn generate_rust_code(
    package: &str,
    flag_ids: HashMap<String, u16>,
    parsed_flags: &[ProtoParsedFlag],
    codegen_mode: CodegenMode,
    package_fingerprint: Option<u64>,
) -> Result<OutputFile> {
    let member_flags: Vec<&ProtoParsedFlag> = parsed_flags
        .iter()
        .filter(|pf| {
            pf.package() == package && pf.metadata.purpose() != ProtoFlagPurpose::PURPOSE_FLAG_GROUP
        })
        .collect();

    let template_flags = member_flags
        .iter()
        .map(|pf| TemplateParsedFlag::new(package, flag_ids.clone(), pf, parsed_flags))
        .collect::<Result<Vec<TemplateParsedFlag>>>()?;
    let has_readwrite = template_flags.iter().any(|item| item.readwrite);
    let container = parsed_flags
        .iter()
        .find(|pf| pf.package() == package)
        .map(|pf| pf.container().to_string())
        .unwrap_or_else(|| "system".to_string());
    let use_package_fingerprint = package_fingerprint.is_some();

    let group_packages = create_group_packages(&template_flags);

    let context = TemplateContext {
        package: package.to_string(),
        template_flags,
        modules: package.split('.').map(|s| s.to_string()).collect::<Vec<_>>(),
        has_readwrite,
        container,
        use_package_fingerprint,
        package_fingerprint: package_fingerprint.unwrap_or_default(),
        group_packages,
    };
    let mut template = TinyTemplate::new();
    template.add_template(
        "rust_code_gen",
        match codegen_mode {
            CodegenMode::Test => include_str!("../../templates/rust_test.template"),
            CodegenMode::Exported | CodegenMode::ForceReadOnly | CodegenMode::Production => {
                include_str!("../../templates/rust.template")
            }
        },
    )?;
    let contents = template.render("rust_code_gen", &context)?;
    let path = ["src", "lib.rs"].iter().collect();
    Ok(OutputFile { contents: contents.into(), path })
}

#[derive(Serialize)]
struct TemplateContext {
    pub package: String,
    pub template_flags: Vec<TemplateParsedFlag>,
    pub modules: Vec<String>,
    pub has_readwrite: bool,
    pub container: String,
    pub use_package_fingerprint: bool,
    pub package_fingerprint: u64,
    pub group_packages: Vec<GroupPackageElement>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GroupPackageElement {
    pub package: String,
    pub package_ident: String,
    pub package_ident_static: String,
    pub fingerprint: String,
}

fn create_group_packages(template_flags: &[TemplateParsedFlag]) -> Vec<GroupPackageElement> {
    let mut group_packages_map = std::collections::HashMap::new();
    for fe in template_flags {
        if fe.is_grouped {
            group_packages_map.insert(
                fe.group_package.clone(),
                GroupPackageElement {
                    package: fe.group_package.clone(),
                    package_ident: fe.group_package_ident.clone(),
                    package_ident_static: fe.group_package_ident_static.clone(),
                    fingerprint: fe.group_package_fingerprint.clone(),
                },
            );
        }
    }
    let mut group_packages: Vec<GroupPackageElement> = group_packages_map.into_values().collect();
    group_packages.sort_by(|a, b| a.package.cmp(&b.package));
    group_packages
}

// Encapsulates type-specific information required for rust code generation.
// This allows the template to uniformly handle different flag types (e.g., boolean vs. integer)
// by providing the specific Rust types, API functions, and struct field names needed for each type.
// Note that the string values in this struct are not arbitrary. They are injected into the rust
// templates and must correspond to identifiers (variable names, function names, etc.) that are
// expected by the template logic.
// When modifying an identifier in a rust template that is sourced from this struct, corresponding
// string literal also needs to be updated.
#[derive(Serialize)]
struct FlagTypeInfo {
    pub rust_type: &'static str,
    pub get_value_fn: &'static str,
    pub override_map: &'static str,
    pub start_index_field: &'static str,
}

static BOOL_TYPE_INFO: FlagTypeInfo = FlagTypeInfo {
    rust_type: "bool",
    get_value_fn: "get_boolean_flag_value",
    override_map: "bool_overrides",
    start_index_field: "boolean_start_index",
};

static INT_TYPE_INFO: FlagTypeInfo = FlagTypeInfo {
    rust_type: "i64",
    get_value_fn: "get_int64_flag_value",
    override_map: "i64_overrides",
    start_index_field: "int_start_index",
};

#[derive(Serialize)]
struct TemplateParsedFlag {
    pub readwrite: bool,
    pub default_value: String,
    pub name: String,
    pub container: String,
    pub flag_offset: u16,
    pub device_config_namespace: String,
    pub device_config_flag: String,
    pub type_info: &'static FlagTypeInfo,
    pub is_grouped: bool,
    pub group_package: String,
    pub group_package_ident: String,
    pub group_package_ident_static: String,
    pub group_name: String,
    pub group_offset: u16,
    pub group_package_fingerprint: String,
    pub group_default_value: String,
}

impl TemplateParsedFlag {
    #[allow(clippy::nonminimal_bool)]
    fn new(
        package: &str,
        flag_ids: HashMap<String, u16>,
        pf: &ProtoParsedFlag,
        parsed_flags: &[ProtoParsedFlag],
    ) -> Result<Self> {
        ensure!(
            pf.metadata.storage() != ProtoFlagStorageBackend::DEVICE_CONFIG,
            "device config storage backend cannot be used in native codegen for flag {}",
            pf.fully_qualified_name()
        );

        let mut is_grouped = false;
        let mut group_package = String::new();
        let mut group_package_ident = String::new();
        let mut group_package_ident_static = String::new();
        let mut group_name = String::new();
        let mut group_offset = 0_u16;
        let mut group_package_fingerprint = "0".to_string();
        let mut group_default_value = String::new();

        if let Some(gi) = pf.group_info.as_ref() {
            if gi.is_group_activated() {
                if let Some(group) = gi.group.as_ref() {
                    is_grouped = true;
                    group_package = group.package().to_string();
                    group_package_ident = group_package.replace('.', "_");
                    group_package_ident_static = group_package_ident.to_ascii_uppercase();
                    group_name = group.name().to_string();
                    group_offset =
                        codegen::get_group_flag_offset(parsed_flags, &group_package, &group_name)?;
                    let fp = codegen::get_group_package_fingerprint(parsed_flags, &group_package);
                    group_package_fingerprint = fp.to_string();

                    if let Some(group_flag) =
                        codegen::find_flag_in_cache(parsed_flags, &group_package, &group_name)
                    {
                        group_default_value = match group_flag.state() {
                            ProtoFlagState::ENABLED => "true".to_string(),
                            ProtoFlagState::DISABLED => "false".to_string(),
                        };
                    } else {
                        anyhow::bail!(
                            "group flag {}.{} not found in cache",
                            group_package,
                            group_name
                        );
                    }
                }
            }
        }

        let type_info = match pf.type_() {
            ProtoFlagType::FLAG_TYPE_BOOLEAN | ProtoFlagType::FLAG_TYPE_UNSPECIFIED => {
                &BOOL_TYPE_INFO
            }
            ProtoFlagType::FLAG_TYPE_INTEGER => &INT_TYPE_INFO,
        };

        let default_value = match pf.type_() {
            ProtoFlagType::FLAG_TYPE_BOOLEAN | ProtoFlagType::FLAG_TYPE_UNSPECIFIED => {
                match pf.state() {
                    ProtoFlagState::ENABLED => "true".to_string(),
                    ProtoFlagState::DISABLED => "false".to_string(),
                }
            }
            ProtoFlagType::FLAG_TYPE_INTEGER => pf.value_int().to_string(),
        };

        Ok(Self {
            readwrite: pf.permission() == ProtoFlagPermission::READ_WRITE,
            default_value,
            name: pf.name().to_string(),
            container: pf.container().to_string(),
            flag_offset: get_flag_offset_in_storage_file(&flag_ids, pf)?,
            device_config_namespace: pf.namespace().to_string(),
            device_config_flag: codegen::create_device_config_ident(package, pf.name())
                .expect("values checked at flag parse time"),
            type_info,
            is_grouped,
            group_package,
            group_package_ident,
            group_package_ident_static,
            group_name,
            group_offset,
            group_package_fingerprint,
            group_default_value,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconfig_protos::ProtoFlagMetadata;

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

    fn compare_with_goldens(test_name: &str, generated_file: OutputFile) {
        let golden_root = find_golden_root("tests/golden/rust");
        let golden_dir = golden_root.join(test_name);
        let update_guidance = format!(
            "Set ACONFIG_UPDATE_RUST_GOLDENS_PATH=${{ANDROID_BUILD_TOP}}/build/make/tools/aconfig/aconfig/{} to update goldens.",
            golden_root.display()
        );

        if let Ok(update_path) = std::env::var("ACONFIG_UPDATE_RUST_GOLDENS_PATH") {
            let update_dir = PathBuf::from(update_path).join(test_name);
            if update_dir.exists() {
                fs::remove_dir_all(&update_dir).unwrap();
            }
            fs::create_dir_all(&update_dir).unwrap();
            let output_path = update_dir.join(&generated_file.path);
            let golden_path = PathBuf::from(format!("{}.golden", output_path.display()));
            fs::create_dir_all(golden_path.parent().unwrap()).unwrap();
            fs::write(golden_path, &generated_file.contents).unwrap();
            println!("Golden file for {} written to {:?}.", test_name, update_dir);
            return;
        }

        assert!(
            golden_dir.exists(),
            "Golden directory not found: {:?}\n{}",
            golden_dir,
            update_guidance
        );

        let _golden_files = find_golden_files(&golden_dir).unwrap_or_else(|e| {
            panic!("Failed to read golden directory {:?}: {}\n{}", golden_dir, e, update_guidance);
        });

        let expected_golden_path = golden_dir.join("src/lib.rs.golden");
        let expected_content = fs::read_to_string(&expected_golden_path).unwrap_or_else(|e| {
            panic!(
                "Failed to read golden file {:?}: {}\n{}",
                expected_golden_path, e, update_guidance
            );
        });
        let generated_content = String::from_utf8(generated_file.contents).unwrap();
        crate::test::assert_no_significant_code_diff(&expected_content, &generated_content);
    }

    fn test_generate_rust_code(test_name: &str, mode: CodegenMode) {
        let parsed_flags = crate::test::parse_test_flags();
        let modified_parsed_flags =
            crate::commands::modify_parsed_flags_based_on_mode(parsed_flags, mode).unwrap();
        let flag_ids =
            assign_flag_ids(crate::test::TEST_PACKAGE, modified_parsed_flags.iter()).unwrap();
        let generated = generate_rust_code(
            crate::test::TEST_PACKAGE,
            flag_ids,
            &modified_parsed_flags,
            mode,
            None,
        )
        .unwrap();
        compare_with_goldens(test_name, generated);
    }

    #[test]
    fn test_generate_rust_code_for_prod() {
        test_generate_rust_code("test_generate_rust_code_for_prod", CodegenMode::Production);
    }

    #[test]
    fn test_generate_rust_code_for_test() {
        test_generate_rust_code("test_generate_rust_code_for_test", CodegenMode::Test);
    }

    #[test]
    fn test_generate_rust_code_for_force_read_only() {
        test_generate_rust_code(
            "test_generate_rust_code_for_force_read_only",
            CodegenMode::ForceReadOnly,
        );
    }

    #[test]
    fn test_generate_rust_code_grouped_flag() {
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

        let generated = generate_rust_code(
            crate::test::TEST_PACKAGE,
            flag_ids,
            &modified_parsed_flags,
            CodegenMode::Production,
            None,
        )
        .unwrap();

        compare_with_goldens("test_generate_rust_code_grouped_flag", generated);
    }

    #[test]
    fn test_generate_rust_code_read_only_grouped_flag() {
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

        let generated = generate_rust_code(
            crate::test::TEST_PACKAGE,
            flag_ids,
            &modified_parsed_flags,
            CodegenMode::Production,
            None,
        )
        .unwrap();

        compare_with_goldens("test_generate_rust_code_read_only_grouped_flag", generated);
    }

    #[test]
    fn test_generate_rust_code_read_only_grouped_flag_test_mode() {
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

        let generated = generate_rust_code(
            crate::test::TEST_PACKAGE,
            flag_ids,
            &modified_parsed_flags,
            CodegenMode::Test,
            None,
        )
        .unwrap();

        compare_with_goldens("test_generate_rust_code_read_only_grouped_flag_test_mode", generated);
    }

    #[test]
    fn test_generate_rust_code_mixed_rw_ro_grouped_flag() {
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

        let generated = generate_rust_code(
            crate::test::TEST_PACKAGE,
            flag_ids,
            &modified_parsed_flags,
            CodegenMode::Production,
            None,
        )
        .unwrap();

        compare_with_goldens("test_generate_rust_code_mixed_rw_ro_grouped_flag", generated);
    }

    #[test]
    fn test_generate_rust_code_mixed_rw_ro_grouped_flag_test_mode() {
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

        let generated = generate_rust_code(
            crate::test::TEST_PACKAGE,
            flag_ids,
            &modified_parsed_flags,
            CodegenMode::Test,
            None,
        )
        .unwrap();

        compare_with_goldens(
            "test_generate_rust_code_mixed_rw_ro_grouped_flag_test_mode",
            generated,
        );
    }

    #[test]
    fn test_generate_rust_code_multi_group_package() {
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

        let generated = generate_rust_code(
            crate::test::TEST_PACKAGE,
            flag_ids,
            &modified_parsed_flags,
            CodegenMode::Production,
            None,
        )
        .unwrap();

        compare_with_goldens("test_generate_rust_code_multi_group_package", generated);
    }

    #[test]
    fn test_generate_rust_code_multi_group_package_test_mode() {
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

        let generated = generate_rust_code(
            crate::test::TEST_PACKAGE,
            flag_ids,
            &modified_parsed_flags,
            CodegenMode::Test,
            None,
        )
        .unwrap();

        compare_with_goldens("test_generate_rust_code_multi_group_package_test_mode", generated);
    }

    #[test]
    fn test_generate_rust_code_omit_group_flags() {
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

        let generated_file = generate_rust_code(
            "com.example.package",
            flag_ids,
            &parsed_flags,
            CodegenMode::Production,
            None,
        )
        .unwrap();
        let contents = std::str::from_utf8(&generated_file.contents).unwrap();

        assert!(contents.contains("my_member_flag"));
        assert!(!contents.contains("my_group_flag"));
    }
}
