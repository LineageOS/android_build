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
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.stream.JsonReader;

import java.io.ByteArrayInputStream;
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
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.Enumeration;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * SoongApiLoader handles the ingestion of Soong metadata (JSON/ZIP) into a SQLite database.
 */
public class Loader {

    private static final int BATCH_SIZE = 10_000;
    private final Gson gson = new Gson();

    // In-memory data holder for parsed records from one chunk
    private static class ParsedChunk {
        final List<ParsedModule> modules = new ArrayList<>();
        final List<ParsedProperty> properties = new ArrayList<>();
    }

    private static class ParsedModule {
        final String name;
        final String type;
        final String rawJson;

        ParsedModule(String name, String type, String rawJson) {
            this.name = name;
            this.type = type;
            this.rawJson = rawJson;
        }
    }

    private static class ParsedProperty {
        final int propertyTypeId;
        final int relativeModuleIndex;
        final String value;

        ParsedProperty(int propertyTypeId, int relativeModuleIndex, String value) {
            this.propertyTypeId = propertyTypeId;
            this.relativeModuleIndex = relativeModuleIndex;
            this.value = value;
        }
    }

    public void load(File inputFile, File outputDb) throws IOException, SQLException {
        if (!inputFile.exists()) {
            throw new FileNotFoundException("Input file not found: " + inputFile.getAbsolutePath());
        }

        String dbUrl = "jdbc:sqlite:" + outputDb.getAbsolutePath();
        try (Connection conn = DriverManager.getConnection(dbUrl)) {
            // 1. Optimize SQLite settings
            try (Statement stmt = conn.createStatement()) {
                stmt.execute("PRAGMA page_size = 65536");
                stmt.execute("PRAGMA journal_mode = OFF");        // No rollback journal file overhead
                stmt.execute("PRAGMA synchronous = OFF");         // No fsync() blocking during inserts
                stmt.execute("PRAGMA locking_mode = EXCLUSIVE");  // Lock exclusively for this process
                stmt.execute("PRAGMA temp_store = MEMORY");       // Sorting & temp data in RAM
                stmt.execute("PRAGMA cache_size = -2097152");     // 2GB RAM page cache
                stmt.execute("PRAGMA mmap_size = 4294967296");    // 4GB memory-mapped I/O
            }

            // 2. Initialize Schema WITHOUT secondary indexes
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
            conn.setAutoCommit(true);

            // 3. Build all secondary indexes in bulk after data is loaded
            createIndexes(conn);
        }
    }

    private void initializeDb(Connection conn) throws SQLException {
        try (Statement stmt = conn.createStatement()) {
            stmt.execute("DROP TABLE IF EXISTS modules");
            stmt.execute("CREATE TABLE modules (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, type TEXT, metadata TEXT)");

            stmt.execute("DROP TABLE IF EXISTS configs");
            stmt.execute("CREATE TABLE configs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, config TEXT)");

            stmt.execute("DROP TABLE IF EXISTS properties");
            stmt.execute("CREATE TABLE properties (id INTEGER NOT NULL, module_id INTEGER NOT NULL, value TEXT NOT NULL, PRIMARY KEY (id, value, module_id)) WITHOUT ROWID");
        }
    }

    private void createIndexes(Connection conn) throws SQLException {
        try (Statement stmt = conn.createStatement()) {
            stmt.execute("CREATE INDEX idx_name ON modules(name)");
            stmt.execute("CREATE INDEX idx_type ON modules(type)");
        }
    }

    private void processZip(Connection conn, File inputZip) throws IOException, SQLException {
        List<String> moduleEntries = new ArrayList<>();
        List<String> configEntries = new ArrayList<>();

        try (ZipFile zf = new ZipFile(inputZip)) {
            Enumeration<? extends ZipEntry> entries = zf.entries();
            while (entries.hasMoreElements()) {
                ZipEntry entry = entries.nextElement();
                String name = entry.getName().toLowerCase();
                if (!entry.isDirectory() && name.endsWith(".json")) {
                    if (name.startsWith("config-")) {
                        configEntries.add(entry.getName());
                    } else {
                        moduleEntries.add(entry.getName());
                    }
                }
            }

            if (moduleEntries.isEmpty() && configEntries.isEmpty()) {
                throw new IOException("No .json files found in " + inputZip.getName());
            }

            moduleEntries.sort(
                Comparator.comparing(
                    s -> String.format("%3s", s.substring(s.indexOf('-') + 1, s.indexOf('.')))));

            // 1. Process Configs
            for (String configEntryName : configEntries) {
                ZipEntry entry = zf.getEntry(configEntryName);
                try (InputStream is = zf.getInputStream(entry)) {
                    String content = new String(is.readAllBytes(), StandardCharsets.UTF_8);
                    parseAndInsertConfig(conn, content, configEntryName.replaceAll(".json", ""));
                }
            }

            // 2. Parallel decompression & JSON parsing across CPU cores
            int numThreads = Math.min(Runtime.getRuntime().availableProcessors(), Math.max(1, moduleEntries.size()));
            ExecutorService executor = Executors.newFixedThreadPool(numThreads);
            List<Future<ParsedChunk>> futures = new ArrayList<>();

            for (String entryName : moduleEntries) {
                ZipEntry entry = zf.getEntry(entryName);
                byte[] data;
                try (InputStream is = zf.getInputStream(entry)) {
                    data = is.readAllBytes();
                }
                futures.add(executor.submit(() -> parseChunkFromBytes(data)));
            }

            // 3. Sequential DB write pipeline from parsed in-memory chunks
            String moduleSql = "INSERT INTO modules (id, name, type, metadata) VALUES (?, ?, ?, ?)";
            String propSql = "INSERT INTO properties (id, module_id, value) VALUES (?, ?, ?)";

            int currentModuleId = 1;

            try (PreparedStatement moduleStmt = conn.prepareStatement(moduleSql);
                PreparedStatement propStmt = conn.prepareStatement(propSql)) {

                int moduleBatchCount = 0;
                int propBatchCount = 0;

                for (Future<ParsedChunk> future : futures) {
                    ParsedChunk chunk;
                    try {
                        chunk = future.get();
                    } catch (Exception e) {
                        executor.shutdownNow();
                        throw new IOException("Failed to parse JSON chunk", e);
                    }

                    int chunkBaseModuleId = currentModuleId;

                    // Write modules
                    for (ParsedModule mod : chunk.modules) {
                        moduleStmt.setInt(1, currentModuleId++);
                        moduleStmt.setString(2, mod.name);
                        moduleStmt.setString(3, mod.type);
                        moduleStmt.setString(4, mod.rawJson);
                        moduleStmt.addBatch();

                        if (++moduleBatchCount % BATCH_SIZE == 0) {
                            moduleStmt.executeBatch();
                        }
                    }

                    // Write properties
                    for (ParsedProperty prop : chunk.properties) {
                        propStmt.setInt(1, prop.propertyTypeId);
                        propStmt.setInt(2, chunkBaseModuleId + prop.relativeModuleIndex);
                        propStmt.setString(3, prop.value);
                        propStmt.addBatch();

                        if (++propBatchCount % BATCH_SIZE == 0) {
                            propStmt.executeBatch();
                        }
                    }
                }

                moduleStmt.executeBatch();
                propStmt.executeBatch();
            } finally {
                executor.shutdown();
            }
        }
    }

    private ParsedChunk parseChunkFromBytes(byte[] data) throws IOException {
        ParsedChunk chunk = new ParsedChunk();
        try (InputStreamReader isr = new InputStreamReader(new ByteArrayInputStream(data), StandardCharsets.UTF_8);
            JsonReader reader = new JsonReader(isr)) {

            reader.beginArray();
            int moduleIndex = 0;

            while (reader.hasNext()) {
                JsonObject jsonObject = gson.fromJson(reader, JsonObject.class);

                if (!jsonObject.has("name") || jsonObject.get("name").isJsonNull()) {
                    continue;
                }
                String name = jsonObject.get("name").getAsString();
                if (name.isEmpty()) {
                    continue;
                }

                String type = (jsonObject.has("type") && !jsonObject.get("type").isJsonNull())
                    ? jsonObject.get("type").getAsString() : "";
                String rawJson = gson.toJson(jsonObject);

                chunk.modules.add(new ParsedModule(name, type, rawJson));

                // Extract install_files directly
                extractProperties(chunk, jsonObject, PropertyType.INSTALL_FILES.getJsonName(), PropertyType.INSTALL_FILES.getId(), moduleIndex);
                // Extract built_files directly
                extractProperties(chunk, jsonObject, PropertyType.BUILT_FILES.getJsonName(), PropertyType.BUILT_FILES.getId(), moduleIndex);

                moduleIndex++;
            }
            reader.endArray();
        }
        return chunk;
    }

    private void extractProperties(ParsedChunk chunk, JsonObject obj, String fieldName, int typeId, int relativeIndex) {
        if (obj.has(fieldName) && !obj.get(fieldName).isJsonNull()) {
            JsonElement elem = obj.get(fieldName);
            if (elem.isJsonArray()) {
                JsonArray arr = elem.getAsJsonArray();
                for (int i = 0; i < arr.size(); i++) {
                    chunk.properties.add(new ParsedProperty(typeId, relativeIndex, arr.get(i).getAsString()));
                }
            }
        }
    }

    private void processJson(Connection conn, File inputJson) throws IOException, SQLException {
        byte[] data;
        try (FileInputStream fis = new FileInputStream(inputJson)) {
            data = fis.readAllBytes();
        }
        ParsedChunk chunk = parseChunkFromBytes(data);

        String moduleSql = "INSERT INTO modules (id, name, type, metadata) VALUES (?, ?, ?, ?)";
        String propSql = "INSERT INTO properties (id, module_id, value) VALUES (?, ?, ?)";

        int moduleId = 1;
        try (PreparedStatement moduleStmt = conn.prepareStatement(moduleSql);
            PreparedStatement propStmt = conn.prepareStatement(propSql)) {

            for (ParsedModule mod : chunk.modules) {
                moduleStmt.setInt(1, moduleId++);
                moduleStmt.setString(2, mod.name);
                moduleStmt.setString(3, mod.type);
                moduleStmt.setString(4, mod.rawJson);
                moduleStmt.addBatch();
            }
            for (ParsedProperty prop : chunk.properties) {
                propStmt.setInt(1, prop.propertyTypeId);
                propStmt.setInt(2, 1 + prop.relativeModuleIndex);
                propStmt.setString(3, prop.value);
                propStmt.addBatch();
            }
            moduleStmt.executeBatch();
            propStmt.executeBatch();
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
}
