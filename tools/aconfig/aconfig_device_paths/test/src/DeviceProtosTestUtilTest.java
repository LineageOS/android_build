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

package android.aconfig;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import android.aconfig.nano.Aconfig.parsed_flag;

import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.JUnit4;

import java.util.List;
import java.util.Set;

@RunWith(JUnit4.class)
public class DeviceProtosTestUtilTest {

    private static final Set<String> PLATFORM_CONTAINERS = Set.of("system", "vendor", "product");

    @Test
    public void testDeviceProtos_loadAndParseFlagProtos() throws Exception {
        List<parsed_flag> flags = DeviceProtosTestUtil.loadAndParseFlagProtos();
        int platformFlags = 0;
        int mainlineFlags = 0;
        for (parsed_flag pf : flags) {
            if (PLATFORM_CONTAINERS.contains(pf.container)) {
                platformFlags++;
            } else {
                mainlineFlags++;
            }
        }

        assertTrue(platformFlags > 3);
        assertTrue(mainlineFlags > 3);
    }

    @Test
    public void testIsContainerMatch_nullOrEmptyContainer() {
        assertTrue(DeviceProtosTestUtil.isContainerMatch(null, "/system/etc/aconfig_flags.pb"));
        assertTrue(DeviceProtosTestUtil.isContainerMatch("", "/system/etc/aconfig_flags.pb"));
    }

    @Test
    public void testIsContainerMatch_partitionPaths() {
        assertTrue(DeviceProtosTestUtil.isContainerMatch("system", "/system/etc/aconfig_flags.pb"));
        assertTrue(DeviceProtosTestUtil.isContainerMatch("vendor", "/vendor/etc/aconfig_flags.pb"));
        assertFalse(DeviceProtosTestUtil.isContainerMatch("system", "/vendor/etc/aconfig_flags.pb"));
        assertFalse(DeviceProtosTestUtil.isContainerMatch("product", "/system/etc/aconfig_flags.pb"));
    }

    @Test
    public void testIsContainerMatch_apexPaths() {
        // Exact match
        assertTrue(DeviceProtosTestUtil.isContainerMatch("com.android.adbd", "/apex/com.android.adbd/etc/aconfig_flags.pb"));
        // Normalized match: container is always the base package name (com.android.adbd),
        // but the path might contain the Google variant (com.google.android.adbd).
        assertTrue(DeviceProtosTestUtil.isContainerMatch("com.android.adbd", "/apex/com.google.android.adbd/etc/aconfig_flags.pb"));

        // Mismatch
        assertFalse(DeviceProtosTestUtil.isContainerMatch("com.android.adbd", "/apex/com.google.android.foo/etc/aconfig_flags.pb"));
        assertFalse(DeviceProtosTestUtil.isContainerMatch("com.android.adbd", "/system/etc/aconfig_flags.pb"));
    }

    @Test
    public void testIsContainerMatch_invalidPaths() {
        assertFalse(DeviceProtosTestUtil.isContainerMatch("system", "invalid_path"));
        assertFalse(DeviceProtosTestUtil.isContainerMatch("system", "/"));
        // If path split length < 3 for apex, it should return false
        assertFalse(DeviceProtosTestUtil.isContainerMatch("com.android.adbd", "/apex"));
        assertFalse(DeviceProtosTestUtil.isContainerMatch("com.android.adbd", "/apex/"));
    }
}
