#[cfg(not(feature = "cargo"))]
mod aconfig_storage_write_api_test {
    use aconfig_storage_file::{FlagInfoBit, FlagValueType, StorageFileType};
    use aconfig_storage_read_api::flag_info_query::find_flag_attribute;
    use aconfig_storage_read_api::flag_value_query::find_boolean_flag_value;
    #[cfg(enable_parse_v4)]
    use aconfig_storage_read_api::flag_value_query::find_int64_flag_value;
    use aconfig_storage_write_api::{
        map_mutable_storage_file, set_boolean_flag_value, set_flag_has_local_override,
        set_flag_has_server_override, set_int64_flag_value,
    };

    use std::fs::{self, File};
    use std::io::Read;
    use tempfile::NamedTempFile;

    /// Create temp file copy
    fn copy_to_temp_rw_file(file_type: StorageFileType, version: u32) -> NamedTempFile {
        let source_file = match file_type {
            StorageFileType::FlagVal => format!("data/v{version}/flag_v{version}.val"),
            StorageFileType::FlagInfo => format!("data/v{version}/flag_v{version}.info"),
            StorageFileType::PackageMap => {
                format!("data/v{version}/package_v{version}.map")
            }
            StorageFileType::FlagMap => format!("data/v{version}/flag_v{version}.map"),
        };
        let file = NamedTempFile::new().unwrap();
        fs::copy(source_file, file.path()).unwrap();
        file
    }

    /// Get boolean flag value from offset
    fn get_boolean_flag_value_at_offset(file: &str, offset: u32) -> bool {
        let mut f = File::open(file).unwrap();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        find_boolean_flag_value(&bytes, offset).unwrap()
    }

    #[cfg(enable_parse_v4)]
    /// Get int64 flag value from offset
    fn get_int64_flag_value_at_offset(file: &str, offset: u32) -> i64 {
        let mut f = File::open(file).unwrap();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        find_int64_flag_value(&bytes, offset).unwrap()
    }

    /// Get flag attribute at offset
    fn get_flag_attribute_at_offset(file: &str, value_type: FlagValueType, offset: u32) -> u8 {
        let mut f = File::open(file).unwrap();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        find_flag_attribute(&bytes, value_type, offset).unwrap()
    }

    #[test]
    /// Test to lock down flag value update api
    fn test_boolean_flag_value_update() {
        let flag_value_file = copy_to_temp_rw_file(StorageFileType::FlagVal, 1);
        let flag_value_path = flag_value_file.path().display().to_string();

        // SAFETY: The safety here is guaranteed because this test operates on a unique, private
        // temporary file, ensuring no concurrent or external writes occur to the mapped memory.
        // copy_to_temp_rw_file creates a new NamedTempFile which generates a randomized, unique
        // path, and no other test thread or external process will write to it, so the mapped file
        // is only accessed and mutated on the single thread running that specific test.
        let mut file = unsafe { map_mutable_storage_file(&flag_value_path).unwrap() };
        for i in 0..8 {
            set_boolean_flag_value(&mut file, i, true).unwrap();
            let value = get_boolean_flag_value_at_offset(&flag_value_path, i);
            assert!(value);

            set_boolean_flag_value(&mut file, i, false).unwrap();
            let value = get_boolean_flag_value_at_offset(&flag_value_path, i);
            assert!(!value);
        }
    }

    #[test]
    /// Test to lock down flag has server override update api
    fn test_set_flag_has_server_override() {
        let flag_info_file = copy_to_temp_rw_file(StorageFileType::FlagInfo, 1);
        let flag_info_path = flag_info_file.path().display().to_string();

        // SAFETY: The safety here is guaranteed because this test operates on a unique, private
        // temporary file, ensuring no concurrent or external writes occur to the mapped memory.
        // copy_to_temp_rw_file creates a new NamedTempFile which generates a randomized, unique
        // path, and no other test thread or external process will write to it, so the mapped file
        // is only accessed and mutated on the single thread running that specific test.
        let mut file = unsafe { map_mutable_storage_file(&flag_info_path).unwrap() };
        for i in 0..8 {
            set_flag_has_server_override(&mut file, FlagValueType::Boolean, i, true).unwrap();
            let attribute =
                get_flag_attribute_at_offset(&flag_info_path, FlagValueType::Boolean, i);
            assert!((attribute & (FlagInfoBit::HasServerOverride as u8)) != 0);
            set_flag_has_server_override(&mut file, FlagValueType::Boolean, i, false).unwrap();
            let attribute =
                get_flag_attribute_at_offset(&flag_info_path, FlagValueType::Boolean, i);
            assert!((attribute & (FlagInfoBit::HasServerOverride as u8)) == 0);
        }
    }

    #[test]
    /// Test to lock down flag has local override update api
    fn test_set_flag_has_local_override() {
        let flag_info_file = copy_to_temp_rw_file(StorageFileType::FlagInfo, 1);
        let flag_info_path = flag_info_file.path().display().to_string();

        // SAFETY: The safety here is guaranteed because this test operates on a unique, private
        // temporary file, ensuring no concurrent or external writes occur to the mapped memory.
        // copy_to_temp_rw_file creates a new NamedTempFile which generates a randomized, unique
        // path, and no other test thread or external process will write to it, so the mapped file
        // is only accessed and mutated on the single thread running that specific test.
        let mut file = unsafe { map_mutable_storage_file(&flag_info_path).unwrap() };
        for i in 0..8 {
            set_flag_has_local_override(&mut file, FlagValueType::Boolean, i, true).unwrap();
            let attribute =
                get_flag_attribute_at_offset(&flag_info_path, FlagValueType::Boolean, i);
            assert!((attribute & (FlagInfoBit::HasLocalOverride as u8)) != 0);
            set_flag_has_local_override(&mut file, FlagValueType::Boolean, i, false).unwrap();
            let attribute =
                get_flag_attribute_at_offset(&flag_info_path, FlagValueType::Boolean, i);
            assert!((attribute & (FlagInfoBit::HasLocalOverride as u8)) == 0);
        }
    }

    #[test]
    #[cfg(enable_parse_v4)]
    /// Test to lock down int64 flag value update api
    fn test_int64_flag_value_update() {
        let flag_value_file = copy_to_temp_rw_file(StorageFileType::FlagVal, 4);
        let flag_value_path = flag_value_file.path().display().to_string();

        // SAFETY: The safety here is guaranteed because this test operates on a unique, private
        // temporary file, ensuring no concurrent or external writes occur to the mapped memory.
        // copy_to_temp_rw_file creates a new NamedTempFile which generates a randomized, unique
        // path, and no other test thread or external process will write to it, so the mapped file
        // is only accessed and mutated on the single thread running that specific test.
        let mut file = unsafe { map_mutable_storage_file(&flag_value_path).unwrap() };
        let baseline: Vec<i64> = vec![42, 0, -100, 12345];
        for i in 0..4 {
            let original_value = baseline[i as usize];
            let new_value = original_value + 99;
            set_int64_flag_value(&mut file, i, new_value).unwrap();
            let value = get_int64_flag_value_at_offset(&flag_value_path, i);
            assert_eq!(value, new_value);

            set_int64_flag_value(&mut file, i, original_value).unwrap();
            let value = get_int64_flag_value_at_offset(&flag_value_path, i);
            assert_eq!(value, original_value);
        }
    }

    #[test]
    #[cfg(enable_parse_v4)]
    /// Test to lock down int64 flag has server override update api
    fn test_int64_set_flag_has_server_override() {
        let flag_info_file = copy_to_temp_rw_file(StorageFileType::FlagInfo, 4);
        let flag_info_path = flag_info_file.path().display().to_string();

        // SAFETY: The safety here is guaranteed because this test operates on a unique, private
        // temporary file, ensuring no concurrent or external writes occur to the mapped memory.
        // copy_to_temp_rw_file creates a new NamedTempFile which generates a randomized, unique
        // path, and no other test thread or external process will write to it, so the mapped file
        // is only accessed and mutated on the single thread running that specific test.
        let mut file = unsafe { map_mutable_storage_file(&flag_info_path).unwrap() };
        for i in 0..4 {
            set_flag_has_server_override(&mut file, FlagValueType::Int64, i, true).unwrap();
            let attribute = get_flag_attribute_at_offset(&flag_info_path, FlagValueType::Int64, i);
            assert!((attribute & (FlagInfoBit::HasServerOverride as u8)) != 0);
            set_flag_has_server_override(&mut file, FlagValueType::Int64, i, false).unwrap();
            let attribute = get_flag_attribute_at_offset(&flag_info_path, FlagValueType::Int64, i);
            assert!((attribute & (FlagInfoBit::HasServerOverride as u8)) == 0);
        }
    }

    #[test]
    #[cfg(enable_parse_v4)]
    /// Test to lock down int64 flag has local override update api
    fn test_int64_set_flag_has_local_override() {
        let flag_info_file = copy_to_temp_rw_file(StorageFileType::FlagInfo, 4);
        let flag_info_path = flag_info_file.path().display().to_string();

        // SAFETY: The safety here is guaranteed because this test operates on a unique, private
        // temporary file, ensuring no concurrent or external writes occur to the mapped memory.
        // copy_to_temp_rw_file creates a new NamedTempFile which generates a randomized, unique
        // path, and no other test thread or external process will write to it, so the mapped file
        // is only accessed and mutated on the single thread running that specific test.
        let mut file = unsafe { map_mutable_storage_file(&flag_info_path).unwrap() };
        for i in 0..4 {
            set_flag_has_local_override(&mut file, FlagValueType::Int64, i, true).unwrap();
            let attribute = get_flag_attribute_at_offset(&flag_info_path, FlagValueType::Int64, i);
            assert!((attribute & (FlagInfoBit::HasLocalOverride as u8)) != 0);
            set_flag_has_local_override(&mut file, FlagValueType::Int64, i, false).unwrap();
            let attribute = get_flag_attribute_at_offset(&flag_info_path, FlagValueType::Int64, i);
            assert!((attribute & (FlagInfoBit::HasLocalOverride as u8)) == 0);
        }
    }

    #[test]
    #[cfg(not(enable_parse_v4))]
    /// Test that int64 updates return errors when enable_parse_v4 feature flag is disabled
    fn test_int64_disabled() {
        let flag_value_file = copy_to_temp_rw_file(StorageFileType::FlagVal, 1);
        let flag_value_path = flag_value_file.path().display().to_string();

        // SAFETY: The safety here is guaranteed because this test operates on a unique, private
        // temporary file, ensuring no concurrent or external writes occur to the mapped memory.
        // copy_to_temp_rw_file creates a new NamedTempFile which generates a randomized, unique
        // path, and no other test thread or external process will write to it, so the mapped file
        // is only accessed and mutated on the single thread running that specific test.
        let mut file = unsafe { map_mutable_storage_file(&flag_value_path).unwrap() };
        let error = set_int64_flag_value(&mut file, 3, 99).unwrap_err();
        assert!(
            format!("{:?}", error)
                .starts_with("HigherStorageFileVersion(Int64 not supported for flag value files.")
        );

        let flag_info_file = copy_to_temp_rw_file(StorageFileType::FlagInfo, 1);
        let flag_info_path = flag_info_file.path().display().to_string();

        // SAFETY: The safety here is guaranteed because this test operates on a unique, private
        // temporary file, ensuring no concurrent or external writes occur to the mapped memory.
        // copy_to_temp_rw_file creates a new NamedTempFile which generates a randomized, unique
        // path, and no other test thread or external process will write to it, so the mapped file
        // is only accessed and mutated on the single thread running that specific test.
        let mut file = unsafe { map_mutable_storage_file(&flag_info_path).unwrap() };
        let error =
            set_flag_has_server_override(&mut file, FlagValueType::Int64, 3, true).unwrap_err();
        assert!(format!("{:?}", error).starts_with(
            "HigherStorageFileVersion(enable_parse_v4 flag is not enabled in this build"
        ));
    }
}
