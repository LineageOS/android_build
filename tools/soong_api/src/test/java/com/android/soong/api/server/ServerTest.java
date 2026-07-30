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

package com.android.soong.api.server;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.assertFalse;

import com.android.soong.api.common.PropertyType;
import com.android.soong.api.db.Dao;
import com.android.soong.api.db.SQLiteDao;
import com.android.soong.api.proto.GetAllModulesRequest;
import com.android.soong.api.proto.GetAllModulesResponse;
import com.android.soong.api.proto.GetModulesByBuiltFilesRequest;
import com.android.soong.api.proto.GetModulesByBuiltFilesResponse;
import com.android.soong.api.proto.GetModulesByInstallPathsRequest;
import com.android.soong.api.proto.GetModulesByInstallPathsResponse;
import com.android.soong.api.proto.GetModulesByIdsRequest;
import com.android.soong.api.proto.GetModulesByIdsResponse;
import com.android.soong.api.proto.GetModulesRequest;
import com.android.soong.api.proto.GetModulesResponse;
import com.android.soong.api.proto.SoongApiServiceGrpc;
import com.android.soong.api.proto.Module;

import com.android.soong.api.service.Service;
import com.android.soong.api.service.ServiceImpl;
import io.grpc.ManagedChannel;
import io.grpc.inprocess.InProcessChannelBuilder;
import io.grpc.inprocess.InProcessServerBuilder;
import io.grpc.testing.GrpcCleanupRule;

import org.junit.After;
import org.junit.Before;
import org.junit.Rule;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.JUnit4;

import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.Statement;
import java.util.List;

/**
 * Tests for {@link GrpcServiceImpl} using an in-process gRPC server.
 */
@RunWith(JUnit4.class)
public class ServerTest {

    @Rule
    public final GrpcCleanupRule grpcCleanup = new GrpcCleanupRule();

    private Connection connection;
    private SoongApiServiceGrpc.SoongApiServiceBlockingStub blockingStub;

    @Before
    public void setUp() throws Exception {
        connection = DriverManager.getConnection("jdbc:sqlite:file:testdb?mode=memory&cache=shared");

        try (Statement stmt = connection.createStatement()) {
            stmt.execute("CREATE TABLE modules (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, type TEXT, metadata TEXT)");
            stmt.execute("CREATE INDEX idx_name ON modules(name)");
            stmt.execute("CREATE INDEX idx_type ON modules(type)");

            String jsonFoo = "{ \"name\": \"libfoo\", \"type\": \"cc_library\", \"path\": \"src/foo\", " +
                             "  \"install_files\": [\"/system/lib64/libfoo.so\"], \"built_files\": [\"out/soong/.intermediates/libfoo.so\"] }";
            stmt.execute(String.format("INSERT INTO modules (name, type, metadata) VALUES ('libfoo', 'cc_library', '%s')", jsonFoo));

            String jsonBar = "{ \"name\": \"app_bar\", \"type\": \"android_app\", \"path\": \"src/bar\", " +
                             "  \"install_files\": [\"/system/app/Bar.apk\"] }";
            stmt.execute(String.format("INSERT INTO modules (name, type, metadata) VALUES ('app_bar', 'android_app', '%s')", jsonBar));

            // Populate properties table for testing
            stmt.execute("CREATE TABLE properties (id INTEGER NOT NULL, module_id INTEGER NOT NULL, value TEXT NOT NULL)");
            stmt.execute("CREATE INDEX idx_properties_module_id ON properties(module_id)");
            stmt.execute("CREATE INDEX idx_properties_value ON properties(value)");

            stmt.execute("INSERT INTO properties (id, module_id, value) SELECT " + PropertyType.INSTALL_FILES.getId() + ", m.id, j.value FROM modules m, json_each(metadata, '$.install_files') j");
            stmt.execute("INSERT INTO properties (id, module_id, value) SELECT " + PropertyType.BUILT_FILES.getId() + ", m.id, j.value FROM modules m, json_each(metadata, '$.built_files') j");
        }

        Dao dao = new SQLiteDao("file:testdb?mode=memory&cache=shared");
        Service service = new ServiceImpl(dao);
        GrpcServiceImpl grpcService = new GrpcServiceImpl(service);

        String serverName = InProcessServerBuilder.generateName();

        grpcCleanup.register(InProcessServerBuilder
                .forName(serverName)
                .directExecutor()
                .addService(grpcService)
                .build()
                .start());

        ManagedChannel channel = grpcCleanup.register(InProcessChannelBuilder
                .forName(serverName)
                .directExecutor()
                .build());

        blockingStub = SoongApiServiceGrpc.newBlockingStub(channel);
    }

    @After
    public void tearDown() throws Exception {
        if (connection != null) {
            connection.close();
        }
    }

    @Test
    public void testGetAllModules_returnsAllData() {
        GetAllModulesRequest request = GetAllModulesRequest.newBuilder().build();
        GetAllModulesResponse response = blockingStub.getAllModules(request);

        List<Module> modules = response.getModulesList();

        assertEquals(2, modules.size());
        assertTrue(modules.stream().anyMatch(m -> m.getName().equals("libfoo")));
    }

    @Test
    public void testGetModules_returnsSpecificData() {
        GetModulesRequest request = GetModulesRequest.newBuilder()
                .addAllNames(List.of("libfoo"))
                .build();
        GetModulesResponse response = blockingStub.getModules(request);

        List<Module> modules = response.getModulesList();
        assertEquals(1, modules.size());
        Module module = modules.get(0);
        assertEquals("libfoo", module.getName());
        assertEquals("cc_library", module.getType());
    }

    @Test
    public void testGetModulesByInstallPaths_returnsCorrectModule() {
        GetModulesByInstallPathsRequest request = GetModulesByInstallPathsRequest.newBuilder()
                .addAllInstallPaths(List.of("/system/app/Bar.apk"))
                .build();

        GetModulesByInstallPathsResponse response = blockingStub.getModulesByInstallPaths(request);
        List<Module> modules = response.getModulesList();
        assertEquals(1, modules.size());
        assertEquals("app_bar", modules.get(0).getName());
    }

    @Test
    public void testGetModulesByBuiltFiles_returnsCorrectModule() {
        GetModulesByBuiltFilesRequest request = GetModulesByBuiltFilesRequest.newBuilder()
                .addAllBuiltFiles(List.of("out/soong/.intermediates/libfoo.so"))
                .build();

        GetModulesByBuiltFilesResponse response = blockingStub.getModulesByBuiltFiles(request);
        List<Module> modules = response.getModulesList();
        assertEquals(1, modules.size());
        assertEquals("libfoo", modules.get(0).getName());
    }

    @Test
    public void testGetModulesByIds_returnsCorrectModule() {
        // First get all modules to retrieve their assigned database IDs
        GetAllModulesResponse allModulesResponse = blockingStub.getAllModules(GetAllModulesRequest.getDefaultInstance());
        List<Module> allModules = allModulesResponse.getModulesList();
        assertTrue(allModules.size() >= 2);

        String id1 = allModules.get(0).getId();
        String id2 = allModules.get(1).getId();

        GetModulesByIdsRequest request = GetModulesByIdsRequest.newBuilder()
                .addAllIds(List.of(id1, id2))
                .build();

        GetModulesByIdsResponse response = blockingStub.getModulesByIds(request);
        List<Module> results = response.getModulesList();

        assertEquals(2, results.size());
        assertEquals(id1, results.get(0).getId());
        assertEquals(id2, results.get(1).getId());
    }
}
