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

import os
import common

def AddOtaRecoveryContainer(output_zip):
  """Builds and adds the ota_recovery_container.img to the target files."""
  OPTIONS = common.OPTIONS
  images_dir = os.path.join(OPTIONS.input_tmp, "IMAGES")
  boot = os.path.join(images_dir, "ota_recovery_boot.img")
  vendor_boot = os.path.join(images_dir, "ota_recovery_vendor_boot.img")
  vbmeta = os.path.join(images_dir, "ota_recovery_vbmeta.img")

  if not (os.path.exists(boot) and os.path.exists(vendor_boot) and os.path.exists(vbmeta)):
    return

  print("--- ota_recovery_container ---")

  layout_json = os.path.join(OPTIONS.input_tmp, "META", "ota_recovery_layout.json")
  out_img = os.path.join(images_dir, "ota_recovery_container.img")

  # 1. gen_dynamic_ota_layout
  cmd = ["gen_dynamic_ota_layout", "--out", layout_json, "--boot", boot, "--vendor_boot", vendor_boot, "--vbmeta", vbmeta]

  init_boot = os.path.join(images_dir, "ota_recovery_init_boot.img")
  if os.path.exists(init_boot):
    cmd.extend(["--init_boot", init_boot])

  pvmfw = os.path.join(images_dir, "ota_recovery_pvmfw.img")
  if os.path.exists(pvmfw):
    cmd.extend(["--pvmfw", pvmfw])

  dtbo = os.path.join(images_dir, "ota_recovery_dtbo.img")
  if os.path.exists(dtbo):
    cmd.extend(["--dtbo", dtbo])

  common.RunAndCheckOutput(cmd)

  # 2. pack_ota_recovery_container
  pack_cmd = ["pack_ota_recovery_container", "--layout", layout_json, "--out", out_img, "--sgdisk", "sgdisk", "--vbmeta", vbmeta, "--boot", boot, "--vendor_boot", vendor_boot]

  if os.path.exists(init_boot):
    pack_cmd.extend(["--init_boot", init_boot])
  if os.path.exists(pvmfw):
    pack_cmd.extend(["--pvmfw", pvmfw])
  if os.path.exists(dtbo):
    pack_cmd.extend(["--dtbo", dtbo])

  common.RunAndCheckOutput(pack_cmd)

  if output_zip:
    arc_name = "IMAGES/ota_recovery_container.img"
    if arc_name in output_zip.namelist():
      OPTIONS.replace_updated_files_list.append(arc_name)
    else:
      common.ZipWrite(output_zip, out_img, arc_name)
