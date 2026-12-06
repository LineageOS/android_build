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

package com.android.aconfig.test.rust.member;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import android.os.flagging.AconfigStorageTestUtils;

import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.JUnit4;

import java.io.InputStream;

@RunWith(JUnit4.class)
public class AconfigJavaGroupingTest {

    private byte[] loadDataResource(String path) throws Exception {
        try (InputStream is = getClass().getClassLoader().getResourceAsStream(path)) {
            if (is == null) {
                java.nio.file.Path file = java.nio.file.Paths.get(path);
                return java.nio.file.Files.readAllBytes(file);
            }
            return is.readAllBytes();
        }
    }

    @Before
    public void setUp() throws Exception {
        byte[] packageMapBytes = loadDataResource("maps/system.package.map");
        byte[] flagMapBytes = loadDataResource("maps/system.flag.map");
        byte[] flagValBytes = loadDataResource("boot/system.val");

        AconfigStorageTestUtils.registerStorageFiles(
                "com.android.aconfig.test.rust.member", packageMapBytes, flagMapBytes, flagValBytes);
        AconfigStorageTestUtils.registerStorageFiles(
                "com.android.aconfig.test.rust.group_a", packageMapBytes, flagMapBytes, flagValBytes);
        AconfigStorageTestUtils.registerStorageFiles(
                "com.android.aconfig.test.rust.group_b", packageMapBytes, flagMapBytes, flagValBytes);
    }

    @After
    public void tearDown() {
        AconfigStorageTestUtils.reset();
    }

    @Test
    public void testFlagsStaticAccessors() {
        // Storage initial readouts for member flags grouped by group_a and group_b
        assertTrue(Flags.rwGroupedFlagA());
        assertTrue(Flags.rwGroupedFlagB());
        assertTrue(Flags.roGroupedFlagA());
        // inactive_grouped_flag should fall back to default false
        assertFalse(Flags.inactiveGroupedFlag());
    }
}
