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
import com.android.soong.api.proto.SnapiServiceGrpc;
import com.android.soong.api.proto.Module;
import com.android.soong.api.proto.GetConfigRequest;
import com.android.soong.api.proto.GetConfigResponse;
import com.android.soong.api.proto.GetAconfigDependenciesRequest;
import com.android.soong.api.proto.GetAconfigDependenciesResponse;
import com.android.soong.api.proto.GetAconfigConsumersRequest;
import com.android.soong.api.proto.GetAconfigConsumersResponse;
import com.android.soong.api.proto.AconfigConsumers;
import io.grpc.StatusRuntimeException;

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
    private SnapiServiceGrpc.SnapiServiceBlockingStub blockingStub;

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

            String jsonSettingsDecl = "{\"name\": \"settings_flags_decl\", \"type\": \"aconfig_declarations\", \"aconfig_declaration_package\": \"com.android.settings.flags\", \"aconfig_declaration_container\": \"system\"}";
            stmt.execute(String.format("INSERT INTO modules (name, type, metadata) VALUES ('settings_flags_decl', 'aconfig_declarations', '%s')", jsonSettingsDecl));

            String jsonDisplayDecl = "{\"name\": \"display_flags_decl\", \"type\": \"aconfig_declarations\", \"aconfig_declaration_package\": \"com.android.display.flags\", \"aconfig_declaration_container\": \"system\"}";
            stmt.execute(String.format("INSERT INTO modules (name, type, metadata) VALUES ('display_flags_decl', 'aconfig_declarations', '%s')", jsonDisplayDecl));

            String jsonSettingsLib = "{\"name\": \"settings_flags_java_lib\", \"type\": \"java_aconfig_library\", \"path\": \"packages/apps/Settings/aconfig\", \"aconfig_declarations\": \"settings_flags_decl\"}";
            stmt.execute(String.format("INSERT INTO modules (name, type, metadata) VALUES ('settings_flags_java_lib', 'java_aconfig_library', '%s')", jsonSettingsLib));

            String jsonDisplayLib = "{\"name\": \"display_flags_java_lib\", \"type\": \"java_aconfig_library\", \"path\": \"packages/modules/Display/aconfig\", \"aconfig_declarations\": \"display_flags_decl\"}";
            stmt.execute(String.format("INSERT INTO modules (name, type, metadata) VALUES ('display_flags_java_lib', 'java_aconfig_library', '%s')", jsonDisplayLib));

            String jsonAppTest = "{\"name\": \"app_test\", \"type\": \"android_app\", \"path\": \"src/app_test\", \"language\": \"java\", \"static_libs\": [\"packages/apps/Settings/aconfig:settings_flags_java_lib\", \"packages/modules/Display/aconfig:display_flags_java_lib\"]}";
            stmt.execute(String.format("INSERT INTO modules (name, type, metadata) VALUES ('app_test', 'android_app', '%s')", jsonAppTest));

            String jsonCtsTest = "{\"name\": \"CtsSettingsTestCases\", \"type\": \"android_test\", \"path\": \"cts/tests/tests/settings\", \"language\": \"java\", \"static_libs\": [\"packages/apps/Settings/aconfig:settings_flags_java_lib\"]}";
            stmt.execute(String.format("INSERT INTO modules (name, type, metadata) VALUES ('CtsSettingsTestCases', 'android_test', '%s')", jsonCtsTest));

            // Populate properties table for testing
            stmt.execute("CREATE TABLE properties (id INTEGER NOT NULL, module_id INTEGER NOT NULL, value TEXT NOT NULL)");
            stmt.execute("CREATE INDEX idx_properties_module_id ON properties(module_id)");
            stmt.execute("CREATE INDEX idx_properties_value ON properties(value)");

            stmt.execute("INSERT INTO properties (id, module_id, value) SELECT " + PropertyType.INSTALL_FILES.getId() + ", m.id, j.value FROM modules m, json_each(metadata, '$.install_files') j WHERE m.type != 'aconfig_declarations' AND json_type(metadata, '$.install_files') IS NOT NULL");
            stmt.execute("INSERT INTO properties (id, module_id, value) SELECT " + PropertyType.BUILT_FILES.getId() + ", m.id, j.value FROM modules m, json_each(metadata, '$.built_files') j WHERE m.type != 'aconfig_declarations' AND json_type(metadata, '$.built_files') IS NOT NULL");

            // Populate configs table for testing
            stmt.execute("CREATE TABLE configs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, config TEXT)");
            String jsonConfig1 = "{\"product\": {\"PRODUCT_NAME\": \"cf_x86_64_phone\", \"PRODUCT_DEVICE\": \"vsoc_x86_64\"}, \"flags\": {\"RELEASE_PLATFORM_VERSION\": \"AP2A\", \"RELEASE_PIXEL_TC_SERVICE_ENABLED\": \"false\"}}";
            String jsonConfig2 = "{\"build\": {\"PRODUCT_OUT\": \"out/target/product/vsoc_x86_64\", \"SOONG_OUT_DIR\": \"out/soong\"}}";
            stmt.execute(String.format("INSERT INTO configs (name, config) VALUES ('config-1', '%s')", jsonConfig1));
            stmt.execute(String.format("INSERT INTO configs (name, config) VALUES ('config-2', '%s')", jsonConfig2));
        }

        Dao dao = new SQLiteDao("file:testdb?mode=memory&cache=shared", true);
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

        blockingStub = SnapiServiceGrpc.newBlockingStub(channel);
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

        assertEquals(8, modules.size());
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

    @Test
    public void testGetAconfigDependencies_returnsCorrectDeps() {
        GetAconfigDependenciesRequest request = GetAconfigDependenciesRequest.newBuilder()
                .addAllModuleFqns(List.of("src/app_test:app_test"))
                .build();

        GetAconfigDependenciesResponse response = blockingStub.getAconfigDependencies(request);
        List<com.android.soong.api.proto.ModuleAconfigDependencies> list = response.getDependenciesList();

        assertEquals(1, list.size());
        com.android.soong.api.proto.ModuleAconfigDependencies dep = list.get(0);
        assertEquals("src/app_test:app_test", dep.getModuleFqn());

        List<Module> decls = dep.getAconfigDeclarationsList();
        assertEquals(2, decls.size());

        assertTrue(decls.stream().anyMatch(d -> d.getName().equals("settings_flags_decl")
                && d.hasAconfigDeclarationsInfo()
                && d.getAconfigDeclarationsInfo().getPackageName().equals("com.android.settings.flags")
                && d.getAconfigDeclarationsInfo().getContainer().equals("system")));
        assertTrue(decls.stream().anyMatch(d -> d.getName().equals("display_flags_decl")
                && d.hasAconfigDeclarationsInfo()
                && d.getAconfigDeclarationsInfo().getPackageName().equals("com.android.display.flags")
                && d.getAconfigDeclarationsInfo().getContainer().equals("system")));
    }

    @Test
    public void testGetAconfigDependencies_throwsErrorForNonFqn() {
        GetAconfigDependenciesRequest request = GetAconfigDependenciesRequest.newBuilder()
                .addAllModuleFqns(List.of("app_test"))
                .build();

        StatusRuntimeException thrown = org.junit.Assert.assertThrows(
                StatusRuntimeException.class,
                () -> blockingStub.getAconfigDependencies(request));
        assertTrue(thrown.getMessage().contains("Invalid module FQN"));
    }

    @Test
    public void testGetAconfigConsumers_returnsCorrectConsumers() {
        GetAconfigConsumersRequest request = GetAconfigConsumersRequest.newBuilder()
                .addAllAconfigPackages(List.of("com.android.settings.flags"))
                .build();

        GetAconfigConsumersResponse response = blockingStub.getAconfigConsumers(request);
        List<AconfigConsumers> results = response.getAconfigConsumersList();

        assertEquals(1, results.size());
        AconfigConsumers res = results.get(0);
        assertEquals("com.android.settings.flags", res.getPackageName());

        assertTrue(res.hasAconfigDeclaration());
        assertEquals("settings_flags_decl", res.getAconfigDeclaration().getName());

        List<Module> consumers = res.getConsumersList();
        assertEquals(3, consumers.size());
        assertTrue(consumers.stream().anyMatch(m -> m.getName().equals("settings_flags_java_lib")));
        assertTrue(consumers.stream().anyMatch(m -> m.getName().equals("app_test")));
        assertTrue(consumers.stream().anyMatch(m -> m.getName().equals("CtsSettingsTestCases")));
    }

    @Test
    public void testGetAconfigConsumers_batchQuery() {
        GetAconfigConsumersRequest request = GetAconfigConsumersRequest.newBuilder()
                .addAllAconfigPackages(List.of("com.android.settings.flags", "com.android.display.flags"))
                .build();

        GetAconfigConsumersResponse response = blockingStub.getAconfigConsumers(request);
        List<AconfigConsumers> results = response.getAconfigConsumersList();

        assertEquals(2, results.size());
        assertEquals("com.android.settings.flags", results.get(0).getPackageName());
        assertEquals("settings_flags_decl", results.get(0).getAconfigDeclaration().getName());
        assertEquals(3, results.get(0).getConsumersCount());

        assertEquals("com.android.display.flags", results.get(1).getPackageName());
        assertEquals("display_flags_decl", results.get(1).getAconfigDeclaration().getName());
        assertEquals(2, results.get(1).getConsumersCount());
    }

    @Test
    public void testGetAconfigConsumers_throwsErrorForUnknownPackage() {
        GetAconfigConsumersRequest request = GetAconfigConsumersRequest.newBuilder()
                .addAllAconfigPackages(List.of("com.android.unknown.flags"))
                .build();

        StatusRuntimeException thrown = org.junit.Assert.assertThrows(
                StatusRuntimeException.class,
                () -> blockingStub.getAconfigConsumers(request));
        assertTrue(thrown.getMessage().contains("Aconfig package not found"));
    }

    @Test
    public void testGetConfig_returnsFlags() {
        GetConfigRequest request = GetConfigRequest.newBuilder().build();
        GetConfigResponse response = blockingStub.getConfig(request);

        com.android.soong.api.proto.Config config = response.getConfig();
        assertTrue(config.containsGroups("product"));
        assertTrue(config.containsGroups("build"));
        assertTrue(config.containsGroups("flags"));

        assertEquals("AP2A", config.getGroupsOrThrow("flags").getPropertiesOrThrow("RELEASE_PLATFORM_VERSION").getSingleValue());
        assertEquals("false", config.getGroupsOrThrow("flags").getPropertiesOrThrow("RELEASE_PIXEL_TC_SERVICE_ENABLED").getSingleValue());
    }
}
