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

package com.android.soong.api.loader;

import com.android.soong.api.common.PropertyType;
import com.google.gson.Gson;
import com.google.gson.JsonObject;
import com.google.gson.stream.JsonReader;


import java.io.File;
import java.io.FileInputStream;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;

import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.PreparedStatement;
import java.sql.SQLException;
import java.sql.Statement;
import java.util.Enumeration;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * SoongApiLoader handles the ingestion of Soong metadata (JSON/ZIP) into a SQLite database.
 */
public class Loader {


    /**
     * Executes the conversion logic: reads the input file and populates the SQLite database.
     *
     * @param inputFile The input soong_api.zip or soong_api.json file.
     * @param outputDb The output SQLite DB file.
     */
    public void load(File inputFile, File outputDb) throws IOException, SQLException {
        if (!inputFile.exists()) {
            throw new FileNotFoundException("Input file not found: " + inputFile.getAbsolutePath());
        }

        // Establish JDBC connection to an in-memory database to avoid disk I/O bottlenecks during parsing
        String memoryDbUrl = "jdbc:sqlite::memory:";
        try (Connection conn = DriverManager.getConnection(memoryDbUrl)) {
            // Apply SQLite optimization pragmas for faster memory-only operations
            try (Statement stmt = conn.createStatement()) {
                stmt.execute("PRAGMA journal_mode = OFF");
                stmt.execute("PRAGMA locking_mode = EXCLUSIVE");
                stmt.execute("PRAGMA temp_store = MEMORY");
            }

            // Initialize Schema
            initializeDb(conn);

            conn.setAutoCommit(false); // Enable transaction for performance

            String inputFileName = inputFile.getName();
            if (inputFileName.endsWith(".zip")) {
                processZip(conn, inputFile);
            } else if (inputFileName.endsWith(".json")) {
                processJson(conn, inputFile);
            } else {
                throw new IllegalArgumentException("Input file must be a .zip or .json file: " + inputFileName);
            }

            conn.commit();

            // Populate normalized properties table from metadata JSON arrays
            conn.setAutoCommit(true);
            String insertSql = "INSERT INTO properties (id, module_id, value) "
                    + "SELECT ?, m.id, j.value FROM modules m, json_each(metadata, ?) j";
            try (PreparedStatement pstmt = conn.prepareStatement(insertSql)) {
                for (PropertyType type : PropertyType.values()) {
                    pstmt.setInt(1, type.getId());
                    pstmt.setString(2, "$." + type.getJsonName());
                    pstmt.execute();
                }
            }

            // Backup the populated in-memory database to the final output file
            try (Statement stmt = conn.createStatement()) {
                stmt.execute("backup to '" + outputDb.getAbsolutePath() + "'");
            }
        }
    }

    private void initializeDb(Connection conn) throws SQLException {
        try (Statement stmt = conn.createStatement()) {
            stmt.execute("DROP TABLE IF EXISTS modules");
            stmt.execute("CREATE TABLE modules (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, type TEXT, metadata TEXT)");
            stmt.execute("CREATE INDEX idx_name ON modules(name)");
            stmt.execute("CREATE INDEX idx_type ON modules(type)");

            stmt.execute("DROP TABLE IF EXISTS configs");
            stmt.execute("CREATE TABLE configs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, config TEXT)");

            stmt.execute("DROP TABLE IF EXISTS properties");
            stmt.execute("CREATE TABLE properties (id INTEGER NOT NULL, module_id INTEGER NOT NULL, value TEXT NOT NULL)");
            stmt.execute("CREATE INDEX idx_properties_module_id ON properties(module_id)");
            stmt.execute("CREATE INDEX idx_properties_value ON properties(value)");
        }
    }

    private void processZip(Connection conn, File inputZip) throws IOException, SQLException {
        try (ZipFile zf = new ZipFile(inputZip)) {
            Enumeration<? extends ZipEntry> entries = zf.entries();
            boolean hasJsonFiles = false;

            while (entries.hasMoreElements()) {
                ZipEntry entry = entries.nextElement();

                String entryName = entry.getName().toLowerCase();
                if (!entry.isDirectory() && entryName.endsWith(".json")) {
                    hasJsonFiles = true;

                    try (InputStream is = zf.getInputStream(entry)) {
                        if (entryName.startsWith("config-")) {
                            // Configs
                            parseAndInsertConfig(conn, new String(is.readAllBytes(),StandardCharsets.UTF_8), entryName.replaceAll(".json", ""));
                        } else {
                            // Modules
                            InputStreamReader isr = new InputStreamReader(is, StandardCharsets.UTF_8);
                            parseAndInsertModule(conn, isr);
                        }
                    }
                }
            }

            if (!hasJsonFiles) {
                throw new IOException("No .json files found in " + inputZip.getName());
            }
        }
    }

    private void processJson(Connection conn, File inputJson) throws IOException, SQLException {
        try (FileInputStream fis = new FileInputStream(inputJson);
             InputStreamReader isr = new InputStreamReader(fis, StandardCharsets.UTF_8)) {
            parseAndInsertModule(conn, isr);
        }
    }

    private void parseAndInsertConfig(Connection conn, String configContent, String configName) throws SQLException {
        // Parse the config to make sure it is valid JSON format.
        Gson gson = new Gson();
        JsonObject unused = gson.fromJson(configContent, JsonObject.class);

        String sql = "INSERT INTO configs (name, config) VALUES (?, ?)";
        try (PreparedStatement pstmt = conn.prepareStatement(sql)) {
            pstmt.setString(1, configName);
            pstmt.setString(2, configContent);
            pstmt.execute();
        }
    }

    private void parseAndInsertModule(Connection conn, InputStreamReader isr) throws IOException, SQLException {
        Gson gson = new Gson();
        String sql = "INSERT INTO modules (name, type, metadata) VALUES (?, ?, ?)";

        try (JsonReader reader = new JsonReader(isr);
             PreparedStatement pstmt = conn.prepareStatement(sql)) {

            reader.beginArray(); // Start reading the JSON array [

            while (reader.hasNext()) {
                // Stream reading to minimize memory footprint.
                JsonObject jsonObject = gson.fromJson(reader, JsonObject.class);

                if (!jsonObject.has("name") || jsonObject.get("name").isJsonNull()) {
                    System.err.println("Warning: Skipping module without a name: " + gson.toJson(jsonObject));
                    continue;
                }

                String name = jsonObject.get("name").getAsString();
                if (name.isEmpty()) {
                    System.err.println("Warning: Skipping module with empty name: " + gson.toJson(jsonObject));
                    continue;
                }

                String type = "";
                if (jsonObject.has("type") && !jsonObject.get("type").isJsonNull()) {
                    type = jsonObject.get("type").getAsString();
                }

                String rawJson = gson.toJson(jsonObject);

                pstmt.setString(1, name);
                pstmt.setString(2, type);
                pstmt.setString(3, rawJson);
                pstmt.addBatch();
            }

            reader.endArray(); // End reading the JSON array ]
            pstmt.executeBatch();
        }
    }
}
