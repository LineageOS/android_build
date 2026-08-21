/*
 * Copyright (C) 2026 The Android Open Source Project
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

package com.android.soong.api.client;

import com.android.soong.api.proto.InstalledFile;
import com.android.soong.api.proto.Module;
import com.android.soong.api.proto.Config;
import com.android.soong.api.proto.ModuleAconfigDependencies;
import com.google.protobuf.util.JsonFormat;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;

public class SoongApiClientExample {

    public static void main(String[] args) {
        // Configures a JSON printer that preserves proto field names (e.g., "install_files")
        // instead of converting to camelCase, matching the raw DB/Evans output style.
        JsonFormat.Printer jsonPrinter = JsonFormat.printer()
                .preservingProtoFieldNames()
                .omittingInsignificantWhitespace();

        System.out.println("Initializing Soong API Client...");

        // Try-with-resources ensures the client (and the server process) is closed automatically.
        try (SoongApiClient client = new SoongApiClient()) {

            // ==================================================================
            // Example 1A: Batch Query by Module & Package Names
            // ==================================================================
            List<String> queryNames = Arrays.asList("Videos", "//art");
            if (args.length > 0) {
                queryNames = Arrays.asList(args);
            }

            System.out.println("\n[1A] Querying GetModules (Names: " + queryNames + ")");
            System.out.println("--------------------------------------------------");

            // Use the convenience method directly
            List<Module> nameResponses = client.getModules(queryNames);

            for (Module mod : nameResponses) {
                printModule(jsonPrinter, mod);
            }

            // ==================================================================
            // Example 1B: Query by Fully-qualified Namespace Module (FQNM)
            // ==================================================================
            String fqnmName = "//device/generic/goldfish:android.hardware.biometrics.fingerprint-service.ranchu";
            System.out.println("\n[1B] Querying GetModules by Fully-qualified Namespace Module (FQNM: " + fqnmName + ")");
            System.out.println("--------------------------------------------------------------------------------");

            List<Module> fqnmResponses = client.getModules(Collections.singletonList(fqnmName));

            for (Module mod : fqnmResponses) {
                printModule(jsonPrinter, mod);
            }

            // ==================================================================
            // Example 1C: Query by Fully-qualified Package Module (FQPM)
            // ==================================================================
            String fqpmName = "hardware/interfaces/automotive/vehicle/aidl/impl/current/utils/common:VehicleHalUtilHeaders";
            System.out.println("\n[1C] Querying GetModules by Fully-qualified Package Module (FQPM: " + fqpmName + ")");
            System.out.println("--------------------------------------------------------------------------------");

            List<Module> fqpmResponses = client.getModules(Collections.singletonList(fqpmName));

            for (Module mod : fqpmResponses) {
                printModule(jsonPrinter, mod);
            }

            // ==========================================
            // Example 2: Query by Install Path
            // ==========================================
            String installPath = "out/target/product/vsoc_x86_64/system_other/product/app/Videos/oat/x86_64/Videos.odex";

            System.out.println("\n[2] Querying GetModulesByInstallPaths (Path: " + installPath + ")");
            System.out.println("--------------------------------------------------");

            // Use the convenience method directly
            List<Module> pathResponses = client.getModulesByInstallPaths(Collections.singletonList(installPath));

            for (Module mod : pathResponses) {
                printModule(jsonPrinter, mod);
            }

            // ==========================================
            // Example 3: Query by Module Type
            // ==========================================
            String queryType = "android_sdk_repo_host";

            System.out.println("\n[3] Querying GetModulesByTypes (Type: " + queryType + ")");
            System.out.println("--------------------------------------------------");

            List<Module> typeResponses = client.getModulesByTypes(Collections.singletonList(queryType));

            int count = 0;
            for (Module mod : typeResponses) {
                printModule(jsonPrinter, mod);
                count++;
                if (count >= 5) {
                    break;
                }
            }

            // ==========================================
            // Example 4: Query configuration
            // ==========================================
            System.out.println("\n[4] Calling GetConfig()");
            System.out.println("--------------------------------------------------");

            Config config = client.getConfig();
            var productGroup = config.getGroupsMap().getOrDefault("product", Config.Properties.getDefaultInstance());
            var productDevice = productGroup.getPropertiesMap().getOrDefault("PRODUCT_DEVICE", Config.Value.getDefaultInstance());
            System.out.println("PRODUCT_DEVICE = " + productDevice.getSingleValue());

            var buildGroup = config.getGroupsMap().getOrDefault("build", Config.Properties.getDefaultInstance());
            var productOut = buildGroup.getPropertiesMap().getOrDefault("PRODUCT_OUT", Config.Value.getDefaultInstance());
            System.out.println("PRODUCT_OUT = " + productOut.getSingleValue());

            var soongOutDir = buildGroup.getPropertiesMap().getOrDefault("SOONG_OUT_DIR", Config.Value.getDefaultInstance());
            System.out.println("SOONG_OUT_DIR = " + soongOutDir.getSingleValue());

            var linkerConfigFiles = buildGroup.getPropertiesMap().getOrDefault("linker_config_files", Config.Value.getDefaultInstance());
            String listStr = linkerConfigFiles.hasListValue() ? linkerConfigFiles.getListValue().getValuesList().toString() : "";
            System.out.println("linker_config_files = " + listStr);

            // ==========================================
            // Example 4B: Query Release Flags
            // ==========================================
            System.out.println("\n[4B] Querying Release Flags from Configuration");
            System.out.println("--------------------------------------------------");

            if (config.containsGroups("flags")) {
                var flagsGroup = config.getGroupsOrThrow("flags");
                var flagsMap = flagsGroup.getPropertiesMap();
                System.out.println("Total Release Flags: " + flagsMap.size());
                System.out.println("Sample Release Flags (First 10):");
                flagsMap.entrySet().stream().sorted(Map.Entry.comparingByKey()).limit(10).forEach(entry -> {
                    System.out.println("  " + entry.getKey() + " = " + entry.getValue().getSingleValue());
                });
            } else {
                System.out.println("No 'flags' group found in config.");
            }

            // ==========================================
            // Example 5: Query by Database IDs
            // ==========================================
            List<String> queryIds = Arrays.asList("1", "2");
            System.out.println("\n[5] Querying GetModulesByIds (IDs: " + queryIds + ")");
            System.out.println("--------------------------------------------------");

            List<Module> idResponses = client.getModulesByIds(queryIds);
            for (Module m : idResponses) {
                printModule(jsonPrinter, m);
            }

            System.out.println("--------------------------------------------------");
            System.out.println("Done.");

            // ==========================================
            // Example 7: Query Aconfig Dependencies
            // ==========================================
            List<String> queryModules = Collections.singletonList("packages/apps/Settings:Settings");
            System.out.println("\n[7] Querying GetAconfigDependencies (Modules: " + queryModules + ")");
            System.out.println("--------------------------------------------------");

            List<ModuleAconfigDependencies> deps = client.getAconfigDependencies(queryModules);
            for (ModuleAconfigDependencies dep : deps) {
                System.out.println("Module FQN: " + dep.getModuleFqn());
                for (Module decl : dep.getAconfigDeclarationsList()) {
                    System.out.println("  - Decl Name: " + decl.getName());
                    if (decl.hasAconfigDeclarationsInfo()) {
                        System.out.println("    Package:   " + decl.getAconfigDeclarationsInfo().getPackageName());
                        System.out.println("    Container: " + decl.getAconfigDeclarationsInfo().getContainer());
                    }
                }
            }

            System.out.println("--------------------------------------------------");
            System.out.println("Done.");

            // ==========================================
            // Example 6: Get info of installed files
            // ==========================================
            System.out.println("\n[6] Calling GetInstalledFiles");
            System.out.println("--------------------------------------------------");

            List<InstalledFile> installedFiles = client.getInstalledFiles();
            System.out.println("Number of installed files: " + installedFiles.size());

            System.out.println("--------------------------------------------------");
            System.out.println("Done.");

        } catch (Exception e) {
            System.err.println("Fatal Error: " + e.getMessage());
            System.exit(1);
        }
    }

    private static void printModule(JsonFormat.Printer printer, Module module) {
        try {
            System.out.println(printer.print(module));
        } catch (Exception e) {
            System.err.println("Error printing module: " + e.getMessage());
        }
    }
}
