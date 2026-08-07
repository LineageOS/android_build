#!/usr/bin/env python3
#
# Copyright (C) 2024 The Android Open Source Project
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

import logging
import sqlite3
from module_pb2 import InstalledFile, Origin
from soong_api_client import SoongApiClient

class MetadataDb:
  def __init__(self, db):
    self.conn = sqlite3.connect(':memory:')
    self.conn.row_factory = sqlite3.Row
    with sqlite3.connect(db) as c:
      c.backup(self.conn)
    self.reorg()

  def reorg(self):
    # package_license table
    self.conn.execute("create table package_license as "
                      "select name as package, pkg_default_applicable_licenses as license "
                      "from modules "
                      "where module_type = 'package' ")
    cursor = self.conn.execute("select package,license from package_license where license like '% %'")
    multi_licenses_packages = cursor.fetchall()
    cursor.close()
    rows = []
    for p in multi_licenses_packages:
      licenses = p['license'].strip().split(' ')
      for lic in licenses:
        rows.append((p['package'], lic))
    self.conn.executemany('insert into package_license values (?, ?)', rows)
    self.conn.commit()

    self.conn.execute("delete from package_license where license like '% %'")
    self.conn.commit()

    # module_license table
    self.conn.execute("create table module_license as "
                      "select distinct name as module, package, licenses as license "
                      "from modules "
                      "where licenses != '' ")
    cursor = self.conn.execute("select module,package,license from module_license where license like '% %'")
    multi_licenses_modules = cursor.fetchall()
    cursor.close()
    rows = []
    for m in multi_licenses_modules:
      licenses = m['license'].strip().split(' ')
      for lic in licenses:
        rows.append((m['module'], m['package'],lic))
    self.conn.executemany('insert into module_license values (?, ?, ?)', rows)
    self.conn.commit()

    self.conn.execute("delete from module_license where license like '% %'")
    self.conn.commit()

    # module_installed_file table
    self.conn.execute("create table module_installed_file as "
                      "select id as module_id, name as module_name, package, installed_files as installed_file "
                      "from modules "
                      "where installed_files != '' ")
    cursor = self.conn.execute("select module_id, module_name, package, installed_file "
                               "from module_installed_file where installed_file like '% %'")
    multi_installed_file_modules = cursor.fetchall()
    cursor.close()
    rows = []
    for m in multi_installed_file_modules:
      installed_files = m['installed_file'].strip().split(' ')
      for f in installed_files:
        rows.append((m['module_id'], m['module_name'], m['package'], f))
    self.conn.executemany('insert into module_installed_file values (?, ?, ?, ?)', rows)
    self.conn.commit()

    self.conn.execute("delete from module_installed_file where installed_file like '% %'")
    self.conn.commit()

    # module_built_file table
    self.conn.execute("create table module_built_file as "
                      "select id as module_id, name as module_name, package, built_files as built_file "
                      "from modules "
                      "where built_files != '' ")
    cursor = self.conn.execute("select module_id, module_name, package, built_file "
                               "from module_built_file where built_file like '% %'")
    multi_built_file_modules = cursor.fetchall()
    cursor.close()
    rows = []
    for m in multi_built_file_modules:
      built_files = m['built_file'].strip().split(' ')
      for f in built_files:
        rows.append((m['module_id'], m['module_name'], m['package'], f))
    self.conn.executemany('insert into module_built_file values (?, ?, ?, ?)', rows)
    self.conn.commit()

    self.conn.execute("delete from module_built_file where built_file like '% %'")
    self.conn.commit()


    # Indexes
    self.conn.execute('create index idx_modules_id on modules (id)')
    self.conn.execute('create index idx_modules_name on modules (name)')
    self.conn.execute('create index idx_package_licnese_package on package_license (package)')
    self.conn.execute('create index idx_package_licnese_license on package_license (license)')
    self.conn.execute('create index idx_module_licnese_module on module_license (module)')
    self.conn.execute('create index idx_module_licnese_license on module_license (license)')
    self.conn.execute('create index idx_module_installed_file_module_id on module_installed_file (module_id)')
    self.conn.execute('create index idx_module_installed_file_installed_file on module_installed_file (installed_file)')
    self.conn.execute('create index idx_module_built_file_module_id on module_built_file (module_id)')
    self.conn.execute('create index idx_module_built_file_built_file on module_built_file (built_file)')
    self.conn.commit()

  def dump_debug_db(self, debug_db):
    with sqlite3.connect(debug_db) as c:
      self.conn.backup(c)

  def get_installed_files(self):
    # Get all records from table make_metadata, which contains all installed files and corresponding make modules' metadata
    cursor = self.conn.execute('select installed_file, module_path, is_soong_module, is_prebuilt_make_module, product_copy_files, kernel_module_copy_files, is_platform_generated, license_text from make_metadata')
    rows = cursor.fetchall()
    cursor.close()
    installed_files_metadata = []
    for row in rows:
      metadata = dict(zip(row.keys(), row))
      installed_files_metadata.append(metadata)
    return installed_files_metadata

  def get_installed_files_of_module(self, module_name):
    # Get install file list of a module
    cursor = self.conn.execute(f'select installed_file, build_output_path from "{module_name}"')
    rows = cursor.fetchall()
    cursor.close()
    installed_files_metadata = []
    for row in rows:
      metadata = dict(zip(row.keys(), row))
      installed_files_metadata.append(metadata)
    return installed_files_metadata

  def get_installed_file_in_dir(self, dir):
    dir = dir.removesuffix('/')
    cursor = self.conn.execute(
        'select installed_file, module_path, is_soong_module, is_prebuilt_make_module, product_copy_files, '
        '       kernel_module_copy_files, is_platform_generated, license_text '
        'from make_metadata '
        'where installed_file like ?', (dir + '/%',))
    rows = cursor.fetchall()
    cursor.close()
    installed_files_metadata = []
    for row in rows:
      metadata = dict(zip(row.keys(), row))
      installed_files_metadata.append(metadata)
    return installed_files_metadata

  def get_soong_modules(self):
    # Get all records from table modules, which contains metadata of all soong modules
    cursor = self.conn.execute('select name, package, package as module_path, module_type as soong_module_type, base_module_type as soong_base_module_type, built_files, installed_files, static_dep_files, whole_static_dep_files from modules')
    rows = cursor.fetchall()
    cursor.close()
    soong_modules = []
    for row in rows:
      soong_module = dict(zip(row.keys(), row))
      soong_modules.append(soong_module)
    return soong_modules

  def get_package_licenses(self, package):
    cursor = self.conn.execute('select m.name, m.package, m.lic_license_text as license_text '
                               'from package_license pl join modules m on pl.license = m.name '
                               'where pl.package = ?',
                               ('//' + package,))
    rows = cursor.fetchall()
    licenses = {}
    for r in rows:
      licenses[r['name']] = r['license_text']
    return licenses

  def get_module_licenses(self, module_name, package):
    licenses = {}
    # If property "licenses" is defined on module
    cursor = self.conn.execute('select m.name, m.package, m.lic_license_text as license_text '
                               'from module_license ml join modules m on ml.license = m.name '
                               'where ml.module = ? and ml.package = ?',
                               (module_name, package))
    rows = cursor.fetchall()
    for r in rows:
      licenses[r['name']] = r['license_text']
    if len(licenses) > 0:
      return licenses

    # Use default package license
    cursor = self.conn.execute('select m.name, m.package, m.lic_license_text as license_text '
                               'from package_license pl join modules m on pl.license = m.name '
                               'where pl.package = ?',
                               ('//' + package,))
    rows = cursor.fetchall()
    for r in rows:
      licenses[r['name']] = r['license_text']
    return licenses

  def get_soong_module_of_installed_file(self, installed_file):
    cursor = self.conn.execute('select name, m.package, m.package as module_path, module_type as soong_module_type, base_module_type as soong_base_module_type, built_files, installed_files, static_dep_files, whole_static_dep_files, cipd_src, prebuilt_src_file '
                               'from modules m join module_installed_file mif on m.id = mif.module_id '
                               'where mif.installed_file = ?',
                               (installed_file,))
    rows = cursor.fetchall()
    cursor.close()
    if rows:
      soong_module = dict(zip(rows[0].keys(), rows[0]))
      return soong_module

    return None

  def get_soong_module_of_built_file(self, built_file):
    cursor = self.conn.execute('select name, m.package, m.package as module_path, module_type as soong_module_type, base_module_type as soong_base_module_type, built_files, installed_files, static_dep_files, whole_static_dep_files, cipd_src, prebuilt_src_file '
                               'from modules m join module_built_file mbf on m.id = mbf.module_id '
                               'where mbf.built_file = ?',
                               (built_file,))
    rows = cursor.fetchall()
    cursor.close()
    if rows:
      soong_module = dict(zip(rows[0].keys(), rows[0]))
      return soong_module

    return None

  def get_cipd_package_version(self, cipd_src):
    cursor = self.conn.execute("select m.cipd_version from modules m join module_built_file mbf on m.module_type = 'cipd_package' and m.id=mbf.module_id and mbf.built_file = ?",
                               (cipd_src,))
    rows = cursor.fetchall()
    cursor.close()
    if rows:
      return rows[0]['cipd_version']

    return None

class SoongApiMetadata:
  logger = logging.getLogger(f'{__name__}.SoongApiMetadata')

  def __init__(self, db_path=None):
    self.client = SoongApiClient(db_path=db_path, rebuild=False, verbose=False)
    self.logger = SoongApiMetadata.logger

  def dump_debug_db(self, *args, **kwargs):
    pass

  def get_installed_files(self):
    config = self.client.GetConfig().config
    prod_props = config.groups['product'].properties
    build_props = config.groups['build'].properties
    prod_out_dir = build_props['PRODUCT_OUT'].single_value

    def is_platform_generated(installed_file):
      return (installed_file in build_props['INSTALLED_PRODUCT_SYSTEM_OTHER_AVBKEY_TARGET'].list_value.values
        or installed_file in build_props['event_log_tags_file'].list_value.values
        or installed_file in build_props['INSTALLED_SYSTEM_OTHER_ODEX_MARKER'].list_value.values
        or installed_file in build_props['ALL_KERNEL_MODULES_BLOCKLIST'].list_value.values
        or installed_file in build_props['ALL_FSVERITY_BUILD_MANIFEST_APK'].list_value.values
        or installed_file in build_props['linker_config_files'].list_value.values
        or installed_file in build_props['PARTITION_COMPAT_SYMLINKS'].list_value.values
        or installed_file in build_props['ALL_FLAGS_FILES'].list_value.values
        or installed_file in build_props['ALL_ROOTDIR_SYMLINKS'].list_value.values
      )

    def get_product_copy_files(mappings):
      result = {}
      for value in mappings:
        values = value.split(':')
        src = values[0]
        dest = values[1]
        # There might be value[2] which is 'owner' and not used here.
        if prod_out_dir + '/' + dest not in result:
          result[prod_out_dir + '/' + dest] = src + ':' + dest
      return result

    def get_kernel_module_copy_files(mappings):
      result = {}
      for value in mappings:
        installed_file = value.split(':')[2]
        result[installed_file] = value
      return result

    product_copy_files = get_product_copy_files(prod_props['PRODUCT_COPY_FILES'].list_value.values)
    kernel_module_copy_files = get_kernel_module_copy_files(build_props['KERNEL_MODULE_COPY_FILES'].list_value.values)
    installed_files = build_props['installed_files'].list_value.values
    install_file_to_module = {}

    installed_files_to_query = []
    for file in installed_files:
      if file in product_copy_files.keys() or file in kernel_module_copy_files.keys() or is_platform_generated(file):
        continue
      installed_files_to_query.append(file)
    modules = self.client.GetModulesByInstallPaths(installed_files_to_query)
    for module in modules:
      for install_file in module.install_files:
        install_file_to_module.setdefault(install_file, []).append(module)

    # Find out which variant contributes to an installed file.
    soong_namespaces = prod_props['PRODUCT_SOONG_NAMESPACES'].list_value.values
    product_packages = prod_props['PRODUCT_PACKAGES'].list_value.values
    product_packages_debug = prod_props['PRODUCT_PACKAGES_DEBUG'].list_value.values
    product_packages_eng = prod_props['PRODUCT_PACKAGES_ENG'].list_value.values
    if build_props['TARGET_BUILD_VARIANT'].single_value == 'eng':
      product_packages.extend(product_packages_eng)
      product_packages.extend(product_packages_debug)
    elif build_props['TARGET_BUILD_VARIANT'].single_value == 'debug':
      product_packages.extend(product_packages_debug)

    for installed_file, modules in install_file_to_module.items():
      # One module or none
      if len(modules) <= 1:
        continue

      # Filter out disabled modules and modules whose soong namespace is not in PRODUCT_SOONG_NAMESPACES
      for i in range(len(modules)-1, -1, -1):
        if (modules[i].disabled
            or (modules[i].soong_namespace and modules[i].soong_namespace not in soong_namespaces)
        ):
          del modules[i]

      # If a module's soong namespace is in PRODUCT_SOONG_NAMESPACES, it is the module that installs the file
      for module in modules:
        if module.soong_namespace in soong_namespaces:
          install_file_to_module[installed_file] = [module]
          break

      # There are still two or more modules, pick the first module in the installed packages
      if len(modules) > 1:
        index = -1
        module_found = None
        for module in modules:
          if module.name in product_packages:
            if not module_found or product_packages.index(module.name) < index:
              module_found = module
              index = product_packages.index(module.name)

        if module_found:
          install_file_to_module[installed_file] = [module_found]

      # There are still two or more modules, pick the first one (the primary module) if all are variants of the same module.
      # Example case:
      #   1) /vendor/etc/vintf/manifest/bluetooth_audio.xml can be installed by both arm and arm64 variants of
      #     android.hardware.bluetooth.audio-impl in hardware/interfaces/bluetooth/audio/aidl/default/Android.bp
      #   2) /vendor/etc/vintf/manifest/audiocontrol-caremu.xml, reported as installed file of shared and static variant
      #     of audiocontrol-caremu in device/generic/car/emulator/audio/halservice/Android.bp
      modules = install_file_to_module[installed_file]
      if len(modules) > 1:
        module_fqn = {}
        for module in modules:
          module_fqn[f'{module.path}:{module.name}'] = True
        if len(module_fqn) == 1:
          install_file_to_module[installed_file] = [modules[0]]

      # Pick the soong module if there is a soong module and some make modules
      # Case: LOCAL_FULL_INIT_RC files, Soong modules are processed first, so rc files from make modules are ignored.
      modules = install_file_to_module[installed_file]
      if len(modules) > 1:
        soong_modules = []
        make_modules = []
        for module in modules:
          if module.is_make_module:
            make_modules.append(module)
          else:
            soong_modules.append(module)
        if len(soong_modules) == 1:
          install_file_to_module[installed_file] = [soong_modules[0]]
        if len(make_modules) == 0:
          install_file_to_module[installed_file] = [soong_modules[0]]

    for installed_file, modules in install_file_to_module.items():
      if len(modules) > 1:
        self.logger.warning(f'{installed_file} == found in multiple modules: {modules}')
        pass
      elif len(modules) < 1:
        self.logger.debug(f'{installed_file} -- not found in any module')
        install_file_to_module[installed_file] = None
      else:
        install_file_to_module[installed_file] = modules[0]

    result = []
    modules_to_query_for_cipd_src = {}
    for install_file in installed_files:
      metadata = {
          'installed_file': install_file,
          'module_path': '',
          'is_soong_module': '',
          'is_prebuilt_make_module': '',
          'product_copy_files': '',
          'kernel_module_copy_files': '',
          'is_platform_generated': '',
          'soong_module_type': '',
          'license_text': '',
          'static_dep_files': '',
          'whole_static_dep_files': '',
      }

      if install_file in product_copy_files.keys():
        metadata['product_copy_files'] = product_copy_files[install_file]
      elif install_file in kernel_module_copy_files.keys():
        metadata['kernel_module_copy_files'] = kernel_module_copy_files[install_file]
      elif is_platform_generated(install_file):
        metadata['is_platform_generated'] = 'Y'
        metadata['license_text'] = 'build/soong/licenses/LICENSE'
      elif install_file in install_file_to_module and install_file_to_module[install_file]:
        module = install_file_to_module[install_file]
        metadata['module_path'] = module.path
        if module.is_make_module:
          metadata['license_text'] = ' '.join(module.notice_files)
          if module.is_prebuilt:
            metadata['is_prebuilt_make_module'] = 'Y'
        else:
          metadata['is_soong_module'] = 'true'
          # Include additional metadata for soong modules
          soong_module_metadata = {
              'name': module.name,
              'package': module.path,
              'module_path': module.path,
              'soong_module_type': module.type,
              'soong_base_module_type': module.base_type,
              'built_files': ' '.join(module.built_files),
              'installed_files': ' '.join(module.install_files),
              'cipd_src': '',
              'prebuilt_src_file': '',
          }
          if module.HasField('cc_info'):
            static_dep_files = []
            static_dep_files.extend(module.cc_info.static_lib_files)
            static_dep_files.extend(module.cc_info.crt_lib_files)
            soong_module_metadata['static_dep_files'] = ' '.join(static_dep_files)
            soong_module_metadata['whole_static_dep_files'] = ' '.join(module.cc_info.whole_static_lib_files)
          elif module.HasField('java_info'):
            soong_module_metadata['static_dep_files'] = ' '.join(module.java_info.static_lib_files)
          elif module.HasField('rust_info'):
            soong_module_metadata['static_dep_files'] = ' '.join(module.rust_info.static_lib_files)
            soong_module_metadata['whole_static_dep_files'] = ' '.join(module.rust_info.whole_static_lib_files)

          metadata.update(soong_module_metadata)
          # Run batch query later and update modules accordingly
          if module.HasField('source_info') and module.source_info.src_files:
            if module.source_info.src_files[0].startswith(build_props['SOONG_OUT_DIR'].single_value):
              modules_to_query_for_cipd_src.setdefault(module.source_info.src_files[0], []).append(metadata)
            else:
              metadata['prebuilt_src_file'] = module.source_info.src_files[0]
      else:
        self.logger.debug(f'** {install_file}: no metadata created')

      result.append(metadata)

    # Query modules for cipd_src
    for module in self.client.GetModulesByBuiltFiles(built_files=list(modules_to_query_for_cipd_src.keys())):
      if module.type == 'cipd_package' or module.base_type == 'cipd_package':
        for built_file in module.built_files:
          if built_file in modules_to_query_for_cipd_src.keys():
            for m in modules_to_query_for_cipd_src[built_file]:
              m['cipd_src'] = module.id

    return result

  def get_installed_files2(self, soong_out_dir):
    installed_files = self.client.GetInstalledFiles()
    result = []
    for installed_file in installed_files:
      metadata = {
          'installed_file': installed_file.path,
          'module_path': '',
          'is_soong_module': '',
          'is_prebuilt_make_module': '',
          'product_copy_files': '',
          'kernel_module_copy_files': '',
          'is_platform_generated': '',
          'soong_module_type': '',
          'license_text': '',
          'static_dep_files': '',
          'whole_static_dep_files': '',
      }
      origin = installed_file.origin
      match origin.type:
        case Origin.Type.PRODUCT_COPY_FILES:
          metadata['product_copy_files'] = f'{origin.product_copy_file.source}:{origin.product_copy_file.dest}'

        case Origin.Type.COPIED_FILE:
          metadata['kernel_module_copy_files'] = origin.copied_file.raw_value

        case Origin.Type.GENERATED_BY_PLATFORM:
          metadata['is_platform_generated'] = 'Y'
          metadata['license_text'] = 'build/soong/licenses/LICENSE'

        case Origin.Type.MODULE:
          self.populate_module_metadata(metadata, origin.module_msg, soong_out_dir)

        case Origin.Type.UNCERTAIN:
          # There are more modules which install to the path
          # and Soong API could not decide which one is the origin
          # pick the first module
          self.logger.debug(f'== {installed_file.path}: uncertain origin: {origin}')
          self.populate_module_metadata(metadata, origin.possible_modules.modules[0], soong_out_dir)

        case Origin.Type.UNKNOWN:
          self.logger.debug(f'** {installed_file.path}: no origin found')
      result.append(metadata)

    return result

  def populate_module_metadata(self, metadata, module, soong_out_dir):
    metadata['module_path'] = module.path
    if module.is_make_module:
      metadata['license_text'] = ' '.join(module.notice_files)
      if module.is_prebuilt:
        metadata['is_prebuilt_make_module'] = 'Y'
    else:
      metadata['is_soong_module'] = 'true'
      # Include additional metadata for soong modules
      soong_module_metadata = {
          'name': module.name,
          'package': module.path,
          'module_path': module.path,
          'soong_module_type': module.type,
          'soong_base_module_type': module.base_type,
          'built_files': ' '.join(module.built_files),
          'installed_files': ' '.join(module.install_files),
          'cipd_src': '',
          'prebuilt_src_file': '',
      }
      if module.HasField('cc_info'):
        static_dep_files = []
        static_dep_files.extend(module.cc_info.static_lib_files)
        static_dep_files.extend(module.cc_info.crt_lib_files)
        soong_module_metadata['static_dep_files'] = ' '.join(static_dep_files)
        soong_module_metadata['whole_static_dep_files'] = ' '.join(module.cc_info.whole_static_lib_files)
      elif module.HasField('java_info'):
        soong_module_metadata['static_dep_files'] = ' '.join(module.java_info.static_lib_files)
      elif module.HasField('rust_info'):
        soong_module_metadata['static_dep_files'] = ' '.join(module.rust_info.static_lib_files)
        soong_module_metadata['whole_static_dep_files'] = ' '.join(module.rust_info.whole_static_lib_files)

      if module.HasField('source_info') and module.source_info.src_files:
        if module.source_info.src_files[0].startswith(soong_out_dir):
          m = self.client.GetModulesByBuiltFiles([module.source_info.src_files[0]])
          if len(m) > 0 and (m[0].type == 'cipd_package' or m[0].base_type == 'cipd_package'):
            soong_module_metadata['cipd_src'] = m[0].id
        else:
          soong_module_metadata['prebuilt_src_file'] = module.source_info.src_files[0]
      metadata.update(soong_module_metadata)

  def get_installed_files_of_module(self, module_name):
    """Queries the mapping between built and installed path of a specific mainline module."""
    # TODO(b/513112621): implement when snapi supports query mainline module installed paths.
    return []

  def get_installed_file_in_dir(self, dir, soong_out_dir):
    """Queries metadata of installed files located in a specific directory."""
    dir = dir.removesuffix('/')
    dir_prefix = dir + '/'
    all_files = self.get_installed_files2(soong_out_dir)

    return [f for f in all_files if f['installed_file'].startswith(dir_prefix)]

  def get_cipd_package_version(self, module_id):
    # The module_id is from the field 'cipd_src' returned by get_installed_files.
    module = self.client.GetModulesByIds(ids=[module_id])[0]
    return module.cipd_package_info.version

  def _get_license_texts(self, license_names):
    license_name_to_license_text_map = {}
    for name in license_names:
      lic_modules = self.client.GetModules(names=name)
      for lic_module in lic_modules:
        if lic_module.license_info.license_texts:
          license_name_to_license_text_map[lic_module.name] = ' '.join(lic_module.license_info.license_texts)

    return license_name_to_license_text_map

  def get_package_licenses(self, package_name):
    """Queries default_applicable_licenses of a package and resolves their license_text paths.

    Args:
      package_name: The package name to query.

    Returns:
      A dictionary mapping each resolved license name/FQNM to its space-separated
      license_text file paths. e.g.
      {
        'Android-Apache-2.0': 'build/soong/licenses/LICENSE',
        'darwinn2_janeiro_license': 'vendor/google_devices/gs201/prebuilts/gchips/tpu/LICENSE'
      }
    """
    if not package_name.startswith('//'):
      package_name = '//' + package_name

    package_modules = self.client.GetModules(names=[package_name])
    if package_modules and package_modules[0].package_info.default_applicable_licenses:
      return self._get_license_texts(package_modules[0].package_info.default_applicable_licenses)

    return {}

  def get_module_licenses(self, module_name, package_name):
    """Fetches module-level licenses, falling back to package-level if undefined.

    Args:
      module_name: The name of the target Soong module.
      package_name: The package directory path containing the module.

    Returns:
      A dictionary mapping each resolved license name/FQN to its space-separated
      license_text file paths. e.g.
      {
        'Android-Apache-2.0': 'build/soong/licenses/LICENSE',
        'darwinn2_janeiro_license': 'vendor/google_devices/gs201/prebuilts/gchips/tpu/LICENSE'
      }
    """
    pruned_pkg = package_name.removeprefix('//')
    fqpn = f"{pruned_pkg}:{module_name}"
    modules = self.client.GetModules(names=[fqpn])

    if modules and modules[0].licenses:
      return self._get_license_texts(modules[0].licenses)

    # Use default package license if module doesn't have license
    return self.get_package_licenses(package_name)

  @staticmethod
  def _convert_module_proto_to_dict(module):
    metadata = {
        'name': module.name,
        'package': module.path,
        'module_path': module.path,
        'soong_module_type': module.type,
        'soong_base_module_type': module.base_type,
        'built_files': ' '.join(module.built_files),
        'installed_files': ' '.join(module.install_files),
        'static_dep_files': '',
        'whole_static_dep_files': '',
        'cipd_src': '',
        'prebuilt_src_file': '',
    }
    if module.HasField('cc_info'):
      static_dep_files = []
      static_dep_files.extend(module.cc_info.static_lib_files)
      static_dep_files.extend(module.cc_info.crt_lib_files)
      metadata['static_dep_files'] = ' '.join(static_dep_files)
      metadata['whole_static_dep_files'] = ' '.join(module.cc_info.whole_static_lib_files)
    elif module.HasField('java_info'):
      metadata['static_dep_files'] = ' '.join(module.java_info.static_lib_files)
    elif module.HasField('rust_info'):
      metadata['static_dep_files'] = ' '.join(module.rust_info.static_lib_files)
      metadata['whole_static_dep_files'] = ' '.join(module.rust_info.whole_static_lib_files)

    return metadata

  def get_soong_module_of_installed_file(self, installed_file):
    """Queries the Soong module that installs the specified file."""
    for module in self.client.GetModulesByInstallPaths(install_paths=[installed_file]):
      if module.is_make_module:
        continue
      return SoongApiMetadata._convert_module_proto_to_dict(module)

    return None

  def get_soong_modules_of_built_files(self, built_files):
    """Queries the Soong modules that builds the specified files."""
    result = []
    for module in self.client.GetModulesByBuiltFiles(built_files=built_files):
      if module.is_make_module:
        continue
      result.append(SoongApiMetadata._convert_module_proto_to_dict(module))

    return result

  def get_soong_module_of_built_file(self, built_file):
    """Queries the Soong module that builds the specified file."""
    modules = self.get_soong_modules_of_built_files([built_file])
    return modules[0] if modules else None
