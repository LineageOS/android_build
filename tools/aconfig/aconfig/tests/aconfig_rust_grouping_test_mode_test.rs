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

#[test]
fn test_setter_override() {
    let mut provider =
        com_android_aconfig_test_rust_member::get_flag_provider_for_internal_testing(".");
    assert!(provider.rw_grouped_flag_a());

    provider.set_rw_grouped_flag_a(false);
    assert!(!provider.rw_grouped_flag_a());

    provider.reset_flags();
}

#[test]
fn test_reset_flags() {
    let mut provider =
        com_android_aconfig_test_rust_member::get_flag_provider_for_internal_testing(".");
    provider.set_rw_grouped_flag_a(false);
    assert!(!provider.rw_grouped_flag_a());

    provider.reset_flags();
    assert!(provider.rw_grouped_flag_a());
}
