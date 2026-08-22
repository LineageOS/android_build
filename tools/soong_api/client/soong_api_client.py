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

import fcntl
import grpc
import os
import platform
import socket
import struct
import subprocess
import tempfile
import time
from pathlib import Path

# Import generated protobuf code
# These come from the genrule :soong_api_python_protoc_gen
import soong_api_pb2
import soong_api_pb2_grpc

# Allow up to 2GB messages to accommodate large Android target metadata
MAX_MESSAGE_LENGTH = 2 * 1024 * 1024 * 1024 -1

class SoongApiClient:
    """
    A Python Client for the Soong API gRPC Service.

    This client handles the lifecycle of the local gRPC server automatically.
    The server can listen on Unix Domain Socket (UDS) or TCP port depending on
    configuration.

    Environment Variables:
        SOONG_API_CLIENT_TIMEOUT (float): Timeout in seconds to wait for the local
            server to start. Defaults to 60.0.
    """

    SOONG_UI_BASH_REL = "build/soong/soong_ui.bash"
    DEFAULT_OUT_DIR = "out"
    DEFAULT_HOST_OUT_REL = "out/host/linux-x86"

    def __init__(self, db_path=None, rebuild=True, verbose=True, use_uds=False, server_path=None):
        """
        Initializes the client.
        Args:
            db_path (str, optional): Path to a custom soong_api.db file.
                If provided, build automation is bypassed.
            rebuild (bool): Whether to trigger 'm soong_api.db' when using
                the standard path. Defaults to True.
            verbose (bool): Print debug logs.
            use_uds (bool): If True, use Unix Domain Socket (UDS). Defaults to False (TCP).
        """
        if not rebuild and db_path and server_path:
            # No need to probe env, for running in ninja
            rebuild = False
            self.server_path = Path(server_path)
        else:
            self._check_os()
            self.android_top = self._find_android_top()
            self.soong_ui = self.android_top / self.SOONG_UI_BASH_REL
            self.server_path = self._resolve_server_path()

        # Handle custom vs standard database path
        if db_path:
            self.db_path = Path(db_path)
            self._is_custom_db = True
        else:
            self.db_path = self._resolve_db_path()
            self._is_custom_db = False

        self.verbose = verbose
        self.use_uds = use_uds
        self._host = SoongApiClient.get_loopback_ip()
        self.server_process = None
        self.channel = None
        self.stub = None
        self._port = None

        timestamp = time.strftime('%Y%m%dT%H%M%S', time.localtime())
        pid = os.getpid()
        tmp_dir = Path(tempfile.gettempdir())
        self.timestamp_file = tmp_dir / f"SoongApiServer-{pid}-{timestamp}"

        if self.use_uds:
            self._socket_path = tmp_dir / f"snapi-{pid}-{timestamp}.sock"
        else:
            self._socket_path = None

        self._ensure_build_artifacts(rebuild)
        self._start_server()

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc_value, traceback):
        self.close()

    @property
    def host(self):
        """Returns the host / loopback IP address used for TCP connections."""
        return self._host

    @property
    def port(self):
        """Returns the port number if connected via TCP, else None."""
        return self._port

    @property
    def socket_path(self):
        """Returns the socket path if connected via UDS, else None."""
        return self._socket_path

    def close(self):
        if self.channel:
            self.channel.close()

        if self.server_process:
            self.log("Shutting down soong_api_server...")
            self.server_process.terminate()
            try:
                self.server_process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                self.server_process.kill()

        if self.use_uds and self._socket_path.exists():
            try:
                self._socket_path.unlink()
            except OSError:
                pass

    @staticmethod
    def get_loopback_ip():
        """
        Gets the IPv4 address of the loopback interface ('lo') directly from the Linux kernel.

        This method is specifically designed for isolated sandbox environments (like NSJail)
        where `/etc/hosts` might not exist, which causes standard methods like
        socket.gethostbyname('localhost') to fail.
        """
        try:
            # Try standard method first, usually '127.0.0.1'.
            return socket.gethostbyname('localhost')
        except socket.gaierror:
            # Fallback to ioctl for NSJail environment, return the first 127.* address.
            ifname = 'lo'
            s = None
            try:
                # Create a dummy UDP ipv4 socket
                s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                # Prepare the C-style struct for ioctl
                # The kernel expects a `struct ifreq`. We allocate a 256-byte buffer to prevent
                # buffer overflow and pack the interface name ('lo') into the beginning of it.
                ifreq_data = struct.pack('256s', ifname.encode('utf-8')[:15])

                # Call ioctl (Input/Output Control)
                # 0x8915 is Linux hex code for SIOCGIFADDR (Socket I/O Control Get Interface Address).
                res = fcntl.ioctl(s.fileno(), 0x8915, ifreq_data)

                # Convert the 4 raw bytes into a human-readable string:
                # Bytes 20-23: The actual 4-byte IPv4 address (e.g., '127.0.1.1')
                return socket.inet_ntoa(res[20:24])

            except Exception:
                return '127.0.0.1'
            finally:
                if s is not None:
                    s.close()

    def log(self, message):
        if self.verbose:
            print(message)

    # --- Public API Methods ---

    def GetAllModules(self):
        """Returns a list of all modules defined in the build system."""
        request = soong_api_pb2.GetAllModulesRequest()
        return self.stub.GetAllModules(request).modules

    def GetModules(self, names=None, **kwargs):
        """
        Query modules by name.
        Args:
            names (str or list of str): The name(s) of the module(s) (e.g., "libc" or ["libc", "libm"]).
        """
        if not names:
            raise ValueError("The 'names' argument is required for GetModules.")

        # Auto-convert string to list for batch query support
        if isinstance(names, str):
            names = [names]

        request = soong_api_pb2.GetModulesRequest(names=names)
        return self.stub.GetModules(request).modules

    def GetModulesByInstallPaths(self, install_paths=None, **kwargs):
        """
        Query modules by their installation path.
        Args:
            install_paths (str or list of str): The installation path(s).
        """
        if not install_paths:
            raise ValueError("The 'install_paths' argument is required for GetModulesByInstallPaths.")

        # Auto-convert string to list for batch query support
        if isinstance(install_paths, str):
            install_paths = [install_paths]

        request = soong_api_pb2.GetModulesByInstallPathsRequest(install_paths=install_paths)
        return self.stub.GetModulesByInstallPaths(request).modules

    def GetModulesByBuiltFiles(self, built_files=None, **kwargs):
        """
        Query modules by their built files.
        Args:
            built_files (str or list of str): The built file path(s).
        """
        if not built_files:
            raise ValueError("The 'built_files' argument is required for GetModulesByBuiltFiles.")

        # Auto-convert string to list for batch query support
        if isinstance(built_files, str):
            built_files = [built_files]

        request = soong_api_pb2.GetModulesByBuiltFilesRequest(built_files=built_files)
        return self.stub.GetModulesByBuiltFiles(request).modules

    def GetModulesByTypes(self, types=None, **kwargs):
        """
        Query modules by their types.
        Args:
            types (str or list of str): The module type(s).
        """
        if not types:
            raise ValueError("The 'types' argument is required for GetModulesByTypes.")

        # Auto-convert string to list for batch query support
        if isinstance(types, str):
            types = [types]

        request = soong_api_pb2.GetModulesByTypesRequest(module_types=types)
        return self.stub.GetModulesByTypes(request).modules

    def GetModulesByIds(self, ids=None, **kwargs):
        """
        Query modules by their database IDs.
        Args:
            ids (int, str or list of int/str): The database ID(s).
        Returns:
            list of Module: A list of Module protobuf messages.
        """
        if not ids:
            raise ValueError("The 'ids' argument is required for GetModulesByIds.")

        # Auto-convert single ID to list for batch query support
        if isinstance(ids, (int, str)):
            ids = [ids]

        # Convert all IDs to string to match proto schema
        ids = [str(x) for x in ids]

        request = soong_api_pb2.GetModulesByIdsRequest(ids=ids)
        response = self.stub.GetModulesByIds(request)
        return response.modules

    def GetConfig(self):
        """Returns configurations of a build."""
        request = soong_api_pb2.GetConfigRequest()
        return self.stub.GetConfig(request)

    def GetInstalledFiles(self, module_id_only=False):
        """Returns installed files info of a build."""
        request = soong_api_pb2.GetInstalledFilesRequest(module_id_only=module_id_only)
        response = self.stub.GetInstalledFiles(request)
        return response.installed_files

    def GetAconfigDependencies(self, module_fqns=None):
        """
        Query aconfig dependencies for the specified starting modules.
        Args:
            module_fqns (str or list of str): The FQNs of the modules (e.g. ["packages/apps/Settings:Settings"]).
        Returns:
            list of ModuleAconfigDependencies: A list of resolved module dependencies.
        """
        if not module_fqns:
            raise ValueError("The 'module_fqns' argument is required for GetAconfigDependencies.")

        if isinstance(module_fqns, str):
            module_fqns = [module_fqns]

        request = soong_api_pb2.GetAconfigDependenciesRequest(module_fqns=module_fqns)
        response = self.stub.GetAconfigDependencies(request)
        return response.dependencies

    def GetAconfigConsumers(self, aconfig_packages=None):
        """
        Query downstream aconfig consumers for the specified aconfig package(s).
        Args:
            aconfig_packages (str or list of str): Aconfig package name(s).
        Returns:
            list of AconfigConsumers: A list of consumer results.
        """
        if not aconfig_packages:
            raise ValueError("The 'aconfig_packages' argument is required for GetAconfigConsumers.")

        if isinstance(aconfig_packages, str):
            aconfig_packages = [aconfig_packages]

        request = soong_api_pb2.GetAconfigConsumersRequest(
            aconfig_packages=aconfig_packages
        )
        response = self.stub.GetAconfigConsumers(request)
        return response.aconfig_consumers

    # --- Internal Methods ---

    def _check_os(self):
        if platform.system() != 'Linux':
            raise OSError("SoongApiClient currently supports Linux only.")

    def _find_android_top(self):
        env_top = os.environ.get('ANDROID_BUILD_TOP')
        if env_top:
            return Path(env_top)

        # Fallback: Check CWD
        cwd = Path.cwd()
        if (cwd / self.SOONG_UI_BASH_REL).exists():
            return cwd

        raise FileNotFoundError(
            "Could not locate Android Root. Please set ANDROID_BUILD_TOP "
            "or run from the root of the source tree."
        )

    def _resolve_server_path(self):
        # Use ANDROID_HOST_OUT if available (e.g. out/host/linux-x86)
        host_out = os.environ.get('ANDROID_HOST_OUT')
        if host_out:
            return Path(host_out) / "bin/soong_api_server"

        return self.android_top / self.DEFAULT_HOST_OUT_REL / "bin/soong_api_server"

    def _resolve_db_path(self):
        # Use OUT_DIR if available, otherwise default to "out"
        out_dir = os.environ.get('OUT_DIR', self.DEFAULT_OUT_DIR)
        out_path = Path(out_dir)

        # Handle relative OUT_DIR (relative to top)
        if not out_path.is_absolute():
            out_path = self.android_top / out_path

        product = os.environ.get('TARGET_PRODUCT', 'generic')
        return out_path / "soong" / "soong_api" / product / "soong_api.db"

    def _ensure_build_artifacts(self, rebuild):
        """Follows the Decision Logic for custom vs. standard DB paths."""
        # Case 1: Custom DB Path - Bypass build logic and only check existence
        if self._is_custom_db:
            if not self.db_path.exists():
                raise FileNotFoundError(f"Custom database file not found: {self.db_path}")
            return

        # Case 2: Standard DB Path - Freshness-first, Existence-fallback logic
        artifacts_exist = self.server_path.exists() and self.db_path.exists()
        has_lunch = os.environ.get('TARGET_PRODUCT') is not None

        if has_lunch:
            if rebuild or not artifacts_exist:
                self.log("Ensuring Soong API artifacts are up-to-date...")
                self._run_build()
            return

        if artifacts_exist:
            self.log("Warning: Build environment not detected. Using existing soong_api.db (may be stale).")
            return

        raise EnvironmentError(
            "Soong API artifacts are missing and build environment (lunch) is not set. "
            "Please run 'lunch' first or ensure soong_api.db exists."
        )

    def _run_build(self):
        cmd = [str(self.soong_ui), "--make-mode", "soong_api.db", "soong_api_server"]
        try:
            # Redirect output to inherit to show build progress
            subprocess.check_call(cmd, cwd=self.android_top)
            self.log("Build successful.")
        except subprocess.CalledProcessError as e:
            raise RuntimeError(f"Build failed with exit code: {e.returncode}") from e

    def _start_server(self):
        self.log("Starting soong_api_server...")

        cmd = [
            str(self.server_path),
            "--db_path", str(self.db_path),
            "--timestamp_file", str(self.timestamp_file),
        ]
        if self.use_uds:
            cmd.extend(["--socket", str(self._socket_path)])

        self.server_process = subprocess.Popen(
            cmd,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.STDOUT
        )

        ready_content = self._wait_for_ready_file(self.timestamp_file)
        self._create_channel(ready_content)

    def _wait_for_ready_file(self, timestamp_file):
        """Waits for the server to write a ready signal file.

        The timeout can be configured using the SOONG_API_CLIENT_TIMEOUT environment
        variable. Defaults to 60.0 seconds.
        """
        start_time = time.time()
        timeout_env = os.environ.get("SOONG_API_CLIENT_TIMEOUT")
        try:
            timeout = float(timeout_env) if timeout_env else 60.0
        except ValueError:
            timeout = 60.0

        while time.time() - start_time < timeout:
            if self.server_process.poll() is not None:
                msg = "Server process exited prematurely."
                if self._socket_path:
                    msg += f" Socket path: {self._socket_path} (length={len(str(self._socket_path))} chars)."
                raise RuntimeError(msg)

            if timestamp_file.exists():
                try:
                    content = timestamp_file.read_text().strip()
                    if content:
                        return len(content) if self.use_uds else int(content)
                except (ValueError, OSError):
                    # File might be partially written or locked
                    pass

            time.sleep(0.1)

        raise TimeoutError(
            f"Timed out waiting for server startup file: {timestamp_file}. "
            f"If the server takes too long to start, try increasing the timeout "
            f"by setting the SOONG_API_CLIENT_TIMEOUT environment variable (in seconds)."
        )

    def _create_channel(self, ready_content):
        options = [
            ('grpc.max_receive_message_length', MAX_MESSAGE_LENGTH),
            ('grpc.max_send_message_length', MAX_MESSAGE_LENGTH),
        ]
        if self.use_uds:
            target_path = str(self._socket_path)
            self.channel = grpc.insecure_channel(f'unix:{target_path}', options=options)
            self.log(f"Server detected on Unix Domain Socket: {target_path}.")
        else:
            self._port = int(ready_content)
            self.channel = grpc.insecure_channel(f'{self._host}:{self._port}', options=options)
            self.log(f"Server detected on TCP port {self._port}.")

        self.stub = soong_api_pb2_grpc.SnapiServiceStub(self.channel)
