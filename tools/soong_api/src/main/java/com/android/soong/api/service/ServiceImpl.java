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

import com.android.soong.api.common.NormalizedModuleName;
import com.android.soong.api.db.Dao;
import com.android.soong.api.proto.Config;
import com.android.soong.api.proto.Module;
import java.util.ArrayList;
import java.util.List;

public class ServiceImpl implements Service {
  private final Dao dao;

  public ServiceImpl(Dao dao) {
    this.dao = dao;
  }

  @Override
  public List<Module> getAllModules(String buildId, String target) throws Exception {
    return dao.getAllModules(buildId, target);
  }

  @Override
  public List<Module> getModules(String buildId, String target, List<String> names)
      throws Exception {
    List<NormalizedModuleName> queries = new ArrayList<>();
    for (String name : names) {
      queries.add(NormalizedModuleName.parse(name));
    }
    return dao.getModules(buildId, target, queries);
  }

  @Override
  public List<Module> getModulesByInstallPaths(String buildId, String target,
      List<String> installPaths) throws Exception {
    return dao.getModulesByInstallPaths(buildId, target, installPaths);
  }

  @Override
  public List<Module> getModulesByBuiltFiles(String buildId, String target, List<String> builtFiles)
      throws Exception {
    return dao.getModulesByBuiltFiles(buildId, target, builtFiles);
  }

  @Override
  public List<Module> getModulesByTypes(String buildId, String target, List<String> types)
      throws Exception {
    return dao.getModulesByTypes(buildId, target, types);
  }

  @Override
  public List<Module> getModulesByIds(String buildId, String target, List<String> ids)
      throws Exception {
    return dao.getModulesByIds(buildId, target, ids);
  }

  @Override
  public Config getConfig(String buildId, String target) throws Exception {
    return dao.getConfig(buildId, target);
  }
}
