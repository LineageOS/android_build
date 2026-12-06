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

package com.android.soong.api.common;

/**
 * Represents a parsed and validated name query pattern for Soong modules.
 * Valid query pattern formats are:
 * <ol>
 *   <li><b>MODULE</b>: A normal module name (e.g., "libc"). Does not start with "//" and does not contain a colon.</li>
 *   <li><b>PACKAGE</b>: A package name module (e.g., "//build/soong"). Starts with "//" and does not contain a colon.</li>
 *   <li><b>FQNM</b>: A fully-qualified namespace module (e.g., "//device/generic/goldfish:android.hardware.biometrics.fingerprint-service.ranchu"). Starts with "//" and contains a colon.</li>
 *   <li><b>FQPM</b>: A fully-qualified package module (e.g., "hardware/interfaces/automotive/vehicle/aidl/impl/current/utils/common:VehicleHalUtilHeaders"). Does not start with "//" and contains a colon.</li>
 * </ol>
 */
public class NormalizedModuleName {
    public enum ModuleNameType {
        MODULE,
        PACKAGE,
        FQNM,
        FQPM
    }

    private final ModuleNameType type;
    private final String rawQuery;
    private final String name;
    private final String segment; // The namespace (for FQNM) or path (for FQPM)

    private NormalizedModuleName(ModuleNameType type, String rawQuery, String name, String segment) {
        this.type = type;
        this.rawQuery = rawQuery;
        this.name = name;
        this.segment = segment;
    }

    public ModuleNameType getType() {
        return type;
    }

    public String getRawQuery() {
        return rawQuery;
    }

    public String getName() {
        return name;
    }

    public String getSegment() {
        return segment;
    }

    /**
     * Parses and validates a raw query string into a NormalizedModuleName.
     *
     * @param rawQuery The raw query string name.
     * @return A validated NormalizedModuleName instance.
     * @throws IllegalArgumentException If the query format is invalid.
     */
    public static NormalizedModuleName parse(String rawQuery) {
        if (rawQuery == null) {
            throw new IllegalArgumentException("Query name cannot be null.");
        }
        if (rawQuery.startsWith(":") || (rawQuery.startsWith("/") && !rawQuery.startsWith("//")) || rawQuery.startsWith("///")) {
            throw new IllegalArgumentException("Invalid query pattern: '" + rawQuery + "'. Supported patterns are:\n" +
                "  1. MODULE (no prefix, no colons) -> e.g. 'libc'\n" +
                "  2. PACKAGE (starts with '//', no colons) -> e.g. '//bionic/libc'\n" +
                "  3. FQNM (Fully-Qualified Name Module: starts with '//', contains ':') -> e.g. '//device/generic/goldfish:android.hardware.biometrics.fingerprint-service.ranchu'\n" +
                "  4. FQPM (Fully-Qualified Path Module: no prefix, contains ':') -> e.g. 'hardware/interfaces/automotive/vehicle/aidl/impl/current/utils/common:VehicleHalUtilHeaders'");
        }

        if (rawQuery.startsWith("//")) {
            if (rawQuery.contains(":")) {
                int colonIndex = rawQuery.indexOf(":");
                String namespace = rawQuery.substring(2, colonIndex);
                String moduleName = rawQuery.substring(colonIndex + 1);
                return new NormalizedModuleName(ModuleNameType.FQNM, rawQuery, moduleName, namespace);
            } else {
                return new NormalizedModuleName(ModuleNameType.PACKAGE, rawQuery, rawQuery, null);
            }
        } else {
            if (rawQuery.contains(":")) {
                int colonIndex = rawQuery.indexOf(":");
                String path = rawQuery.substring(0, colonIndex);
                String moduleName = rawQuery.substring(colonIndex + 1);
                return new NormalizedModuleName(ModuleNameType.FQPM, rawQuery, moduleName, path);
            } else {
                return new NormalizedModuleName(ModuleNameType.MODULE, rawQuery, rawQuery, null);
            }
        }
    }
}
