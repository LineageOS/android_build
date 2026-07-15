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
    ParsedFlagExt, ProtoFlagPermission, ProtoFlagState, ProtoFlagStorageBackend, ProtoFlagType,
    ProtoParsedFlag,
};

use crate::codegen::{self, CodegenMode, get_flag_offset_in_storage_file};
use crate::commands::OutputFile;

pub fn generate_cpp_code(
    package: &str,
    parsed_flags: &[ProtoParsedFlag],
    codegen_mode: CodegenMode,
    flag_ids: HashMap<String, u16>,
    package_fingerprint: Option<u64>,
) -> Result<Vec<OutputFile>> {
    let mut readwrite_bool_count = 0;
    let mut readwrite_int_count = 0;

    let member_flags: Vec<&ProtoParsedFlag> =
        parsed_flags.iter().filter(|pf| pf.package() == package).collect();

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
    ensure!(class_elements.len() > 0);
    let container = class_elements[0].container.clone();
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
    use aconfig_protos::ProtoParsedFlags;
    use std::collections::HashMap;

    const EXPORTED_PROD_HEADER_EXPECTED: &str = r#"
#pragma once

// Avoid destruction for thread safety.
// Only enable this with clang.
#if defined(__clang__)
#ifndef ACONFIG_NO_DESTROY
#define ACONFIG_NO_DESTROY [[clang::no_destroy]]
#endif
#else
#warning "not built with clang disable no_destroy"
#ifndef ACONFIG_NO_DESTROY
#define ACONFIG_NO_DESTROY
#endif
#endif

#ifndef COM_ANDROID_ACONFIG_TEST
#define COM_ANDROID_ACONFIG_TEST(FLAG) COM_ANDROID_ACONFIG_TEST_##FLAG
#endif

#ifndef COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO
#define COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO true
#endif

#ifndef COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO_EXPORTED
#define COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO_EXPORTED true
#endif

#ifdef __cplusplus

#include <memory>

namespace com::android::aconfig::test {

class flag_provider_interface {
public:
    virtual ~flag_provider_interface() = default;

    virtual bool disabled_ro() = 0;

    virtual bool disabled_rw() = 0;

    virtual bool disabled_rw_exported() = 0;

    virtual bool disabled_rw_in_other_namespace() = 0;

    virtual bool enabled_fixed_ro() = 0;

    virtual bool enabled_fixed_ro_exported() = 0;

    virtual bool enabled_ro() = 0;

    virtual bool enabled_ro_exported() = 0;

    virtual bool enabled_rw() = 0;

    virtual int64_t ro_int_flag() = 0;

    virtual int64_t rw_int_flag() = 0;
};

ACONFIG_NO_DESTROY extern std::unique_ptr<flag_provider_interface> provider_;

inline bool disabled_ro() {
    return false;
}

inline bool disabled_rw() {
    return provider_->disabled_rw();
}

inline bool disabled_rw_exported() {
    return provider_->disabled_rw_exported();
}

inline bool disabled_rw_in_other_namespace() {
    return provider_->disabled_rw_in_other_namespace();
}

constexpr inline bool enabled_fixed_ro() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
}

constexpr inline bool enabled_fixed_ro_exported() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO_EXPORTED;
}

inline bool enabled_ro() {
    return true;
}

inline bool enabled_ro_exported() {
    return true;
}

inline bool enabled_rw() {
    return provider_->enabled_rw();
}

inline int64_t ro_int_flag() {
    return -11;
}

inline int64_t rw_int_flag() {
    return provider_->rw_int_flag();
}

}

extern "C" {
#endif // __cplusplus

bool com_android_aconfig_test_disabled_ro();
bool com_android_aconfig_test_disabled_rw();
bool com_android_aconfig_test_disabled_rw_exported();
bool com_android_aconfig_test_disabled_rw_in_other_namespace();
bool com_android_aconfig_test_enabled_fixed_ro();
bool com_android_aconfig_test_enabled_fixed_ro_exported();
bool com_android_aconfig_test_enabled_ro();
bool com_android_aconfig_test_enabled_ro_exported();
bool com_android_aconfig_test_enabled_rw();
int64_t com_android_aconfig_test_ro_int_flag();
int64_t com_android_aconfig_test_rw_int_flag();

#ifdef __cplusplus
} // extern "C"
#endif
"#;

    const EXPORTED_TEST_HEADER_EXPECTED: &str = r#"
#pragma once

#ifdef __cplusplus

#include <memory>

namespace com::android::aconfig::test {

class flag_provider_interface {
public:

    virtual ~flag_provider_interface() = default;

    virtual bool disabled_ro() = 0;
    virtual bool disabled_rw() = 0;
    virtual bool disabled_rw_exported() = 0;
    virtual bool disabled_rw_in_other_namespace() = 0;
    virtual bool enabled_fixed_ro() = 0;
    virtual bool enabled_fixed_ro_exported() = 0;
    virtual bool enabled_ro() = 0;
    virtual bool enabled_ro_exported() = 0;
    virtual bool enabled_rw() = 0;

    virtual int64_t ro_int_flag() = 0;
    virtual int64_t rw_int_flag() = 0;

    virtual void disabled_ro(bool val) = 0;
    virtual void disabled_rw(bool val) = 0;
    virtual void disabled_rw_exported(bool val) = 0;
    virtual void disabled_rw_in_other_namespace(bool val) = 0;
    virtual void enabled_fixed_ro(bool val) = 0;
    virtual void enabled_fixed_ro_exported(bool val) = 0;
    virtual void enabled_ro(bool val) = 0;
    virtual void enabled_ro_exported(bool val) = 0;
    virtual void enabled_rw(bool val) = 0;

    virtual void ro_int_flag(int64_t val) = 0;
    virtual void rw_int_flag(int64_t val) = 0;

    virtual void reset_flags() {}
};

extern std::unique_ptr<flag_provider_interface> provider_;

inline bool disabled_ro() {
    return provider_->disabled_ro();
}

inline void disabled_ro(bool val) {
    provider_->disabled_ro(val);
}

inline bool disabled_rw() {
    return provider_->disabled_rw();
}

inline void disabled_rw(bool val) {
    provider_->disabled_rw(val);
}

inline bool disabled_rw_exported() {
    return provider_->disabled_rw_exported();
}

inline void disabled_rw_exported(bool val) {
    provider_->disabled_rw_exported(val);
}

inline bool disabled_rw_in_other_namespace() {
    return provider_->disabled_rw_in_other_namespace();
}

inline void disabled_rw_in_other_namespace(bool val) {
    provider_->disabled_rw_in_other_namespace(val);
}

inline bool enabled_fixed_ro() {
    return provider_->enabled_fixed_ro();
}

inline void enabled_fixed_ro(bool val) {
    provider_->enabled_fixed_ro(val);
}

inline bool enabled_fixed_ro_exported() {
    return provider_->enabled_fixed_ro_exported();
}

inline void enabled_fixed_ro_exported(bool val) {
    provider_->enabled_fixed_ro_exported(val);
}

inline bool enabled_ro() {
    return provider_->enabled_ro();
}

inline void enabled_ro(bool val) {
    provider_->enabled_ro(val);
}

inline bool enabled_ro_exported() {
    return provider_->enabled_ro_exported();
}

inline void enabled_ro_exported(bool val) {
    provider_->enabled_ro_exported(val);
}

inline bool enabled_rw() {
    return provider_->enabled_rw();
}

inline void enabled_rw(bool val) {
    provider_->enabled_rw(val);
}

inline int64_t ro_int_flag() {
    return provider_->ro_int_flag();
}

inline void ro_int_flag(int64_t val) {
    provider_->ro_int_flag(val);
}

inline int64_t rw_int_flag() {
    return provider_->rw_int_flag();
}

inline void rw_int_flag(int64_t val) {
    provider_->rw_int_flag(val);
}

inline void reset_flags() {
    return provider_->reset_flags();
}

}

extern "C" {
#endif // __cplusplus

bool com_android_aconfig_test_disabled_ro();

void set_com_android_aconfig_test_disabled_ro(bool val);

bool com_android_aconfig_test_disabled_rw();

void set_com_android_aconfig_test_disabled_rw(bool val);

bool com_android_aconfig_test_disabled_rw_exported();

void set_com_android_aconfig_test_disabled_rw_exported(bool val);

bool com_android_aconfig_test_disabled_rw_in_other_namespace();

void set_com_android_aconfig_test_disabled_rw_in_other_namespace(bool val);

bool com_android_aconfig_test_enabled_fixed_ro();

void set_com_android_aconfig_test_enabled_fixed_ro(bool val);

bool com_android_aconfig_test_enabled_fixed_ro_exported();

void set_com_android_aconfig_test_enabled_fixed_ro_exported(bool val);

bool com_android_aconfig_test_enabled_ro();

void set_com_android_aconfig_test_enabled_ro(bool val);

bool com_android_aconfig_test_enabled_ro_exported();

void set_com_android_aconfig_test_enabled_ro_exported(bool val);

bool com_android_aconfig_test_enabled_rw();

void set_com_android_aconfig_test_enabled_rw(bool val);

int64_t com_android_aconfig_test_ro_int_flag();

void set_com_android_aconfig_test_ro_int_flag(int64_t val);

int64_t com_android_aconfig_test_rw_int_flag();

void set_com_android_aconfig_test_rw_int_flag(int64_t val);

void com_android_aconfig_test_reset_flags();


#ifdef __cplusplus
} // extern "C"
#endif


"#;

    const EXPORTED_FORCE_READ_ONLY_HEADER_EXPECTED: &str = r#"
#pragma once

#ifndef COM_ANDROID_ACONFIG_TEST
#define COM_ANDROID_ACONFIG_TEST(FLAG) COM_ANDROID_ACONFIG_TEST_##FLAG
#endif

#ifndef COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO
#define COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO true
#endif

#ifdef __cplusplus

#include <memory>

namespace com::android::aconfig::test {

class flag_provider_interface {
public:
    virtual ~flag_provider_interface() = default;

    virtual bool disabled_ro() = 0;

    virtual bool disabled_rw() = 0;

    virtual bool disabled_rw_in_other_namespace() = 0;

    virtual bool enabled_fixed_ro() = 0;

    virtual bool enabled_ro() = 0;

    virtual bool enabled_rw() = 0;

    virtual int64_t ro_int_flag() = 0;

    virtual int64_t rw_int_flag() = 0;
};

extern std::unique_ptr<flag_provider_interface> provider_;

inline bool disabled_ro() {
    return false;
}

inline bool disabled_rw() {
    return false;
}

inline bool disabled_rw_in_other_namespace() {
    return false;
}

constexpr inline bool enabled_fixed_ro() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
}

inline bool enabled_ro() {
    return true;
}

inline bool enabled_rw() {
    return true;
}

inline int64_t ro_int_flag() {
    return -11;
}

inline int64_t rw_int_flag() {
    return 44;
}

}

extern "C" {
#endif // __cplusplus

bool com_android_aconfig_test_disabled_ro();

bool com_android_aconfig_test_disabled_rw();

bool com_android_aconfig_test_disabled_rw_in_other_namespace();

bool com_android_aconfig_test_enabled_fixed_ro();

bool com_android_aconfig_test_enabled_ro();

bool com_android_aconfig_test_enabled_rw();

int64_t com_android_aconfig_test_ro_int_flag();

int64_t com_android_aconfig_test_rw_int_flag();

#ifdef __cplusplus
} // extern "C"
#endif
"#;

    const PROD_SOURCE_FILE_EXPECTED: &str = r#"
#include "com_android_aconfig_test.h"

#include <unistd.h>
#include "aconfig_storage/aconfig_storage_read_api.hpp"
#include <android/log.h>
#define LOG_TAG "aconfig_cpp_codegen"
#define ALOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)
#define ALOGI(...) __android_log_print(ANDROID_LOG_INFO, LOG_TAG, __VA_ARGS__)

#include <atomic>
#include <vector>
#include <cstdint>

namespace com::android::aconfig::test {

class flag_provider : public flag_provider_interface {
    public:

        flag_provider()
            : flag_value_file_(nullptr)
            , boolean_cache_(4)
            , boolean_start_index_()
            , int64_cache_(1)
            , int_start_index_()
            , package_exists_in_storage_(true) {
            for (size_t i = 0; i < 4; i++) {
                boolean_cache_[i] = -1;
            }
            for (size_t i = 0; i < 1; i++) {
                int64_cache_[i] = INT64_MIN;
            }

// Storage files are only available on Android, not on host.
#ifndef __ANDROID__
            package_exists_in_storage_ = false;
            return;
#endif
            auto package_map_file_ret = aconfig_storage::get_mapped_file(
                 "system",
                 aconfig_storage::StorageFileType::package_map);
            if (!package_map_file_ret.ok()) {
                ALOGE("error: failed to get package map file: %s", package_map_file_ret.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }
            std::unique_ptr<aconfig_storage::MappedStorageFile> package_map_file(*package_map_file_ret);
            auto context = aconfig_storage::get_package_read_context(
                *package_map_file, "com.android.aconfig.test");
            if (!context.ok()) {
                ALOGE("error: failed to get package read context: %s", context.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }

            if (!(context->package_exists)) {
                package_exists_in_storage_ = false;
            } else {
                // cache package boolean flag start index
                boolean_start_index_ = context->boolean_start_index;
                // cache package integer flag start index
                int_start_index_ = context->int_start_index;
            }

            auto flag_value_file = aconfig_storage::get_mapped_file(
                "system",
                aconfig_storage::StorageFileType::flag_val);
            if (!flag_value_file.ok()) {
                ALOGE("error: failed to get flag value file: %s", flag_value_file.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }

            // cache flag value file
            flag_value_file_ = std::unique_ptr<aconfig_storage::MappedStorageFile>(
                *flag_value_file);

        }
        virtual bool disabled_ro() override {
            return false;
        }
        virtual bool disabled_rw() override {
            if (boolean_cache_[0].load(std::memory_order_relaxed) == -1) {
                if (!package_exists_in_storage_) {
                    return false;
                }
                
                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    boolean_start_index_ + 0);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return false;
                }

                boolean_cache_[0].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[0].load(std::memory_order_relaxed);
        }
        virtual bool disabled_rw_exported() override {
            if (boolean_cache_[1].load(std::memory_order_relaxed) == -1) {
                if (!package_exists_in_storage_) {
                    return false;
                }
                
                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    boolean_start_index_ + 1);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return false;
                }

                boolean_cache_[1].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[1].load(std::memory_order_relaxed);
        }
        virtual bool disabled_rw_in_other_namespace() override {
            if (boolean_cache_[2].load(std::memory_order_relaxed) == -1) {
                if (!package_exists_in_storage_) {
                    return false;
                }
                
                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    boolean_start_index_ + 2);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return false;
                }

                boolean_cache_[2].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[2].load(std::memory_order_relaxed);
        }
        virtual bool enabled_fixed_ro() override {
            return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
        }
        virtual bool enabled_fixed_ro_exported() override {
            return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO_EXPORTED;
        }
        virtual bool enabled_ro() override {
            return true;
        }
        virtual bool enabled_ro_exported() override {
            return true;
        }
        virtual bool enabled_rw() override {
            if (boolean_cache_[3].load(std::memory_order_relaxed) == -1) {
                if (!package_exists_in_storage_) {
                    return true;
                }
                
                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    boolean_start_index_ + 7);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return true;
                }

                boolean_cache_[3].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[3].load(std::memory_order_relaxed);
        }
        virtual int64_t ro_int_flag() override {
            return -11;
        }
        virtual int64_t rw_int_flag() override {
            if (int64_cache_[0].load(std::memory_order_relaxed) == INT64_MIN) {
                if (!package_exists_in_storage_) {
                    return 44;
                }
                
                auto value = aconfig_storage::get_int64_flag_value(
                    *flag_value_file_,
                    int_start_index_ + 9);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return 44;
                }

                int64_cache_[0].store(*value, std::memory_order_relaxed);
            }
            return int64_cache_[0].load(std::memory_order_relaxed);
        }

    private:
        std::unique_ptr<aconfig_storage::MappedStorageFile> flag_value_file_;
        std::vector<std::atomic_int8_t> boolean_cache_;
        uint32_t boolean_start_index_;
        std::vector<std::atomic_int64_t> int64_cache_;
        uint32_t int_start_index_;
        bool package_exists_in_storage_;
    };

    static flag_provider_interface* get_provider_instance() {
        static flag_provider* instance_ = new flag_provider();
        return instance_;
    }

    std::unique_ptr<flag_provider_interface> provider_(get_provider_instance());
}
bool com_android_aconfig_test_disabled_ro() {
    return false;
}

bool com_android_aconfig_test_disabled_rw() {
    return com::android::aconfig::test::disabled_rw();
}

bool com_android_aconfig_test_disabled_rw_exported() {
    return com::android::aconfig::test::disabled_rw_exported();
}

bool com_android_aconfig_test_disabled_rw_in_other_namespace() {
    return com::android::aconfig::test::disabled_rw_in_other_namespace();
}

bool com_android_aconfig_test_enabled_fixed_ro() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
}

bool com_android_aconfig_test_enabled_fixed_ro_exported() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO_EXPORTED;
}

bool com_android_aconfig_test_enabled_ro() {
    return true;
}

bool com_android_aconfig_test_enabled_ro_exported() {
    return true;
}

bool com_android_aconfig_test_enabled_rw() {
    return com::android::aconfig::test::enabled_rw();
}

int64_t com_android_aconfig_test_ro_int_flag() {
    return -11;
}

int64_t com_android_aconfig_test_rw_int_flag() {
    return com::android::aconfig::test::rw_int_flag();
}

"#;

    const PROD_SOURCE_FILE_EXPECTED_WITH_FINGERPRINT: &str = r#"
#include "com_android_aconfig_test.h"

#include <unistd.h>
#include "aconfig_storage/aconfig_storage_read_api.hpp"
#include <android/log.h>
#define LOG_TAG "aconfig_cpp_codegen"
#define ALOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)
#define ALOGI(...) __android_log_print(ANDROID_LOG_INFO, LOG_TAG, __VA_ARGS__)

#include <atomic>
#include <vector>
#include <cstdint>

namespace com::android::aconfig::test {

class flag_provider : public flag_provider_interface {
    public:

        flag_provider()
            : flag_value_file_(nullptr)
            , boolean_cache_(4)
            , boolean_start_index_()
            , int64_cache_(1)
            , int_start_index_()
            , package_exists_in_storage_(true)
            , fingerprint_matches_(true) {
            for (size_t i = 0; i < 4; i++) {
                boolean_cache_[i] = -1;
            }
            for (size_t i = 0; i < 1; i++) {
                int64_cache_[i] = INT64_MIN;
            }

// Storage files are only available on Android, not on host.
#ifndef __ANDROID__
            package_exists_in_storage_ = false;
            return;
#endif
            auto package_map_file_ret = aconfig_storage::get_mapped_file(
                 "system",
                 aconfig_storage::StorageFileType::package_map);
            if (!package_map_file_ret.ok()) {
                ALOGE("error: failed to get package map file: %s", package_map_file_ret.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }
            std::unique_ptr<aconfig_storage::MappedStorageFile> package_map_file(*package_map_file_ret);
            auto context = aconfig_storage::get_package_read_context(
                *package_map_file, "com.android.aconfig.test");
            if (!context.ok()) {
                ALOGE("error: failed to get package read context: %s", context.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }

            if (!(context->package_exists)) {
                package_exists_in_storage_ = false;
            } else {
                if (context->fingerprint != 5801144784618221668ULL) {
                    ALOGE("Fingerprint mismatch for package com.android.aconfig.test.");
                    fingerprint_matches_ = false;
                }

                // cache package boolean flag start index
                boolean_start_index_ = context->boolean_start_index;
                // cache package integer flag start index
                int_start_index_ = context->int_start_index;
            }
            auto flag_value_file = aconfig_storage::get_mapped_file(
                "system",
                aconfig_storage::StorageFileType::flag_val);
            if (!flag_value_file.ok()) {
                ALOGE("error: failed to get flag value file: %s", flag_value_file.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }

            // cache flag value file
            flag_value_file_ = std::unique_ptr<aconfig_storage::MappedStorageFile>(
                *flag_value_file);

        }
        virtual bool disabled_ro() override {
            return false;
        }
        virtual bool disabled_rw() override {
            if (boolean_cache_[0].load(std::memory_order_relaxed) == -1) {
                if (!package_exists_in_storage_) {
                    return false;
                }
                if (!fingerprint_matches_) {
                    return false;
                }

                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    boolean_start_index_ + 0);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return false;
                }

                boolean_cache_[0].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[0].load(std::memory_order_relaxed);
        }
        virtual bool disabled_rw_exported() override {
            if (boolean_cache_[1].load(std::memory_order_relaxed) == -1) {
                if (!package_exists_in_storage_) {
                    return false;
                }
                if (!fingerprint_matches_) {
                    return false;
                }

                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    boolean_start_index_ + 1);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return false;
                }

                boolean_cache_[1].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[1].load(std::memory_order_relaxed);
        }
        virtual bool disabled_rw_in_other_namespace() override {
            if (boolean_cache_[2].load(std::memory_order_relaxed) == -1) {
                if (!package_exists_in_storage_) {
                    return false;
                }
                if (!fingerprint_matches_) {
                    return false;
                }

                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    boolean_start_index_ + 2);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return false;
                }

                boolean_cache_[2].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[2].load(std::memory_order_relaxed);
        }
        virtual bool enabled_fixed_ro() override {
            return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
        }
        virtual bool enabled_fixed_ro_exported() override {
            return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO_EXPORTED;
        }
        virtual bool enabled_ro() override {
            return true;
        }
        virtual bool enabled_ro_exported() override {
            return true;
        }
        virtual bool enabled_rw() override {
            if (boolean_cache_[3].load(std::memory_order_relaxed) == -1) {
                if (!package_exists_in_storage_) {
                    return true;
                }
                if (!fingerprint_matches_) {
                    return true;
                }

                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    boolean_start_index_ + 7);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return true;
                }

                boolean_cache_[3].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[3].load(std::memory_order_relaxed);
        }
        virtual int64_t ro_int_flag() override {
            return -11;
        }
        virtual int64_t rw_int_flag() override {
            if (int64_cache_[0].load(std::memory_order_relaxed) == INT64_MIN) {
                if (!package_exists_in_storage_) {
                    return 44;
                }
                if (!fingerprint_matches_) {
                    return 44;
                }

                auto value = aconfig_storage::get_int64_flag_value(
                    *flag_value_file_,
                    int_start_index_ + 9);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return 44;
                }

                int64_cache_[0].store(*value, std::memory_order_relaxed);
            }
            return int64_cache_[0].load(std::memory_order_relaxed);
        }

    private:
        std::unique_ptr<aconfig_storage::MappedStorageFile> flag_value_file_;
        std::vector<std::atomic_int8_t> boolean_cache_;
        uint32_t boolean_start_index_;
        std::vector<std::atomic_int64_t> int64_cache_;
        uint32_t int_start_index_;
        bool package_exists_in_storage_;
        bool fingerprint_matches_;
    };

    static flag_provider_interface* get_provider_instance() {
        static flag_provider* instance_ = new flag_provider();
        return instance_;
    }

    std::unique_ptr<flag_provider_interface> provider_(get_provider_instance());
}

bool com_android_aconfig_test_disabled_ro() {
    return false;
}

bool com_android_aconfig_test_disabled_rw() {
    return com::android::aconfig::test::disabled_rw();
}

bool com_android_aconfig_test_disabled_rw_exported() {
    return com::android::aconfig::test::disabled_rw_exported();
}

bool com_android_aconfig_test_disabled_rw_in_other_namespace() {
    return com::android::aconfig::test::disabled_rw_in_other_namespace();
}

bool com_android_aconfig_test_enabled_fixed_ro() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
}

bool com_android_aconfig_test_enabled_fixed_ro_exported() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO_EXPORTED;
}

bool com_android_aconfig_test_enabled_ro() {
    return true;
}

bool com_android_aconfig_test_enabled_ro_exported() {
    return true;
}

bool com_android_aconfig_test_enabled_rw() {
    return com::android::aconfig::test::enabled_rw();
}

int64_t com_android_aconfig_test_ro_int_flag() {
    return -11;
}

int64_t com_android_aconfig_test_rw_int_flag() {
    return com::android::aconfig::test::rw_int_flag();
}
"#;

    const TEST_SOURCE_FILE_EXPECTED: &str = r#"
#include "com_android_aconfig_test.h"

#include <unistd.h>
#include "aconfig_storage/aconfig_storage_read_api.hpp"
#include <android/log.h>
#define LOG_TAG "aconfig_cpp_codegen"
#define ALOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)
#define ALOGI(...) __android_log_print(ANDROID_LOG_INFO, LOG_TAG, __VA_ARGS__)


#include <unordered_map>
#include <string>
#include <cstdint>

namespace com::android::aconfig::test {


    class flag_provider : public flag_provider_interface {
    private:
        std::unordered_map<std::string, bool> bool_overrides_;
        std::unordered_map<std::string, int64_t> i64_overrides_;
        uint32_t boolean_start_index_;
        uint32_t int_start_index_;
        std::unique_ptr<aconfig_storage::MappedStorageFile> flag_value_file_;
        bool package_exists_in_storage_;

    public:
    flag_provider()
            : bool_overrides_()
            , i64_overrides_()
            , boolean_start_index_()
            , int_start_index_()
            , flag_value_file_(nullptr)
            , package_exists_in_storage_(true) {

// Storage files are only available on Android, not on host.
#ifndef __ANDROID__
            package_exists_in_storage_ = false;
            return;
#endif
            auto package_map_file_ret = aconfig_storage::get_mapped_file(
                 "system",
                 aconfig_storage::StorageFileType::package_map);

            if (!package_map_file_ret.ok()) {
                ALOGE("error: failed to get package map file: %s", package_map_file_ret.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }
            std::unique_ptr<aconfig_storage::MappedStorageFile> package_map_file(*package_map_file_ret);
            auto context = aconfig_storage::get_package_read_context(
                *package_map_file, "com.android.aconfig.test");

            if (!context.ok()) {
                ALOGE("error: failed to get package read context: %s", context.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }

            if (!(context->package_exists)) {
                package_exists_in_storage_ = false;
            } else {
                // cache package boolean flag start index
                boolean_start_index_ = context->boolean_start_index;
                // cache package integer flag start index
                int_start_index_ = context->int_start_index;
            }

            auto flag_value_file = aconfig_storage::get_mapped_file(
                "system",
                aconfig_storage::StorageFileType::flag_val);
            if (!flag_value_file.ok()) {
                ALOGE("error: failed to get flag value file: %s", flag_value_file.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }

            // cache flag value file
            flag_value_file_ = std::unique_ptr<aconfig_storage::MappedStorageFile>(
                *flag_value_file);

        }

    
        virtual bool disabled_ro() override {
            auto it = bool_overrides_.find("disabled_ro");
            if (it != bool_overrides_.end()) {
                return it->second;
            } else {
                return false;
            }
        }

        virtual void disabled_ro(bool val) override {
            bool_overrides_["disabled_ro"] = val;
        }
    
        virtual bool disabled_rw() override {
            auto it = bool_overrides_.find("disabled_rw");
            if (it != bool_overrides_.end()) {
                return it->second;
            } else {
                if (!package_exists_in_storage_) {
                        return false;
                    }
                    
                    auto value = aconfig_storage::get_boolean_flag_value(
                        *flag_value_file_,
                        boolean_start_index_ + 0);

                    if (!value.ok()) {
                        ALOGE("error: failed to read flag value: %s", value.error().c_str());
                        return false;
                    } else {
                        return *value;
                    }
            }
        }

        virtual void disabled_rw(bool val) override {
            bool_overrides_["disabled_rw"] = val;
        }
    
        virtual bool disabled_rw_exported() override {
            auto it = bool_overrides_.find("disabled_rw_exported");
            if (it != bool_overrides_.end()) {
                return it->second;
            } else {
                if (!package_exists_in_storage_) {
                        return false;
                    }
                    
                    auto value = aconfig_storage::get_boolean_flag_value(
                        *flag_value_file_,
                        boolean_start_index_ + 1);

                    if (!value.ok()) {
                        ALOGE("error: failed to read flag value: %s", value.error().c_str());
                        return false;
                    } else {
                        return *value;
                    }
            }
        }

        virtual void disabled_rw_exported(bool val) override {
            bool_overrides_["disabled_rw_exported"] = val;
        }
    
        virtual bool disabled_rw_in_other_namespace() override {
            auto it = bool_overrides_.find("disabled_rw_in_other_namespace");
            if (it != bool_overrides_.end()) {
                return it->second;
            } else {
                if (!package_exists_in_storage_) {
                        return false;
                    }
                    
                    auto value = aconfig_storage::get_boolean_flag_value(
                        *flag_value_file_,
                        boolean_start_index_ + 2);

                    if (!value.ok()) {
                        ALOGE("error: failed to read flag value: %s", value.error().c_str());
                        return false;
                    } else {
                        return *value;
                    }
            }
        }

        virtual void disabled_rw_in_other_namespace(bool val) override {
            bool_overrides_["disabled_rw_in_other_namespace"] = val;
        }
    
        virtual bool enabled_fixed_ro() override {
            auto it = bool_overrides_.find("enabled_fixed_ro");
            if (it != bool_overrides_.end()) {
                return it->second;
            } else {
                return true;
            }
        }

        virtual void enabled_fixed_ro(bool val) override {
            bool_overrides_["enabled_fixed_ro"] = val;
        }
    
        virtual bool enabled_fixed_ro_exported() override {
            auto it = bool_overrides_.find("enabled_fixed_ro_exported");
            if (it != bool_overrides_.end()) {
                return it->second;
            } else {
                return true;
            }
        }

        virtual void enabled_fixed_ro_exported(bool val) override {
            bool_overrides_["enabled_fixed_ro_exported"] = val;
        }
    
        virtual bool enabled_ro() override {
            auto it = bool_overrides_.find("enabled_ro");
            if (it != bool_overrides_.end()) {
                return it->second;
            } else {
                return true;
            }
        }

        virtual void enabled_ro(bool val) override {
            bool_overrides_["enabled_ro"] = val;
        }
    
        virtual bool enabled_ro_exported() override {
            auto it = bool_overrides_.find("enabled_ro_exported");
            if (it != bool_overrides_.end()) {
                return it->second;
            } else {
                return true;
            }
        }

        virtual void enabled_ro_exported(bool val) override {
            bool_overrides_["enabled_ro_exported"] = val;
        }
    
        virtual bool enabled_rw() override {
            auto it = bool_overrides_.find("enabled_rw");
            if (it != bool_overrides_.end()) {
                return it->second;
            } else {
                if (!package_exists_in_storage_) {
                        return true;
                    }
                    
                    auto value = aconfig_storage::get_boolean_flag_value(
                        *flag_value_file_,
                        boolean_start_index_ + 7);

                    if (!value.ok()) {
                        ALOGE("error: failed to read flag value: %s", value.error().c_str());
                        return true;
                    } else {
                        return *value;
                    }
            }
        }

        virtual void enabled_rw(bool val) override {
            bool_overrides_["enabled_rw"] = val;
        }
    
        virtual int64_t ro_int_flag() override {
            auto it = i64_overrides_.find("ro_int_flag");
            if (it != i64_overrides_.end()) {
                return it->second;
            } else {
                return -11;
            }
        }

        virtual void ro_int_flag(int64_t val) override {
            i64_overrides_["ro_int_flag"] = val;
        }
    
        virtual int64_t rw_int_flag() override {
            auto it = i64_overrides_.find("rw_int_flag");
            if (it != i64_overrides_.end()) {
                return it->second;
            } else {
                if (!package_exists_in_storage_) {
                        return 44;
                    }
                    
                    auto value = aconfig_storage::get_int64_flag_value(
                        *flag_value_file_,
                        int_start_index_ + 9);

                    if (!value.ok()) {
                        ALOGE("error: failed to read flag value: %s", value.error().c_str());
                        return 44;
                    } else {
                        return *value;
                    }
            }
        }

        virtual void rw_int_flag(int64_t val) override {
            i64_overrides_["rw_int_flag"] = val;
        }
    

        virtual void reset_flags() override {
            bool_overrides_.clear();
            i64_overrides_.clear();
        }
    };

    static flag_provider_interface* get_provider_instance() {
        static flag_provider* instance_ = new flag_provider();
        return instance_;
    }

    std::unique_ptr<flag_provider_interface> provider_(get_provider_instance());
}


bool com_android_aconfig_test_disabled_ro() {
    return com::android::aconfig::test::disabled_ro();
}
void set_com_android_aconfig_test_disabled_ro(bool val) {
    com::android::aconfig::test::disabled_ro(val);
}

bool com_android_aconfig_test_disabled_rw() {
    return com::android::aconfig::test::disabled_rw();
}
void set_com_android_aconfig_test_disabled_rw(bool val) {
    com::android::aconfig::test::disabled_rw(val);
}

bool com_android_aconfig_test_disabled_rw_exported() {
    return com::android::aconfig::test::disabled_rw_exported();
}
void set_com_android_aconfig_test_disabled_rw_exported(bool val) {
    com::android::aconfig::test::disabled_rw_exported(val);
}

bool com_android_aconfig_test_disabled_rw_in_other_namespace() {
    return com::android::aconfig::test::disabled_rw_in_other_namespace();
}
void set_com_android_aconfig_test_disabled_rw_in_other_namespace(bool val) {
    com::android::aconfig::test::disabled_rw_in_other_namespace(val);
}

bool com_android_aconfig_test_enabled_fixed_ro() {
    return com::android::aconfig::test::enabled_fixed_ro();
}
void set_com_android_aconfig_test_enabled_fixed_ro(bool val) {
    com::android::aconfig::test::enabled_fixed_ro(val);
}

bool com_android_aconfig_test_enabled_fixed_ro_exported() {
    return com::android::aconfig::test::enabled_fixed_ro_exported();
}
void set_com_android_aconfig_test_enabled_fixed_ro_exported(bool val) {
    com::android::aconfig::test::enabled_fixed_ro_exported(val);
}

bool com_android_aconfig_test_enabled_ro() {
    return com::android::aconfig::test::enabled_ro();
}
void set_com_android_aconfig_test_enabled_ro(bool val) {
    com::android::aconfig::test::enabled_ro(val);
}

bool com_android_aconfig_test_enabled_ro_exported() {
    return com::android::aconfig::test::enabled_ro_exported();
}
void set_com_android_aconfig_test_enabled_ro_exported(bool val) {
    com::android::aconfig::test::enabled_ro_exported(val);
}

bool com_android_aconfig_test_enabled_rw() {
    return com::android::aconfig::test::enabled_rw();
}
void set_com_android_aconfig_test_enabled_rw(bool val) {
    com::android::aconfig::test::enabled_rw(val);
}

int64_t com_android_aconfig_test_ro_int_flag() {
    return com::android::aconfig::test::ro_int_flag();
}
void set_com_android_aconfig_test_ro_int_flag(int64_t val) {
    com::android::aconfig::test::ro_int_flag(val);
}

int64_t com_android_aconfig_test_rw_int_flag() {
    return com::android::aconfig::test::rw_int_flag();
}
void set_com_android_aconfig_test_rw_int_flag(int64_t val) {
    com::android::aconfig::test::rw_int_flag(val);
}

void com_android_aconfig_test_reset_flags() {
     com::android::aconfig::test::reset_flags();
}
"#;

    const FORCE_READ_ONLY_SOURCE_FILE_EXPECTED: &str = r#"
#include "com_android_aconfig_test.h"

namespace com::android::aconfig::test {

    class flag_provider : public flag_provider_interface {
        public:

            virtual bool disabled_ro() override {
                return false;
            }

            virtual bool disabled_rw() override {
                return false;
            }

            virtual bool disabled_rw_in_other_namespace() override {
                return false;
            }

            virtual bool enabled_fixed_ro() override {
                return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
            }

            virtual bool enabled_ro() override {
                return true;
            }

            virtual bool enabled_rw() override {
                return true;
            }

            virtual int64_t ro_int_flag() override {
                return -11;
            }

            virtual int64_t rw_int_flag() override {
                return 44;
            }
    };

    static flag_provider_interface* get_provider_instance() {
        static flag_provider* instance_ = new flag_provider();
        return instance_;
    }

    std::unique_ptr<flag_provider_interface> provider_(get_provider_instance());
}

bool com_android_aconfig_test_disabled_ro() {
    return false;
}

bool com_android_aconfig_test_disabled_rw() {
    return false;
}

bool com_android_aconfig_test_disabled_rw_in_other_namespace() {
    return false;
}

bool com_android_aconfig_test_enabled_fixed_ro() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
}

bool com_android_aconfig_test_enabled_ro() {
    return true;
}

bool com_android_aconfig_test_enabled_rw() {
    return true;
}

int64_t com_android_aconfig_test_ro_int_flag() {
    return -11;
}

int64_t com_android_aconfig_test_rw_int_flag() {
    return 44;
}

"#;

    const READ_ONLY_EXPORTED_PROD_HEADER_EXPECTED: &str = r#"
#pragma once

#ifndef COM_ANDROID_ACONFIG_TEST
#define COM_ANDROID_ACONFIG_TEST(FLAG) COM_ANDROID_ACONFIG_TEST_##FLAG
#endif

#ifndef COM_ANDROID_ACONFIG_TEST_DISABLED_FIXED_RO
#define COM_ANDROID_ACONFIG_TEST_DISABLED_FIXED_RO false
#endif

#ifndef COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO
#define COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO true
#endif

#ifdef __cplusplus

#include <memory>

namespace com::android::aconfig::test {

class flag_provider_interface {
public:
    virtual ~flag_provider_interface() = default;

    virtual bool disabled_fixed_ro() = 0;

    virtual bool disabled_ro() = 0;

    virtual bool enabled_fixed_ro() = 0;

    virtual bool enabled_ro() = 0;
};

extern std::unique_ptr<flag_provider_interface> provider_;

constexpr inline bool disabled_fixed_ro() {
    return COM_ANDROID_ACONFIG_TEST_DISABLED_FIXED_RO;
}

inline bool disabled_ro() {
    return false;
}

constexpr inline bool enabled_fixed_ro() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
}

inline bool enabled_ro() {
    return true;
}
}

extern "C" {
#endif // __cplusplus

bool com_android_aconfig_test_disabled_fixed_ro();

bool com_android_aconfig_test_disabled_ro();

bool com_android_aconfig_test_enabled_fixed_ro();

bool com_android_aconfig_test_enabled_ro();

#ifdef __cplusplus
} // extern "C"
#endif
"#;

    const READ_ONLY_PROD_SOURCE_FILE_EXPECTED: &str = r#"
#include "com_android_aconfig_test.h"

namespace com::android::aconfig::test {

    class flag_provider : public flag_provider_interface {
        public:

            virtual bool disabled_fixed_ro() override {
                return COM_ANDROID_ACONFIG_TEST_DISABLED_FIXED_RO;
            }

            virtual bool disabled_ro() override {
                return false;
            }

            virtual bool enabled_fixed_ro() override {
                return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
            }

            virtual bool enabled_ro() override {
                return true;
            }
    };

    static flag_provider_interface* get_provider_instance() {
        static flag_provider* instance_ = new flag_provider();
        return instance_;
    }

    std::unique_ptr<flag_provider_interface> provider_(get_provider_instance());
}

bool com_android_aconfig_test_disabled_fixed_ro() {
    return COM_ANDROID_ACONFIG_TEST_DISABLED_FIXED_RO;
}

bool com_android_aconfig_test_disabled_ro() {
    return false;
}

bool com_android_aconfig_test_enabled_fixed_ro() {
    return COM_ANDROID_ACONFIG_TEST_ENABLED_FIXED_RO;
}

bool com_android_aconfig_test_enabled_ro() {
    return true;
}
"#;
    use crate::commands::assign_flag_ids;

    fn test_generate_cpp_code(
        parsed_flags: ProtoParsedFlags,
        mode: CodegenMode,
        expected_header: &str,
        expected_src: &str,
        with_fingerprint: bool,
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
        )
        .unwrap();
        let mut generated_files_map = HashMap::new();
        for file in generated {
            generated_files_map.insert(
                String::from(file.path.to_str().unwrap()),
                String::from_utf8(file.contents).unwrap(),
            );
        }

        let mut target_file_path = String::from("include/com_android_aconfig_test.h");
        assert!(generated_files_map.contains_key(&target_file_path));
        crate::test::assert_no_significant_code_diff(
            expected_header,
            generated_files_map.get(&target_file_path).unwrap(),
        );

        target_file_path = String::from("com_android_aconfig_test.cc");
        assert!(generated_files_map.contains_key(&target_file_path));
        crate::test::assert_no_significant_code_diff(
            expected_src,
            generated_files_map.get(&target_file_path).unwrap(),
        );
    }

    #[test]
    fn test_generate_cpp_code_for_prod() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            parsed_flags,
            CodegenMode::Production,
            EXPORTED_PROD_HEADER_EXPECTED,
            PROD_SOURCE_FILE_EXPECTED,
            false,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_prod_with_fingerprint() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            parsed_flags,
            CodegenMode::Production,
            EXPORTED_PROD_HEADER_EXPECTED,
            PROD_SOURCE_FILE_EXPECTED_WITH_FINGERPRINT,
            true,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_test() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            parsed_flags,
            CodegenMode::Test,
            EXPORTED_TEST_HEADER_EXPECTED,
            TEST_SOURCE_FILE_EXPECTED,
            false,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_force_read_only() {
        let parsed_flags = crate::test::parse_test_flags();
        test_generate_cpp_code(
            parsed_flags,
            CodegenMode::ForceReadOnly,
            EXPORTED_FORCE_READ_ONLY_HEADER_EXPECTED,
            FORCE_READ_ONLY_SOURCE_FILE_EXPECTED,
            false,
        );
    }

    #[test]
    fn test_generate_cpp_code_for_read_only_prod() {
        let parsed_flags = crate::test::parse_read_only_test_flags();
        test_generate_cpp_code(
            parsed_flags,
            CodegenMode::Production,
            READ_ONLY_EXPORTED_PROD_HEADER_EXPECTED,
            READ_ONLY_PROD_SOURCE_FILE_EXPECTED,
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
        )
        .unwrap();

        let mut generated_files_map = HashMap::new();
        for file in generated {
            generated_files_map.insert(
                String::from(file.path.to_str().unwrap()),
                String::from_utf8(file.contents).unwrap(),
            );
        }

        let header_file = generated_files_map.get("include/com_android_aconfig_test.h").unwrap();
        let cc_file = generated_files_map.get("com_android_aconfig_test.cc").unwrap();

        let expected_header = r#"
#pragma once

// Avoid destruction for thread safety.
// Only enable this with clang.
#if defined(__clang__)
#ifndef ACONFIG_NO_DESTROY
#define ACONFIG_NO_DESTROY [[clang::no_destroy]]
#endif
#else
#warning "not built with clang disable no_destroy"
#ifndef ACONFIG_NO_DESTROY
#define ACONFIG_NO_DESTROY
#endif
#endif

#ifdef __cplusplus

#include <memory>

namespace com::android::aconfig::test {

class flag_provider_interface {
public:
    virtual ~flag_provider_interface() = default;

    virtual bool member_flag() = 0;

    virtual bool non_grouped_flag() = 0;
};

ACONFIG_NO_DESTROY extern std::unique_ptr<flag_provider_interface> provider_;

inline bool member_flag() {
    return provider_->member_flag();
}

inline bool non_grouped_flag() {
    return provider_->non_grouped_flag();
}

}

extern "C" {
#endif // __cplusplus

bool com_android_aconfig_test_member_flag();
bool com_android_aconfig_test_non_grouped_flag();

#ifdef __cplusplus
} // extern "C"
#endif
"#;

        let expected_cc = r#"
#include "com_android_aconfig_test.h"

#include <unistd.h>
#include "aconfig_storage/aconfig_storage_read_api.hpp"
#include <android/log.h>
#define LOG_TAG "aconfig_cpp_codegen"
#define ALOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)
#define ALOGI(...) __android_log_print(ANDROID_LOG_INFO, LOG_TAG, __VA_ARGS__)

#include <atomic>
#include <vector>

namespace com::android::aconfig::test {

    class flag_provider : public flag_provider_interface {
    public:

        flag_provider()
            : flag_value_file_(nullptr)
            , boolean_cache_(2)
            , boolean_start_index_()
            , com_android_aconfig_test_group_boolean_start_index_()
            , com_android_aconfig_test_group_package_exists_in_storage_(true)
            , com_android_aconfig_test_group_fingerprint_matches_(true)
            , package_exists_in_storage_(true) {
            for (size_t i = 0; i < 2; i++) {
                boolean_cache_[i] = -1;
            }

// Storage files are only available on Android, not on host.
#ifndef __ANDROID__
            package_exists_in_storage_ = false;
            com_android_aconfig_test_group_package_exists_in_storage_ = false;
            return;
#endif
            auto package_map_file_ret = aconfig_storage::get_mapped_file(
                 "system",
                 aconfig_storage::StorageFileType::package_map);
            if (!package_map_file_ret.ok()) {
                ALOGE("error: failed to get package map file: %s", package_map_file_ret.error().c_str());
                package_exists_in_storage_ = false;
                com_android_aconfig_test_group_package_exists_in_storage_ = false;
                return;
            }
            std::unique_ptr<aconfig_storage::MappedStorageFile> package_map_file(*package_map_file_ret);
            auto context = aconfig_storage::get_package_read_context(
                *package_map_file, "com.android.aconfig.test");
            if (!context.ok()) {
                ALOGE("error: failed to get package read context: %s", context.error().c_str());
                package_exists_in_storage_ = false;
                return;
            }

            if (!(context->package_exists)) {
                package_exists_in_storage_ = false;
            } else {
                // cache package boolean flag start index
                boolean_start_index_ = context->boolean_start_index;
            }

            auto com_android_aconfig_test_group_context = aconfig_storage::get_package_read_context(
                *package_map_file, "com.android.aconfig.test.group");
            if (!com_android_aconfig_test_group_context.ok()) {
                ALOGE("error: failed to get package read context for com.android.aconfig.test.group: %s", com_android_aconfig_test_group_context.error().c_str());
                com_android_aconfig_test_group_package_exists_in_storage_ = false;
            } else if (!(com_android_aconfig_test_group_context->package_exists)) {
                com_android_aconfig_test_group_package_exists_in_storage_ = false;
            } else {
                if (com_android_aconfig_test_group_context->fingerprint != 0xC816DF371114CA90ULL) {
                    ALOGE("Fingerprint mismatch for package com.android.aconfig.test.group. expected %s, got %llu", "0xC816DF371114CA90ULL", (unsigned long long)com_android_aconfig_test_group_context->fingerprint);
                    com_android_aconfig_test_group_fingerprint_matches_ = false;
                }
                com_android_aconfig_test_group_boolean_start_index_ = com_android_aconfig_test_group_context->boolean_start_index;
            }

            auto flag_value_file = aconfig_storage::get_mapped_file(
                "system",
                aconfig_storage::StorageFileType::flag_val);
            if (!flag_value_file.ok()) {
                ALOGE("error: failed to get flag value file: %s", flag_value_file.error().c_str());
                package_exists_in_storage_ = false;
                com_android_aconfig_test_group_package_exists_in_storage_ = false;
                return;
            }

            // cache flag value file
            flag_value_file_ = std::unique_ptr<aconfig_storage::MappedStorageFile>(
                *flag_value_file);
        }
        virtual bool member_flag() override {
            if (boolean_cache_[0].load(std::memory_order_relaxed) == -1) {
                if (!com_android_aconfig_test_group_package_exists_in_storage_) {
                    return true;
                }
                if (!com_android_aconfig_test_group_fingerprint_matches_) {
                    return true;
                }
                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    com_android_aconfig_test_group_boolean_start_index_ + 1);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return true;
                }

                boolean_cache_[0].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[0].load(std::memory_order_relaxed);
        }
        virtual bool non_grouped_flag() override {
            if (boolean_cache_[1].load(std::memory_order_relaxed) == -1) {
                if (!package_exists_in_storage_) {
                    return true;
                }
                auto value = aconfig_storage::get_boolean_flag_value(
                    *flag_value_file_,
                    boolean_start_index_ + 1);

                if (!value.ok()) {
                    ALOGE("error: failed to read flag value: %s", value.error().c_str());
                    return true;
                }

                boolean_cache_[1].store(*value, std::memory_order_relaxed);
            }
            return boolean_cache_[1].load(std::memory_order_relaxed);
        }

    private:
        std::unique_ptr<aconfig_storage::MappedStorageFile> flag_value_file_;
        std::vector<std::atomic_int8_t> boolean_cache_;
        uint32_t boolean_start_index_;
        uint32_t com_android_aconfig_test_group_boolean_start_index_;
        bool com_android_aconfig_test_group_package_exists_in_storage_;
        bool com_android_aconfig_test_group_fingerprint_matches_;
        bool package_exists_in_storage_;
    };

    static flag_provider_interface* get_provider_instance() {
        static flag_provider* instance_ = new flag_provider();
        return instance_;
    }

    std::unique_ptr<flag_provider_interface> provider_(get_provider_instance());
}

bool com_android_aconfig_test_member_flag() {
    return com::android::aconfig::test::member_flag();
}

bool com_android_aconfig_test_non_grouped_flag() {
    return com::android::aconfig::test::non_grouped_flag();
}
"#;

        crate::test::assert_no_significant_code_diff(expected_header, header_file);
        crate::test::assert_no_significant_code_diff(expected_cc, cc_file);
    }

    fn dummy_class_element(
        is_grouped: bool,
        group_package: &str,
        fingerprint: &str,
    ) -> ClassElement {
        ClassElement {
            readwrite_idx: 0,
            readwrite: false,
            is_fixed_read_only: false,
            default_value: String::new(),
            flag_name: String::new(),
            flag_macro: String::new(),
            flag_offset: 0,
            device_config_namespace: String::new(),
            device_config_flag: String::new(),
            container: String::new(),
            type_info: &BOOL_TYPE_INFO,
            is_grouped,
            group_package: group_package.to_string(),
            group_package_ident: group_package.replace('.', "_"),
            group_name: String::new(),
            group_offset: 0,
            group_package_fingerprint: fingerprint.to_string(),
            group_default_value: String::new(),
        }
    }

    #[test]
    fn test_create_group_packages() {
        let class_elements = vec![
            dummy_class_element(true, "com.foo", "0x1234ULL"),
            dummy_class_element(true, "com.bar", "0x5678ULL"),
            dummy_class_element(true, "com.foo", "0x1234ULL"),
            dummy_class_element(false, "", ""),
        ];

        let group_packages = create_group_packages(&class_elements);
        assert_eq!(group_packages.len(), 2);

        assert_eq!(group_packages[0].package, "com.bar");
        assert_eq!(group_packages[0].package_ident, "com_bar");
        assert_eq!(group_packages[0].package_macro, "COM_BAR");
        assert_eq!(group_packages[0].fingerprint, "0x5678ULL");

        assert_eq!(group_packages[1].package, "com.foo");
        assert_eq!(group_packages[1].package_ident, "com_foo");
        assert_eq!(group_packages[1].package_macro, "COM_FOO");
        assert_eq!(group_packages[1].fingerprint, "0x1234ULL");
    }
}
