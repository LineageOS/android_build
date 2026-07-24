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
import com.android.soong.api.proto.Config;
import com.android.soong.api.proto.Module;
import java.util.List;

/**
 * Data Access Object interface for Soong API metadata.
 */
public interface Dao {

    /**
     * Retrieves all modules from the database.
     */
    List<Module> getAllModules(String buildId, String target) throws Exception;

    /**
     * Retrieves modules by a list of parsed and validated query objects. Returns all distinct variants found.
     * Supported query name formats are:
     * <ul>
     *   <li>Simple module name (e.g., "Videos") -> Matches modules where `name = ?`.</li>
     *   <li>Fully-qualified Namespace Module (FQNM) (e.g., "//device/generic/goldfish:android.hardware.biometrics.fingerprint-service.ranchu") -> Matches modules where both name and namespace match.</li>
     *   <li>Fully-qualified Package Module (FQPM) (e.g., "hardware/interfaces/automotive/vehicle/aidl/impl/current/utils/common:VehicleHalUtilHeaders") -> Matches modules where both name and package path match.</li>
     *   <li>Package name (e.g., "//build/soong") -> Matches package modules where `name = ?`.</li>
     * </ul>
     *
     * @param queries The list of parsed and validated query objects.
     * @return A list of matching Module protos.
     * @throws Exception If database query fails.
     */
    List<Module> getModules(String buildId, String target, List<NormalizedModuleName> queries) throws Exception;

    /**
     * Retrieves modules that install specific files.
     */
    List<Module> getModulesByInstallPaths(String buildId, String target, List<String> installPaths) throws Exception;

    /**
     * Retrieves modules that match specific built files.
     */
    List<Module> getModulesByBuiltFiles(String buildId, String target, List<String> builtFiles) throws Exception;

    /**
     * Retrieves modules by a list of types. Returns all distinct variants found.
     */
    List<Module> getModulesByTypes(String buildId, String target, List<String> types) throws Exception;

    /**
     * Retrieves modules by a list of database IDs.
     */
    List<Module> getModulesByIds(String buildId, String target, List<String> ids) throws Exception;

    /**
     * Retrieves configuration of a build.
     */
    Config getConfig(String buildId, String target) throws Exception;
}
