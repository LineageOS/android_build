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
     * Retrieves modules by name. Returns all distinct variants found.
     */
    public List<Module> getModule(String name) throws SQLException {
        String sql = "SELECT metadata FROM modules WHERE name = ?";
        return executeQuery(sql, name);
    }

    /**
     * Retrieves modules that install a specific file.
     */
    public List<Module> getModulesByInstallPath(String installPath) throws SQLException {
        String sql = "SELECT metadata FROM modules WHERE EXISTS (" +
                     "  SELECT 1 FROM json_each(modules.metadata, '$.install_files') " +
                     "  WHERE value = ?" +
                     ")";
        return executeQuery(sql, installPath);
    }

    /**
     * Executes the SQL query and converts each row's metadata JSON into a Module proto.
     * No aggregation is performed; each row in the result set produces one Module.
     */
    private List<Module> executeQuery(String sql, String param) throws SQLException {
        List<Module> results = new ArrayList<>();
        JsonFormat.Parser parser = JsonFormat.parser().ignoringUnknownFields();

        try (PreparedStatement pstmt = connection.prepareStatement(sql)) {
            if (param != null) {
                pstmt.setString(1, param);
            }

            try (ResultSet rs = pstmt.executeQuery()) {
                while (rs.next()) {
                    String jsonStr = rs.getString("metadata");
                    Module.Builder builder = Module.newBuilder();
                    try {
                        parser.merge(jsonStr, builder);
                        results.add(builder.build());
                    } catch (Exception e) {
                        System.err.println("Error converting JSON to Protobuf: " + e.getMessage());
                    }
                }
            }
        }
        return results;
    }
}
