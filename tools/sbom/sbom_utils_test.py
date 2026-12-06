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

"""Unit tests for sbom_utils."""

import unittest
import uuid
import sbom_utils


class SbomUtilsTest(unittest.TestCase):

  def test_generate_document_namespace(self):
    doc_name = 'test_doc'
    namespace = sbom_utils.generate_document_namespace(doc_name)

    # Verify prefix
    self.assertTrue(namespace.startswith('https://spdx.google/'))

    # Verify suffix is a valid UUID
    uuid_str = namespace.removeprefix('https://spdx.google/')
    try:
      u = uuid.UUID(uuid_str)
    except ValueError:
      self.fail(f'Namespace suffix {uuid_str} is not a valid UUID')

    # Verify UUID version is 5 (SHA1 based)
    self.assertEqual(u.version, 5)

    # Verify determinism (same input -> same output)
    namespace2 = sbom_utils.generate_document_namespace(doc_name)
    self.assertEqual(namespace, namespace2)

    # Verify uniqueness (different input -> different output)
    namespace_diff = sbom_utils.generate_document_namespace('other_doc')
    self.assertNotEqual(namespace, namespace_diff)

    # Verify expected UUID value based on URL
    expected_uuid = uuid.uuid5(
        uuid.NAMESPACE_URL, f'https://spdx.google/android/{doc_name}'
    )
    self.assertEqual(uuid_str, str(expected_uuid))


if __name__ == '__main__':
  unittest.main()
