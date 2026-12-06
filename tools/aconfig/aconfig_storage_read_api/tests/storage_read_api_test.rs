mod aconfig_storage_rust_test {
    use aconfig_storage_file::{FlagInfoBit, FlagValueType, StorageFileType, StoredFlagType};
    #[cfg(enable_parse_v4)]
    use aconfig_storage_read_api::get_int64_flag_value;
    use aconfig_storage_read_api::{
        PackageReadContext, get_boolean_flag_value, get_flag_attribute, get_flag_read_context,
        get_package_read_context, get_storage_file_version, mapped_file::get_mapped_file,
    };
    use rand::prelude::*;
    use std::fs;

    fn get_data_file_path(path: &str) -> String {
        let base_dir = if cfg!(feature = "cargo") { "../aconfig_storage_file/tests" } else { "." };
        format!("{base_dir}/{path}")
    }

    fn create_test_storage_files(version: u32) -> String {
        let mut rng = rand::rng();
        let number: u32 = rng.random();
        let storage_dir = String::from("/tmp/") + &number.to_string();
        if std::fs::metadata(&storage_dir).is_ok() {
            fs::remove_dir_all(&storage_dir).unwrap();
        }
        let maps_dir = storage_dir.clone() + "/maps";
        let boot_dir = storage_dir.clone() + "/boot";
        fs::create_dir(&storage_dir).unwrap();
        fs::create_dir(maps_dir).unwrap();
        fs::create_dir(boot_dir).unwrap();

        let package_map = storage_dir.clone() + "/maps/mockup.package.map";
        let flag_map = storage_dir.clone() + "/maps/mockup.flag.map";
        let flag_val = storage_dir.clone() + "/boot/mockup.val";
        let flag_info = storage_dir.clone() + "/boot/mockup.info";

        fs::copy(
            get_data_file_path(&format!("data/v{version}/package_v{version}.map")),
            package_map,
        )
        .unwrap();
        fs::copy(get_data_file_path(&format!("data/v{version}/flag_v{version}.map")), flag_map)
            .unwrap();
        fs::copy(get_data_file_path(&format!("data/v{version}/flag_v{version}.val")), flag_val)
            .unwrap();
        fs::copy(get_data_file_path(&format!("data/v{version}/flag_v{version}.info")), flag_info)
            .unwrap();

        storage_dir
    }

    #[test]
    fn test_unavailable_storage() {
        let storage_dir = create_test_storage_files(1);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let err = unsafe {
            get_mapped_file(&storage_dir, "vendor", StorageFileType::PackageMap).unwrap_err()
        };
        assert!(format!("{err:?}").starts_with(&format!(
            "StorageFileNotFound(storage file {}/maps/vendor.package.map does not exist",
            storage_dir
        )));
    }

    #[test]
    fn test_package_context_query() {
        let storage_dir = create_test_storage_files(1);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let package_mapped_file = unsafe {
            get_mapped_file(&storage_dir, "mockup", StorageFileType::PackageMap).unwrap()
        };

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_1")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 0,
            boolean_start_index: 0,
            int_start_index: 0,
            fingerprint: 0,
        };
        assert_eq!(package_context, expected_package_context);

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_2")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 1,
            boolean_start_index: 3,
            int_start_index: 0,
            fingerprint: 0,
        };
        assert_eq!(package_context, expected_package_context);

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_4")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 2,
            boolean_start_index: 6,
            int_start_index: 0,
            fingerprint: 0,
        };
        assert_eq!(package_context, expected_package_context);
    }

    #[test]
    fn test_package_context_query_with_fingerprint() {
        let storage_dir = create_test_storage_files(2);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let package_mapped_file = unsafe {
            get_mapped_file(&storage_dir, "mockup", StorageFileType::PackageMap).unwrap()
        };

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_1")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 0,
            boolean_start_index: 0,
            int_start_index: 0,
            fingerprint: 15248948510590158086u64,
        };
        assert_eq!(package_context, expected_package_context);

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_2")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 1,
            boolean_start_index: 3,
            int_start_index: 0,
            fingerprint: 4431940502274857964u64,
        };
        assert_eq!(package_context, expected_package_context);

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_4")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 2,
            boolean_start_index: 6,
            int_start_index: 0,
            fingerprint: 16233229917711622375u64,
        };
        assert_eq!(package_context, expected_package_context);
    }

    #[cfg(enable_parse_v4)]
    #[test]
    fn test_package_context_query_v4() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let package_mapped_file = unsafe {
            get_mapped_file(&storage_dir, "mockup", StorageFileType::PackageMap).unwrap()
        };

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_1")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 0,
            boolean_start_index: 0,
            int_start_index: 0,
            fingerprint: 15248948510590158086u64,
        };
        assert_eq!(package_context, expected_package_context);

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_2")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 1,
            boolean_start_index: 3,
            int_start_index: 0,
            fingerprint: 16866824318612615213u64,
        };
        assert_eq!(package_context, expected_package_context);

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_4")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 2,
            boolean_start_index: 6,
            int_start_index: 1,
            fingerprint: 2866845680295358604u64,
        };
        assert_eq!(package_context, expected_package_context);

        let package_context =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_int")
                .unwrap()
                .unwrap();
        let expected_package_context = PackageReadContext {
            package_id: 3,
            boolean_start_index: 8,
            int_start_index: 2,
            fingerprint: 1285075473159618136u64,
        };
        assert_eq!(package_context, expected_package_context);
    }

    #[test]
    fn test_none_exist_package_context_query() {
        let storage_dir = create_test_storage_files(1);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let package_mapped_file = unsafe {
            get_mapped_file(&storage_dir, "mockup", StorageFileType::PackageMap).unwrap()
        };

        let package_context_option =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_3")
                .unwrap();
        assert_eq!(package_context_option, None);
    }

    #[test]
    fn test_flag_context_query() {
        let storage_dir = create_test_storage_files(1);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_mapped_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagMap).unwrap() };

        let baseline = vec![
            (0, "enabled_ro", StoredFlagType::ReadOnlyBoolean, 1u16),
            (0, "enabled_rw", StoredFlagType::ReadWriteBoolean, 2u16),
            (2, "enabled_rw", StoredFlagType::ReadWriteBoolean, 1u16),
            (1, "disabled_rw", StoredFlagType::ReadWriteBoolean, 0u16),
            (1, "enabled_fixed_ro", StoredFlagType::FixedReadOnlyBoolean, 1u16),
            (1, "enabled_ro", StoredFlagType::ReadOnlyBoolean, 2u16),
            (2, "enabled_fixed_ro", StoredFlagType::FixedReadOnlyBoolean, 0u16),
            (0, "disabled_rw", StoredFlagType::ReadWriteBoolean, 0u16),
        ];
        for (package_id, flag_name, flag_type, flag_index) in baseline.into_iter() {
            let flag_context =
                get_flag_read_context(&flag_mapped_file, package_id, flag_name).unwrap().unwrap();
            assert_eq!(flag_context.flag_type, flag_type);
            assert_eq!(flag_context.flag_index, flag_index);
        }
    }

    #[cfg(enable_parse_v4)]
    #[test]
    fn test_flag_context_query_v4() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_mapped_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagMap).unwrap() };

        let baseline = vec![
            (0, "disabled_rw", StoredFlagType::ReadWriteBoolean, 0u16),
            (2, "fixed_ro_int", StoredFlagType::FixedReadOnlyInt64, 0u16),
            (1, "enabled_fixed_ro", StoredFlagType::FixedReadOnlyBoolean, 1u16),
            (3, "ro_int", StoredFlagType::ReadOnlyInt64, 0u16),
            (0, "enabled_rw", StoredFlagType::ReadWriteBoolean, 2u16),
            (1, "enabled_ro", StoredFlagType::ReadOnlyBoolean, 2u16),
            (1, "rw_int", StoredFlagType::ReadWriteInt64, 0u16),
            (2, "enabled_fixed_ro", StoredFlagType::FixedReadOnlyBoolean, 0u16),
            (0, "enabled_ro", StoredFlagType::ReadOnlyBoolean, 1u16),
            (2, "enabled_rw", StoredFlagType::ReadWriteBoolean, 1u16),
            (3, "rw_int", StoredFlagType::ReadWriteInt64, 1u16),
            (1, "disabled_rw", StoredFlagType::ReadWriteBoolean, 0u16),
        ];
        for (package_id, flag_name, flag_type, flag_index) in baseline.into_iter() {
            let flag_context =
                get_flag_read_context(&flag_mapped_file, package_id, flag_name).unwrap().unwrap();
            assert_eq!(flag_context.flag_type, flag_type);
            assert_eq!(flag_context.flag_index, flag_index);
        }
    }

    #[test]
    fn test_none_exist_flag_context_query() {
        let storage_dir = create_test_storage_files(1);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_mapped_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagMap).unwrap() };
        let flag_context_option =
            get_flag_read_context(&flag_mapped_file, 0, "none_exist").unwrap();
        assert_eq!(flag_context_option, None);

        let flag_context_option =
            get_flag_read_context(&flag_mapped_file, 3, "enabled_ro").unwrap();
        assert_eq!(flag_context_option, None);
    }

    #[cfg(not(enable_parse_v4))]
    #[test]
    fn test_package_context_query_v4_disabled() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let package_mapped_file = unsafe {
            get_mapped_file(&storage_dir, "mockup", StorageFileType::PackageMap).unwrap()
        };
        let err =
            get_package_read_context(&package_mapped_file, "com.android.aconfig.storage.test_1")
                .unwrap_err();
        assert!(format!("{err:?}").starts_with(
            "HigherStorageFileVersion(Cannot read storage file with a higher version of 4 with lib version 3"
        ));
    }

    #[cfg(not(enable_parse_v4))]
    #[test]
    fn test_flag_context_query_v4_disabled() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_mapped_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagMap).unwrap() };
        let err = get_flag_read_context(&flag_mapped_file, 0, "disabled_rw").unwrap_err();
        assert!(format!("{err:?}").starts_with(
            "HigherStorageFileVersion(Cannot read storage file with a higher version of 4 with lib version 3"
        ));
    }

    #[test]
    fn test_boolean_flag_value_query() {
        let storage_dir = create_test_storage_files(1);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_value_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagVal).unwrap() };
        let baseline: Vec<bool> = vec![false, true, true, false, true, true, true, true];
        for (offset, expected_value) in baseline.into_iter().enumerate() {
            let flag_value = get_boolean_flag_value(&flag_value_file, offset as u32).unwrap();
            assert_eq!(flag_value, expected_value);
        }
    }

    #[test]
    fn test_invalid_boolean_flag_value_query() {
        let storage_dir = create_test_storage_files(1);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_value_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagVal).unwrap() };
        let err = get_boolean_flag_value(&flag_value_file, 8u32).unwrap_err();
        assert!(format!("{err:?}").starts_with(
            "InvalidStorageFileOffset(Flag value offset goes beyond the end of the file."
        ));
    }

    #[cfg(enable_parse_v4)]
    #[test]
    fn test_int_flag_value_query_v4() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_value_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagVal).unwrap() };
        let baseline: Vec<i64> = vec![42, 0, -100, 12345];
        for (offset, expected_value) in baseline.into_iter().enumerate() {
            let flag_value = get_int64_flag_value(&flag_value_file, offset as u32).unwrap();
            assert_eq!(flag_value, expected_value);
        }
    }

    #[cfg(enable_parse_v4)]
    #[test]
    fn test_invalid_int_flag_value_query_v4() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_value_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagVal).unwrap() };
        let err = get_int64_flag_value(&flag_value_file, 4u32).unwrap_err();
        assert!(format!("{err:?}").starts_with(
            "InvalidStorageFileOffset(Flag value offset goes beyond the end of the file."
        ));
    }

    #[cfg(not(enable_parse_v4))]
    #[test]
    fn test_flag_value_query_v4_disabled() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_value_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagVal).unwrap() };
        let err = get_boolean_flag_value(&flag_value_file, 0).unwrap_err();
        assert!(format!("{err:?}").starts_with(
            "HigherStorageFileVersion(Cannot read storage file with a higher version of 4 with lib version 3"
        ));
    }

    #[test]
    fn test_flag_info_query() {
        let storage_dir = create_test_storage_files(1);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_info_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagInfo).unwrap() };
        let is_rw: Vec<bool> = vec![true, false, true, true, false, false, false, true];
        for (offset, expected_value) in is_rw.into_iter().enumerate() {
            let attribute =
                get_flag_attribute(&flag_info_file, FlagValueType::Boolean, offset as u32).unwrap();
            assert!((attribute & FlagInfoBit::HasServerOverride as u8) == 0u8);
            assert_eq!((attribute & FlagInfoBit::IsReadWrite as u8) != 0u8, expected_value);
            assert!((attribute & FlagInfoBit::HasLocalOverride as u8) == 0u8);
        }
    }

    #[test]
    fn test_invalid_boolean_flag_info_query() {
        let storage_dir = create_test_storage_files(1);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_info_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagInfo).unwrap() };
        let err = get_flag_attribute(&flag_info_file, FlagValueType::Boolean, 8u32).unwrap_err();
        assert!(format!("{err:?}").starts_with(
            "InvalidStorageFileOffset(Flag info offset goes beyond the end of the file."
        ));
    }

    #[cfg(enable_parse_v4)]
    #[test]
    fn test_flag_info_query_v4() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_info_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagInfo).unwrap() };
        let is_rw: Vec<bool> = vec![true, false, false, true];
        for (offset, expected_value) in is_rw.into_iter().enumerate() {
            let attribute =
                get_flag_attribute(&flag_info_file, FlagValueType::Int64, offset as u32).unwrap();
            assert!((attribute & FlagInfoBit::HasServerOverride as u8) == 0u8);
            assert_eq!((attribute & FlagInfoBit::IsReadWrite as u8) != 0u8, expected_value);
            assert!((attribute & FlagInfoBit::HasLocalOverride as u8) == 0u8);
        }
    }

    #[cfg(enable_parse_v4)]
    #[test]
    fn test_invalid_int_flag_info_query_v4() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_info_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagInfo).unwrap() };
        let err = get_flag_attribute(&flag_info_file, FlagValueType::Int64, 4u32).unwrap_err();
        assert!(format!("{err:?}").starts_with(
            "InvalidStorageFileOffset(Flag info offset goes beyond the end of the file."
        ));
    }

    #[cfg(not(enable_parse_v4))]
    #[test]
    fn test_flag_info_query_v4_disabled() {
        let storage_dir = create_test_storage_files(4);
        // SAFETY:
        // The safety here is ensured as the test process will not write to temp storage file
        let flag_info_file =
            unsafe { get_mapped_file(&storage_dir, "mockup", StorageFileType::FlagInfo).unwrap() };
        let err = get_flag_attribute(&flag_info_file, FlagValueType::Boolean, 0).unwrap_err();
        assert!(format!("{err:?}").starts_with(
            "HigherStorageFileVersion(Cannot read storage file with a higher version of 4 with lib version 3"
        ));
    }

    #[test]
    fn test_storage_version_query_v1() {
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v1/package_v1.map")).unwrap(),
            1
        );
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v1/flag_v1.map")).unwrap(),
            1
        );
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v1/flag_v1.val")).unwrap(),
            1
        );
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v1/flag_v1.info")).unwrap(),
            1
        );
    }

    #[test]
    fn test_storage_version_query_v2() {
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v2/package_v2.map")).unwrap(),
            2
        );
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v2/flag_v2.map")).unwrap(),
            2
        );
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v2/flag_v2.val")).unwrap(),
            2
        );
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v2/flag_v2.info")).unwrap(),
            2
        );
    }

    #[test]
    fn test_storage_version_query_v4() {
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v4/package_v4.map")).unwrap(),
            4
        );
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v4/flag_v4.map")).unwrap(),
            4
        );
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v4/flag_v4.val")).unwrap(),
            4
        );
        assert_eq!(
            get_storage_file_version(&get_data_file_path("data/v4/flag_v4.info")).unwrap(),
            4
        );
    }
}
