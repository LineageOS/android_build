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

import com.android.soong.api.common.NormalizedModuleName;
import com.android.soong.api.common.PropertyType;
import com.android.soong.api.common.ModuleConverter;
import com.android.soong.api.proto.Config;
import com.android.soong.api.proto.Module;

import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * SQLite implementation of the SoongApiDao.
 * This class exposes raw module variants without implicit aggregation.
 */
public class SQLiteDao implements Dao {
    private final String dbUrl;

    /**
     * @param dbPath The file path of the SQLite database.
     */
    public SQLiteDao(String dbPath) {
        this(dbPath, false);
    }

    public SQLiteDao(String dbPath, boolean forTest) {
        if (forTest) {
            this.dbUrl = "jdbc:sqlite:" + dbPath;
        } else {
            this.dbUrl = "jdbc:sqlite:file:" + dbPath + "?mode=ro";
        }
    }

    /**
     * Retrieves all modules from the database.
     */
    @Override
    public List<Module> getAllModules(String buildId, String target) throws SQLException {
        String sql = "SELECT id, metadata FROM modules";
        return executeQuery(sql, null);
    }

    /**
     * Retrieves modules by a list of parsed and validated query objects. Returns all distinct variants found.
     */
    @Override
    public List<Module> getModules(String buildId, String target, List<NormalizedModuleName> queries) throws SQLException {
        if (queries.isEmpty()) {
            return Collections.emptyList();
        }
        StringBuilder sqlBuilder = new StringBuilder("SELECT id, metadata FROM modules WHERE ");
        List<String> params = new ArrayList<>();
        for (int i = 0; i < queries.size(); i++) {
            if (i > 0) {
                sqlBuilder.append(" OR ");
            }
            NormalizedModuleName query = queries.get(i);

            switch (query.getType()) {
                case MODULE:
                case PACKAGE:
                    sqlBuilder.append("(name = ?)");
                    params.add(query.getName());
                    break;

                case FQNM:
                case FQPM:
                    String namespaceOrPathField = (query.getType() == NormalizedModuleName.ModuleNameType.FQNM) ? "$.namespace" : "$.path";

                    sqlBuilder.append("(name = ? AND json_extract(metadata, '")
                              .append(namespaceOrPathField)
                              .append("') = ?)");
                    params.add(query.getName());
                    params.add(query.getSegment());
                    break;
            }
        }

        return executeQuery(sqlBuilder.toString(), params);
    }

    /**
     * Retrieves modules that install specific files.
     */
    @Override
    public List<Module> getModulesByInstallPaths(String buildId, String target, List<String> installPaths) throws SQLException {
        String placeholders = String.join(",", Collections.nCopies(installPaths.size(), "?"));
        String sql = "SELECT id, metadata FROM modules WHERE id IN (" +
                     "  SELECT DISTINCT module_id FROM properties " +
                     "  WHERE id = ? AND value IN (" + placeholders + ")" +
                     ")";

        List<String> params = new ArrayList<>(installPaths.size() + 1);
        params.add(String.valueOf(PropertyType.INSTALL_FILES.getId()));
        params.addAll(installPaths);

        return executeQuery(sql, params);
    }

    /**
     * Retrieves modules that match specific built files.
     */
    @Override
    public List<Module> getModulesByBuiltFiles(String buildId, String target, List<String> builtFiles) throws SQLException {
        String placeholders = String.join(",", Collections.nCopies(builtFiles.size(), "?"));
        String sql = "SELECT id, metadata FROM modules WHERE id IN (" +
                     "  SELECT DISTINCT module_id FROM properties " +
                     "  WHERE id = ? AND value IN (" + placeholders + ")" +
                     ")";

        List<String> params = new ArrayList<>(builtFiles.size() + 1);
        params.add(String.valueOf(PropertyType.BUILT_FILES.getId()));
        params.addAll(builtFiles);

        return executeQuery(sql, params);
    }

    /**
     * Retrieves modules by a list of types. Returns all distinct variants found.
     */
    @Override
    public List<Module> getModulesByTypes(String buildId, String target, List<String> types) throws SQLException {
        String placeholders = String.join(",", Collections.nCopies(types.size(), "?"));
        String sql = "SELECT id, metadata FROM modules WHERE type IN (" + placeholders + ") " +
                     "OR json_extract(metadata, '$.base_type') IN (" + placeholders + ")";

        List<String> params = new ArrayList<>(types);
        params.addAll(types);

        return executeQuery(sql, params);
    }

    /**
     * Retrieves modules by a list of database IDs.
     */
    @Override
    public List<Module> getModulesByIds(String buildId, String target, List<String> ids) throws SQLException {
        String placeholders = String.join(",", Collections.nCopies(ids.size(), "?"));
        String sql = "SELECT id, metadata FROM modules WHERE id IN (" + placeholders + ")";
        return executeQuery(sql, ids);
    }

    @Override
    public Config getConfig(String buildId, String target) throws SQLException {
        String sql = "SELECT config FROM configs ORDER BY name";
        List<String> configs = new ArrayList<>();
        try (Connection connection = getConnection();
            PreparedStatement ps = connection.prepareStatement(sql)) {
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    configs.add(rs.getString("config"));
                }
            }
        }

        return ModuleConverter.convertToConfig(configs);
    }

    /**
     * Executes the SQL query and converts each row's metadata JSON into a Module proto.
     */
    private List<Module> executeQuery(String sql, List<String> params) throws SQLException {
        List<Module> results = new ArrayList<>();
        try (Connection connection = getConnection();
            PreparedStatement pstmt = connection.prepareStatement(sql)) {
            if (params != null) {
                for (int i = 0; i < params.size(); i++) {
                    pstmt.setString(i + 1, params.get(i));
                }
            }

            try (ResultSet rs = pstmt.executeQuery()) {
                while (rs.next()) {
                    String id = rs.getString("id");
                    String rawJsonStr = rs.getString("metadata");

                    if (rawJsonStr == null || rawJsonStr.trim().isEmpty()) {
                        throw new SQLException("Database corrupted: metadata column is null or empty.");
                    }

                    Module module = ModuleConverter.convertToProto(rawJsonStr);

                    if (module == null) {
                        throw new SQLException("Failed to convert metadata to Proto for JSON: " + rawJsonStr);
                    }
                    results.add(module.toBuilder().setId(id).build());
                }
            }
        }
        return results;
    }

    private Connection getConnection() throws SQLException {
        return DriverManager.getConnection(this.dbUrl);
    }
}
