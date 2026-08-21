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
import com.android.soong.api.proto.DeviceInfo;
import com.android.soong.api.proto.FilesystemInfo;
import com.android.soong.api.proto.InstallPair;
import com.android.soong.api.proto.Module;
import com.android.soong.api.proto.InstalledFile;
import com.android.soong.api.proto.Origin;
import com.android.soong.api.proto.ModuleAconfigDependencies;
import com.android.soong.api.proto.AconfigConsumers;
import java.io.File;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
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

  static class Conf {
    private Config config;
    private Config.Properties prodProps;
    private Config.Properties buildProps;

    Conf(Config config) {
      this.config = config;
      this.prodProps = config.getGroupsOrThrow("product");
      this.buildProps = config.getGroupsOrThrow("build");
    }

    Config getConfig() {
      return config;
    }

    boolean isSoongOnlyBuild() {
      return "true".equalsIgnoreCase(getSingleValueOrDefault(prodProps, "PRODUCT_SOONG_ONLY", ""));
    }

    String getProdOut() {
      return getSingleValueOrDefault(buildProps, "PRODUCT_OUT", null);
    }

    String getSoongOut() {
      return getSingleValueOrDefault(buildProps, "SOONG_OUT_DIR", null);
    }

    List<String> getSoongNamespaces(){
      return getListValue(prodProps, "PRODUCT_SOONG_NAMESPACES");
    }

    List<String> getProductPackages() {
      List<String> productPackages = new ArrayList<>(getListValue(prodProps, "PRODUCT_PACKAGES"));
      String buildVariant = getSingleValueOrDefault(buildProps, "TARGET_BUILD_VARIANT", "");
      if ("eng".equals(buildVariant)) {
        productPackages.addAll(getListValue(prodProps, "PRODUCT_PACKAGES_ENG"));
        productPackages.addAll(getListValue(prodProps, "PRODUCT_PACKAGES_DEBUG"));
      } else if ("debug".equals(buildVariant)) {
        productPackages.addAll(getListValue(prodProps, "PRODUCT_PACKAGES_DEBUG"));
      }
      return productPackages;
    }

    List<String> getProductCopyFiles() {
      return getListValue(prodProps, "PRODUCT_COPY_FILES");
    }
  }

  @Override
  public List<InstalledFile> getInstalledFiles(String buildId, String target, boolean moduleIdOnly)
      throws Exception {
    Conf conf = new Conf(dao.getConfig(buildId, target));
    if (conf.isSoongOnlyBuild()) {
      return getInstalledFileSoongOnly(buildId, target, moduleIdOnly, conf);
    }
    return getInstalledFilesMake(buildId, target, moduleIdOnly, conf);
  }

  private List<InstalledFile> getInstalledFileSoongOnly(String buildId, String target,
      boolean moduleIdOnly, Conf conf) throws Exception {
    List<Module> devices = getModulesByTypes(buildId, target, List.of("android_device"));
    Module mainDevice = null;
    for (Module deviceModule : devices) {
      if (deviceModule.getDeviceInfo().getMainDevice()) {
        mainDevice = deviceModule;
        break;
      }
    }
    if (mainDevice == null) {
      throw new Exception("Could not find main device.");
    }

    DeviceInfo deviceInfo = mainDevice.getDeviceInfo();
    List<String> filesystems = new ArrayList<>(deviceInfo.getFilesystemsList());
    if (!deviceInfo.getSuperPartitionName().isEmpty()) {
      // Get filesystems from super partition
      Module superPartitionModule =
          getExactOneModuleByName(buildId, target, deviceInfo.getSuperPartitionName());
      filesystems.addAll(superPartitionModule.getSuperPartitionInfo().getFilesystemsList());
    }

    // Prepare all installed files and their builders
    Map<String, InstalledFile.Builder> installedFileMap = new TreeMap<>();
    List<Module> fsModules = new ArrayList<>(filesystems.size());
    for (String fsName : filesystems) {
      Module fsModule = getExactOneModuleByName(buildId, target, fsName);
      fsModules.add(fsModule);
      for (InstallPair pair : fsModule.getFilesystemInfo().getInstallPairsList()) {
        String installedFile = pair.getInstalledFile();
        InstalledFile.Builder builder = InstalledFile.newBuilder().setPath(installedFile);
        installedFileMap.put(installedFile, builder);
      }
    }

    // Kernel and dtb.img
    //TODO: for android products only
    String kernelInstallPath = conf.getProdOut() + "/" + "kernel";
    installedFileMap.put(kernelInstallPath, InstalledFile.newBuilder().setPath(kernelInstallPath));
    String dtbInstallPath = conf.getProdOut() + "/" + "dtb.img";
    installedFileMap.put(dtbInstallPath, InstalledFile.newBuilder().setPath(dtbInstallPath));

    // Update installed files' origin if they are from PRODUCT_COPY_FILES
    UpdateInstallFileInfoWithProductCopyFiles(installedFileMap, conf);

    // Iterate all remaining installed files and update their origins
    for (Module fsModule : fsModules) {
      FilesystemInfo fsInfo = fsModule.getFilesystemInfo();
      List<String> platformGeneratedFiles = fsInfo.getPlatformGeneratedFilesList();
      for (InstallPair pair : fsInfo.getInstallPairsList()) {
        InstalledFile.Builder builder = installedFileMap.get(pair.getInstalledFile());
        Origin.Builder originBuilder = builder.getOriginBuilder();
        if (originBuilder.getType() != Origin.Type.UNKNOWN) {
          continue;
        }

        if (pair.getIsDirectory() || platformGeneratedFiles.contains(pair.getInstalledFile())) {
          originBuilder.setType(Origin.Type.GENERATED_BY_PLATFORM);
          continue;
        }
        if (!pair.getSymlinkTarget().isEmpty()) {
          List<Module> modules =
              getModulesByInstallPaths(buildId, target, List.of(pair.getInstalledFile()));
          if (modules.isEmpty()) {
            originBuilder.setType(Origin.Type.GENERATED_BY_PLATFORM);
          } else if (modules.size() == 1) {
            originBuilder.setType(Origin.Type.MODULE);
            setModuleInfo(moduleIdOnly, originBuilder, modules.get(0));
          } else {
            determineModuleOrigin(moduleIdOnly, conf, originBuilder, modules);
            if (originBuilder.getType() != Origin.Type.UNCERTAIN) {
              continue;
            }
            // If still UNCERTAIN after running determineModuleOrigin, check if the symlink file is
            // installed by the symlink target's module
            List<String> possibleModuleIds =
                originBuilder.getPossibleModules().getModulesList()
                    .stream().map(Module::getId).toList();
            Path symlinkPath = Paths.get(pair.getInstalledFile());
            String targetPath = getInstallPathOfSymlinkTarget(conf.getProdOut(), symlinkPath,
                pair.getSymlinkTarget());
            if (installedFileMap.containsKey(targetPath)
                && installedFileMap.get(targetPath).getOrigin().getType() == Origin.Type.MODULE) {
              Module module;
              Origin.Builder targetFileOrigin =
                  installedFileMap.get(targetPath).getOriginBuilder();
              if (targetFileOrigin.hasModuleMsg()) {
                module = targetFileOrigin.getModuleMsg();
              } else {
                module = getModulesByIds(
                    buildId, target, List.of(targetFileOrigin.getModuleId())).get(0);
              }
              if (module.getInstallFilesList().contains(pair.getInstalledFile())
                  && possibleModuleIds.contains(module.getId())) {
                originBuilder.setType(Origin.Type.MODULE);
                setModuleInfo(moduleIdOnly, originBuilder, module);
              }
            }
          }
          continue;
        }

        String source = pair.getSource();
        List<Module> modules;
        if (source.startsWith(conf.getSoongOut())) {
          // Build output of a module
          modules = getModulesByBuiltFiles(buildId, target, List.of(source));
        } else {
          // File in source tree
          modules = getModulesByInstallPaths(buildId, target, List.of(pair.getInstalledFile()));
        }
        //filter out modules that don't install to the installed file
        modules.removeIf(m -> !m.getInstallFilesList().contains(pair.getInstalledFile()));
        if (modules.size() == 1) {
          originBuilder.setType(Origin.Type.MODULE);
          setModuleInfo(moduleIdOnly, originBuilder, modules.get(0));
        } else if (modules.size() > 1) {
          determineModuleOrigin(moduleIdOnly, conf, originBuilder, modules);
        }
      }
    }

    return installedFileMap.values().stream()
        .map(InstalledFile.Builder::build)
        .collect(Collectors.toList());
  }

  private static String getInstallPathOfSymlinkTarget(
      String prodOutDir, Path symlinkPath, String symlinkTarget) {
    String targetPath;
    if (Paths.get(symlinkTarget).isAbsolute()) {
      targetPath = prodOutDir + symlinkTarget;
    } else {
      Path baseDir = symlinkPath.getParent();
      Path resolvedPath = baseDir.resolve(symlinkTarget);
      targetPath = resolvedPath.normalize().toString();
    }
    return targetPath;
  }

  private Module getExactOneModuleByName(String buildId, String target, String moduleName)
      throws Exception {
    List<Module> modules = getModules(buildId, target, List.of(moduleName));
    if (modules.isEmpty()) {
      throw new Exception(String.format("Module [%s]: not found", moduleName));
    } else if (modules.size() > 1) {
      throw new Exception(
          String.format("Module [%s]: multiple modules found with the name", moduleName));
    }
    return modules.get(0);
  }

  private List<InstalledFile> getInstalledFilesMake(String buildId, String target,
      boolean moduleIdOnly, Conf conf) throws Exception {
    Config.Properties buildProps = conf.getConfig().getGroupsOrThrow("build");

    // Get installed files from configuration
    List<String> installedFiles = getListValue(buildProps, "installed_files");
    Map<String, InstalledFile.Builder> installedFileMap = new LinkedHashMap<>(
        installedFiles.size());
    for (String installedFile : installedFiles) {
      installedFileMap.put(installedFile, InstalledFile.newBuilder().setPath(installedFile));
    }

    // Update info of files installed by PRODUCT_COPY_FILES
    UpdateInstallFileInfoWithProductCopyFiles(installedFileMap, conf);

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
    List<String> kernelModuleCopyFiles = getListValue(buildProps, "KERNEL_MODULE_COPY_FILES");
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
        setModuleInfo(moduleIdOnly, originBuilder, modules.get(0));
        continue;
      }
      determineModuleOrigin(moduleIdOnly, conf, originBuilder, modules);
    }

    return installedFileMap.values().stream()
        .map(InstalledFile.Builder::build)
        .collect(Collectors.toList());
  }

  private static void determineModuleOrigin(
      boolean moduleIdOnly, Conf conf, Origin.Builder originBuilder, List<Module> modules) {
    // There are multiple modules, figure out which one is the origin.
    // Remove modules which have soong namespace that is not included in PRODUCT_SOONG_NAMESPACES
    List<String> soongNamespaces = conf.getSoongNamespaces();
    modules.removeIf(m -> m.getDisabled() ||
        (!m.getSoongNamespace().isEmpty() && !soongNamespaces.contains(m.getSoongNamespace())));
    if (modules.size() == 1) {
      originBuilder.setType(Origin.Type.MODULE);
      setModuleInfo(moduleIdOnly, originBuilder, modules.get(0));
      return;
    }

    // Pick the module which appears in installed packages first
    List<String> productPackages = conf.getProductPackages();
    int firstPackageIndex = -1;
    Module firstModule = null;
    for (Module m : modules) {
      int idx = productPackages.indexOf(m.getName());
      if (idx == -1) {
        continue;
      }
      String soongNamespace = m.getSoongNamespace();
      if ((firstModule == null || idx < firstPackageIndex) &&
          (soongNamespace.isEmpty() || soongNamespaces.contains(soongNamespace))){
        firstModule = m;
        firstPackageIndex = idx;
      }
    }
    if (firstModule != null) {
      originBuilder.setType(Origin.Type.MODULE);
      setModuleInfo(moduleIdOnly, originBuilder, firstModule);
      return;
    }

    // Pick the module which has soong namespace that is included in PRODUCT_SOONG_NAMESPACES
    boolean found = false;
    for (Module m : modules) {
      if (!m.getSoongNamespace().isEmpty() && soongNamespaces.contains(m.getSoongNamespace())) {
        originBuilder.setType(Origin.Type.MODULE);
        setModuleInfo(moduleIdOnly, originBuilder, m);
        found = true;
      }
    }
    if (found) {
      return;
    }

    // There are still two or more modules, pick the first one (the primary module) if all are
    // variants of the same module.
    // Example case:
    //   1) /vendor/etc/vintf/manifest/bluetooth_audio.xml can be installed by both arm and arm64
    //   variants of android.hardware.bluetooth.audio-impl in
    //      hardware/interfaces/bluetooth/audio/aidl/default/Android.bp
    //   2) /vendor/etc/vintf/manifest/audiocontrol-caremu.xml, reported as installed file of
    //   shared and static variant of audiocontrol-caremu in
    //      device/generic/car/emulator/audio/halservice/Android.bp
    Set<String> fqns = new HashSet<>();
    for (Module m : modules) {
      fqns.add(m.getPath() + ":" + m.getName());
    }
    if (fqns.size() == 1) {
      originBuilder.setType(Origin.Type.MODULE);
      setModuleInfo(moduleIdOnly, originBuilder, modules.get(0));
      return;
    }

    // Pick the soong module if there is a soong module and some make modules
    // Case: LOCAL_FULL_INIT_RC files, Soong modules are processed first, so rc files from make
    // modules are ignored.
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
      setModuleInfo(moduleIdOnly, originBuilder, soongModules.get(0));
      return;
    }

    // Not sure which one to pick
    originBuilder
        .setType(Origin.Type.UNCERTAIN)
        .getPossibleModulesBuilder()
        .addAllModules(modules);
  }

  private static void UpdateInstallFileInfoWithProductCopyFiles(
      Map<String, InstalledFile.Builder> installedFileMap, Conf conf) {
    for (String pair : conf.getProductCopyFiles()) {
      String[] parts = pair.split(":");
      if (parts.length < 2) {
        continue;
      }
      String src = parts[0];
      String dest = parts[1];
      String owner = parts.length > 2 ? parts[2] : null;

      String installedFilePath = conf.getProdOut() + "/" + dest;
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
  }

  private static void setModuleInfo(
      boolean moduleIdOnly, Origin.Builder originBuilder, Module module) {
    if (moduleIdOnly) {
      originBuilder.setModuleId(module.getId());
    } else {
      originBuilder.setModuleMsg(module);
    }
  }

  private static List<String> getListValue(Config.Properties props, String key) {
    Config.Value val = props.getPropertiesMap().get(key);
    return val.getListValue().getValuesList();
  }

  private static String getSingleValueOrDefault(
      Config.Properties props, String key, String defaultVal) {
    Config.Value val = props.getPropertiesMap().get(key);
    if (val != null && val.hasSingleValue()) {
      return val.getSingleValue();
    }
    return defaultVal;
  }

  /**
   * Transitively resolves all aconfig declarations that the specified target modules depend on.
   *
   * <p>This method performs a bottom-up Breadth-First Search (BFS) graph traversal for each input
   * module FQN until leaf-level aconfig_declarations modules are reached.
   */
  @Override
  public List<ModuleAconfigDependencies> getAconfigDependencies(
      String buildId, String target, List<String> moduleFqns) throws Exception {
    List<ModuleAconfigDependencies> results = new ArrayList<>();

    for (String fqn : moduleFqns) {
      NormalizedModuleName q = NormalizedModuleName.parse(fqn);
      if (q.getType() != NormalizedModuleName.ModuleNameType.FQPM
          && q.getType() != NormalizedModuleName.ModuleNameType.FQNM) {
        throw new IllegalArgumentException(
            "Invalid module FQN: '" + fqn + "'. Must be a Fully Qualified Name in the format "
            + "'<path>:<module_name>' (e.g. 'packages/apps/Settings:Settings') or "
            + "'//<namespace>:<module_name>'.");
      }

      List<Module> rootModules = dao.getModules(buildId, target, Collections.singletonList(q));

      for (Module rootModule : rootModules) {
        ModuleAconfigDependencies.Builder builder = ModuleAconfigDependencies.newBuilder()
            .setModuleFqn(fqn);

        Set<String> visited = new HashSet<>();
        visited.add(rootModule.getName());
        List<Module> currentLevel = Collections.singletonList(rootModule);

        while (!currentLevel.isEmpty()) {
          List<String> nextLevelNames = new ArrayList<>();

          for (Module m : currentLevel) {
            if (m.hasAconfigDeclarationsInfo()) {
              builder.addAconfigDeclarations(m);
              continue;
            }

            for (String dep : getDependencies(m)) {
              if (!dep.isEmpty() && visited.add(dep)) {
                nextLevelNames.add(dep);
              }
            }
          }

          if (nextLevelNames.isEmpty()) {
            break;
          }

          List<NormalizedModuleName> nextQueries = nextLevelNames.stream()
              .map(NormalizedModuleName::parse)
              .collect(Collectors.toList());

          currentLevel = dao.getModules(buildId, target, nextQueries);
        }

        results.add(builder.build());
      }
    }

    return results;
  }

  private static List<String> getDependencies(Module module) {
    List<String> deps = new ArrayList<>();
    if (module.hasCcInfo()) {
      deps.addAll(module.getCcInfo().getLibsList());
      deps.addAll(module.getCcInfo().getStaticLibsList());
      deps.addAll(module.getCcInfo().getWholeStaticLibsList());
      deps.addAll(module.getCcInfo().getHeaderLibsList());
    }
    if (module.hasJavaInfo()) {
      deps.addAll(module.getJavaInfo().getLibsList());
      deps.addAll(module.getJavaInfo().getStaticLibsList());
    }
    if (module.hasRustInfo()) {
      deps.addAll(module.getRustInfo().getStaticLibsList());
      deps.addAll(module.getRustInfo().getWholeStaticLibsList());
    }
    if (module.hasAconfigLibraryInfo()) {
      deps.add(module.getAconfigLibraryInfo().getAconfigDeclarations());
    }
    return deps;
  }

  /**
   * Returns modules that transitively consume the specified aconfig packages.
   *
   * <p>This method builds an in-memory reverse dependency graph by traversing all modules and
   * performs top-down Breadth-First Search (BFS) starting from the matched aconfig_declarations.
   */
  @Override
  public List<AconfigConsumers> getAconfigConsumers(
      String buildId, String target, List<String> aconfigPackages) throws Exception {
    List<AconfigConsumers> results = new ArrayList<>();
    if (aconfigPackages == null || aconfigPackages.isEmpty()) {
      return results;
    }

    List<Module> allModules = dao.getAllModules(buildId, target);

    // Pass 1: Index aconfig_declarations modules by package and map their short names to FQNs.
    // In Android.bp, aconfig codegen libraries (e.g. java_aconfig_library) declare dependencies
    // using short names (e.g. aconfig_declarations: "settings_flags_decl"). We pre-index
    // declarations to FQNs so reverseDeps can be uniformly constructed with pure FQN keys.
    Map<String, String> declShortNameToFqn = new HashMap<>();
    Map<String, Module> packageToDeclModule = new HashMap<>();
    for (Module m : allModules) {
      if (m.hasAconfigDeclarationsInfo()) {
        declShortNameToFqn.put(m.getName(), getModuleFqn(m));
        String pkg = m.getAconfigDeclarationsInfo().getPackageName();
        if (!pkg.isEmpty()) {
          packageToDeclModule.put(pkg, m);
        }
      }
    }

    // Pass 2: Invert dependency edges to construct the reverse dependency graph with normalized
    // FQN keys.
    Map<String, List<Module>> reverseDeps = new HashMap<>();
    for (Module m : allModules) {
      for (String dep : getDependencies(m)) {
        if (!dep.isEmpty()) {
          String resolvedDep = declShortNameToFqn.getOrDefault(dep, dep);
          reverseDeps.computeIfAbsent(resolvedDep, k -> new ArrayList<>()).add(m);
        }
      }
    }

    // Process queries by aconfig_packages
    for (String pkgName : aconfigPackages) {
      Module declModule = packageToDeclModule.get(pkgName);
      if (declModule == null) {
        throw new IllegalArgumentException("Aconfig package not found: " + pkgName);
      }

      AconfigConsumers.Builder builder =
          AconfigConsumers.newBuilder()
              .setPackageName(pkgName)
              .setAconfigDeclaration(declModule);
      List<Module> consumers =
          findTransitiveConsumers(Collections.singletonList(declModule), reverseDeps);
      builder.addAllConsumers(consumers);
      results.add(builder.build());
    }

    return results;
  }

  private static String getModuleFqn(Module module) {
    if (module.getPath().isEmpty() || ".".equals(module.getPath())) {
      return module.getName();
    }
    return module.getPath() + ":" + module.getName();
  }

  /**
   * Traverses the reverse dependency graph using Breadth-First Search (BFS) to find all downstream
   * consumer modules that transitively depend on the starting root declaration modules.
   *
   * @param rootModules The initial aconfig_declarations module(s) to start traversing from.
   * @param reverseDeps The in-memory reverse dependency graph (dependency FQN -> list of
   *     consumers).
   * @return A list of all unique downstream modules that depend on the root modules.
   */
  private static List<Module> findTransitiveConsumers(
      List<Module> rootModules, Map<String, List<Module>> reverseDeps) {
    List<Module> consumers = new ArrayList<>();
    Set<String> visited = new HashSet<>();
    List<Module> currentLevel = new ArrayList<>();

    // Initialize the BFS starting level with the root declaration modules.
    for (Module root : rootModules) {
      visited.add(root.getId());
      currentLevel.add(root);
    }

    // Traverse the graph level-by-level (BFS).
    while (!currentLevel.isEmpty()) {
      List<Module> nextLevel = new ArrayList<>();
      for (Module current : currentLevel) {
        String fqn = getModuleFqn(current);
        List<Module> directConsumers = reverseDeps.get(fqn);
        if (directConsumers != null) {
          for (Module consumer : directConsumers) {
            // Avoid cycles or duplicate visits using the unique module database ID.
            if (visited.add(consumer.getId())) {
              consumers.add(consumer);
              nextLevel.add(consumer);
            }
          }
        }
      }
      currentLevel = nextLevel;
    }

    return consumers;
  }
}
