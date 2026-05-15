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

import com.android.soong.api.proto.Module;
import com.google.protobuf.util.JsonFormat;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * Data Access Object for Soong API metadata stored in SQLite.
 * This class exposes raw module variants without implicit aggregation.
 */
public class SoongApiDao {
    private final Connection connection;

    /**
     * @param connection The JDBC connection to the SQLite database.
     */
    public SoongApiDao(Connection connection) {
        this.connection = connection;
    }

    /**
     * Retrieves all modules from the database.
     * Each record in the database is returned as a distinct Module proto (raw variant).
     */
    public List<Module> getAllModules() throws SQLException {
        String sql = "SELECT metadata FROM modules";
        return executeQuery(sql, null);
    }

    /**
     * Retrieves modules by a list of names. Returns all distinct variants found.
     */
    public List<Module> getModules(List<String> names) throws SQLException {
        String placeholders = String.join(",", Collections.nCopies(names.size(), "?"));
        String sql = "SELECT metadata FROM modules WHERE name IN (" + placeholders + ")";

        return executeQuery(sql, names);
    }

    /**
     * Retrieves modules that install specific files.
     */
    public List<Module> getModulesByInstallPaths(List<String> installPaths) throws SQLException {
        String placeholders = String.join(",", Collections.nCopies(installPaths.size(), "?"));
        // Note: The raw DB JSON still uses "install_files", so we query it explicitly.
        String sql = "SELECT metadata FROM modules WHERE EXISTS (" +
                     "  SELECT 1 FROM json_each(modules.metadata, '$.install_files') " +
                     "  WHERE value IN (" + placeholders + ")" +
                     ")";

        return executeQuery(sql, installPaths);
    }

    /**
     * Retrieves modules that match specific built files.
     */
    public List<Module> getModulesByBuiltFiles(List<String> builtFiles) throws SQLException {
        String placeholders = String.join(",", Collections.nCopies(builtFiles.size(), "?"));
        String sql = "SELECT metadata FROM modules WHERE EXISTS (" +
                     "  SELECT 1 FROM json_each(modules.metadata, '$.built_files') " +
                     "  WHERE value IN (" + placeholders + ")" +
                     ")";

        return executeQuery(sql, builtFiles);
    }

    /**
     * Retrieves modules by a list of types. Returns all distinct variants found.
     */
    public List<Module> getModulesByTypes(List<String> types) throws SQLException {
        String placeholders = String.join(",", Collections.nCopies(types.size(), "?"));
        String sql = "SELECT metadata FROM modules WHERE type IN (" + placeholders + ") " +
                     "OR json_extract(metadata, '$.base_type') IN (" + placeholders + ")";

        List<String> params = new ArrayList<>(types);
        params.addAll(types);

        return executeQuery(sql, params);
    }

    /**
     * Executes the SQL query and converts each row's metadata JSON into a Module proto.
     */
    private List<Module> executeQuery(String sql, List<String> params) throws SQLException {
        List<Module> results = new ArrayList<>();
        JsonFormat.Parser parser = JsonFormat.parser().ignoringUnknownFields();

        try (PreparedStatement pstmt = connection.prepareStatement(sql)) {
            if (params != null) {
                for (int i = 0; i < params.size(); i++) {
                    pstmt.setString(i + 1, params.get(i));
                }
            }

            try (ResultSet rs = pstmt.executeQuery()) {
                while (rs.next()) {
                    String rawJsonStr = rs.getString("metadata");

                    if (rawJsonStr == null || rawJsonStr.trim().isEmpty()) {
                        throw new SQLException("Database corrupted: metadata column is null or empty.");
                    }

                    Module module = SoongApiModuleConverter.convertToProto(rawJsonStr);

                    if (module == null) {
                        throw new SQLException("Failed to convert metadata to Proto for JSON: " + rawJsonStr);
                    }
                    results.add(module);
                }
            }
        }
        return results;
    }
}
