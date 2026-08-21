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

import com.android.soong.api.proto.GetAllModulesRequest;
import com.android.soong.api.proto.GetAllModulesResponse;
import com.android.soong.api.proto.GetInstalledFilesRequest;
import com.android.soong.api.proto.GetInstalledFilesResponse;
import com.android.soong.api.proto.GetModulesByBuiltFilesRequest;
import com.android.soong.api.proto.GetModulesByBuiltFilesResponse;
import com.android.soong.api.proto.GetModulesByInstallPathsRequest;
import com.android.soong.api.proto.GetModulesByInstallPathsResponse;
import com.android.soong.api.proto.GetModulesByTypesRequest;
import com.android.soong.api.proto.GetModulesByTypesResponse;
import com.android.soong.api.proto.GetModulesByIdsRequest;
import com.android.soong.api.proto.GetModulesByIdsResponse;
import com.android.soong.api.proto.GetModulesRequest;
import com.android.soong.api.proto.GetModulesResponse;
import com.android.soong.api.proto.InstalledFile;
import com.android.soong.api.proto.Module;
import com.android.soong.api.proto.Config;
import com.android.soong.api.proto.GetConfigRequest;
import com.android.soong.api.proto.GetConfigResponse;
import com.android.soong.api.proto.GetAconfigDependenciesRequest;
import com.android.soong.api.proto.GetAconfigDependenciesResponse;
import com.android.soong.api.proto.ModuleAconfigDependencies;
import com.android.soong.api.proto.GetAconfigConsumersRequest;
import com.android.soong.api.proto.GetAconfigConsumersResponse;
import com.android.soong.api.proto.AconfigConsumers;
import com.android.soong.api.proto.SnapiServiceGrpc;
import io.grpc.ManagedChannel;
import io.grpc.ManagedChannelBuilder;
import io.grpc.netty.shaded.io.grpc.netty.NettyChannelBuilder;
import io.grpc.netty.shaded.io.netty.channel.EventLoopGroup;
import io.grpc.netty.shaded.io.netty.channel.epoll.EpollDomainSocketChannel;
import io.grpc.netty.shaded.io.netty.channel.epoll.EpollEventLoopGroup;
import io.grpc.netty.shaded.io.netty.channel.unix.DomainSocketAddress;
import java.io.File;
import java.io.IOException;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.NetworkInterface;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.time.LocalDateTime;
import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.TimeUnit;

/**
 * A Java Client for the Soong API gRPC Service.
 *
 * <p>This client handles the lifecycle of the local gRPC server automatically.
 * On initialization, it checks for the existence of {@code soong_api.db}. By default,
 * it triggers a build using the Android build system to ensure data freshness.
 * The server can listen on Unix Domain Socket (UDS) or TCP port depending on configuration.
 *
 * <p>The startup timeout can be configured using the environment variable
 * {@code SOONG_API_CLIENT_TIMEOUT} (in seconds). Defaults to 60 seconds.
 *
 * <p>Implements {@link AutoCloseable} to ensure the server process is terminated
 * when the client is closed.
 */
public class SoongApiClient implements AutoCloseable {

    private static final String SOONG_UI_BASH_REL = "build/soong/soong_ui.bash";
    // Default relative paths if environment variables are not set.
    private static final String DEFAULT_HOST_OUT_REL = "out/host/linux-x86";
    private static final String DEFAULT_OUT_DIR_REL = "out";
    private static final int MAX_MESSAGE_SIZE = Integer.MAX_VALUE;

    private final Path androidTop;
    private final Path serverBinary;
    private final Path databasePath;
    private final boolean isCustomDb;
    private final boolean useUds;
    private final File timestampFile;
    private final File socketFile;

    private Process serverProcess;
    private ManagedChannel channel;
    private EventLoopGroup eventLoopGroup;
    private SnapiServiceGrpc.SnapiServiceBlockingStub blockingStub;
    private int port;
    private boolean verbose;

    /**
     * Standard constructor using environment build paths and enabling rebuild by default.
     */
    public SoongApiClient() throws IOException, InterruptedException {
        this(null, true, true, false);
    }

    /**
     * Constructor allowing custom database path and rebuild control.
     *
     * @param customDbPath Path to an existing soong_api.db. If provided, build logic is bypassed.
     * @param rebuild Whether to trigger 'm soong_api.db' when using standard paths.
     */
    public SoongApiClient(String customDbPath, boolean rebuild) throws IOException, InterruptedException {
        this(customDbPath, rebuild, true, false);
    }

    public SoongApiClient(String customDbPath, boolean rebuild, boolean verbose) throws IOException, InterruptedException {
        this(customDbPath, rebuild, verbose, false);
    }

    public SoongApiClient(String customDbPath, boolean rebuild, boolean verbose, boolean useUds) throws IOException, InterruptedException {
        this.verbose = verbose;
        this.useUds = useUds;
        checkOs();
        this.androidTop = findAndroidTop();
        this.serverBinary = resolveServerBinary();

        if (customDbPath != null) {
            this.databasePath = Paths.get(customDbPath);
            this.isCustomDb = true;
        } else {
            this.databasePath = resolveDatabasePath();
            this.isCustomDb = false;
        }

        String timestamp = LocalDateTime.now(ZoneId.systemDefault()).format(DateTimeFormatter.ofPattern("yyyyMMdd'T'HHmmss"));
        String pid = String.valueOf(ProcessHandle.current().pid());
        String tempDirPath = System.getProperty("java.io.tmpdir");
        this.timestampFile = new File(tempDirPath, "SoongApiServer-" + pid + "-" + timestamp);
        this.socketFile = this.useUds ? new File(tempDirPath, "snapi-" + pid + "-"  + timestamp + ".sock") : null;

        ensureBuildArtifacts(rebuild);
        startServer();
    }

    /**
     * Returns the socket file if connected via UDS.
     */
    public File getSocketFile() {
        return this.socketFile;
    }

    /**
     * Returns the port number the local server is listening on.
     */
    public int getPort() {
        return this.port;
    }

    private void log(String message) {
        if (verbose) {
            System.out.println(message);
        }
    }

    // --- Public API Methods ---

    /**
     * Returns a list of all modules defined in the build system.
     */
    public List<Module> getAllModules() {
        return blockingStub.getAllModules(GetAllModulesRequest.getDefaultInstance()).getModulesList();
    }

    /**
     * Query modules by a list of names.
     *
     * @param names A list of module names (e.g., ["libc", "Settings"]).
     * @return A list of modules matching the names.
     */
    public List<Module> getModules(List<String> names) {
        GetModulesRequest request = GetModulesRequest.newBuilder().addAllNames(names).build();
        return blockingStub.getModules(request).getModulesList();
    }

    /**
     * Query modules by their installation paths.
     *
     * @param installPaths A list of installation paths.
     * @return A list of modules contributing to those paths.
     */
    public List<Module> getModulesByInstallPaths(List<String> installPaths) {
        GetModulesByInstallPathsRequest request =
                GetModulesByInstallPathsRequest.newBuilder().addAllInstallPaths(installPaths).build();
        return blockingStub.getModulesByInstallPaths(request).getModulesList();
    }

    /**
     * Query modules by their built files.
     *
     * @param builtFiles A list of built files.
     * @return A list of modules matching the built files.
     */
    public List<Module> getModulesByBuiltFiles(List<String> builtFiles) {
        GetModulesByBuiltFilesRequest request =
                GetModulesByBuiltFilesRequest.newBuilder().addAllBuiltFiles(builtFiles).build();
        return blockingStub.getModulesByBuiltFiles(request).getModulesList();
    }

    /**
     * Query modules by a list of types.
     *
     * @param types A list of module types.
     * @return A list of modules matching the types.
     */
    public List<Module> getModulesByTypes(List<String> types) {
        GetModulesByTypesRequest request =
                GetModulesByTypesRequest.newBuilder().addAllModuleTypes(types).build();
        return blockingStub.getModulesByTypes(request).getModulesList();
    }

    /**
     * Query modules by a list of database IDs.
     *
     * @param ids A list of database IDs.
     * @return A list of modules matching the IDs.
     */
    public List<Module> getModulesByIds(List<String> ids) {
        GetModulesByIdsRequest request =
                GetModulesByIdsRequest.newBuilder().addAllIds(ids).build();
        return blockingStub.getModulesByIds(request).getModulesList();
    }

    /**
     * Query the build configuration.
     *
     * @return The Config proto.
     */
    public Config getConfig() {
        GetConfigResponse response =
                blockingStub.getConfig(GetConfigRequest.getDefaultInstance());
        return response.getConfig();
    }

    public List<InstalledFile> getInstalledFiles() {
        return getInstalledFiles(false);
    }

    public List<InstalledFile> getInstalledFiles(boolean module_id_only) {
        GetInstalledFilesResponse response =
            blockingStub.getInstalledFiles(
                GetInstalledFilesRequest.newBuilder().setModuleIdOnly(module_id_only).build());
        return response.getInstalledFilesList();
    }

    /**
     * Query aconfig dependencies for the specified starting modules.
     *
     * @param moduleFqns A list of module names or FQNs.
     * @return A list of resolved module dependencies.
     */
    public List<ModuleAconfigDependencies> getAconfigDependencies(List<String> moduleFqns) {
        GetAconfigDependenciesRequest request =
            GetAconfigDependenciesRequest.newBuilder().addAllModuleFqns(moduleFqns).build();
        return blockingStub.getAconfigDependencies(request).getDependenciesList();
    }

    /**
     * Query downstream aconfig consumers for the specified aconfig package(s).
     *
     * @param aconfigPackages A list of aconfig package names.
     * @return A list of consumer results.
     */
    public List<AconfigConsumers> getAconfigConsumers(List<String> aconfigPackages) {
        GetAconfigConsumersRequest.Builder builder = GetAconfigConsumersRequest.newBuilder();
        if (aconfigPackages != null) {
            builder.addAllAconfigPackages(aconfigPackages);
        }
        return blockingStub.getAconfigConsumers(builder.build()).getAconfigConsumersList();
    }

    // --- Lifecycle and Internal Management Methods ---

    /**
     * Gets the IPv4 address of the loopback interface ('lo').
     * Tries standard resolution first, falling back to direct kernel interface inspection
     * for isolated sandbox environments (e.g. NSJail) where /etc/hosts may be missing.
     */
    private static String getLoopbackIp() {
        try {
            // Try standard method first, usually "127.0.0.1".
            return InetAddress.getByName("localhost").getHostAddress();
        } catch (Exception ignored) {
            // Fallback to interface enumeration, returning the first 127.* IPv4 address.
            try {
                NetworkInterface lo = NetworkInterface.getByName("lo");
                if (lo != null) {
                    Enumeration<InetAddress> addrs = lo.getInetAddresses();
                    while (addrs.hasMoreElements()) {
                        InetAddress addr = addrs.nextElement();
                        if (addr instanceof Inet4Address) {
                            return addr.getHostAddress();
                        }
                    }
                }
                Enumeration<NetworkInterface> interfaces = NetworkInterface.getNetworkInterfaces();
                while (interfaces.hasMoreElements()) {
                    NetworkInterface iface = interfaces.nextElement();
                    Enumeration<InetAddress> addrs = iface.getInetAddresses();
                    while (addrs.hasMoreElements()) {
                        InetAddress addr = addrs.nextElement();
                        String ip = addr.getHostAddress();
                        if (ip.startsWith("127.")) {
                            return ip;
                        }
                    }
                }
            } catch (Exception e) {
                // Ignore fallback exceptions
            }
            return "127.0.0.1";
        }
    }

    private void checkOs() {
        String os = System.getProperty("os.name").toLowerCase(Locale.US);
        if (!os.contains("linux")) {
            throw new UnsupportedOperationException("SoongApiClient currently supports Linux only.");
        }
    }

    private Path findAndroidTop() throws IOException {
        String envTop = System.getenv("ANDROID_BUILD_TOP");
        if (envTop != null && !envTop.isEmpty()) {
            return Paths.get(envTop);
        }
        Path cwd = Paths.get(".").toAbsolutePath().normalize();
        if (Files.exists(cwd.resolve(SOONG_UI_BASH_REL))) {
            return cwd;
        }
        throw new IOException("Could not locate Android Root. Please set ANDROID_BUILD_TOP.");
    }

    /**
     * Resolves the server binary path, respecting ANDROID_HOST_OUT if set.
     */
    private Path resolveServerBinary() {
        String hostOut = System.getenv("ANDROID_HOST_OUT");
        if (hostOut != null && !hostOut.isEmpty()) {
            return Paths.get(hostOut).resolve("bin/soong_api_server");
        }
        return androidTop.resolve(DEFAULT_HOST_OUT_REL).resolve("bin/soong_api_server");
    }

    /**
     * Resolves the database path, respecting OUT_DIR if set.
     */
    private Path resolveDatabasePath() {
        String outDir = System.getenv("OUT_DIR");
        Path baseOut;
        if (outDir != null && !outDir.isEmpty()) {
            baseOut = Paths.get(outDir);
            if (!baseOut.isAbsolute()) {
                baseOut = androidTop.resolve(baseOut);
            }
        } else {
            baseOut = androidTop.resolve(DEFAULT_OUT_DIR_REL);
        }
        String product = System.getenv("TARGET_PRODUCT");
        if (product == null || product.isEmpty()) {
            product = "generic";
        }
        return baseOut.resolve("soong/soong_api").resolve(product).resolve("soong_api.db");
    }

    private void ensureBuildArtifacts(boolean rebuild) throws IOException, InterruptedException {
        if (isCustomDb) {
            if (!Files.exists(databasePath)) {
                throw new IOException("Custom database file not found: " + databasePath);
            }
            return;
        }

        boolean artifactsExist = Files.exists(serverBinary) && Files.exists(databasePath);
        String targetProduct = System.getenv("TARGET_PRODUCT");

        // Ideal Case: Lunch exists, ensure freshness
        if (targetProduct != null && !targetProduct.isEmpty()) {
            if (rebuild || !artifactsExist) {
                log("Ensuring Soong API artifacts are up-to-date...");
                runBuild();
            }
            return;
        }

        // Fallback Case: No lunch, use existing if available
        if (artifactsExist) {
            log("Warning: Build environment not detected. Using existing database.");
            return;
        }

        throw new IOException("Soong API artifacts missing and 'lunch' environment not set.");
    }

    private void runBuild() throws IOException, InterruptedException {
        ProcessBuilder pb = new ProcessBuilder(
                androidTop.resolve(SOONG_UI_BASH_REL).toString(),
                "--make-mode",
                "soong_api.db",
                "soong_api_server");

        pb.directory(androidTop.toFile());
        pb.inheritIO();
        int exitCode = pb.start().waitFor();
        if (exitCode != 0) {
            throw new IOException("Build failed with exit code: " + exitCode);
        }
    }

    private void startServer() throws IOException {
        log("Starting soong_api_server...");

        List<String> cmd = new ArrayList<>(List.of(
            serverBinary.toString(),
            "--db_path", databasePath.toString(),
            "--timestamp_file", timestampFile.toString()
        ));
        if (this.useUds) {
            cmd.addAll(List.of("--socket", socketFile.toString()));
        }

        ProcessBuilder pb = new ProcessBuilder(cmd);
        pb.redirectErrorStream(true);
        serverProcess = pb.start();

        // Wait for the server to write its transport content to the temporary file
        int readyResult = waitForReadyFile(timestampFile);
        createChannel(readyResult);
    }

    private int waitForReadyFile(File timestampFile) throws IOException {
        long start = System.currentTimeMillis();
        long timeoutMs = 60000; // Default 60 seconds

        String envTimeout = System.getenv("SOONG_API_CLIENT_TIMEOUT");
        if (envTimeout != null && !envTimeout.isEmpty()) {
            try {
                timeoutMs = Long.parseLong(envTimeout) * 1000;
            } catch (NumberFormatException e) {
                // Keep the default timeout if parsing fails
            }
        }

        while (System.currentTimeMillis() - start < timeoutMs) {
            if (!serverProcess.isAlive()) {
                StringBuilder msg = new StringBuilder("Server process exited prematurely.");
                if (this.socketFile != null) {
                    msg.append(" Socket path: ").append(this.socketFile.getAbsolutePath())
                       .append(" (length=").append(this.socketFile.getAbsolutePath().length()).append(" chars).");
                }
                try {
                    String output = new String(serverProcess.getInputStream().readAllBytes()).trim();
                    if (!output.isEmpty()) {
                        msg.append("\nOutput:\n").append(output);
                    }
                } catch (IOException ignored) {
                }
                throw new IOException(msg.toString());
            }
            if (timestampFile.exists()) {
                try {
                    String content = Files.readString(timestampFile.toPath()).trim();
                    if (!content.isEmpty()) {
                        if (!this.useUds) {
                            return Integer.parseInt(content);
                        } else {
                            return content.length();
                        }
                    }
                } catch (NumberFormatException ignored) {
                    // File might be in the middle of being written
                }
            }
            try {
                TimeUnit.MILLISECONDS.sleep(100);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                throw new IOException("Interrupted while waiting for server ready file.", e);
            }
        }
        throw new IOException(
                "Timed out waiting for server ready file: " + timestampFile + ". "
                + "If the server takes too long to start, try increasing the timeout "
                + "by setting the SOONG_API_CLIENT_TIMEOUT environment variable (in seconds)."
        );
    }

    private void createChannel(int readyResult) {
        if (this.useUds) {
            String sockPathStr = this.socketFile.getAbsolutePath();
            this.eventLoopGroup = new EpollEventLoopGroup();
            this.channel = NettyChannelBuilder.forAddress(new DomainSocketAddress(sockPathStr))
                .channelType(EpollDomainSocketChannel.class)
                .eventLoopGroup(eventLoopGroup)
                .usePlaintext()
                .maxInboundMessageSize(MAX_MESSAGE_SIZE)
                .build();
        } else {
            this.port = readyResult;
            this.channel = ManagedChannelBuilder.forAddress(getLoopbackIp(), this.port)
                .usePlaintext()
                .maxInboundMessageSize(MAX_MESSAGE_SIZE)
                .build();
        }
        this.blockingStub = SnapiServiceGrpc.newBlockingStub(channel);
    }

    @Override
    public void close() {
        if (channel != null) {
            channel.shutdown();
            try {
                if (!channel.awaitTermination(2, TimeUnit.SECONDS)) {
                    channel.shutdownNow();
                }
            } catch (InterruptedException e) {
                channel.shutdownNow();
            }
        }

        if (this.useUds) {
            if (eventLoopGroup != null) {
                try {
                    eventLoopGroup.shutdownGracefully().sync();
                } catch (InterruptedException e) {
                    e.printStackTrace();
                }
            }
            if (socketFile.exists()) {
                socketFile.delete();
            }
        }

        if (serverProcess != null) {
            log("Shutting down soong_api_server...");
            serverProcess.destroy();
            try {
                if (!serverProcess.waitFor(2, TimeUnit.SECONDS)) {
                    serverProcess.destroyForcibly();
                }
            } catch (InterruptedException e) {
                serverProcess.destroyForcibly();
            }
        }
    }
}
