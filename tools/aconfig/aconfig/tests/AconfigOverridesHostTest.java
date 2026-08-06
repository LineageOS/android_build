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

package com.android.aconfig.test;

import com.android.tradefed.testtype.DeviceJUnit4ClassRunner;
import com.android.tradefed.testtype.junit4.BaseHostJUnit4Test;
import org.junit.Test;
import org.junit.runner.RunWith;
import java.io.File;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.stream.Stream;

// TODO: Next steps - Add a custom config and alert to this test
@RunWith(DeviceJUnit4ClassRunner.class)
public class AconfigOverridesHostTest extends BaseHostJUnit4Test {

    @Test
    public void testNoForcefullyOverriddenFlags() throws Exception {
        String outDir = System.getenv("OUT_DIR");
        if (outDir == null || outDir.isEmpty()) {
            outDir = "out";
        }
        Path root = Paths.get(outDir);
        if (!Files.exists(root)) {
            System.out.println("No OUT_DIR found, skipping test");
            return;
        }

        boolean foundOverrides = false;
        StringBuilder errorMsg = new StringBuilder("WARNING: Forcefully overridden flags found in:\n");
        try (Stream<Path> paths = Files.walk(root)) {
            paths.filter(Files::isRegularFile)
                 .filter(p -> p.toString().endsWith("overrides.txt"))
                 .forEach(p -> {
                     try {
                         String content = new String(Files.readAllBytes(p)).trim();
                         if (!content.isEmpty()) {
                             System.err.println("WARNING: Forcefully overridden flags found in: " + p);
                             System.err.println(content);
                             errorMsg.append("File: ").append(p).append("\n").append(content).append("\n");
                         }
                     } catch (Exception e) {
                         System.err.println("Failed to read " + p);
                     }
                 });
        }
        if (errorMsg.toString().length() > "WARNING: Forcefully overridden flags found in:\n".length()) {
            org.junit.Assert.fail(errorMsg.toString());
        }
    }
}
