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

"""Utility functions for SBOM generation."""

import uuid

# The Google conformance checker requires the document namespace to be strictly
# in the format 'https://spdx.google/<uuid>' where <uuid> is a valid UUID.
# Any additional path segments (like 'android/') in the URL suffix will fail validation.
# We use UUID v5 to ensure reproducibility of the namespace across builds.
GOOGLE_SPDX_NAMESPACE_PREFIX = 'https://spdx.google/'
# We use 'android/' as a prefix in the input to the UUID generator to scope
# the UUIDs to Android and prevent collisions with other Google projects.
ANDROID_NAMESPACE_PREFIX = 'android/'


def generate_document_namespace(doc_name: str) -> str:
  """Generates a unique document namespace URI using UUID v5."""
  # We use uuid.NAMESPACE_URL which requires the input name to be a valid URL.
  # Therefore, we prepend GOOGLE_SPDX_NAMESPACE_PREFIX (https://spdx.google/)
  # to the input name, even though we also append the resulting UUID to it
  # in the return value. The input URL (logical path) and output URL (SPDX namespace)
  # are semantically different.
  namespace_uuid = uuid.uuid5(
      uuid.NAMESPACE_URL,
      f'{GOOGLE_SPDX_NAMESPACE_PREFIX}{ANDROID_NAMESPACE_PREFIX}{doc_name}',
  )
  return f'{GOOGLE_SPDX_NAMESPACE_PREFIX}{namespace_uuid}'
