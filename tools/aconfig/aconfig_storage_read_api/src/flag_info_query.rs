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

//! flag value query module defines the flag value file read from mapped bytes

use crate::AconfigStorageError;
use aconfig_storage_file::{
    FlagInfoHeader, FlagValueType, MAX_SUPPORTED_FILE_VERSION, read_u8_from_bytes,
};
use anyhow::anyhow;

/// Get flag attribute bitfield
pub fn find_flag_attribute(
    buf: &[u8],
    flag_type: FlagValueType,
    flag_index: u32,
) -> Result<u8, AconfigStorageError> {
    let interpreted_header = FlagInfoHeader::from_bytes(buf)?;
    if interpreted_header.version > MAX_SUPPORTED_FILE_VERSION {
        return Err(AconfigStorageError::HigherStorageFileVersion(anyhow!(
            "Cannot read storage file with a higher version of {} with lib version {}",
            interpreted_header.version,
            MAX_SUPPORTED_FILE_VERSION
        )));
    }

    // get byte offset to the flag info
    let mut head = match flag_type {
        FlagValueType::Boolean => interpreted_header.get_offset_for_boolean_flag(flag_index)?,
        FlagValueType::Int64 => interpreted_header.get_offset_for_int_flag(flag_index)?,
    };

    let val = read_u8_from_bytes(buf, &mut head)?;
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconfig_storage_file::{
        FlagInfoBit, INT_FLAG_MIN_VERSION, MAX_SUPPORTED_FILE_VERSION,
        test_utils::create_test_flag_info_list,
    };

    #[test]
    // this test point locks down query if flag has server override
    fn test_is_flag_sticky() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let flag_info_list = create_test_flag_info_list(version).into_bytes();
            for offset in 0..8 {
                let attribute =
                    find_flag_attribute(&flag_info_list[..], FlagValueType::Boolean, offset)
                        .unwrap();
                assert!((attribute & FlagInfoBit::HasServerOverride as u8) == 0u8);
            }
        }
    }

    #[test]
    // this test point locks down query if flag is readwrite
    fn test_is_flag_readwrite() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let flag_info_list = create_test_flag_info_list(version).into_bytes();
            let baseline: Vec<bool> = vec![true, false, true, true, false, false, false, true];
            for offset in 0..8 {
                let attribute =
                    find_flag_attribute(&flag_info_list[..], FlagValueType::Boolean, offset)
                        .unwrap();
                assert_eq!(
                    (attribute & FlagInfoBit::IsReadWrite as u8) != 0u8,
                    baseline[offset as usize]
                );
            }
        }
    }

    #[test]
    // this test point locks down query if flag has local override
    fn test_flag_has_override() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let flag_info_list = create_test_flag_info_list(version).into_bytes();
            for offset in 0..8 {
                let attribute =
                    find_flag_attribute(&flag_info_list[..], FlagValueType::Boolean, offset)
                        .unwrap();
                assert!((attribute & FlagInfoBit::HasLocalOverride as u8) == 0u8);
            }
        }
    }

    #[test]
    // this test point locks down query beyond the end of boolean section
    fn test_boolean_out_of_range() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let flag_info_list = create_test_flag_info_list(version).into_bytes();
            let error =
                find_flag_attribute(&flag_info_list[..], FlagValueType::Boolean, 8).unwrap_err();
            let expected_error = if version < INT_FLAG_MIN_VERSION {
                "InvalidStorageFileOffset(Flag info offset goes beyond the end of the file."
            } else {
                "InvalidStorageFileOffset(Flag info offset goes beyond the end of the boolean section."
            };
            assert!(format!("{:?}", error).starts_with(expected_error));
        }
    }

    #[test]
    #[cfg(enable_parse_v4)]
    // this test point locks down query beyond the end of int section
    fn test_int_out_of_range() {
        let flag_info_list = create_test_flag_info_list(INT_FLAG_MIN_VERSION).into_bytes();
        let error = find_flag_attribute(&flag_info_list[..], FlagValueType::Int64, 8).unwrap_err();
        assert!(format!("{:?}", error).starts_with(
            "InvalidStorageFileOffset(Flag info offset goes beyond the end of the file."
        ));
    }

    #[test]
    // this test point locks down query error when file has a higher version
    fn test_higher_version_storage_file() {
        for version in 1..=MAX_SUPPORTED_FILE_VERSION {
            let mut info_list = create_test_flag_info_list(version);
            info_list.header.version = MAX_SUPPORTED_FILE_VERSION + 1;
            let flag_info = info_list.into_bytes();
            let error = find_flag_attribute(&flag_info[..], FlagValueType::Boolean, 4).unwrap_err();
            assert!(
                format!("{:?}", error).starts_with(
                &format!(
                    "HigherStorageFileVersion(Cannot read storage file with a higher version of {} with lib version {}",
                    MAX_SUPPORTED_FILE_VERSION + 1,
                    MAX_SUPPORTED_FILE_VERSION
                ))
            );
        }
    }

    #[test]
    #[cfg(enable_parse_v4)]
    fn test_int64_flag_info_query() {
        let flag_info_list = create_test_flag_info_list(INT_FLAG_MIN_VERSION).into_bytes();
        let baseline: Vec<bool> = vec![true, false, true, true, false, false, false, true];
        for offset in 0..8 {
            let attribute =
                find_flag_attribute(&flag_info_list[..], FlagValueType::Int64, offset).unwrap();
            assert_eq!(
                (attribute & FlagInfoBit::IsReadWrite as u8) != 0u8,
                baseline[offset as usize]
            );
        }
    }

    #[test]
    #[cfg(not(enable_parse_v4))]
    fn test_int64_disabled() {
        let flag_info_list = create_test_flag_info_list(1).into_bytes();
        let error = find_flag_attribute(&flag_info_list[..], FlagValueType::Int64, 3).unwrap_err();
        assert!(format!("{:?}", error).starts_with(
            "HigherStorageFileVersion(enable_parse_v4 flag is not enabled in this build"
        ));
    }
}
