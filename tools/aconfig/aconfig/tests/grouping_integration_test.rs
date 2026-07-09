use aconfig_protos::ProtoParsedFlags;
use anyhow::{Context, Result};
use std::fs::File;
use std::io::Read;

fn load_cache_file(filename: &str) -> Result<Option<ProtoParsedFlags>> {
    let file = match File::open(filename) {
        Ok(f) => f,
        Err(_) => {
            let mut path = std::env::current_exe().unwrap();
            path.pop();
            path.push(filename);
            match File::open(&path) {
                Ok(f) => f,
                Err(_) => {
                    return Ok(None);
                }
            }
        }
    };
    let mut file = file;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let parsed_flags =
        protobuf::Message::parse_from_bytes(&bytes).context("Failed to parse ProtoParsedFlags")?;
    Ok(Some(parsed_flags))
}

#[test]
fn test_member1_cache_composition() -> Result<()> {
    let Some(member1_flags) = load_cache_file("aconfig.test.member1.declarations.aconfig.pb")?
    else {
        return Ok(());
    };

    // Member 1 cache should contain exactly 6 flags:
    // - Its own grouped "member_flag_one" (active)
    // - Its own grouped "member_flag_inactive_group" (inactive)
    // - Its own ungrouped "regular_member_flag"
    // - The imported "the_group_flag" (active group flag)
    // - The imported "inactive_group_flag" (imported due to full package import)
    // - The imported "regular_flag_in_group_package" (imported due to full package import)
    assert_eq!(member1_flags.parsed_flag.len(), 6);

    let has_grouped_member =
        member1_flags.parsed_flag.iter().any(|f| f.name() == "member_flag_one");
    let has_inactive_grouped_member =
        member1_flags.parsed_flag.iter().any(|f| f.name() == "member_flag_inactive_group");
    let has_ungrouped_member =
        member1_flags.parsed_flag.iter().any(|f| f.name() == "regular_member_flag");
    let has_group1 = member1_flags.parsed_flag.iter().any(|f| f.name() == "the_group_flag");
    let has_inactive_group =
        member1_flags.parsed_flag.iter().any(|f| f.name() == "inactive_group_flag");
    let has_regular_group_pkg =
        member1_flags.parsed_flag.iter().any(|f| f.name() == "regular_flag_in_group_package");

    assert!(has_grouped_member, "Member 1 cache missing its grouped flag");
    assert!(has_inactive_grouped_member, "Member 1 cache missing its inactive grouped flag");
    assert!(has_ungrouped_member, "Member 1 cache missing its standard ungrouped flag");
    assert!(has_group1, "Member 1 cache missing imported group flag");
    assert!(has_inactive_group, "Member 1 cache missing inactive group flag");
    assert!(has_regular_group_pkg, "Member 1 cache missing non-group flag from group package");

    // Verify properties of the active grouped member flag
    let active_member =
        member1_flags.parsed_flag.iter().find(|f| f.name() == "member_flag_one").unwrap();
    assert!(
        active_member.group_info.as_ref().unwrap().is_group_activated(),
        "Active member should have is_group_activated true"
    );

    // Verify properties of the inactive grouped member flag
    let inactive_member = member1_flags
        .parsed_flag
        .iter()
        .find(|f| f.name() == "member_flag_inactive_group")
        .unwrap();
    assert!(
        inactive_member.group_info.as_ref().unwrap().group.is_some(),
        "Inactive member should have group declared"
    );
    assert_eq!(
        inactive_member.group_info.as_ref().unwrap().group.as_ref().unwrap().name(),
        "inactive_group_flag"
    );
    assert!(
        !inactive_member.group_info.as_ref().unwrap().is_group_activated(),
        "Inactive member should NOT have is_group_activated set"
    );

    // Verify properties of the imported group flag inside Member 1's cache
    let group_flag =
        member1_flags.parsed_flag.iter().find(|f| f.name() == "the_group_flag").unwrap();
    assert_eq!(group_flag.package(), "com.android.aconfig.test.group");
    assert_eq!(group_flag.container(), "system");
    assert_eq!(group_flag.permission(), aconfig_protos::ProtoFlagPermission::READ_ONLY);

    Ok(())
}

#[test]
fn test_member2_cache_multi_group_composition() -> Result<()> {
    let Some(member2_flags) = load_cache_file("aconfig.test.member2.declarations.aconfig.pb")?
    else {
        return Ok(());
    };

    // Expect exactly 7 flags:
    // - member_flag_two (local, grouped by Group 1)
    // - member_flag_three (local, grouped by Group 2)
    // - the_group_flag (imported from Group 1)
    // - another_group_flag (imported from Group 2)
    // - inactive_group_flag (imported from Group 1)
    // - regular_flag_in_group_package (imported from Group 1)
    // - regular_flag_in_group2_package (imported from Group 2)
    assert_eq!(member2_flags.parsed_flag.len(), 7);

    let has_member_two = member2_flags.parsed_flag.iter().any(|f| f.name() == "member_flag_two");
    let has_member_three =
        member2_flags.parsed_flag.iter().any(|f| f.name() == "member_flag_three");
    let has_group1 = member2_flags.parsed_flag.iter().any(|f| f.name() == "the_group_flag");
    let has_group2 = member2_flags.parsed_flag.iter().any(|f| f.name() == "another_group_flag");

    assert!(has_member_two, "Missing member_flag_two");
    assert!(has_member_three, "Missing member_flag_three");
    assert!(has_group1, "Missing imported group flag 1");
    assert!(has_group2, "Missing imported group flag 2");

    // Ensure regular flags from the group packages are imported
    let has_regular1 =
        member2_flags.parsed_flag.iter().any(|f| f.name() == "regular_flag_in_group_package");
    let has_regular2 =
        member2_flags.parsed_flag.iter().any(|f| f.name() == "regular_flag_in_group2_package");
    let has_inactive_group =
        member2_flags.parsed_flag.iter().any(|f| f.name() == "inactive_group_flag");
    assert!(has_regular1, "Missing regular flag from Group 1");
    assert!(has_regular2, "Missing regular flag from Group 2");
    assert!(has_inactive_group, "Missing inactive group flag from Group 1");

    Ok(())
}
