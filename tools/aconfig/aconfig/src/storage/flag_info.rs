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

use crate::commands::{assign_flag_ids, should_include_flag};
use crate::storage::FlagPackage;
use aconfig_protos::ProtoFlagPermission;
use aconfig_storage_file::{
    FlagInfoHeader, FlagInfoList, FlagInfoNode, INT_FLAG_MIN_VERSION, StorageFileType,
    check_int_flag_support,
};
use anyhow::{Result, anyhow};

fn new_header(
    container: &str,
    num_boolean_flags: u32,
    num_int_flags: u32,
    version: u32,
) -> FlagInfoHeader {
    FlagInfoHeader {
        version,
        container: String::from(container),
        file_type: StorageFileType::FlagInfo as u8,
        file_size: 0,
        num_boolean_flags,
        boolean_flag_offset: 0,
        num_int_flags,
        int_flag_offset: 0,
    }
}

pub fn create_flag_info(
    container: &str,
    packages: &[FlagPackage],
    version: u32,
) -> Result<FlagInfoList> {
    // Exclude system/vendor/product boolean flags that are RO+disabled.
    let mut filtered_packages = packages.to_vec();
    for package in filtered_packages.iter_mut() {
        package.boolean_flags.retain(|b| should_include_flag(b));
    }

    let num_boolean_flags =
        filtered_packages.iter().map(|pkg| pkg.boolean_flags.len() as u32).sum();
    let num_int_flags = filtered_packages.iter().map(|pkg| pkg.int_flags.len() as u32).sum();

    // If int flags are not supported, they should be filtered out from
    // `packages` before this function is called.
    if num_int_flags > 0 {
        check_int_flag_support(version)?;
    }

    let mut boolean_flags_is_rw = vec![false; num_boolean_flags as usize];
    let mut int_flags_is_rw = vec![false; num_int_flags as usize];
    for pkg in filtered_packages {
        let boolean_start_index = pkg.boolean_start_index as usize;
        let boolean_flag_ids =
            assign_flag_ids(pkg.package_name, pkg.boolean_flags.iter().copied())?;
        for pf in pkg.boolean_flags {
            let fid = boolean_flag_ids
                .get(pf.name())
                .ok_or(anyhow!(format!("missing flag id for {}", pf.name())))?;
            boolean_flags_is_rw[boolean_start_index + (*fid as usize)] =
                pf.permission() == ProtoFlagPermission::READ_WRITE;
        }

        let int_start_index = pkg.int_start_index as usize;
        let int_flag_ids = assign_flag_ids(pkg.package_name, pkg.int_flags.iter().copied())?;
        for pf in pkg.int_flags {
            let fid = int_flag_ids
                .get(pf.name())
                .ok_or(anyhow!(format!("missing flag id for {}", pf.name())))?;
            int_flags_is_rw[int_start_index + (*fid as usize)] =
                pf.permission() == ProtoFlagPermission::READ_WRITE;
        }
    }

    let mut list = FlagInfoList {
        header: new_header(container, num_boolean_flags, num_int_flags, version),
        boolean_nodes: boolean_flags_is_rw.iter().map(|&rw| FlagInfoNode::create(rw)).collect(),
        int_nodes: int_flags_is_rw.iter().map(|&rw| FlagInfoNode::create(rw)).collect(),
    };

    // initialize all header fields
    list.header.boolean_flag_offset = list.header.into_bytes().len() as u32;
    let bytes_per_node = FlagInfoNode::create(false).into_bytes().len() as u32;

    // Integer flags are only supported in storage file version 4 and above.
    // Ensure in-memory representation is 0 for older versions to maintain layout
    // consistency and structural compatibility with older file versions, allowing
    // in-memory representation checks in tests to match correctly.
    if version < INT_FLAG_MIN_VERSION {
        assert_eq!(
            list.header.int_flag_offset, 0,
            "invalid int flag offset: expected 0 for version < {}, got {}",
            INT_FLAG_MIN_VERSION, list.header.int_flag_offset
        );
    } else {
        list.header.int_flag_offset =
            list.header.boolean_flag_offset + bytes_per_node * num_boolean_flags;
    }

    list.header.file_size =
        list.header.boolean_flag_offset + (num_boolean_flags + num_int_flags) * bytes_per_node;

    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{group_flags_by_package, tests::parse_all_test_flags};
    use aconfig_storage_file::MAX_SUPPORTED_FILE_VERSION;

    pub fn create_test_flag_info_list_from_source(version: u32) -> Result<FlagInfoList> {
        let caches = parse_all_test_flags();
        let packages = group_flags_by_package(caches.iter(), version);
        create_flag_info("mockup", &packages, version)
    }

    #[test]
    // this test point locks down the flag info creation and each field
    fn test_list_contents() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let flag_info_list = create_test_flag_info_list_from_source(version);
            assert!(flag_info_list.is_ok());
            let expected_flag_info_list =
                aconfig_storage_file::test_utils::create_test_flag_info_list(version);
            assert_eq!(flag_info_list.unwrap(), expected_flag_info_list);
        }
    }
}
