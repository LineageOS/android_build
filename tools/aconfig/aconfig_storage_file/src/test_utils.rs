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

use crate::flag_info::{FlagInfoHeader, FlagInfoList, FlagInfoNode};
use crate::flag_table::{FlagTable, FlagTableHeader, FlagTableNode};
use crate::flag_value::{FlagValueHeader, FlagValueList};
use crate::package_table::{PackageTable, PackageTableHeader, PackageTableNode};
use crate::{AconfigStorageError, StorageFileType, StoredFlagType};

use anyhow::anyhow;
use std::io::Write;
use std::path::PathBuf;
use tempfile::NamedTempFile;

pub fn create_test_package_table(version: u32) -> PackageTable {
    let header = PackageTableHeader {
        version,
        container: String::from("mockup"),
        file_type: StorageFileType::PackageMap as u8,
        file_size: match version {
            1 => 209, // 31(header)+7*4(buckets)+3*50(nodes)
            2 => 233, // 31(header)+7*4(buckets)+3*58(nodes, +8 for fingerprint)
            3 => 236, // 31(header)+7*4(buckets)+3*59(nodes, +1 for redaction)
            4 => 353, // 31(header)+17*4(buckets)+4*63(nodes)
            _ => panic!("Unsupported version."),
        },
        num_packages: match version {
            1..=3 => 3,
            4 => 4,
            _ => panic!("Unsupported version."),
        },
        bucket_offset: 31,
        node_offset: match version {
            1..=3 => 59,
            4 => 99,
            _ => panic!("Unsupported version."),
        },
    };
    let buckets: Vec<Option<u32>> = match version {
        1 => vec![Some(59), None, None, Some(109), None, None, None],
        2 => vec![Some(59), None, None, Some(117), None, None, None],
        3 => vec![Some(59), None, None, Some(118), None, None, None],
        4 => vec![
            None,
            None,
            None,
            Some(99),
            Some(162),
            None,
            Some(225),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(288),
            None,
            None,
        ],
        _ => panic!("Unsupported version."),
    };
    let first_node = PackageTableNode {
        package_name: String::from("com.android.aconfig.storage.test_2"),
        package_id: 1,
        fingerprint: match version {
            1 => 0,
            2..=3 => 4431940502274857964u64,
            4 => 16866824318612615213u64,
            _ => panic!("Unsupported version."),
        },
        redact_exported_reads: false,
        boolean_start_index: 3,
        int_start_index: 0,
        next_offset: None,
    };
    let nodes = match version {
        1..=3 => {
            let second_node_v1 = PackageTableNode {
                package_name: String::from("com.android.aconfig.storage.test_1"),
                package_id: 0,
                fingerprint: match version {
                    1 => 0,
                    2..=3 => 15248948510590158086u64,
                    _ => panic!("Unsupported version."),
                },
                redact_exported_reads: match version {
                    1..=2 => false,
                    3 => true,
                    _ => panic!("unsupported version."),
                },
                boolean_start_index: 0,
                int_start_index: 0,
                next_offset: match version {
                    1 => Some(159),
                    2 => Some(175),
                    3 => Some(177),
                    _ => panic!("Unsupported version."),
                },
            };
            let third_node_v1 = PackageTableNode {
                package_name: String::from("com.android.aconfig.storage.test_4"),
                package_id: 2,
                fingerprint: match version {
                    1 => 0,
                    2..=3 => 16233229917711622375u64,
                    _ => panic!("Unsupported version."),
                },
                redact_exported_reads: match version {
                    1..=2 => false,
                    3 => true,
                    _ => panic!("unsupported version."),
                },
                boolean_start_index: 6,
                int_start_index: 0,
                next_offset: None,
            };
            vec![first_node, second_node_v1, third_node_v1]
        }
        4 => {
            let second_node_v4 = PackageTableNode {
                package_name: String::from("com.android.aconfig.storage.test_4"),
                package_id: 2,
                fingerprint: 2866845680295358604u64,
                redact_exported_reads: true,
                boolean_start_index: 6,
                int_start_index: 1,
                next_offset: None,
            };
            let third_node_v4 = PackageTableNode {
                package_name: String::from("com.android.aconfig.storage.test_1"),
                package_id: 0,
                fingerprint: 15248948510590158086u64,
                redact_exported_reads: true,
                boolean_start_index: 0,
                int_start_index: 0,
                next_offset: None,
            };
            let fourth_node = PackageTableNode {
                package_name: String::from("com.android.aconfig.storage.test_int"),
                package_id: 3,
                fingerprint: 1285075473159618136u64,
                redact_exported_reads: false,
                boolean_start_index: 8,
                int_start_index: 2,
                next_offset: None,
            };
            vec![first_node, second_node_v4, third_node_v4, fourth_node]
        }
        _ => panic!("Unsupported version."),
    };
    PackageTable { header, buckets, nodes }
}

impl FlagTableNode {
    // create test baseline, syntactic sugar
    fn new_expected(
        package_id: u32,
        flag_name: &str,
        flag_type: StoredFlagType,
        flag_index: u16,
        next_offset: Option<u32>,
    ) -> Self {
        Self { package_id, flag_name: flag_name.to_string(), flag_type, flag_index, next_offset }
    }
}

pub fn create_test_flag_table(version: u32) -> FlagTable {
    let header = FlagTableHeader {
        version,
        container: String::from("mockup"),
        file_type: StorageFileType::FlagMap as u8,
        file_size: match version {
            1..=3 => 321,
            4 => 463,
            _ => panic!("Unsupported version."),
        },
        num_flags: match version {
            1..=3 => 8,
            4 => 12,
            _ => panic!("Unsupported version."),
        },
        bucket_offset: 31,
        node_offset: match version {
            1..=3 => 99,
            4 => 147,
            _ => panic!("Unsupported version."),
        },
    };
    let buckets: Vec<Option<u32>> = match version {
        1..=3 => vec![
            Some(99),
            Some(125),
            None,
            None,
            None,
            None,
            Some(177),
            Some(204),
            None,
            Some(262),
            None,
            None,
            None,
            None,
            None,
            Some(294),
            None,
        ],
        4 => vec![
            None,
            None,
            Some(147),
            None,
            None,
            None,
            Some(174),
            None,
            None,
            None,
            None,
            None,
            Some(202),
            Some(256),
            None,
            Some(308),
            None,
            Some(330),
            Some(362),
            None,
            None,
            None,
            Some(414),
            None,
            None,
            None,
            Some(436),
            None,
            None,
        ],
        _ => panic!("Unsupported version."),
    };
    let nodes = match version {
        1..=3 => vec![
            FlagTableNode::new_expected(0, "enabled_ro", StoredFlagType::ReadOnlyBoolean, 1, None),
            FlagTableNode::new_expected(
                0,
                "enabled_rw",
                StoredFlagType::ReadWriteBoolean,
                2,
                Some(151),
            ),
            FlagTableNode::new_expected(2, "enabled_rw", StoredFlagType::ReadWriteBoolean, 1, None),
            FlagTableNode::new_expected(
                1,
                "disabled_rw",
                StoredFlagType::ReadWriteBoolean,
                0,
                None,
            ),
            FlagTableNode::new_expected(
                1,
                "enabled_fixed_ro",
                StoredFlagType::FixedReadOnlyBoolean,
                1,
                Some(236),
            ),
            FlagTableNode::new_expected(1, "enabled_ro", StoredFlagType::ReadOnlyBoolean, 2, None),
            FlagTableNode::new_expected(
                2,
                "enabled_fixed_ro",
                StoredFlagType::FixedReadOnlyBoolean,
                0,
                None,
            ),
            FlagTableNode::new_expected(
                0,
                "disabled_rw",
                StoredFlagType::ReadWriteBoolean,
                0,
                None,
            ),
        ],
        4 => vec![
            FlagTableNode::new_expected(
                0,
                "disabled_rw",
                StoredFlagType::ReadWriteBoolean,
                0,
                None,
            ),
            FlagTableNode::new_expected(
                2,
                "fixed_ro_int",
                StoredFlagType::FixedReadOnlyInt64,
                0,
                None,
            ),
            FlagTableNode::new_expected(
                1,
                "enabled_fixed_ro",
                StoredFlagType::FixedReadOnlyBoolean,
                1,
                Some(234),
            ),
            FlagTableNode::new_expected(3, "ro_int", StoredFlagType::ReadOnlyInt64, 0, None),
            FlagTableNode::new_expected(
                0,
                "enabled_rw",
                StoredFlagType::ReadWriteBoolean,
                2,
                Some(282),
            ),
            FlagTableNode::new_expected(1, "enabled_ro", StoredFlagType::ReadOnlyBoolean, 2, None),
            FlagTableNode::new_expected(1, "rw_int", StoredFlagType::ReadWriteInt64, 0, None),
            FlagTableNode::new_expected(
                2,
                "enabled_fixed_ro",
                StoredFlagType::FixedReadOnlyBoolean,
                0,
                None,
            ),
            FlagTableNode::new_expected(
                0,
                "enabled_ro",
                StoredFlagType::ReadOnlyBoolean,
                1,
                Some(388),
            ),
            FlagTableNode::new_expected(2, "enabled_rw", StoredFlagType::ReadWriteBoolean, 1, None),
            FlagTableNode::new_expected(3, "rw_int", StoredFlagType::ReadWriteInt64, 1, None),
            FlagTableNode::new_expected(
                1,
                "disabled_rw",
                StoredFlagType::ReadWriteBoolean,
                0,
                None,
            ),
        ],
        _ => panic!("Unsupported version."),
    };
    FlagTable { header, buckets, nodes }
}

pub fn create_test_flag_value_list(version: u32) -> FlagValueList {
    let header = FlagValueHeader {
        version,
        container: String::from("mockup"),
        file_type: StorageFileType::FlagVal as u8,
        file_size: match version {
            1..=3 => 35,
            4 => 75,
            _ => panic!("Unsupported version."),
        },
        num_boolean_flags: 8,
        boolean_value_offset: match version {
            1..=3 => 27,
            4 => 35,
            _ => panic!("Unsupported version."),
        },
        num_int_flags: match version {
            1..=3 => 0,
            4 => 4,
            _ => panic!("Unsupported version."),
        },
        int_value_offset: match version {
            1..=3 => 0,
            4 => 43,
            _ => panic!("Unsupported version."),
        },
    };
    let booleans: Vec<bool> = vec![false, true, true, false, true, true, true, true];
    let ints: Vec<i64> = match version {
        1..=3 => vec![],
        4 => vec![42, 0, -100, 12345],
        _ => panic!("Unsupported version."),
    };
    FlagValueList { header, booleans, ints }
}

pub fn create_test_flag_info_list(version: u32) -> FlagInfoList {
    let header = FlagInfoHeader {
        version,
        container: String::from("mockup"),
        file_type: StorageFileType::FlagInfo as u8,
        file_size: match version {
            1..=3 => 35,
            4 => 47,
            _ => panic!("Unsupported version."),
        },
        num_boolean_flags: 8,
        boolean_flag_offset: match version {
            1..=3 => 27,
            4 => 35,
            _ => panic!("Unsupported version."),
        },
        num_int_flags: match version {
            1..=3 => 0,
            4 => 4,
            _ => panic!("Unsupported version."),
        },
        int_flag_offset: match version {
            1..=3 => 0,
            4 => 43, // boolean_flag_offset + num_boolean_flags
            _ => panic!("Unsupported version."),
        },
    };
    let is_flag_rw = [true, false, true, true, false, false, false, true];
    let boolean_info = is_flag_rw.iter().map(|&rw| FlagInfoNode::create(rw)).collect();
    let int_info = match version {
        1..=3 => vec![],
        4 => [true, false, false, true].iter().map(|&rw| FlagInfoNode::create(rw)).collect(),
        _ => panic!("Unsupported version."),
    };
    FlagInfoList { header, boolean_nodes: boolean_info, int_nodes: int_info }
}

pub fn write_bytes_to_temp_file(bytes: &[u8]) -> Result<NamedTempFile, AconfigStorageError> {
    let mut file = NamedTempFile::new().map_err(|_| {
        AconfigStorageError::FileCreationFail(anyhow!("Failed to create temp file"))
    })?;
    file.write_all(bytes)
        .map_err(|_| AconfigStorageError::FileWriteFail(anyhow!("Failed to write to temp file")))?;
    Ok(file)
}

pub fn get_test_data_path(file_type: StorageFileType, version: u32) -> PathBuf {
    let relative_path = get_source_file_name(file_type, version);
    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        // Running with cargo, construct the path to the data files
        // relative to aconfig_storage_read_api's manifest.
        let mut path = PathBuf::from(manifest_dir);
        path.pop(); // .../aconfig
        path.push("aconfig_storage_file");
        path.push("tests");
        path.push(relative_path);
        path
    } else {
        // Running with atest, test data is in the current directory
        PathBuf::from(relative_path)
    }
}

fn get_source_file_name(file_type: StorageFileType, version: u32) -> String {
    match file_type {
        StorageFileType::PackageMap => format!("data/v{version}/package_v{version}.map"),
        StorageFileType::FlagMap => format!("data/v{version}/flag_v{version}.map"),
        StorageFileType::FlagVal => format!("data/v{version}/flag_v{version}.val"),
        StorageFileType::FlagInfo => format!("data/v{version}/flag_v{version}.info"),
    }
}

#[cfg(test)]
mod tests {
    use crate::MAX_SUPPORTED_FILE_VERSION;

    use super::*;

    // Verify that the test data is in sync with the util functions defined in
    // this module. Test data can be regenerated with the following command:
    //   aconfig-storage generate-test-data
    #[test]
    fn test_test_data_consistency() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let path = get_test_data_path(StorageFileType::PackageMap, version);
            let file_bytes = std::fs::read(path).unwrap();
            let generated_bytes = create_test_package_table(version).into_bytes();
            assert_eq!(file_bytes, generated_bytes, "package.map mismath for v{}", version);

            let path = get_test_data_path(StorageFileType::FlagMap, version);
            let file_bytes = std::fs::read(path).unwrap();
            let generated_bytes = create_test_flag_table(version).into_bytes();
            assert_eq!(file_bytes, generated_bytes, "flag.map file mismatch for v{}", version);

            let path = get_test_data_path(StorageFileType::FlagVal, version);
            let file_bytes = std::fs::read(path).unwrap();
            let generated_bytes = create_test_flag_value_list(version).into_bytes();
            assert_eq!(file_bytes, generated_bytes, "flag.val file mismatch for v{}", version);

            let path = get_test_data_path(StorageFileType::FlagInfo, version);
            let file_bytes = std::fs::read(path).unwrap();
            let generated_bytes = create_test_flag_info_list(version).into_bytes();
            assert_eq!(file_bytes, generated_bytes, "flag.info file mismatch for v{}", version);
        }
    }
}
