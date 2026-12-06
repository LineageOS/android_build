#!/usr/bin/env python3
#
# Copyright (C) 2026 The Android Open Source Project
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

import argparse
import sys
import time
import grpc
from google.protobuf.json_format import MessageToJson

# Import the client library and generated stubs
from soong_api_client import SoongApiClient
import soong_api_pb2
import soong_api_pb2_grpc

class SoongApiQuery:
    def __init__(self):
        pass

    def run(self):
        parser = argparse.ArgumentParser(
            description="Soong API Query Tool: A native AOSP tool to query build metadata.",
            formatter_class=argparse.RawDescriptionHelpFormatter,
            epilog="""
Usage Examples:
  Example 1: Start a persistent server listening on TCP (default):
    1. Start Soong API server in a terminal:
       $ soong_api_query -i
    2. Query the running server in another terminal:
       $ soong_api_query GetModules --name libc --port <PORT_NUMBER>

  Example 2: Start a persistent server listening on Unix Domain Socket:
    1. Start Soong API server in a terminal:
       $ soong_api_query -i --uds
    2. Query the running server in another terminal:
       $ soong_api_query GetModules --name libc --socket <SOCKET_PATH>

  Example 3: Run one-shot query (starts and stops a private server automatically):
     $ soong_api_query GetModules --name libc
            """
        )

        parser.add_argument(
            "-i", "--interactive",
            action="store_true",
            help="Keep the gRPC server running for external clients."
        )

        parser.add_argument(
            "--uds",
            action="store_true",
            help="Start the persistent server using Unix Domain Socket (UDS) instead of TCP."
        )

        conn_group = parser.add_mutually_exclusive_group()
        conn_group.add_argument(
            "--port",
            type=int,
            help="Connect to an existing server on this port instead of starting a new one."
        )
        conn_group.add_argument(
            "--socket",
            type=str,
            help="Connect to an existing server on this Unix Domain Socket path instead of starting a new one."
        )

        parser.add_argument(
            "--rebuild",
            action=argparse.BooleanOptionalAction,
            default=True,
            help="Rebuild soong_api.db if needed."
        )
        parser.add_argument(
            "method",
            nargs="?",
            help="The gRPC method to call (e.g., GetModules)"
        )

        args, unknown = parser.parse_known_args()

        try:
            # Scenario A: Connect to an existing port or socket (Client-only mode)
            if args.port or args.socket:
                if not args.method:
                    print("Error: A method name is required when using --port or --socket.")
                    sys.exit(1)
                self._execute_remote_query(args.port, args.socket, args.method, unknown)
                return

            # Scenario B: Lifecycle management mode (Starts a server)
            with SoongApiClient(rebuild=args.rebuild, use_uds=args.uds) as client:
                if args.interactive or not args.method:
                    self._show_server_info(client)
                    try:
                        while True:
                            time.sleep(1)
                    except KeyboardInterrupt:
                        print("\nStopping Soong API Server...")
                    return

                self._execute_query(client, args.method, unknown)

        except KeyboardInterrupt:
            print("\nInterrupted.")
        except Exception as e:
            print(f"Fatal Error: {e}")
            sys.exit(1)

    def _show_server_info(self, client):
        """Prints clear instructions on how to query the active server."""
        if client.socket_path:
            conn_target = f"Unix Domain Socket: {client.socket_path}"
            conn_flag = f"--socket {client.socket_path}"
        else:
            conn_target = f"{client.host}:{client.port}"
            conn_flag = f"--port {client.port}"

        print(f"\n🚀 Soong API Server is active on {conn_target}")
        print("=" * 70)
        print("The server is ready. To run queries, open ANOTHER terminal and run:")
        print(f"\n  soong_api_query GetModules --name <MODULE_NAME> {conn_flag}")
        print(f"  soong_api_query GetAllModules {conn_flag}")
        print("\nOr use external tools:")
        if client.port:
            print(f"  - Postman: Create gRPC request to '{client.host}:{client.port}'")
        else:
            print(f"  - Postman / gRPC CLI: Connect via 'unix:{client.socket_path}'")
        print("=" * 70)
        print("Press Ctrl+C to shut down the server.")

    def _execute_remote_query(self, port, socket_path, method_name, raw_params):
        """Connects to an existing port or socket and executes a query."""
        # Allow up to 2GB messages to accommodate large Android target metadata
        MAX_MESSAGE_LENGTH = 2 * 1024 * 1024 * 1024 - 1
        options = [
            ('grpc.max_receive_message_length', MAX_MESSAGE_LENGTH),
            ('grpc.max_send_message_length', MAX_MESSAGE_LENGTH),
        ]
        if socket_path:
            target = f'unix:{socket_path}'
        else:
            target = f'{SoongApiClient.get_loopback_ip()}:{port}'
        channel = grpc.insecure_channel(target, options=options)
        stub = soong_api_pb2_grpc.SnapiServiceStub(channel)

        # We need a dummy client object that has the stub but didn't start a server
        class RemoteClient:
            def __init__(self, stub):
                self.stub = stub

            def GetAllModules(self):
                return self.stub.GetAllModules(soong_api_pb2.GetAllModulesRequest()).modules

            def GetModules(self, names=None, **kwargs):
                return self.stub.GetModules(soong_api_pb2.GetModulesRequest(names=names)).modules

            def GetModulesByInstallPaths(self, install_paths=None, **kwargs):
                return self.stub.GetModulesByInstallPaths(soong_api_pb2.GetModulesByInstallPathsRequest(install_paths=install_paths)).modules

            def GetModulesByBuiltFiles(self, built_files=None, **kwargs):
                return self.stub.GetModulesByBuiltFiles(soong_api_pb2.GetModulesByBuiltFilesRequest(built_files=built_files)).modules

            def GetModulesByTypes(self, types=None, **kwargs):
                return self.stub.GetModulesByTypes(soong_api_pb2.GetModulesByTypesRequest(module_types=types)).modules

            def GetModulesByIds(self, ids=None, **kwargs):
                response = self.stub.GetModulesByIds(soong_api_pb2.GetModulesByIdsRequest(ids=ids))
                return response.modules

            def GetInstalledFiles(self):
                response = self.stub.GetInstalledFiles(soong_api_pb2.GetInstalledFilesRequest())
                return response.installed_files

            def GetAconfigDependencies(self, module_fqns=None):
                request = soong_api_pb2.GetAconfigDependenciesRequest(module_fqns=module_fqns)
                return self.stub.GetAconfigDependencies(request).dependencies

            def GetAconfigConsumers(self, aconfig_packages=None):
                request = soong_api_pb2.GetAconfigConsumersRequest(
                    aconfig_packages=aconfig_packages or []
                )
                return self.stub.GetAconfigConsumers(request).aconfig_consumers

        remote_client = RemoteClient(stub)
        self._execute_query(remote_client, method_name, raw_params)

    def _execute_query(self, client, method_name, raw_params):
        """Common logic to execute a method and print JSON."""
        params = {}
        current_key = None

        # Parse arguments to support lists (e.g., --names libc libm)
        for arg in raw_params:
            if arg.startswith('-'):
                current_key = arg.lstrip('-')
                # Map old singular CLI arguments to new plural argument names internally
                if current_key == "name":
                    current_key = "names"
                elif current_key == "install_path":
                    current_key = "install_paths"
                elif current_key == "built_file":
                    current_key = "built_files"
                elif current_key == "type":
                    current_key = "types"
                elif current_key == "id":
                    current_key = "ids"
                elif current_key == "module_fqn" or current_key == "module_fqns":
                    current_key = "module_fqns"
                elif current_key == "aconfig_package" or current_key == "aconfig_packages":
                    current_key = "aconfig_packages"

                params[current_key] = []
            elif current_key:
                val = arg
                if current_key == "ids":
                    val = arg
                params[current_key].append(val)

        if not hasattr(client, method_name):
            print(f"Error: Unknown method '{method_name}'.")
            sys.exit(1)

        try:
            import json
            method = getattr(client, method_name)
            responses = method(**params)
            if hasattr(responses, 'items'):
                output_dict = {}
                for k, v in responses.items():
                    output_dict[k] = json.loads(MessageToJson(v, preserving_proto_field_name=True))
                print(json.dumps(output_dict, indent=2))
            else:
                for msg in responses:
                    print(MessageToJson(msg, preserving_proto_field_name=True))
        except Exception as e:
            print(f"Error during gRPC call: {e}")

if __name__ == "__main__":
    tool = SoongApiQuery()
    tool.run()
