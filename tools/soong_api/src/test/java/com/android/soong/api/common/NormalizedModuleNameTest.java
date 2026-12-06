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

package com.android.soong.api.common;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.JUnit4;

/**
 * Tests for {@link NormalizedModuleName}.
 */
@RunWith(JUnit4.class)
public class NormalizedModuleNameTest {

    @Test
    public void testParse_module() {
        NormalizedModuleName query = NormalizedModuleName.parse("libc");
        assertEquals(NormalizedModuleName.ModuleNameType.MODULE, query.getType());
        assertEquals("libc", query.getRawQuery());
        assertEquals("libc", query.getName());
        assertNull(query.getSegment());
    }

    @Test
    public void testParse_package() {
        NormalizedModuleName query = NormalizedModuleName.parse("//bionic/libc");
        assertEquals(NormalizedModuleName.ModuleNameType.PACKAGE, query.getType());
        assertEquals("//bionic/libc", query.getRawQuery());
        assertEquals("//bionic/libc", query.getName());
        assertNull(query.getSegment());
    }

    @Test
    public void testParse_fqnm() {
        NormalizedModuleName query = NormalizedModuleName.parse("//bionic/libc:libc");
        assertEquals(NormalizedModuleName.ModuleNameType.FQNM, query.getType());
        assertEquals("//bionic/libc:libc", query.getRawQuery());
        assertEquals("libc", query.getName());
        assertEquals("bionic/libc", query.getSegment());
    }

    @Test
    public void testParse_fqpm() {
        NormalizedModuleName query = NormalizedModuleName.parse("bionic/libc:libc");
        assertEquals(NormalizedModuleName.ModuleNameType.FQPM, query.getType());
        assertEquals("bionic/libc:libc", query.getRawQuery());
        assertEquals("libc", query.getName());
        assertEquals("bionic/libc", query.getSegment());
    }

    @Test
    public void testParse_invalid_startingWithColon() {
        try {
            NormalizedModuleName.parse(":libc");
            fail("Should have thrown IllegalArgumentException for starting with colon");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("Invalid query pattern"));
        }
    }

    @Test
    public void testParse_invalid_startingWithSingleSlash() {
        try {
            NormalizedModuleName.parse("/bionic/libc");
            fail("Should have thrown IllegalArgumentException for starting with single slash");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("Invalid query pattern"));
        }
    }

    @Test
    public void testParse_invalid_startingWithThreeSlashes() {
        try {
            NormalizedModuleName.parse("///bionic/libc");
            fail("Should have thrown IllegalArgumentException for starting with three slashes");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("Invalid query pattern"));
        }
    }

    @Test
    public void testParse_invalid_startingWithFiveSlashes() {
        try {
            NormalizedModuleName.parse("/////bionic/libc");
            fail("Should have thrown IllegalArgumentException for starting with five slashes");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("Invalid query pattern"));
        }
    }

    @Test
    public void testParse_invalid_nullQuery() {
        try {
            NormalizedModuleName.parse(null);
            fail("Should have thrown IllegalArgumentException for null query");
        } catch (IllegalArgumentException e) {
            assertEquals("Query name cannot be null.", e.getMessage());
        }
    }
}
