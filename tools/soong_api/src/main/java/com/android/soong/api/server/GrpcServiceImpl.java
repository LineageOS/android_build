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

import com.android.soong.api.proto.GetAllModulesRequest;
import com.android.soong.api.proto.GetAllModulesResponse;
import com.android.soong.api.proto.GetInstalledFilesRequest;
import com.android.soong.api.proto.GetInstalledFilesResponse;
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
import com.android.soong.api.proto.SnapiServiceGrpc;
import com.android.soong.api.proto.Module;
import com.android.soong.api.proto.GetAconfigDependenciesRequest;
import com.android.soong.api.proto.GetAconfigDependenciesResponse;
import com.android.soong.api.proto.ModuleAconfigDependencies;
import com.android.soong.api.proto.GetAconfigConsumersRequest;
import com.android.soong.api.proto.GetAconfigConsumersResponse;
import com.android.soong.api.proto.AconfigConsumers;

import com.android.soong.api.service.Service;
import io.grpc.Status;
import io.grpc.stub.StreamObserver;

import java.util.List;
import java.util.Map;

/**
 * Implementation of the gRPC SoongApiService.
 */
public class GrpcServiceImpl extends SnapiServiceGrpc.SnapiServiceImplBase {

    private final Service service;

    public GrpcServiceImpl(Service service) {
        this.service = service;
    }

    /**
     * Returns all modules.
     */
    @Override
    public void getAllModules(GetAllModulesRequest request, StreamObserver<GetAllModulesResponse> responseObserver) {
        try {
            List<Module> modules = service.getAllModules(request.getBuildId(), request.getTarget());
            GetAllModulesResponse response = GetAllModulesResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in getAllModules: " + e.getMessage())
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
        try {
            List<String> names = request.getNamesList();
            List<Module> modules = service.getModules(request.getBuildId(), request.getTarget(), names);
            GetModulesResponse response = GetModulesResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (IllegalArgumentException e) {
            responseObserver.onError(
                Status.INVALID_ARGUMENT
                    .withDescription("Invalid argument in getModules: " + e.getMessage())
                    .asRuntimeException());
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in getModules: " + e.getMessage())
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
        try {
            List<String> installPaths = request.getInstallPathsList();
            List<Module> modules = service.getModulesByInstallPaths(request.getBuildId(), request.getTarget(), installPaths);
            GetModulesByInstallPathsResponse response = GetModulesByInstallPathsResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in getModulesByInstallPaths: " + e.getMessage())
                    .asRuntimeException());
        }
    }

    /**
     * Returns modules that match the specified built files.
     */
    @Override
    public void getModulesByBuiltFiles(GetModulesByBuiltFilesRequest request, StreamObserver<GetModulesByBuiltFilesResponse> responseObserver) {
        try {
            List<String> builtFiles = request.getBuiltFilesList();
            List<Module> modules = service.getModulesByBuiltFiles(request.getBuildId(), request.getTarget(), builtFiles);
            GetModulesByBuiltFilesResponse response = GetModulesByBuiltFilesResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in getModulesByBuiltFiles: " + e.getMessage())
                    .asRuntimeException());
        }
    }

    /**
     * Returns modules that match the specified module types.
     */
    @Override
    public void getModulesByTypes(GetModulesByTypesRequest request, StreamObserver<GetModulesByTypesResponse> responseObserver) {
        try {
            List<String> types = request.getModuleTypesList();
            List<Module> modules = service.getModulesByTypes(request.getBuildId(), request.getTarget(), types);
            GetModulesByTypesResponse response = GetModulesByTypesResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in getModulesByTypes: " + e.getMessage())
                    .asRuntimeException());
        }
    }

    /**
     * Returns modules that match the specified module IDs.
     */
    @Override
    public void getModulesByIds(GetModulesByIdsRequest request, StreamObserver<GetModulesByIdsResponse> responseObserver) {
        try {
            List<String> ids = request.getIdsList();
            List<Module> modules = service.getModulesByIds(request.getBuildId(), request.getTarget(), ids);
            GetModulesByIdsResponse response = GetModulesByIdsResponse.newBuilder()
                    .addAllModules(modules)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in getModulesByIds: " + e.getMessage())
                    .asRuntimeException());
        }
    }

    /**
     * Returns some configs of a build.
     */
    @Override
    public void getConfig(GetConfigRequest request, StreamObserver<GetConfigResponse> responseObserver) {
        try {
            GetConfigResponse.Builder responseBuilder = GetConfigResponse.newBuilder();
            responseBuilder.setConfig(service.getConfig(request.getBuildId(), request.getTarget()));
            responseObserver.onNext(responseBuilder.build());
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in GetConfig: " + e.getMessage())
                    .asRuntimeException());
        }
    }

    @Override
    public void getInstalledFiles(GetInstalledFilesRequest request,StreamObserver<GetInstalledFilesResponse> responseObserver) {
        try {
            GetInstalledFilesResponse.Builder responseBuilder =
                GetInstalledFilesResponse.newBuilder()
                    .addAllInstalledFiles(
                        service.getInstalledFiles(request.getBuildId(), request.getTarget(), request.getModuleIdOnly()));
            responseObserver.onNext(responseBuilder.build());
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in getInstalledFiles: " + e.getMessage())
                    .asRuntimeException());
        }
    }

    @Override
    public void getAconfigDependencies(GetAconfigDependenciesRequest request, StreamObserver<GetAconfigDependenciesResponse> responseObserver) {
        try {
            List<ModuleAconfigDependencies> deps =
                service.getAconfigDependencies(request.getBuildId(), request.getTarget(), request.getModuleFqnsList());

            GetAconfigDependenciesResponse response = GetAconfigDependenciesResponse.newBuilder()
                    .addAllDependencies(deps)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in getAconfigDependencies: " + e.getMessage())
                    .asRuntimeException());
        }
    }

    @Override
    public void getAconfigConsumers(GetAconfigConsumersRequest request, StreamObserver<GetAconfigConsumersResponse> responseObserver) {
        try {
            List<AconfigConsumers> consumers =
                service.getAconfigConsumers(
                    request.getBuildId(),
                    request.getTarget(),
                    request.getAconfigPackagesList());

            GetAconfigConsumersResponse response = GetAconfigConsumersResponse.newBuilder()
                    .addAllAconfigConsumers(consumers)
                    .build();
            responseObserver.onNext(response);
            responseObserver.onCompleted();
        } catch (Exception e) {
            responseObserver.onError(
                Status.INTERNAL
                    .withDescription("Error in getAconfigConsumers: " + e.getMessage())
                    .asRuntimeException());
        }
    }
}
