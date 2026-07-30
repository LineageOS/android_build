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
import com.android.soong.api.proto.InstalledFile;
import com.android.soong.api.proto.Origin;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;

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

  @Override
  public List<InstalledFile> getInstalledFiles(String buildId, String target,
      boolean module_id_only) throws Exception {
    Config config = dao.getConfig(buildId, target);
    Config.Properties prodProps = config.getGroupsOrThrow("product");
    boolean soongOnlyBuild = "true".equalsIgnoreCase(
        getSingleValueOrDefault(prodProps, "PRODUCT_SOONG_ONLY", ""));
    if (soongOnlyBuild) {
      return getInstalledFileSoongOnly(buildId, target, module_id_only, config);
    }
    return getInstalledFilesMake(buildId, target, module_id_only, config);
  }

  private List<InstalledFile> getInstalledFileSoongOnly(String buildId, String target,
      boolean moduleIdOnly, Config config) throws Exception {
    //TODO: implement this for Soong-only builds.
    throw new Exception("Not implemented for Soong-only builds.");
  }

  private List<InstalledFile> getInstalledFilesMake(String buildId, String target,
      boolean module_id_only, Config config) throws Exception {
    Config.Properties prodProps = config.getGroupsOrThrow("product");
    Config.Properties buildProps = config.getGroupsOrThrow("build");

    // Get installed files from configuration
    List<String> installedFiles = getListValue(buildProps, "installed_files");
    Map<String, InstalledFile.Builder> installedFileMap = new LinkedHashMap<>(
        installedFiles.size());
    for (String installedFile : installedFiles) {
      installedFileMap.put(installedFile, InstalledFile.newBuilder().setPath(installedFile));
    }

    // Update info of files installed by PRODUCT_COPY_FILES
    String prodOutDir = getSingleValueOrDefault(buildProps, "PRODUCT_OUT", null);
    List<String> productCopyFilePairs = getListValue(prodProps, "PRODUCT_COPY_FILES");
    for (String pair : productCopyFilePairs) {
      String[] parts = pair.split(":");
      if (parts.length < 2) {
        continue;
      }
      String src = parts[0];
      String dest = parts[1];
      String owner = parts.length > 2 ? parts[2] : null;

      String installedFilePath = prodOutDir + "/" + dest;
      if (!installedFileMap.containsKey(installedFilePath)) {
        continue;
      }
      InstalledFile.Builder builder = installedFileMap.get(installedFilePath);
      if (builder.getOrigin().getType() != Origin.Type.UNKNOWN) {
        continue;
      }
      builder.getOriginBuilder()
          .setType(Origin.Type.PRODUCT_COPY_FILES)
          .getProductCopyFileBuilder()
          .setSource(src)
          .setDest(dest)
          .setRawValue(pair);
      if (owner != null) {
        builder.getOriginBuilder().getProductCopyFileBuilder().setOwner(owner);
      }
    }

    // Update info of files generated in the build process
    Set<String> platformGeneratedFiles = new HashSet<>();
    for (String key : List.of(
        "INSTALLED_PRODUCT_SYSTEM_OTHER_AVBKEY_TARGET",
        "event_log_tags_file",
        "INSTALLED_SYSTEM_OTHER_ODEX_MARKER",
        "ALL_KERNEL_MODULES_BLOCKLIST",
        "ALL_FSVERITY_BUILD_MANIFEST_APK",
        "linker_config_files",
        "PARTITION_COMPAT_SYMLINKS",
        "ALL_FLAGS_FILES",
        "ALL_ROOTDIR_SYMLINKS"
    )) {
      platformGeneratedFiles.addAll(getListValue(buildProps, key));
    }
    for (String installedFilePath : platformGeneratedFiles) {
      if (!installedFileMap.containsKey(installedFilePath)) {
        continue;
      }
      InstalledFile.Builder builder = installedFileMap.get(installedFilePath);
      if (builder.getOrigin().getType() != Origin.Type.UNKNOWN) {
        continue;
      }
      builder.getOriginBuilder().setType(Origin.Type.GENERATED_BY_PLATFORM);
    }

    // kernel module copy files
    List<String> kernelModuleCopyFiles = getListValue(buildProps,
        "KERNEL_MODULE_COPY_FILES");
    for (String pair : kernelModuleCopyFiles) {
      String[] parts = pair.split(":");
      if (parts.length < 3) {
        continue;
      }
      String installedFilePath = parts[2];
      if (!installedFileMap.containsKey(installedFilePath)) {
        continue;
      }
      InstalledFile.Builder builder = installedFileMap.get(installedFilePath);
      if (builder.getOrigin().getType() != Origin.Type.UNKNOWN) {
        continue;
      }
      builder.getOriginBuilder()
          .setType(Origin.Type.COPIED_FILE)
          .getCopiedFileBuilder()
          .setSource(parts[0])
          .setDest(parts[1])
          .setRawValue(pair);

    }

    // Figure out which make/soong module is the origin of an installed file.
    List<String> productPackages = new ArrayList<>(getListValue(prodProps, "PRODUCT_PACKAGES"));
    String buildVariant = getSingleValueOrDefault(buildProps, "TARGET_BUILD_VARIANT", "");
    if ("eng".equals(buildVariant)) {
      productPackages.addAll(getListValue(prodProps, "PRODUCT_PACKAGES_ENG"));
      productPackages.addAll(getListValue(prodProps, "PRODUCT_PACKAGES_DEBUG"));
    } else if ("debug".equals(buildVariant)) {
      productPackages.addAll(getListValue(prodProps, "PRODUCT_PACKAGES_DEBUG"));
    }

    for (Map.Entry<String, InstalledFile.Builder> entry : installedFileMap.entrySet()) {
      String installedFilePath = entry.getKey();
      InstalledFile.Builder installedFileBuilder = entry.getValue();
      Origin.Builder originBuilder = installedFileBuilder.getOriginBuilder();
      if (originBuilder.getType() != Origin.Type.UNKNOWN) {
        continue;
      }
      List<Module> modules = dao.getModulesByInstallPaths(
          buildId, target, List.of(installedFilePath));
      if (modules.size() == 0) {
        continue;
      }
      if (modules.size() == 1) {
        originBuilder.setType(Origin.Type.MODULE);
        setModuleInfo(module_id_only, originBuilder, modules.get(0));
        continue;
      }

      // There are multiple modules, figure out which one is the origin.
      List<String> soongNamespaces = getListValue(prodProps, "PRODUCT_SOONG_NAMESPACES");
      // Remove modules which have soong namespace that is not included in PRODUCT_SOONG_NAMESPACES
      modules.removeIf(m -> m.getDisabled() ||
          (!m.getSoongNamespace().isEmpty() && !soongNamespaces.contains(m.getSoongNamespace())));
      if (modules.size() == 1) {
        originBuilder.setType(Origin.Type.MODULE);
        setModuleInfo(module_id_only, originBuilder, modules.get(0));
        continue;
      }

      // Pick the module which has soong namespace that is included in PRODUCT_SOONG_NAMESPACES
      boolean found = false;
      for (Module m : modules) {
        if (!m.getSoongNamespace().isEmpty() && soongNamespaces.contains(m.getSoongNamespace())) {
          originBuilder.setType(Origin.Type.MODULE);
          setModuleInfo(module_id_only, originBuilder, modules.get(0));
          found = true;
        }
      }
      if (found) {
        continue;
      }

      // Pick the module which appears in installed packages first
      int firstPackageIndex = -1;
      Module firstModule = null;
      for (Module m : modules) {
        int idx = productPackages.indexOf(m.getName());
        if (idx != -1) {
          if (firstModule == null || idx < firstPackageIndex) {
            firstModule = m;
            firstPackageIndex = idx;
          }
        }
      }
      if (firstModule != null) {
        originBuilder.setType(Origin.Type.MODULE);
        setModuleInfo(module_id_only, originBuilder, firstModule);
        continue;
      }

      // There are still two or more modules, pick the first one (the primary module) if all are variants of the same module.
      // Example case:
      //   1) /vendor/etc/vintf/manifest/bluetooth_audio.xml can be installed by both arm and arm64 variants of
      //      android.hardware.bluetooth.audio-impl in hardware/interfaces/bluetooth/audio/aidl/default/Android.bp
      //   2) /vendor/etc/vintf/manifest/audiocontrol-caremu.xml, reported as installed file of shared and static variant
      //      of audiocontrol-caremu in device/generic/car/emulator/audio/halservice/Android.bp
      Set<String> fqns = new HashSet<>();
      for (Module m : modules) {
        fqns.add(m.getPath() + ":" + m.getName());
      }
      if (fqns.size() == 1) {
        originBuilder.setType(Origin.Type.MODULE);
        setModuleInfo(module_id_only, originBuilder, modules.get(0));
        continue;
      }

      // Pick the soong module if there is a soong module and some make modules
      // Case: LOCAL_FULL_INIT_RC files, Soong modules are processed first, so rc files from make modules are ignored.
      List<Module> soongModules = new ArrayList<>();
      List<Module> makeModules = new ArrayList<>();
      for (Module m : modules) {
        if (m.getIsMakeModule()) {
          makeModules.add(m);
        } else {
          soongModules.add(m);
        }

      }
      if (soongModules.size() == 1) {
        originBuilder.setType(Origin.Type.MODULE);
        setModuleInfo(module_id_only, originBuilder, soongModules.get(0));
        continue;

      } else if (makeModules.isEmpty()) {
        originBuilder.setType(Origin.Type.MODULE);
        setModuleInfo(module_id_only, originBuilder, soongModules.get(0));
        continue;

      }

      // Not sure which one to pick
      originBuilder
          .setType(Origin.Type.UNCERTAIN)
          .getPossibleModulesBuilder()
          .addAllModules(modules);
    }

    return installedFileMap.values().stream()
        .map(InstalledFile.Builder::build)
        .collect(Collectors.toList());
  }

  private static void setModuleInfo(
      boolean module_id_only, Origin.Builder originBuilder, Module module) {
    if (module_id_only) {
      originBuilder.setModuleId(module.getId());
    } else {
      originBuilder.setModule(module);
    }
  }

  private static List<String> getListValue(Config.Properties props, String key) {
    Config.Value val = props.getPropertiesMap().get(key);
    return val.getListValue().getValuesList();
  }

  private String getSingleValueOrDefault(Config.Properties props, String key, String defaultVal) {
    Config.Value val = props.getPropertiesMap().get(key);
    if (val != null && val.hasSingleValue()) {
      return val.getSingleValue();
    }
    return defaultVal;
  }
}
