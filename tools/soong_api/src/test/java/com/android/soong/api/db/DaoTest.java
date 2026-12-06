/*
 * Copyright (C) 2025 The Android Open Source Project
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

package com.android.soong.api.db;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import com.android.soong.api.common.NormalizedModuleName;
import com.android.soong.api.common.PropertyType;
import com.android.soong.api.proto.Module;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.JUnit4;

import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.Statement;
import java.util.Arrays;
import java.util.List;

/**
 * Tests for {@link Dao}.
 */
@RunWith(JUnit4.class)
public class DaoTest {

    private static final String TEST_BUILD_ID = "test_build_id";
    private static final String TEST_TARGET = "test_target";

    private Connection connection;
    private Dao dao;

    @Before
    public void setUp() throws Exception {
        connection = DriverManager.getConnection("jdbc:sqlite:file:testdb?mode=memory&cache=shared");

        try (Statement stmt = connection.createStatement()) {
            stmt.execute("CREATE TABLE modules (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, type TEXT, metadata TEXT)");
            // 1. libfoo
            insertModule(stmt, "libfoo", "cc_library",
                "{ \"name\": \"libfoo\", \"type\": \"cc_library\", \"path\": \"src/foo\", \"install_files\": [\"/lib64/libfoo.so\"], \"built_files\": [\"out/soong/.intermediates/libfoo.cil\"] }");
            insertModule(stmt, "libfoo", "cc_library",
                "{ \"name\": \"libfoo\", \"type\": \"cc_library\", \"path\": \"src/foo\", \"install_files\":[\"/lib/libfoo.so\"] }");

            // 2. Videos
            insertModule(stmt, "Videos", "android_app",
                "{ \"name\": \"Videos\", \"type\": \"android_app\", \"path\": \"vendor/mobile\", \"install_files\": [\"/app/Videos.apk\"], \"built_files\": [\"out/soong/.intermediates/Videos.cil\"] }");

            // 3. bar
            insertModule(stmt, "bar", "java_library",
                "{ \"name\": \"bar\", \"type\": \"java_library\", \"path\": \"src/bar\", \"install_files\":[] }");

            // 4. libfoo under a different path to test module path filtering
            insertModule(stmt, "libfoo", "cc_library",
                "{ \"name\": \"libfoo\", \"type\": \"cc_library\", \"path\": \"src/other_foo\", \"install_files\":[\"/other/libfoo.so\"] }");

            // 5. package module for testing package lookup
            insertModule(stmt, "//src/bar", "package",
                "{ \"name\": \"//src/bar\", \"type\": \"package\", \"package_default_applicable_licenses\": [\"my_license\"] }");

            // 6. Module with namespace to test FQNM
            insertModule(stmt, "my_ns_module", "cc_binary",
                "{ \"name\": \"my_ns_module\", \"type\": \"cc_binary\", \"path\": \"src/ns_mod\", \"namespace\": \"my/namespace\" }");

            // Populate properties table for testing
            stmt.execute("CREATE TABLE properties (id INTEGER NOT NULL, module_id INTEGER NOT NULL, value TEXT NOT NULL)");
            stmt.execute("CREATE INDEX idx_properties_module_id ON properties(module_id)");
            stmt.execute("CREATE INDEX idx_properties_value ON properties(value)");

            stmt.execute("INSERT INTO properties (id, module_id, value) SELECT " + PropertyType.INSTALL_FILES.getId() + ", m.id, j.value FROM modules m, json_each(metadata, '$.install_files') j");
            stmt.execute("INSERT INTO properties (id, module_id, value) SELECT " + PropertyType.BUILT_FILES.getId() + ", m.id, j.value FROM modules m, json_each(metadata, '$.built_files') j");
        }

        dao = new SQLiteDao("file:testdb?mode=memory&cache=shared", true);
    }

    @After
    public void tearDown() throws Exception {
        if (connection != null) {
            connection.close();
        }
    }

    private void insertModule(Statement stmt, String name, String type, String json) throws Exception {
        String sql = String.format("INSERT INTO modules (name, type, metadata) VALUES ('%s', '%s', '%s')", name, type, json);
        stmt.execute(sql);
    }

    private List<NormalizedModuleName> parseQueries(String... names) {
        return Arrays.stream(names)
                     .map(NormalizedModuleName::parse)
                     .collect(java.util.stream.Collectors.toList());
    }

    @Test
    public void testGetModules_batchQuery() throws Exception {
        // Query multiple modules
        List<Module> modules = dao.getModules(TEST_BUILD_ID, TEST_TARGET, parseQueries("libfoo", "bar"));

        // Expected: 3 for libfoo, 1 for bar
        assertEquals(4, modules.size());

        // Verify singular mapping works (getInstallFileList instead of getInstallFilesList)
        Module libfooVariant1 = modules.stream().filter(m -> m.getInstallFilesList().contains("/lib64/libfoo.so")).findFirst().orElse(null);
        assertNotNull("Should map 'install_files' to singular proto property", libfooVariant1);
    }

    @Test
    public void testGetModules_fqpmQuery() throws Exception {
        // Query by FQPM: path:module (Rule 3)
        List<Module> fqModules = dao.getModules(TEST_BUILD_ID, TEST_TARGET, parseQueries("src/foo:libfoo"));

        // Expected: only the 2 variants of libfoo residing under "src/foo" path
        assertEquals(2, fqModules.size());
        assertTrue(fqModules.stream().allMatch(m -> m.getPath().equals("src/foo")));

        // Query by standard name without package path
        List<Module> allModules = dao.getModules(TEST_BUILD_ID, TEST_TARGET, parseQueries("libfoo"));

        // Expected: all 3 variants across both "src/foo" and "src/other_foo" paths
        assertEquals(3, allModules.size());
    }

    @Test
    public void testGetModules_fqnmQuery() throws Exception {
        // Query by FQNM: //namespace:module (Rule 4)
        List<Module> fqnmModules = dao.getModules(TEST_BUILD_ID, TEST_TARGET, parseQueries("//my/namespace:my_ns_module"));

        assertEquals(1, fqnmModules.size());
        assertEquals("my_ns_module", fqnmModules.get(0).getName());
        assertEquals("my/namespace", fqnmModules.get(0).getSoongNamespace());
    }

    @Test
    public void testGetModules_packageQuery() throws Exception {
        // Query by package name: //src/bar (Rule 2)
        List<Module> pkgModules = dao.getModules(TEST_BUILD_ID, TEST_TARGET, parseQueries("//src/bar"));

        assertEquals(1, pkgModules.size());
        assertEquals("//src/bar", pkgModules.get(0).getName());
        assertEquals("package", pkgModules.get(0).getType());
    }

    @Test
    public void testGetModules_invalidQueryThrowsException() {
        // Query starting with slash (but not double-slash)
        try {
            NormalizedModuleName.parse("/src/foo:libfoo");
            fail("Should have thrown IllegalArgumentException for query starting with single /");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("Invalid query pattern"));
        }

        // Query starting with colon
        try {
            NormalizedModuleName.parse(":libfoo");
            fail("Should have thrown IllegalArgumentException for query starting with :");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("Invalid query pattern"));
        }
    }

    @Test
    public void testGetModulesByInstallPaths_batchQuery() throws Exception {
        List<Module> modules = dao.getModulesByInstallPaths(TEST_BUILD_ID, TEST_TARGET, Arrays.asList("/lib64/libfoo.so", "/app/Videos.apk"));
        assertEquals(2, modules.size());

        boolean hasLibFoo = modules.stream().anyMatch(m -> m.getName().equals("libfoo"));
        boolean hasVideos = modules.stream().anyMatch(m -> m.getName().equals("Videos"));

        assertTrue(hasLibFoo);
        assertTrue(hasVideos);
    }

    @Test
    public void testGetModulesByBuiltFiles_batchQuery() throws Exception {
        List<Module> modules = dao.getModulesByBuiltFiles(TEST_BUILD_ID, TEST_TARGET, Arrays.asList("out/soong/.intermediates/libfoo.cil", "out/soong/.intermediates/Videos.cil"));
        assertEquals(2, modules.size());

        boolean hasLibFoo = modules.stream().anyMatch(m -> m.getName().equals("libfoo"));
        boolean hasVideos = modules.stream().anyMatch(m -> m.getName().equals("Videos"));

        assertTrue(hasLibFoo);
        assertTrue(hasVideos);
    }

    @Test
    public void testGetModulesByTypes_batchQuery() throws Exception {
        List<Module> modules = dao.getModulesByTypes(TEST_BUILD_ID, TEST_TARGET, Arrays.asList("cc_library", "java_library"));
        assertEquals(4, modules.size()); // 3 libfoo (cc_library) + 1 bar (java_library)

        boolean hasLibFoo = modules.stream().anyMatch(m -> m.getName().equals("libfoo"));
        boolean hasBar = modules.stream().anyMatch(m -> m.getName().equals("bar"));

        assertTrue(hasLibFoo);
        assertTrue(hasBar);
    }

    @Test
    public void testGetAllModules() throws Exception {
        // Verifies that getAllModules retrieves all records from the database
        List<Module> modules = dao.getAllModules(TEST_BUILD_ID, TEST_TARGET);

        // Expected: 7 modules inserted in setUp (3 variants of libfoo, 1 Videos, 1 bar, 1 package, 1 my_ns_module)
        assertEquals(7, modules.size());

        // Verify that all distinct module names are present in the result
        assertContainsModule(modules, "libfoo");
        assertContainsModule(modules, "Videos");
        assertContainsModule(modules, "bar");
        assertContainsModule(modules, "//src/bar");
        assertContainsModule(modules, "my_ns_module");
    }

    @Test
    public void testGetModulesByIds_batchQuery() throws Exception {
        // First get some modules to find their auto-assigned IDs
        List<Module> allModules = dao.getAllModules(TEST_BUILD_ID, TEST_TARGET);
        assertTrue(allModules.size() >= 2);

        // Let's get the IDs of the first two modules
        String id1 = allModules.get(0).getId();
        String id2 = allModules.get(1).getId();

        List<Module> modules = dao.getModulesByIds(TEST_BUILD_ID, TEST_TARGET, Arrays.asList(id1, id2));
        assertEquals(2, modules.size());

        assertEquals(id1, modules.get(0).getId());
        assertEquals(id2, modules.get(1).getId());
    }

    private void assertContainsModule(List<Module> modules, String expectedName) {
        boolean found = modules.stream().anyMatch(m -> m.getName().equals(expectedName));
        assertTrue("Result should contain '" + expectedName + "'", found);
    }
}
