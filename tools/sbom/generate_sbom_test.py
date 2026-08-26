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

"""Tests for the generate-sbom.py entry point.

This test ensures that generate-sbom.py can be imported and executed without
errors, and generate valid SPDX document metadata.
"""

import unittest
from unittest.mock import patch
import os
import tempfile
import json
import sys
import importlib
import sbom_utils

# import_module is used because 'generate-sbom' has a hyphen and cannot be imported with standard import syntax.
generate_sbom = importlib.import_module("generate-sbom")

class GenerateSbomTest(unittest.TestCase):

  def setUp(self):
    self.test_dir = tempfile.TemporaryDirectory()
    self.output_file = os.path.join(self.test_dir.name, "sbom.spdx.json")
    self.metadata_file = os.path.join(self.test_dir.name, "metadata.csv")

    # Empty values are used for boolean-like fields (is_platform_generated, is_static_lib,
    # is_prebuilt_make_module) because they are evaluated directly in boolean contexts
    # as strings.
    csv_data = (
        "installed_file,module_path,product_copy_files,kernel_module_copy_files,"
        "is_platform_generated,build_output_path,is_static_lib,is_prebuilt_make_module,"
        "soong_module_type,static_libraries,whole_static_libraries\n"
        "out/target/product/vsoc_x86_64/system/bin/init,system/core/init,,,,"
        "out/target/product/vsoc_x86_64/system/bin/init,,,cc_binary,,\n"
    )
    with open(self.metadata_file, 'w') as f:
      f.write(csv_data)

  def tearDown(self):
    self.test_dir.cleanup()

  def test_main_generation(self):
    # Passing "Google" as product manufacturer to test internal mapping to "Google LLC"
    test_args = [
        'generate-sbom.py',
        '--output_file', self.output_file,
        '--metadata', self.metadata_file,
        '--product_mfr', 'Google',
        '--build_version', '12345',
        '--json'
    ]

    with patch.object(generate_sbom.os.path, 'isfile') as mock_isfile:
      mock_isfile.return_value = True
      with patch.object(generate_sbom, 'checksum') as mock_checksum:
        mock_checksum.return_value = 'SHA1: 1234567890abcdef'
        with patch.object(sys, 'argv', test_args):
          generate_sbom.main()

    expected_json_file = self.output_file
    self.assertTrue(os.path.exists(expected_json_file))
    with open(expected_json_file, 'r') as f:
      sbom_json = json.load(f)

    creators = sbom_json.get('creationInfo', {}).get('creators', [])
    self.assertIn('Tool: Android Build Systems generate-sbom-1', creators)
    self.assertIn('Organization: Google LLC', creators)

    namespace = sbom_json.get('documentNamespace', '')
    expected_namespace = sbom_utils.generate_document_namespace('12345')
    self.assertEqual(namespace, expected_namespace)

  def test_unbundled_apk_generation(self):
    """Tests SBOM generation for unbundled APKs.

    This test uses a custom metadata CSV to ensure the build_output_path
    matches the temporary output_file path, which is required for the
    generator to pass its path filter and process the packages.
    """
    output_file = os.path.join(self.test_dir.name, "init.spdx.json")
    metadata_file = os.path.join(self.test_dir.name, "unbundled_metadata.csv")
    build_output_path = os.path.join(self.test_dir.name, "init")

    # We must write a custom CSV because the generator filters metadata by matching
    # build_output_path + '.spdx.json' to the --output_file argument. Since the
    # test must output to a temporary directory (/tmp/...), the CSV's path
    # must be updated to match it.
    csv_data = (
        "installed_file,module_path,product_copy_files,kernel_module_copy_files,"
        "is_platform_generated,build_output_path,is_static_lib,is_prebuilt_make_module,"
        "soong_module_type,static_libraries,whole_static_libraries\n"
        f"out/target/product/vsoc_x86_64/system/bin/init,system/core/init,,,,"
        f"{build_output_path},,,cc_binary,,\n"
    )
    with open(metadata_file, 'w') as f:
      f.write(csv_data)

    test_args = [
        'generate-sbom.py',
        '--output_file', output_file,
        '--metadata', metadata_file,
        '--product_mfr', 'Google',
        '--build_version', '12345',
        '--unbundled_apk',
        '--json'
    ]

    with patch.object(generate_sbom.os.path, 'isfile') as mock_isfile:
      mock_isfile.return_value = True
      with patch.object(generate_sbom, 'checksum') as mock_checksum:
        mock_checksum.return_value = 'SHA1: 1234567890abcdef'
        with patch.object(sys, 'argv', test_args):
          generate_sbom.main()

    self.assertTrue(os.path.exists(output_file))
    with open(output_file, 'r') as f:
      sbom_json = json.load(f)

    self.assertEqual(sbom_json.get('name'), 'prebuilt/12345/init')

    namespace = sbom_json.get('documentNamespace', '')
    expected_namespace = sbom_utils.generate_document_namespace('prebuilt/12345/init')
    self.assertEqual(namespace, expected_namespace)

    # Verify that the package was actually processed and added
    packages = sbom_json.get('packages', [])
    self.assertTrue(len(packages) > 0)
    package_names = [p.get('name') for p in packages]
    self.assertIn('system/core/init', package_names)

  def test_unbundled_apex_generation(self):
    test_args = [
        'generate-sbom.py',
        '--output_file', self.output_file,
        '--metadata', self.metadata_file,
        '--product_mfr', 'Google',
        '--build_version', '12345',
        '--unbundled_apex',
        '--module_name', 'init',
        '--json'
    ]

    with patch.object(generate_sbom.os.path, 'isfile') as mock_isfile:
      mock_isfile.return_value = True
      with patch.object(generate_sbom, 'checksum') as mock_checksum:
        mock_checksum.return_value = 'SHA1: 1234567890abcdef'
        with patch.object(sys, 'argv', test_args):
          generate_sbom.main()

    self.assertTrue(os.path.exists(self.output_file))
    with open(self.output_file, 'r') as f:
      sbom_json = json.load(f)

    self.assertEqual(sbom_json.get('name'), 'prebuilt/12345/init')

    namespace = sbom_json.get('documentNamespace', '')
    expected_namespace = sbom_utils.generate_document_namespace('prebuilt/12345/init')
    self.assertEqual(namespace, expected_namespace)

if __name__ == '__main__':
  unittest.main()
