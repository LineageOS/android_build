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

import com.android.soong.api.common.NormalizedModuleName;
import com.android.soong.api.db.Dao;
import com.android.soong.api.proto.GetAllModulesRequest;
import com.android.soong.api.proto.GetAllModulesResponse;
import com.android.soong.api.proto.GetModulesByBuiltFilesRequest;
import com.android.soong.api.proto.GetModulesByBuiltFilesResponse;
import com.android.soong.api.proto.GetConfigRequest;
import com.android.soong.api.proto.GetConfigResponse;
import com.android.soong.api.proto.GetModulesByInstallPathsRequest;
import com.android.soong.api.proto.GetModulesByInstallPathsResponse;
import com.android.soong.api.proto.GetModulesByTypesRequest;
import com.android.soong.api.proto.GetModulesByTypesResponse;
import com.android.soong.api.proto.GetModulesByIdsRequest;
import com.android.soong.api.proto.GetModulesByIdsResponse;
import com.android.soong.api.proto.GetModulesRequest;
import com.android.soong.api.proto.GetModulesResponse;
import com.android.soong.api.proto.SoongApiServiceGrpc;
import com.android.soong.api.proto.Module;

import io.grpc.Status;
import io.grpc.stub.StreamObserver;

import java.util.ArrayList;
import java.util.List;

/**
 * Implementation of the gRPC SoongApiService.
 */
public class GrpcServiceImpl extends SoongApiServiceGrpc.SoongApiServiceImplBase {

    private final Dao dao;

    public GrpcServiceImpl(Dao dao) {
        this.dao = dao;
    }

    /**
     * Returns <b>all</b> modules found in the database.
     */
    @Override
    public void getAllModules(GetAllModulesRequest request, StreamObserver<GetAllModulesResponse> responseObserver) {
        try {
            List<Module> modules = dao.getAllModules(request.getBuildId(), request.getTarget());
            GetAllModulesResponse response = GetAllModulesResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(Status.INTERNAL
                .withDescription("Database error during getAllModules: " + e.getMessage())
                .asRuntimeException());
        }
    }

    /**
     * Returns modules matching the given list of names.
     * <p>
     * Supports batch querying. Returns a list because a single name (e.g., "Videos")
     * might map to multiple distinct module definitions (e.g., different source paths,
     * variants, or architectures).
     */
    @Override
    public void getModules(GetModulesRequest request, StreamObserver<GetModulesResponse> responseObserver) {
        List<String> names = request.getNamesList();
        if (names.isEmpty()) {
            responseObserver.onNext(GetModulesResponse.getDefaultInstance());
            responseObserver.onCompleted();
            return;
        }

        try {
            List<NormalizedModuleName> queries = new ArrayList<>();
            for (String name : names) {
                queries.add(NormalizedModuleName.parse(name));
            }
            // Batch Query: fetch by a list of parsed queries
            List<Module> modules = dao.getModules(request.getBuildId(), request.getTarget(), queries);
            GetModulesResponse response = GetModulesResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (IllegalArgumentException e) {
            responseObserver.onError(Status.INVALID_ARGUMENT
                .withDescription("Invalid argument in getModules: " + e.getMessage())
                .asRuntimeException());
        } catch (Exception e) {
            responseObserver.onError(Status.INTERNAL
                .withDescription("Database error during getModules: " + e.getMessage())
                .asRuntimeException());
        }
    }

    /**
     * Returns modules that install the specified files.
     * <p>
     * Supports batch querying by taking a list of installation paths. Returns a list
     * because multiple modules may claim to install the same file, or multiple paths
     * were requested.
     */
    @Override
    public void getModulesByInstallPaths(GetModulesByInstallPathsRequest request, StreamObserver<GetModulesByInstallPathsResponse> responseObserver) {
        List<String> installPaths = request.getInstallPathsList();
        if (installPaths.isEmpty()) {
            responseObserver.onNext(GetModulesByInstallPathsResponse.getDefaultInstance());
            responseObserver.onCompleted();
            return;
        }

        try {
            // Batch Query: fetch by a list of install paths
            List<Module> modules = dao.getModulesByInstallPaths(request.getBuildId(), request.getTarget(), request.getInstallPathsList());
            GetModulesByInstallPathsResponse response = GetModulesByInstallPathsResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(Status.INTERNAL
                .withDescription("Database error during getModulesByInstallPaths: " + e.getMessage())
                .asRuntimeException());
        }
    }

    /**
     * Returns modules that match the specified built files.
     */
    @Override
    public void getModulesByBuiltFiles(GetModulesByBuiltFilesRequest request, StreamObserver<GetModulesByBuiltFilesResponse> responseObserver) {
        List<String> builtFiles = request.getBuiltFilesList();
        if (builtFiles.isEmpty()) {
            responseObserver.onNext(GetModulesByBuiltFilesResponse.getDefaultInstance());
            responseObserver.onCompleted();
            return;
        }

        try {
            List<Module> modules = dao.getModulesByBuiltFiles(request.getBuildId(), request.getTarget(), builtFiles);
            GetModulesByBuiltFilesResponse response = GetModulesByBuiltFilesResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(Status.INTERNAL
                .withDescription("Database error during getModulesByBuiltFiles: " + e.getMessage())
                .asRuntimeException());
        }
    }

    /**
     * Returns modules that match the specified module types.
     */
    @Override
    public void getModulesByTypes(GetModulesByTypesRequest request, StreamObserver<GetModulesByTypesResponse> responseObserver) {
        List<String> types = request.getTypesList();
        if (types.isEmpty()) {
            responseObserver.onNext(GetModulesByTypesResponse.getDefaultInstance());
            responseObserver.onCompleted();
            return;
        }

        try {
            List<Module> modules = dao.getModulesByTypes(request.getBuildId(), request.getTarget(), types);
            GetModulesByTypesResponse response = GetModulesByTypesResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(Status.INTERNAL
                .withDescription("Database error during getModulesByTypes: " + e.getMessage())
                .asRuntimeException());
        }
    }

    /**
     * Retrieves modules that match the specified database IDs.
     */
    @Override
    public void getModulesByIds(GetModulesByIdsRequest request, StreamObserver<GetModulesByIdsResponse> responseObserver) {
        List<String> ids = request.getIdsList();
        if (ids.isEmpty()) {
            responseObserver.onNext(GetModulesByIdsResponse.getDefaultInstance());
            responseObserver.onCompleted();
            return;
        }

        try {
            List<Module> modules = dao.getModulesByIds(request.getBuildId(), request.getTarget(), ids);
            GetModulesByIdsResponse response = GetModulesByIdsResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(Status.INTERNAL
                .withDescription("Database error during getModulesByIds: " + e.getMessage())
                .asRuntimeException());
        }
    }

    @Override
    public void getConfig(GetConfigRequest request, StreamObserver<GetConfigResponse> responseObserver) {
        try {
            GetConfigResponse.Builder responseBuilder = GetConfigResponse.newBuilder();
            responseBuilder.setConfig(dao.getConfig(request.getBuildId(), request.getTarget()));
            responseObserver.onNext(responseBuilder.build());
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(Status.INTERNAL
                .withDescription("Error in GetConfig: " + e.getMessage())
                .asRuntimeException());
        }
    }
}
