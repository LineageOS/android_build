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

package com.android.soong.api.server;

import com.android.soong.api.db.Dao;
import com.android.soong.api.db.SQLiteDao;
import io.grpc.protobuf.services.ProtoReflectionService;
import io.grpc.ServerBuilder;
import io.grpc.netty.shaded.io.grpc.netty.NettyServerBuilder;
import io.grpc.netty.shaded.io.netty.channel.EventLoopGroup;
import io.grpc.netty.shaded.io.netty.channel.epoll.EpollEventLoopGroup;
import io.grpc.netty.shaded.io.netty.channel.epoll.EpollServerDomainSocketChannel;
import io.grpc.netty.shaded.io.netty.channel.unix.DomainSocketAddress;

import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.sql.Connection;
import java.sql.DriverManager;
import java.sql.SQLException;
import java.util.concurrent.TimeUnit;

/**
 * Main entry point for the Soong API Server (SNAPI).
 * <p>
 * Usage: {@code soong_api_server --db_path <path> [--socket <path>] [--port <port>] [--timestamp_file <token>]}
 */
public class Server {
    private io.grpc.Server server;
    private Connection connection;
    private Path timestampFilePath;
    private Path socketFilePath;
    private EventLoopGroup eventLoopGroup;

    private void start(String socketPath, Integer port, String dbPath, String timestampFile) throws IOException, SQLException {
        // 1. Initialize DB Connection
        String url = "jdbc:sqlite:" + dbPath;
        connection = DriverManager.getConnection(url);
        System.out.println("Connected to Soong API database: " + dbPath);

        // 2. Initialize DAO and Service
        Dao dao = new SQLiteDao(connection);
        Service service = new ServiceImpl(dao);
        GrpcServiceImpl grpcService = new GrpcServiceImpl(service);

        // 3. Dispatch Transport Mode
        if (socketPath != null && !socketPath.isEmpty()) {
            // Unix Domain Socket Mode
            Path sockPath = Path.of(socketPath);
            Files.deleteIfExists(sockPath);
            this.socketFilePath = sockPath;

            eventLoopGroup = new EpollEventLoopGroup();
            server = NettyServerBuilder.forAddress(new DomainSocketAddress(socketPath))
                    .channelType(EpollServerDomainSocketChannel.class)
                    .workerEventLoopGroup(eventLoopGroup)
                    .bossEventLoopGroup(eventLoopGroup)
                    .addService(grpcService)
                    .addService(ProtoReflectionService.newInstance())
                    .maxInboundMessageSize(1024 * 1024 * 1024) // 1GB limit for large metadata
                    .build()
                    .start();

            System.out.println("Soong API Server started, listening on Unix Domain Socket: " + socketPath);
            if (timestampFile != null) {
                writeReadySignalToFile(socketPath, timestampFile);
            }
        } else {
            // TCP Mode (Default fallback when --socket is not specified)
            int tcpPort = (port != null) ? port : 0;
            server = ServerBuilder.forPort(tcpPort)
                    .addService(grpcService)
                    .addService(ProtoReflectionService.newInstance())
                    .maxInboundMessageSize(1024 * 1024 * 1024) // 1GB limit for large metadata
                    .build()
                    .start();

            int actualPort = server.getPort();
            System.out.println("Soong API Server started, listening on port " + actualPort);
            if (timestampFile != null) {
                writeReadySignalToFile(String.valueOf(actualPort), timestampFile);
            }
        }

        // 4. Add Shutdown Hook for graceful termination
        Runtime.getRuntime().addShutdownHook(new Thread(() -> {
            System.err.println("*** shutting down SNAPI server since JVM is shutting down");
            try {
                Server.this.stop();
            } catch (InterruptedException e) {
                System.err.println("Server shutdown interrupted: " + e.getMessage());
                Thread.currentThread().interrupt();
            }
            System.err.println("*** SNAPI server shut down");
        }));
    }

    private void writeReadySignalToFile(String content, String timestampFile) throws IOException {
        this.timestampFilePath = Path.of(timestampFile);

        Files.writeString(this.timestampFilePath, content);
        System.out.println("Ready signal written to: " + timestampFilePath);
    }

    private void stop() throws InterruptedException {
        if (server != null) {
            server.shutdown().awaitTermination(30, TimeUnit.SECONDS);
        }

        if (eventLoopGroup != null) {
            eventLoopGroup.shutdownGracefully();
        }

        // Clean up the socket file
        if (socketFilePath != null) {
            try {
                Files.deleteIfExists(socketFilePath);
            } catch (IOException e) {
                System.err.println("Failed to delete socket file: " + e.getMessage());
            }
        }

        // Clean up the ready signal file
        if (timestampFilePath != null) {
            try {
                Files.deleteIfExists(timestampFilePath);
            } catch (IOException e) {
                System.err.println("Failed to delete timestamp file: " + e.getMessage());
            }
        }

        if (connection != null) {
            try {
                connection.close();
                System.out.println("Database connection closed.");
            } catch (SQLException e) {
                System.err.println("Error closing database connection: " + e.getMessage());
            }
        }
    }

    private void blockUntilShutdown() throws InterruptedException {
        if (server != null) {
            server.awaitTermination();
        }
    }

    private static void printUsageAndExit(int exitCode) {
        System.err.println("Usage: soong_api_server --db_path <metadata.db> [--socket <socket_path> | --port <port>] [--timestamp_file <file_path>]");
        System.err.println();
        System.err.println("Options:");
        System.err.println("  --db_path <path>         Path to soong_api.db (required)");
        System.err.println("  --socket <socket_path>   Bind server to Unix Domain Socket at specified path");
        System.err.println("  --port <port>            Bind server to TCP port (default: 0 for ephemeral port assignment)");
        System.err.println("  --timestamp_file <path>  File path to write readiness signal (bound port or socket path)");
        System.exit(exitCode);
    }

    public static void main(String[] args) throws IOException, InterruptedException, SQLException {
        String socketPath = null;
        Integer port = null;
        String dbPath = null;
        String timestampFile = null;

        for (int i = 0; i < args.length; i++) {
            if ("--db_path".equals(args[i]) && i + 1 < args.length) {
                dbPath = args[i + 1];
                i++;
            } else if ("--socket".equals(args[i]) && i + 1 < args.length) {
                socketPath = args[i + 1];
                i++;
            } else if ("--port".equals(args[i]) && i + 1 < args.length) {
                port = Integer.parseInt(args[i + 1]);
                i++;
            } else if ("--timestamp_file".equals(args[i]) && i + 1 < args.length) {
                timestampFile = args[i + 1];
                i++;
            } else if ("--help".equals(args[i]) || "-h".equals(args[i])) {
                printUsageAndExit(0);
            }
        }

        if (socketPath != null && port != null) {
            System.err.println("Error: Cannot specify both --socket and --port. Please specify either --socket or --port, not both.");
            printUsageAndExit(1);
        }

        if (dbPath == null) {
            printUsageAndExit(1);
        }

        if (!new File(dbPath).exists()) {
            System.err.println("Error: Database file not found: " + dbPath);
            System.exit(1);
        }

        final Server server = new Server();
        try {
            server.start(socketPath, port, dbPath, timestampFile);
            server.blockUntilShutdown();
        } catch (Exception e) {
            System.err.println("SNAPI Server failed to start: " + e.getMessage());
            System.exit(1);
        }
    }
}
