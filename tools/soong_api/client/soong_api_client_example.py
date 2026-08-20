#!/usr/bin/env python3
#
# Copyright (C) 2025 The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#      http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

import sys
from google.protobuf import json_format
from soong_api_client import SoongApiClient

def print_module(module):
    """Helper to print a module in JSON format preserving field names."""
    try:
        # preserving_proto_field_name=True ensures 'install_files' matches DB/Evans output
        json_str = json_format.MessageToJson(
            module,
            preserving_proto_field_name=True,
            indent=2
        )
        print(json_str)
    except Exception as e:
        print(f"Error printing module: {e}", file=sys.stderr)

def main():
    print("Initializing Soong API Client...")

    try:
        with SoongApiClient() as client:

            # ==================================================================
            # Example 1A: Batch Query by Module & Package Names
            # ==================================================================
            query_names = ["Videos", "//art"]
            if len(sys.argv) > 1:
                query_names = sys.argv[1:]

            print(f"\n[1A] Querying GetModules (Names: {query_names})")
            print("-" * 50)

            # Use the convenience method (Pass as list to demonstrate batch query)
            modules = client.GetModules(query_names)
            for mod in modules:
                print_module(mod)

            # ==================================================================
            # Example 1B: Query by Fully-qualified Namespace Module (FQNM)
            # ==================================================================
            fqnm_name = "//device/generic/goldfish:android.hardware.biometrics.fingerprint-service.ranchu"
            print(f"\n[1B] Querying GetModules by Fully-qualified Namespace Module (FQNM: {fqnm_name})")
            print("-" * 90)

            modules = client.GetModules([fqnm_name])
            for mod in modules:
                print_module(mod)

            # ==================================================================
            # Example 1C: Query by Fully-qualified Package Module (FQPM)
            # ==================================================================
            fqpm_name = "hardware/interfaces/automotive/vehicle/aidl/impl/current/utils/common:VehicleHalUtilHeaders"
            print(f"\n[1C] Querying GetModules by Fully-qualified Package Module (FQPM: {fqpm_name})")
            print("-" * 90)

            modules = client.GetModules([fqpm_name])
            for mod in modules:
                print_module(mod)

            # ==========================================
            # Example 2: Query by Install Path
            # ==========================================
            install_path = "out/target/product/vsoc_x86_64/system_other/product/app/Videos/oat/x86_64/Videos.odex"

            print(f"\n[2] Querying GetModulesByInstallPaths (Path: {install_path})")
            print("-" * 50)

            # Use the convenience method
            modules = client.GetModulesByInstallPaths([install_path])
            for mod in modules:
                print_module(mod)

            # ==========================================
            # Example 3: Query by Module Type
            # ==========================================
            query_type = "android_sdk_repo_host"

            print(f"\n[3] Querying GetModulesByTypes (Type: {query_type})")
            print("-" * 50)

            modules = list(client.GetModulesByTypes([query_type]))
            for mod in modules[:5]:
                print_module(mod)

            # ==========================================
            # Example 4: Query configuration
            # ==========================================
            print(f"\n[4] Calling GetConfig()")
            print("-" * 50)

            config = client.GetConfig().config
            print('PRODUCT_DEVICE =', config.groups['product'].properties['PRODUCT_DEVICE'].single_value)
            print('PRODUCT_OUT =', config.groups['build'].properties['PRODUCT_OUT'].single_value)
            print('SOONG_OUT_DIR = ', config.groups['build'].properties['SOONG_OUT_DIR'].single_value)
            print('linker_config_files = ', config.groups['build'].properties['linker_config_files'].list_value)

            # ==========================================
            # Example 4B: Query Release Flags
            # ==========================================
            print(f"\n[4B] Querying Release Flags from Configuration")
            print("-" * 50)

            if "flags" in config.groups:
                release_flags = config.groups["flags"].properties
                print(f"Total Release Flags: {len(release_flags)}")
                print("Sample Release Flags (First 10):")
                for flag_name in sorted(release_flags.keys())[:10]:
                    val = release_flags[flag_name].single_value
                    print(f"  {flag_name} = {val}")
            else:
                print("No 'flags' group found in config.")

            # ==========================================
            # Example 5: Query by Database IDs
            # ==========================================
            query_ids = [1, 2]
            print(f"\n[5] Querying GetModulesByIds (IDs: {query_ids})")
            print("-" * 50)

            modules = client.GetModulesByIds(query_ids)
            for mod in modules:
                print_module(mod)

            print("-" * 50)

            # ==================================================================
            # Example 6: GetAllModules and calculate payload size
            # ==================================================================
            print(f"\n[6] Calling GetAllModules and calculating payload size...")
            print("-" * 50)

            # 6A. Query via the high-level client API (returns a list-like container)
            all_modules = client.GetAllModules()
            print(f"Total modules retrieved via client API: {len(all_modules):,}")

            # 6B. Access the underlying stub to measure the exact serialized binary payload size
            import soong_api_pb2
            stub_response = client.stub.GetAllModules(soong_api_pb2.GetAllModulesRequest())
            serialized_payload = stub_response.SerializeToString()
            print(f"Exact serialized gRPC payload size: {len(serialized_payload):,} bytes ({len(serialized_payload) / 1024 / 1024:.2f} MB)")

            print("-" * 50)
            print("Done.")

            # ==================================================================
            # Example 8: Query Aconfig Dependencies
            # ==================================================================
            query_modules = ["packages/apps/Settings:Settings"]
            print(f"\n[8] Querying GetAconfigDependencies (Modules: {query_modules})")
            print("-" * 50)

            deps = client.GetAconfigDependencies(query_modules)
            for dep in deps:
                print(f"Module FQN: {dep.module_fqn}")
                for decl in dep.aconfig_declarations:
                    print(f"  - Decl Name: {decl.name}")
                    if decl.HasField("aconfig_declarations_info"):
                        print(f"    Package:   {decl.aconfig_declarations_info.package_name}")
                        print(f"    Container: {decl.aconfig_declarations_info.container}")

            print("-" * 50)
            print("Done.")

            # ==================================================================
            # Example 7: GetInstalledFiles
            # ==================================================================
            print(f"\n[7] Calling GetInstalledFiles")
            print("-" * 50)

            installed_files = client.GetInstalledFiles()
            print(f"Number of installed files: {len(installed_files)}")
            print(f"Example installed file: {installed_files[0]}")

            print("-" * 50)
            print("Done.")

            # ==================================================================
            # Example 9: Query Aconfig Consumers
            # ==================================================================
            query_packages = ["com.android.settings.flags"]
            print(f"\n[9] Querying GetAconfigConsumers (Packages: {query_packages})")
            print("-" * 50)

            results = client.GetAconfigConsumers(aconfig_packages=query_packages)
            for res in results:
                print(f"Package: {res.package_name}")
                if res.HasField("aconfig_declaration"):
                    print(f"  Declaration: {res.aconfig_declaration.name}")
                print(f"  Consumers ({len(res.consumers)}): {[c.name for c in res.consumers[:10]]}")
                if len(res.consumers) > 10:
                    print(f"    ... and {len(res.consumers) - 10} more")

            print("-" * 50)
            print("Done.")

    except Exception as e:
        print(f"Fatal Error: {e}", file=sys.stderr)
        sys.exit(1)

if __name__ == "__main__":
    main()
