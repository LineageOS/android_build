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

pub mod cpp;
pub mod java;
pub mod rust;

use crate::commands::should_include_flag;
use aconfig_protos::{ParsedFlagExt, ProtoParsedFlag};
use aconfig_protos::{is_valid_name_ident, is_valid_package_ident};
use anyhow::{Result, ensure};
use clap::ValueEnum;
use std::collections::HashMap;

pub fn create_device_config_ident(package: &str, flag_name: &str) -> Result<String> {
    ensure!(is_valid_package_ident(package), "bad package");
    ensure!(is_valid_name_ident(flag_name), "bad flag name");
    Ok(format!("{package}.{flag_name}"))
}

pub(crate) fn find_flag_in_cache<'a>(
    parsed_flags: &'a [ProtoParsedFlag],
    package: &str,
    name: &str,
) -> Option<&'a ProtoParsedFlag> {
    parsed_flags.iter().find(|pf| pf.package() == package && pf.name() == name)
}

pub(crate) fn get_group_flag_offset(
    parsed_flags: &[ProtoParsedFlag],
    group_package: &str,
    group_name: &str,
) -> Result<u16> {
    let group_flag = parsed_flags
        .iter()
        .find(|pf| pf.package() == group_package && pf.name() == group_name)
        .ok_or_else(|| {
            anyhow::anyhow!("group flag {}.{} not found in cache", group_package, group_name)
        })?;

    if !should_include_flag(group_flag) {
        return Ok(u16::MAX);
    }

    let group_flags_iter = parsed_flags.iter().filter(|pf| pf.package() == group_package);
    let flag_ids = crate::commands::assign_flag_ids(group_package, group_flags_iter)?;

    flag_ids.get(group_name).cloned().ok_or_else(|| {
        anyhow::anyhow!("active group flag {}.{} did not get an ID", group_package, group_name)
    })
}

pub(crate) fn get_group_package_fingerprint(
    parsed_flags: &[ProtoParsedFlag],
    group_package: &str,
) -> u64 {
    let mut flag_names: Vec<String> = parsed_flags
        .iter()
        .filter(|pf| pf.package() == group_package)
        .map(|pf| pf.name().to_string())
        .collect();
    crate::commands::compute_flags_fingerprint(&mut flag_names)
}

pub(crate) fn get_flag_offset_in_storage_file(
    flag_ids: &HashMap<String, u16>,
    pf: &ProtoParsedFlag,
) -> Result<u16> {
    match flag_ids.get(pf.name()) {
        Some(offset) => {
            ensure!(
                should_include_flag(pf),
                "flag {} should not have an assigned flag id in new storage file",
                pf.fully_qualified_name()
            );
            Ok(*offset)
        }
        None => {
            ensure!(
                !should_include_flag(pf),
                "flag {} should have an assigned flag id in new storage file",
                pf.fully_qualified_name()
            );
            Ok(u16::MAX)
        }
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum CodegenMode {
    Exported,
    ForceReadOnly,
    Production,
    #[default]
    Test,
}

impl std::fmt::Display for CodegenMode {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            CodegenMode::Exported => write!(f, "exported"),
            CodegenMode::ForceReadOnly => write!(f, "force-read-only"),
            CodegenMode::Production => write!(f, "production"),
            CodegenMode::Test => write!(f, "test"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconfig_protos::{ProtoFlagPermission, ProtoFlagState};

    #[test]
    fn test_create_device_config_ident() {
        assert_eq!(
            "com.foo.bar.some_flag",
            create_device_config_ident("com.foo.bar", "some_flag").unwrap()
        );
    }

    #[test]
    fn test_get_flag_offset_in_storage_file() {
        let mut parsed_flags = crate::test::parse_test_flags();
        let pf = parsed_flags.parsed_flag.iter_mut().find(|pf| pf.name() == "disabled_rw").unwrap();
        let flag_ids = HashMap::from([(String::from("disabled_rw"), 0_u16)]);

        assert_eq!(0_u16, get_flag_offset_in_storage_file(&flag_ids, pf).unwrap());

        pf.set_permission(ProtoFlagPermission::READ_ONLY);
        let error = get_flag_offset_in_storage_file(&flag_ids, pf).unwrap_err();
        assert_eq!(
            error.to_string(),
            "flag com.android.aconfig.test.disabled_rw should not have an assigned flag id in new storage file"
        );

        pf.set_name(String::from("enabled_rw"));
        assert_eq!(u16::MAX, get_flag_offset_in_storage_file(&flag_ids, pf).unwrap());

        pf.set_permission(ProtoFlagPermission::READ_WRITE);
        let error = get_flag_offset_in_storage_file(&flag_ids, pf).unwrap_err();
        assert_eq!(
            error.to_string(),
            "flag com.android.aconfig.test.enabled_rw should have an assigned flag id in new storage file"
        );
    }

    #[test]
    fn test_find_flag_in_cache() {
        let mut f1 = ProtoParsedFlag::new();
        f1.set_package("com.foo".to_string());
        f1.set_name("flag1".to_string());
        let mut f2 = ProtoParsedFlag::new();
        f2.set_package("com.bar".to_string());
        f2.set_name("flag2".to_string());
        let flags = vec![f1.clone(), f2.clone()];

        assert_eq!(find_flag_in_cache(&flags, "com.foo", "flag1"), Some(&f1));
        assert_eq!(find_flag_in_cache(&flags, "com.bar", "flag2"), Some(&f2));
        assert_eq!(find_flag_in_cache(&flags, "com.foo", "flag2"), None);
    }

    #[test]
    fn test_get_group_flag_offset() {
        let mut f1 = ProtoParsedFlag::new();
        f1.set_package("com.group".to_string());
        f1.set_name("flag1".to_string());
        f1.set_permission(ProtoFlagPermission::READ_WRITE); // active
        f1.set_state(ProtoFlagState::ENABLED);
        f1.set_container("system".to_string());

        let mut f2 = ProtoParsedFlag::new();
        f2.set_package("com.group".to_string());
        f2.set_name("flag2".to_string());
        f2.set_permission(ProtoFlagPermission::READ_ONLY); // inactive
        f2.set_state(ProtoFlagState::DISABLED);
        f2.set_container("system".to_string());

        let mut f3 = ProtoParsedFlag::new();
        f3.set_package("com.group".to_string());
        f3.set_name("flag3".to_string());
        f3.set_permission(ProtoFlagPermission::READ_WRITE); // active
        f3.set_state(ProtoFlagState::ENABLED);
        f3.set_container("system".to_string());

        let mut f4 = ProtoParsedFlag::new();
        f4.set_package("com.target".to_string());
        f4.set_name("member_flag".to_string());
        f4.set_permission(ProtoFlagPermission::READ_WRITE);
        f4.set_state(ProtoFlagState::ENABLED);
        f4.set_container("system".to_string());

        let flags = vec![f1, f2, f3, f4];

        assert_eq!(0, get_group_flag_offset(&flags, "com.group", "flag1").unwrap());
        assert_eq!(1, get_group_flag_offset(&flags, "com.group", "flag3").unwrap());
        assert_eq!(u16::MAX, get_group_flag_offset(&flags, "com.group", "flag2").unwrap());
        assert!(get_group_flag_offset(&flags, "com.group", "flag4").is_err());
    }

    #[test]
    fn test_get_group_package_fingerprint() {
        let mut f1 = ProtoParsedFlag::new();
        f1.set_package("com.group".to_string());
        f1.set_name("flag1".to_string());
        let mut f2 = ProtoParsedFlag::new();
        f2.set_package("com.group".to_string());
        f2.set_name("flag2".to_string());
        let mut f3 = ProtoParsedFlag::new();
        f3.set_package("com.target".to_string());
        f3.set_name("flag3".to_string());
        let flags = vec![f1, f2, f3];

        let mut expected_names = vec!["flag1".to_string(), "flag2".to_string()];
        let expected_fp = crate::commands::compute_flags_fingerprint(&mut expected_names);

        assert_eq!(expected_fp, get_group_package_fingerprint(&flags, "com.group"));
    }
}
