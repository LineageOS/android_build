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
    ParsedFlagExt, ProtoFlagPermission, ProtoFlagState, ProtoFlagStorageBackend, ProtoFlagType,
    ProtoParsedFlag,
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
    let member_flags: Vec<&ProtoParsedFlag> =
        parsed_flags.iter().filter(|pf| pf.package() == package).collect();

    let template_flags = member_flags
        .iter()
        .map(|pf| TemplateParsedFlag::new(package, flag_ids.clone(), pf, parsed_flags))
        .collect::<Result<Vec<TemplateParsedFlag>>>()?;
    let has_readwrite = template_flags.iter().any(|item| item.readwrite);
    let container = (template_flags.first().expect("zero template flags").container).to_string();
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

    const PROD_EXPECTED: &str = r#"
//! codegenerated rust flag lib
use aconfig_storage_read_api::{Mmap, AconfigStorageError, StorageFileType, PackageReadContext, get_mapped_storage_file, get_boolean_flag_value, get_int64_flag_value, get_package_read_context};
use std::path::Path;
use std::io::Write;
use std::sync::LazyLock;
use log::{log, LevelFilter, Level};

/// flag provider
pub struct FlagProvider;

static PACKAGE_CONTEXT: LazyLock<Result<Option<PackageReadContext>, AconfigStorageError>> = LazyLock::new(|| unsafe {
    get_mapped_storage_file("system", StorageFileType::PackageMap)
    .and_then(|package_map| get_package_read_context(&package_map, "com.android.aconfig.test"))
});

static FLAG_VAL_MAP: LazyLock<Result<Mmap, AconfigStorageError>> = LazyLock::new(|| unsafe {
    get_mapped_storage_file("system", StorageFileType::FlagVal)
});

/// flag value cache for disabled_rw
static CACHED_disabled_rw: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 0)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return false;
        }
    }

});
/// flag value cache for disabled_rw_exported
static CACHED_disabled_rw_exported: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 1)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return false;
        }
    }

});
/// flag value cache for disabled_rw_in_other_namespace
static CACHED_disabled_rw_in_other_namespace: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 2)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return false;
        }
    }

});
/// flag value cache for enabled_rw
static CACHED_enabled_rw: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 7)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return true;
        }
    }

});
/// flag value cache for rw_int_flag
static CACHED_rw_int_flag: LazyLock<i64> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_int64_flag_value(&flag_val_map, context.int_start_index + 9)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return 44;
        }
    }

});

impl FlagProvider {


    /// query flag disabled_ro
    pub fn disabled_ro(&self) -> bool {
        false
    }

    /// query flag disabled_rw
    pub fn disabled_rw(&self) -> bool {
        *CACHED_disabled_rw
    }

    /// query flag disabled_rw_exported
    pub fn disabled_rw_exported(&self) -> bool {
        *CACHED_disabled_rw_exported
    }

    /// query flag disabled_rw_in_other_namespace
    pub fn disabled_rw_in_other_namespace(&self) -> bool {
        *CACHED_disabled_rw_in_other_namespace
    }

    /// query flag enabled_fixed_ro
    pub fn enabled_fixed_ro(&self) -> bool {
        true
    }

    /// query flag enabled_fixed_ro_exported
    pub fn enabled_fixed_ro_exported(&self) -> bool {
        true
    }

    /// query flag enabled_ro
    pub fn enabled_ro(&self) -> bool {
        true
    }

    /// query flag enabled_ro_exported
    pub fn enabled_ro_exported(&self) -> bool {
        true
    }

    /// query flag enabled_rw
    pub fn enabled_rw(&self) -> bool {
        *CACHED_enabled_rw
    }

    /// query flag ro_int_flag
    pub fn ro_int_flag(&self) -> i64 {
        -11
    }

    /// query flag rw_int_flag
    pub fn rw_int_flag(&self) -> i64 {
        *CACHED_rw_int_flag
    }


}

/// flag provider
pub static PROVIDER: FlagProvider = FlagProvider;


/// query flag disabled_ro
#[inline(always)]
pub fn disabled_ro() -> bool {
    false
}

/// query flag disabled_rw
#[inline(always)]
pub fn disabled_rw() -> bool {
    PROVIDER.disabled_rw()
}

/// query flag disabled_rw_exported
#[inline(always)]
pub fn disabled_rw_exported() -> bool {
    PROVIDER.disabled_rw_exported()
}

/// query flag disabled_rw_in_other_namespace
#[inline(always)]
pub fn disabled_rw_in_other_namespace() -> bool {
    PROVIDER.disabled_rw_in_other_namespace()
}

/// query flag enabled_fixed_ro
#[inline(always)]
pub fn enabled_fixed_ro() -> bool {
    true
}

/// query flag enabled_fixed_ro_exported
#[inline(always)]
pub fn enabled_fixed_ro_exported() -> bool {
    true
}

/// query flag enabled_ro
#[inline(always)]
pub fn enabled_ro() -> bool {
    true
}

/// query flag enabled_ro_exported
#[inline(always)]
pub fn enabled_ro_exported() -> bool {
    true
}

/// query flag enabled_rw
#[inline(always)]
pub fn enabled_rw() -> bool {
    PROVIDER.enabled_rw()
}

/// query flag ro_int_flag
#[inline(always)]
pub fn ro_int_flag() -> i64 {
    -11
}

/// query flag rw_int_flag
#[inline(always)]
pub fn rw_int_flag() -> i64 {
    PROVIDER.rw_int_flag()
}
"#;

    const TEST_EXPECTED: &str = r#"
    //! codegenerated rust flag lib
    use aconfig_storage_read_api::{Mmap, AconfigStorageError, StorageFileType, PackageReadContext, get_mapped_storage_file, get_boolean_flag_value, get_int64_flag_value, get_package_read_context};
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::io::Write;
    use std::sync::{LazyLock, Mutex};
    use log::{log, LevelFilter, Level};

    /// flag provider
    pub struct FlagProvider {
    bool_overrides: BTreeMap<&'static str, bool>,
    i64_overrides: BTreeMap<&'static str, i64>,
    }

    static PACKAGE_CONTEXT: LazyLock<Result<Option<PackageReadContext>, AconfigStorageError>> = LazyLock::new(|| unsafe {
    get_mapped_storage_file("system", StorageFileType::PackageMap)
    .and_then(|package_map| get_package_read_context(&package_map, "com.android.aconfig.test"))
    });

    static FLAG_VAL_MAP: LazyLock<Result<Mmap, AconfigStorageError>> = LazyLock::new(|| unsafe {
    get_mapped_storage_file("system", StorageFileType::FlagVal)
    });
    /// flag value cache for disabled_rw
    static CACHED_disabled_rw: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 0)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return false;
        }
    }

    });
    /// flag value cache for disabled_rw_exported
    static CACHED_disabled_rw_exported: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 1)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return false;
        }
    }

    });
    /// flag value cache for disabled_rw_in_other_namespace
    static CACHED_disabled_rw_in_other_namespace: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 2)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return false;
        }
    }

    });
    /// flag value cache for enabled_rw
    static CACHED_enabled_rw: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 7)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return true;
        }
    }

    });
    /// flag value cache for rw_int_flag
    static CACHED_rw_int_flag: LazyLock<i64> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_int64_flag_value(&flag_val_map, context.int_start_index + 9)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return 44;
        }
    }

    });

    impl FlagProvider {

    /// query flag disabled_ro
    pub fn disabled_ro(&self) -> bool {
        self.bool_overrides.get("disabled_ro").copied().unwrap_or(
        false
        )
    }

    /// set flag disabled_ro
    pub fn set_disabled_ro(&mut self, val: bool) {
        self.bool_overrides.insert("disabled_ro", val);
    }

    /// query flag disabled_rw
    pub fn disabled_rw(&self) -> bool {
        self.bool_overrides.get("disabled_rw").copied().unwrap_or(
        *CACHED_disabled_rw
        )
    }

    /// set flag disabled_rw
    pub fn set_disabled_rw(&mut self, val: bool) {
        self.bool_overrides.insert("disabled_rw", val);
    }

    /// query flag disabled_rw_exported
    pub fn disabled_rw_exported(&self) -> bool {
        self.bool_overrides.get("disabled_rw_exported").copied().unwrap_or(
        *CACHED_disabled_rw_exported
        )
    }

    /// set flag disabled_rw_exported
    pub fn set_disabled_rw_exported(&mut self, val: bool) {
        self.bool_overrides.insert("disabled_rw_exported", val);
    }

    /// query flag disabled_rw_in_other_namespace
    pub fn disabled_rw_in_other_namespace(&self) -> bool {
        self.bool_overrides.get("disabled_rw_in_other_namespace").copied().unwrap_or(
        *CACHED_disabled_rw_in_other_namespace
        )
    }

    /// set flag disabled_rw_in_other_namespace
    pub fn set_disabled_rw_in_other_namespace(&mut self, val: bool) {
        self.bool_overrides.insert("disabled_rw_in_other_namespace", val);
    }

    /// query flag enabled_fixed_ro
    pub fn enabled_fixed_ro(&self) -> bool {
        self.bool_overrides.get("enabled_fixed_ro").copied().unwrap_or(
        true
        )
    }

    /// set flag enabled_fixed_ro
    pub fn set_enabled_fixed_ro(&mut self, val: bool) {
        self.bool_overrides.insert("enabled_fixed_ro", val);
    }

    /// query flag enabled_fixed_ro_exported
    pub fn enabled_fixed_ro_exported(&self) -> bool {
        self.bool_overrides.get("enabled_fixed_ro_exported").copied().unwrap_or(
        true
        )
    }

    /// set flag enabled_fixed_ro_exported
    pub fn set_enabled_fixed_ro_exported(&mut self, val: bool) {
        self.bool_overrides.insert("enabled_fixed_ro_exported", val);
    }

    /// query flag enabled_ro
    pub fn enabled_ro(&self) -> bool {
        self.bool_overrides.get("enabled_ro").copied().unwrap_or(
        true
        )
    }

    /// set flag enabled_ro
    pub fn set_enabled_ro(&mut self, val: bool) {
        self.bool_overrides.insert("enabled_ro", val);
    }

    /// query flag enabled_ro_exported
    pub fn enabled_ro_exported(&self) -> bool {
        self.bool_overrides.get("enabled_ro_exported").copied().unwrap_or(
        true
        )
    }

    /// set flag enabled_ro_exported
    pub fn set_enabled_ro_exported(&mut self, val: bool) {
        self.bool_overrides.insert("enabled_ro_exported", val);
    }

    /// query flag enabled_rw
    pub fn enabled_rw(&self) -> bool {
        self.bool_overrides.get("enabled_rw").copied().unwrap_or(
        *CACHED_enabled_rw
        )
    }

    /// set flag enabled_rw
    pub fn set_enabled_rw(&mut self, val: bool) {
        self.bool_overrides.insert("enabled_rw", val);
    }

    /// query flag ro_int_flag
    pub fn ro_int_flag(&self) -> i64 {
        self.i64_overrides.get("ro_int_flag").copied().unwrap_or(
        -11
        )
    }

    /// set flag ro_int_flag
    pub fn set_ro_int_flag(&mut self, val: i64) {
        self.i64_overrides.insert("ro_int_flag", val);
    }

    /// query flag rw_int_flag
    pub fn rw_int_flag(&self) -> i64 {
        self.i64_overrides.get("rw_int_flag").copied().unwrap_or(
        *CACHED_rw_int_flag
        )
    }

    /// set flag rw_int_flag
    pub fn set_rw_int_flag(&mut self, val: i64) {
        self.i64_overrides.insert("rw_int_flag", val);
    }


    /// clear all flag overrides
    pub fn reset_flags(&mut self) {
        self.bool_overrides.clear();
        self.i64_overrides.clear();
    }
    }

    /// flag provider
    pub static PROVIDER: Mutex<FlagProvider> = Mutex::new(
    FlagProvider {
        bool_overrides: BTreeMap::new(),
        i64_overrides: BTreeMap::new(),
    }
    );


    /// query flag disabled_ro
    #[inline(always)]
    pub fn disabled_ro() -> bool {
    PROVIDER.lock().unwrap().disabled_ro()
    }

    /// set flag disabled_ro
    #[inline(always)]
    pub fn set_disabled_ro(val: bool) {
    PROVIDER.lock().unwrap().set_disabled_ro(val);
    }

    /// query flag disabled_rw
    #[inline(always)]
    pub fn disabled_rw() -> bool {
    PROVIDER.lock().unwrap().disabled_rw()
    }

    /// set flag disabled_rw
    #[inline(always)]
    pub fn set_disabled_rw(val: bool) {
    PROVIDER.lock().unwrap().set_disabled_rw(val);
    }

    /// query flag disabled_rw_exported
    #[inline(always)]
    pub fn disabled_rw_exported() -> bool {
    PROVIDER.lock().unwrap().disabled_rw_exported()
    }

    /// set flag disabled_rw_exported
    #[inline(always)]
    pub fn set_disabled_rw_exported(val: bool) {
    PROVIDER.lock().unwrap().set_disabled_rw_exported(val);
    }

    /// query flag disabled_rw_in_other_namespace
    #[inline(always)]
    pub fn disabled_rw_in_other_namespace() -> bool {
    PROVIDER.lock().unwrap().disabled_rw_in_other_namespace()
    }

    /// set flag disabled_rw_in_other_namespace
    #[inline(always)]
    pub fn set_disabled_rw_in_other_namespace(val: bool) {
    PROVIDER.lock().unwrap().set_disabled_rw_in_other_namespace(val);
    }

    /// query flag enabled_fixed_ro
    #[inline(always)]
    pub fn enabled_fixed_ro() -> bool {
    PROVIDER.lock().unwrap().enabled_fixed_ro()
    }

    /// set flag enabled_fixed_ro
    #[inline(always)]
    pub fn set_enabled_fixed_ro(val: bool) {
    PROVIDER.lock().unwrap().set_enabled_fixed_ro(val);
    }

    /// query flag enabled_fixed_ro_exported
    #[inline(always)]
    pub fn enabled_fixed_ro_exported() -> bool {
    PROVIDER.lock().unwrap().enabled_fixed_ro_exported()
    }

    /// set flag enabled_fixed_ro_exported
    #[inline(always)]
    pub fn set_enabled_fixed_ro_exported(val: bool) {
    PROVIDER.lock().unwrap().set_enabled_fixed_ro_exported(val);
    }

    /// query flag enabled_ro
    #[inline(always)]
    pub fn enabled_ro() -> bool {
    PROVIDER.lock().unwrap().enabled_ro()
    }

    /// set flag enabled_ro
    #[inline(always)]
    pub fn set_enabled_ro(val: bool) {
    PROVIDER.lock().unwrap().set_enabled_ro(val);
    }

    /// query flag enabled_ro_exported
    #[inline(always)]
    pub fn enabled_ro_exported() -> bool {
    PROVIDER.lock().unwrap().enabled_ro_exported()
    }

    /// set flag enabled_ro_exported
    #[inline(always)]
    pub fn set_enabled_ro_exported(val: bool) {
    PROVIDER.lock().unwrap().set_enabled_ro_exported(val);
    }

    /// query flag enabled_rw
    #[inline(always)]
    pub fn enabled_rw() -> bool {
    PROVIDER.lock().unwrap().enabled_rw()
    }

    /// set flag enabled_rw
    #[inline(always)]
    pub fn set_enabled_rw(val: bool) {
    PROVIDER.lock().unwrap().set_enabled_rw(val);
    }

    /// query flag ro_int_flag
    #[inline(always)]
    pub fn ro_int_flag() -> i64 {
    PROVIDER.lock().unwrap().ro_int_flag()
    }

    /// set flag ro_int_flag
    #[inline(always)]
    pub fn set_ro_int_flag(val: i64) {
    PROVIDER.lock().unwrap().set_ro_int_flag(val);
    }

    /// query flag rw_int_flag
    #[inline(always)]
    pub fn rw_int_flag() -> i64 {
    PROVIDER.lock().unwrap().rw_int_flag()
    }

    /// set flag rw_int_flag
    #[inline(always)]
    pub fn set_rw_int_flag(val: i64) {
    PROVIDER.lock().unwrap().set_rw_int_flag(val);
    }


    /// clear all flag override
    pub fn reset_flags() {
    PROVIDER.lock().unwrap().reset_flags()
    }
    "#;
    const FORCE_READ_ONLY_EXPECTED: &str = r#"
//! codegenerated rust flag lib
use aconfig_storage_read_api::{Mmap, AconfigStorageError, StorageFileType, PackageReadContext, get_mapped_storage_file, get_boolean_flag_value, get_int64_flag_value, get_package_read_context};
use std::path::Path;
use std::io::Write;
use std::sync::LazyLock;
use log::{log, LevelFilter, Level};

/// flag provider
pub struct FlagProvider;



impl FlagProvider {


    /// query flag disabled_ro
    pub fn disabled_ro(&self) -> bool {
        false
    }

    /// query flag disabled_rw
    pub fn disabled_rw(&self) -> bool {
        false
    }

    /// query flag disabled_rw_in_other_namespace
    pub fn disabled_rw_in_other_namespace(&self) -> bool {
        false
    }

    /// query flag enabled_fixed_ro
    pub fn enabled_fixed_ro(&self) -> bool {
        true
    }

    /// query flag enabled_ro
    pub fn enabled_ro(&self) -> bool {
        true
    }

    /// query flag enabled_rw
    pub fn enabled_rw(&self) -> bool {
        true
    }

    /// query flag ro_int_flag
    pub fn ro_int_flag(&self) -> i64 {
        -11
    }

    /// query flag rw_int_flag
    pub fn rw_int_flag(&self) -> i64 {
        44
    }


}

/// flag provider
pub static PROVIDER: FlagProvider = FlagProvider;


/// query flag disabled_ro
#[inline(always)]
pub fn disabled_ro() -> bool {
    false
}

/// query flag disabled_rw
#[inline(always)]
pub fn disabled_rw() -> bool {
    false
}

/// query flag disabled_rw_in_other_namespace
#[inline(always)]
pub fn disabled_rw_in_other_namespace() -> bool {
    false
}

/// query flag enabled_fixed_ro
#[inline(always)]
pub fn enabled_fixed_ro() -> bool {
    true
}

/// query flag enabled_ro
#[inline(always)]
pub fn enabled_ro() -> bool {
    true
}

/// query flag enabled_rw
#[inline(always)]
pub fn enabled_rw() -> bool {
    true
}

/// query flag ro_int_flag
#[inline(always)]
pub fn ro_int_flag() -> i64 {
    -11
}

/// query flag rw_int_flag
#[inline(always)]
pub fn rw_int_flag() -> i64 {
    44
}
"#;
    use crate::commands::assign_flag_ids;

    fn test_generate_rust_code(mode: CodegenMode, expected: &str) {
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
        assert_eq!("src/lib.rs", format!("{}", generated.path.display()));
        crate::test::assert_no_significant_code_diff(
            expected,
            &String::from_utf8(generated.contents).unwrap(),
        );
    }

    #[test]
    fn test_generate_rust_code_for_prod() {
        test_generate_rust_code(CodegenMode::Production, PROD_EXPECTED);
    }

    #[test]
    fn test_generate_rust_code_for_test() {
        test_generate_rust_code(CodegenMode::Test, TEST_EXPECTED);
    }

    #[test]
    fn test_generate_rust_code_for_force_read_only() {
        test_generate_rust_code(CodegenMode::ForceReadOnly, FORCE_READ_ONLY_EXPECTED);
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

        let expected = r#"
//! codegenerated rust flag lib
use aconfig_storage_read_api::{Mmap, AconfigStorageError, StorageFileType, PackageReadContext, get_mapped_storage_file, get_boolean_flag_value, get_int64_flag_value, get_package_read_context};
use std::path::Path;
use std::io::Write;
use std::sync::LazyLock;
use log::{log, LevelFilter, Level};

/// flag provider
pub struct FlagProvider;

static PACKAGE_CONTEXT: LazyLock<Result<Option<PackageReadContext>, AconfigStorageError>> = LazyLock::new(|| unsafe {
    get_mapped_storage_file("system", StorageFileType::PackageMap)
    .and_then(|package_map| get_package_read_context(&package_map, "com.android.aconfig.test"))
});

static COM_ANDROID_ACONFIG_TEST_GROUP_PACKAGE_CONTEXT: LazyLock<Result<Option<PackageReadContext>, AconfigStorageError>> = LazyLock::new(|| unsafe {
    get_mapped_storage_file("system", StorageFileType::PackageMap)
    .and_then(|package_map| get_package_read_context(&package_map, "com.android.aconfig.test.group"))
});

static FLAG_VAL_MAP: LazyLock<Result<Mmap, AconfigStorageError>> = LazyLock::new(|| unsafe {
    get_mapped_storage_file("system", StorageFileType::FlagVal)
});

/// flag value cache for member_flag
static CACHED_member_flag: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            COM_ANDROID_ACONFIG_TEST_GROUP_PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 1)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test.group");
                            Err(format!("failed to flag package com.android.aconfig.test.group"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return true;
        }
    }

});

/// flag value cache for non_grouped_flag
static CACHED_non_grouped_flag: LazyLock<bool> = LazyLock::new(|| {

    let flag_value_result = FLAG_VAL_MAP
        .as_ref()
        .map_err(|err| format!("failed to get flag val map: {err}"))
        .and_then(|flag_val_map| {
            PACKAGE_CONTEXT
                .as_ref()
                .map_err(|err| format!("failed to get package read context: {err}"))
                .and_then(|package_context| {
                    match package_context {
                        Some(context) => {
                            get_boolean_flag_value(&flag_val_map, context.boolean_start_index + 1)
                                .map_err(|err| format!("failed to get flag: {err}"))
                        },
                        None => {
                            log!(Level::Error, "no context found for package com.android.aconfig.test");
                            Err(format!("failed to flag package com.android.aconfig.test"))
                        }
                    }
                })
            });

    match flag_value_result {
        Ok(flag_value) => {
            return flag_value;
        },
        Err(err) => {
            log!(Level::Error, "aconfig_rust_codegen: error: {err}");
            return true;
        }
    }

});

impl FlagProvider {

    /// query flag member_flag
    pub fn member_flag(&self) -> bool {
        *CACHED_member_flag
    }

    /// query flag non_grouped_flag
    pub fn non_grouped_flag(&self) -> bool {
        *CACHED_non_grouped_flag
    }

}

/// flag provider
pub static PROVIDER: FlagProvider = FlagProvider;

/// query flag member_flag
#[inline(always)]
pub fn member_flag() -> bool {
    PROVIDER.member_flag()
}

/// query flag non_grouped_flag
#[inline(always)]
pub fn non_grouped_flag() -> bool {
    PROVIDER.non_grouped_flag()
}
"#;
        assert_eq!("src/lib.rs", format!("{}", generated.path.display()));
        crate::test::assert_no_significant_code_diff(
            expected,
            &String::from_utf8(generated.contents).unwrap(),
        );
    }
}
