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

"""Tests for the gen_sbom.py entry point.

This test ensures that gen_sbom.py can be imported and executed without module
errors, and generate valid SPDX document metadata.
"""

import unittest
from unittest.mock import patch, MagicMock
import os
import tempfile
import json
import sys
import sbom_utils

import gen_sbom

class GenSbomTest(unittest.TestCase):

  def setUp(self):
    self.test_dir = tempfile.TemporaryDirectory()
    self.output_file = os.path.join(self.test_dir.name, "sbom.spdx.json")

  def tearDown(self):
    self.test_dir.cleanup()

  @patch('compliance_metadata.MetadataDb')
  @patch('gen_sbom.checksum')
  @patch('os.path.isfile')
  @patch('os.path.islink')
  def test_main_generation(self, mock_islink, mock_isfile, mock_checksum, mock_db_class):
    mock_db = MagicMock()
    mock_db_class.return_value = mock_db

    mock_db.get_installed_files.return_value = [
        {
            'installed_file': 'out/target/product/vsoc_x86_64/system/bin/init',
            'module_path': 'system/core/init',
            'product_copy_files': None,
            'kernel_module_copy_files': None,
            'is_platform_generated': False,
            'is_soong_module': False,
            'build_output_path': 'out/target/product/vsoc_x86_64/system/bin/init',
            'is_static_lib': False,
            'is_prebuilt_make_module': False,
            'soong_module_type': 'cc_binary',
            'static_dep_files': '',
            'whole_static_dep_files': ''
        }
    ]
    mock_db.get_soong_module_of_installed_file.return_value = None

    mock_isfile.return_value = True
    mock_islink.return_value = False
    mock_checksum.return_value = 'SHA1: 1234567890abcdef'

    # Passing "Google" as product manufacturer to test internal mapping to
    # "Google LLC"
    test_args = [
        'gen_sbom.py',
        '--output_file', self.output_file,
        '--metadata', 'dummy.db',
        '--product_out', 'out/target/product/vsoc_x86_64',
        '--soong_out', 'out/soong',
        '--build_version', '12345',
        '--product_mfr', 'Google',
        '--json'
    ]

    with patch.object(sys, 'argv', test_args):
      gen_sbom.main()

    expected_json_file = self.output_file
    self.assertTrue(os.path.exists(expected_json_file))
    with open(expected_json_file, 'r') as f:
      sbom_json = json.load(f)

    creators = sbom_json.get('creationInfo', {}).get('creators', [])
    self.assertIn('Tool: Android Build Systems gen_sbom-2', creators)
    self.assertIn('Organization: Google LLC', creators)

    namespace = sbom_json.get('documentNamespace', '')
    expected_namespace = sbom_utils.generate_document_namespace('12345')
    self.assertEqual(namespace, expected_namespace)

  @patch('compliance_metadata.MetadataDb')
  @patch('gen_sbom.checksum')
  @patch('os.path.isfile')
  @patch('os.path.islink')
  def test_unbundled_module_generation(self, mock_islink, mock_isfile, mock_checksum, mock_db_class):
    mock_db = MagicMock()
    mock_db_class.return_value = mock_db

    mock_db.get_installed_files_of_module.return_value = [
        {
            'installed_file': 'out/target/product/vsoc_x86_64/system/bin/init',
            'module_path': 'system/core/init',
            'product_copy_files': None,
            'kernel_module_copy_files': None,
            'is_platform_generated': False,
            'is_soong_module': False,
            'build_output_path': 'out/target/product/vsoc_x86_64/system/bin/init',
            'is_static_lib': False,
            'is_prebuilt_make_module': False,
            'soong_module_type': 'cc_binary',
            'static_dep_files': '',
            'whole_static_dep_files': ''
        }
    ]
    mock_db.get_soong_module_of_installed_file.return_value = None

    mock_isfile.return_value = True
    mock_islink.return_value = False
    mock_checksum.return_value = 'SHA1: 1234567890abcdef'

    test_args = [
        'gen_sbom.py',
        '--output_file', self.output_file,
        '--metadata', 'dummy.db',
        '--product_out', 'out/target/product/vsoc_x86_64',
        '--soong_out', 'out/soong',
        '--build_version', '12345',
        '--product_mfr', 'Google',
        '--unbundled_module', 'init',
        '--json'
    ]

    with patch.object(sys, 'argv', test_args):
      gen_sbom.main()

    expected_json_file = self.output_file
    self.assertTrue(os.path.exists(expected_json_file))
    with open(expected_json_file, 'r') as f:
      sbom_json = json.load(f)

    namespace = sbom_json.get('documentNamespace', '')
    expected_namespace = sbom_utils.generate_document_namespace('prebuilt/12345/init')
    self.assertEqual(namespace, expected_namespace)

if __name__ == '__main__':
  unittest.main()
