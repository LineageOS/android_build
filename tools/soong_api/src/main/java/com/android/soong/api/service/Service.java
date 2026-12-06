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

package com.android.soong.api.service;

import com.android.soong.api.proto.AconfigConsumers;
import com.android.soong.api.proto.Config;
import com.android.soong.api.proto.Module;
import com.android.soong.api.proto.InstalledFile;
import com.android.soong.api.proto.ModuleAconfigDependencies;
import java.util.List;

public interface Service {

  /**
   * Returns all modules.
   */
  List<Module> getAllModules(String buildId, String target) throws Exception;

  /**
   * Returns modules matching the given list of names.
   */
  List<Module> getModules(String buildId, String target, List<String> names) throws Exception;

  /**
   * Returns modules that install the specified files.
   */
  List<Module> getModulesByInstallPaths(String buildId, String target, List<String> installPaths)
      throws Exception;

  /**
   * Returns modules that match the specified built files.
   */
  List<Module> getModulesByBuiltFiles(String buildId, String target, List<String> builtFiles)
      throws Exception;

  /**
   * Returns modules that match the specified module types.
   */
  List<Module> getModulesByTypes(String buildId, String target, List<String> types)
      throws Exception;

  /**
   * Retrieves modules that match the specified module IDs.
   */
  List<Module> getModulesByIds(String buildId, String target, List<String> ids) throws Exception;

  /**
   * Returns some configs of a build
   */
  Config getConfig(String buildId, String target) throws Exception;

  List<InstalledFile> getInstalledFiles(String buildId, String target, boolean module_id_only)
      throws Exception;

  /**
   * Returns transitively resolved aconfig dependencies for the given modules.
   */
  List<ModuleAconfigDependencies> getAconfigDependencies(
      String buildId, String target, List<String> moduleFqns) throws Exception;

  /**
   * Returns modules that transitively consume the specified aconfig packages.
   */
  List<AconfigConsumers> getAconfigConsumers(
      String buildId, String target, List<String> aconfigPackages) throws Exception;
}
