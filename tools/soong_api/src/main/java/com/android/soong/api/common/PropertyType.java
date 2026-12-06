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
 * Represents the type of module properties normalized into the properties table.
 */
public enum PropertyType {
    INSTALL_FILES(1, "install_files"),
    BUILT_FILES(2, "built_files");

    private final int id;
    private final String jsonName;

    PropertyType(int id, String jsonName) {
        this.id = id;
        this.jsonName = jsonName;
    }

    public int getId() {
        return id;
    }

    public String getJsonName() {
        return jsonName;
    }
}
