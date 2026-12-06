/*
 * Copyright (C) 2026 The Android Open Source Project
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

use aconfig_protos::{ParsedFlagExt, ProtoFlagState, ProtoParsedFlags};
use std::collections::HashSet;

pub(crate) type FlagId = String;

pub(crate) fn extract_flags_from_cache(parsed_flags: ProtoParsedFlags) -> HashSet<FlagId> {
    parsed_flags
        .parsed_flag
        .into_iter()
        .filter(|flag| flag.state() == ProtoFlagState::ENABLED)
        .map(|flag| flag.fully_qualified_name())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconfig_protos::ProtoParsedFlag;
    use std::collections::HashSet;

    fn create_test_flag(package: &str, name: &str, state: ProtoFlagState) -> ProtoParsedFlag {
        let mut flag = ProtoParsedFlag::new();
        flag.set_package(package.to_string());
        flag.set_name(name.to_string());
        flag.set_state(state);
        flag
    }

    #[test]
    fn test_extract_flags() {
        let mut parsed_flags = ProtoParsedFlags::new();
        parsed_flags.parsed_flag.push(create_test_flag(
            "com.android",
            "enabled_flag",
            ProtoFlagState::ENABLED,
        ));
        parsed_flags.parsed_flag.push(create_test_flag(
            "com.android",
            "disabled_flag",
            ProtoFlagState::DISABLED,
        ));

        let extracted: HashSet<String> =
            extract_flags_from_cache(parsed_flags).into_iter().collect();
        let expected: HashSet<String> = HashSet::from(["com.android.enabled_flag".to_string()]);
        assert_eq!(extracted, expected);
    }
}
