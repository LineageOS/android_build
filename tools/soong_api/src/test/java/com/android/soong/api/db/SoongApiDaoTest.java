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

import static org.junit.Assert.*;

import com.android.soong.api.proto.Module;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.JUnit4;

import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.Statement;
import java.util.List;

/**
 * Tests for {@link SoongApiDao}.
 */
@RunWith(JUnit4.class)
public class SoongApiDaoTest {

    private Connection connection;
    private SoongApiDao dao;

    @Before
    public void setUp() throws Exception {
        connection = DriverManager.getConnection("jdbc:sqlite::memory:");

        try (Statement stmt = connection.createStatement()) {
            stmt.execute("CREATE TABLE modules (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, type TEXT, metadata TEXT)");
            stmt.execute("CREATE INDEX idx_name ON modules(name)");
            stmt.execute("CREATE INDEX idx_type ON modules(type)");

            // --- Dataset Setup ---
            // 1. libfoo: 2 Variants (Same Path)
            insertModule(stmt, "libfoo", "cc_library",
                "{ \"name\": \"libfoo\", \"type\": \"cc_library\", \"path\": \"src/foo\", \"install_files\": [\"/lib64/libfoo.so\"] }");
            insertModule(stmt, "libfoo", "cc_library",
                "{ \"name\": \"libfoo\", \"type\": \"cc_library\", \"path\": \"src/foo\", \"install_files\":[\"/lib/libfoo.so\"] }");

            // 2. Videos: 2 Distinct Definitions (Different Path)
            insertModule(stmt, "Videos", "android_app",
                "{ \"name\": \"Videos\", \"type\": \"android_app\", \"path\": \"vendor/mobile\", \"install_files\":[\"/app/Videos.apk\"] }");
            insertModule(stmt, "Videos", "android_app",
                "{ \"name\": \"Videos\", \"type\": \"android_app\", \"path\": \"vendor/old\", \"install_files\":[] }");

            // 3. Simple Module
            insertModule(stmt, "bar", "java_library",
                "{ \"name\": \"bar\", \"type\": \"java_library\", \"path\": \"src/bar\", \"install_files\":[] }");
        }

        dao = new SoongApiDao(connection);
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

    @Test
    public void testGetAllModules_returnsAllRawVariants() throws Exception {
        List<Module> allModules = dao.getAllModules();
        // Expect 5 raw rows since no aggregation is performed in the DAO.
        assertEquals("Should return all 5 raw records from the database", 5, allModules.size());
    }

    @Test
    public void testGetModule_returnsAllVariants() throws Exception {
        List<Module> modules = dao.getModule("libfoo");
        // Expect 2 distinct variants for the same name.
        assertEquals(2, modules.size());
        assertEquals("libfoo", modules.get(0).getName());
        assertEquals("libfoo", modules.get(1).getName());
    }

    @Test
    public void testGetModulesByInstallPath_returnsCorrectModule() throws Exception {
        List<Module> modules = dao.getModulesByInstallPath("/lib64/libfoo.so");
        assertEquals(1, modules.size());
        assertEquals("libfoo", modules.get(0).getName());
    }
}
