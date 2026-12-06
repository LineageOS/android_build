# Copyright 2026, The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

"""Tests for test_discovery_agent.py"""

import json
import os
import subprocess
from unittest import mock
import ci_test_lib
from pyfakefs import fake_filesystem_unittest
import test_discovery_agent


class TestDiscoveryAgentTest(fake_filesystem_unittest.TestCase):

  def setUp(self):
    self.setUpPyfakefs()
    os_environ_patcher = mock.patch.dict('os.environ', {'TOP': '/top'})
    self.addCleanup(os_environ_patcher.stop)
    os_environ_patcher.start()

    subprocess_run_patcher = mock.patch('subprocess.run')
    self.addCleanup(subprocess_run_patcher.stop)
    self.mock_subprocess_run = subprocess_run_patcher.start()

    self.fs.create_dir('/top/out')

  def test_discover_test_zip_regexes_missing_key_raises_error(self):
    def fake_run(*args, **kwargs):
      discovery_file = os.path.join('/top/out', 'test_discovery_agent.txt')
      with open(discovery_file, 'w') as f:
        json.dump({}, f)
      return mock.MagicMock(stdout='')

    self.mock_subprocess_run.side_effect = fake_run

    agent = test_discovery_agent.TestDiscoveryAgent(tradefed_args=[])
    with self.assertRaises(test_discovery_agent.TestDiscoveryError):
      agent.discover_test_zip_regexes()

  def test_discover_test_zip_regexes_empty_list_succeeds(self):
    def fake_run(*args, **kwargs):
      discovery_file = os.path.join('/top/out', 'test_discovery_agent.txt')
      with open(discovery_file, 'w') as f:
        json.dump({'TestZipRegexes': []}, f)
      return mock.MagicMock(stdout='')

    self.mock_subprocess_run.side_effect = fake_run

    agent = test_discovery_agent.TestDiscoveryAgent(tradefed_args=[])
    self.assertEqual(agent.discover_test_zip_regexes(), [])

  def test_discover_test_mapping_test_modules_missing_key_raises_error(self):
    def fake_run(*args, **kwargs):
      discovery_file = os.path.join('/top/out', 'test_discovery_agent.txt')
      with open(discovery_file, 'w') as f:
        json.dump({}, f)
      return mock.MagicMock(stdout='')

    self.mock_subprocess_run.side_effect = fake_run

    agent = test_discovery_agent.TestDiscoveryAgent(tradefed_args=[])
    with self.assertRaises(test_discovery_agent.TestDiscoveryError):
      agent.discover_test_mapping_test_modules()

  def test_discover_test_mapping_test_modules_empty_list_succeeds(self):
    def fake_run(*args, **kwargs):
      discovery_file = os.path.join('/top/out', 'test_discovery_agent.txt')
      with open(discovery_file, 'w') as f:
        json.dump({'TestModules': [], 'TestDependencies': []}, f)
      return mock.MagicMock(stdout='')

    self.mock_subprocess_run.side_effect = fake_run

    agent = test_discovery_agent.TestDiscoveryAgent(tradefed_args=[])
    self.assertEqual(agent.discover_test_mapping_test_modules(), ([], []))


if __name__ == '__main__':
  ci_test_lib.main()
