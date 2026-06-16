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

use crate::commands::{UNINITIALIZED_INT_FLAG_VALUE, assign_flag_ids, should_include_flag};
use crate::storage::FlagPackage;
use aconfig_protos::ProtoFlagState;
use aconfig_storage_file::{
    FlagValueHeader, FlagValueList, INT_FLAG_MIN_VERSION, StorageFileType, check_int_flag_support,
};
use anyhow::{Result, anyhow};

fn new_header(
    container: &str,
    num_boolean_flags: u32,
    num_int_flags: u32,
    version: u32,
) -> FlagValueHeader {
    FlagValueHeader {
        version,
        container: String::from(container),
        file_type: StorageFileType::FlagVal as u8,
        file_size: 0,
        num_boolean_flags,
        boolean_value_offset: 0,
        num_int_flags,
        int_value_offset: 0,
    }
}

pub fn create_flag_value(
    container: &str,
    packages: &[FlagPackage],
    version: u32,
) -> Result<FlagValueList> {
    // Exclude system/vendor/product flags that are RO+disabled.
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

    let mut list = FlagValueList {
        header: new_header(container, num_boolean_flags, num_int_flags, version),
        booleans: vec![false; num_boolean_flags as usize],
        ints: vec![UNINITIALIZED_INT_FLAG_VALUE; num_int_flags as usize],
    };
    for pkg in filtered_packages {
        let boolean_start_index = pkg.boolean_start_index as usize;
        let boolean_flag_ids =
            assign_flag_ids(pkg.package_name, pkg.boolean_flags.iter().copied())?;
        for pf in pkg.boolean_flags.iter() {
            let fid = boolean_flag_ids
                .get(pf.name())
                .ok_or(anyhow!(format!("missing flag id for {}", pf.name())))?;

            list.booleans[boolean_start_index + (*fid as usize)] =
                pf.state() == ProtoFlagState::ENABLED;
        }

        let int_start_index = pkg.int_start_index as usize;
        let int_flag_ids = assign_flag_ids(pkg.package_name, pkg.int_flags.iter().copied())?;
        for pf in pkg.int_flags.iter() {
            let fid = int_flag_ids
                .get(pf.name())
                .ok_or(anyhow!(format!("missing flag id for {}", pf.name())))?;

            list.ints[int_start_index + (*fid as usize)] = pf.value_int();
        }
    }

    // initialize all header fields
    list.header.boolean_value_offset = list.header.to_bytes().len() as u32;

    // Integer flags are only supported in storage file version 4 and above.
    // Ensure in-memory representation is 0 for older versions to maintain layout
    // consistency and structural compatibility with older file versions, allowing
    // in-memory representation checks in tests to match correctly.
    if version < INT_FLAG_MIN_VERSION {
        assert_eq!(
            list.header.int_value_offset, 0,
            "invalid int flag value offset: expected 0 for version < {}, got {}",
            INT_FLAG_MIN_VERSION, list.header.int_value_offset
        );
    } else {
        list.header.int_value_offset = list.header.boolean_value_offset + num_boolean_flags;
    }
    list.header.file_size = list.header.boolean_value_offset
        + num_boolean_flags
        + num_int_flags * (std::mem::size_of::<i64>() as u32);

    Ok(list)
}
#[cfg(test)]
mod tests {
    use aconfig_storage_file::MAX_SUPPORTED_FILE_VERSION;

    use super::*;
    use crate::storage::{group_flags_by_package, tests::parse_all_test_flags};

    pub fn create_test_flag_value_list_from_source(version: u32) -> Result<FlagValueList> {
        let caches = parse_all_test_flags();
        let packages = group_flags_by_package(caches.iter(), version);
        create_flag_value("mockup", &packages, version)
    }

    #[test]
    // this test point locks down the flag value creation and each field
    fn test_list_contents() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let flag_value_list = create_test_flag_value_list_from_source(version);
            assert!(flag_value_list.is_ok());
            let expected_flag_value_list =
                aconfig_storage_file::test_utils::create_test_flag_value_list(version);
            assert_eq!(flag_value_list.unwrap(), expected_flag_value_list);
        }
    }
}
