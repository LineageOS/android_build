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

"""SNAPI Metadata Duplication Auditor.

This script unpacks soong_api.zip and scans all module records for duplicate
elements inside array fields (like direct_src_files, libs, etc.). This helps to
identify if Go-side deduplication via `FirstUniqueStrings` is strictly necessary.
"""

import argparse
import json
import os
import sys
import tempfile
import zipfile
from collections import Counter
from typing import List, Dict, Any

# Default fields inside SoongApiModuleRecord to audit for duplicate strings.
# Users can modify this list or add/remove fields easily.
DEFAULT_AUDITED_FIELDS = [
    "built_files",
    "libs",
    "lib_files",
    "static_libs",
    "static_lib_files",
    "whole_static_libs",
    "whole_static_lib_files",
    "header_libs",
    "direct_src_files",
    "src_module_deps"
]

class DuplicationAuditor:
    def __init__(self, audited_fields: List[str]):
        self.audited_fields = audited_fields
        # Track duplication statistics per field
        # Format: { field_name: { module_name: (duplicate_item, count) } }
        self.stats: Dict[str, Dict[str, List[tuple]]] = {field: {} for field in audited_fields}
        self.total_modules = 0

    def audit_record(self, record: Dict[str, Any]):
        self.total_modules += 1
        module_name = record.get("name", "<unknown>")
        module_type = record.get("type", "<unknown>")

        for field in self.audited_fields:
            if field not in record:
                continue

            val = record[field]
            if not isinstance(val, list):
                continue

            # Check for duplicates using Counter
            counter = Counter(val)
            duplicates = [(item, count) for item, count in counter.items() if count > 1]

            if duplicates:
                self.stats[field][f"{module_name} ({module_type})"] = duplicates

    def print_report(self):
        print("=" * 80)
        print("SNAPI Metadata Duplication Analysis Report")
        print("=" * 80)
        print(f"Total Modules Analyzed: {self.total_modules:,}\n")

        print("Duplication Summary by Field:")
        print("-" * 50)
        for field in self.audited_fields:
            dup_modules_count = len(self.stats[field])
            percentage = (dup_modules_count / self.total_modules) * 100 if self.total_modules > 0 else 0.0
            print(f"- {field:<25}: {dup_modules_count:>5} modules ({percentage:>6.2f}%)")
        print("-" * 50)

        # Print details of duplicates
        has_any_dup = any(len(self.stats[f]) > 0 for f in self.audited_fields)
        if not has_any_dup:
            print("\n🎉 Success: No string duplication found in any audited fields!")
            print("=" * 80)
            return

        print("\nDetailed Duplication Trace:")
        print("=" * 80)
        for field in self.audited_fields:
            dup_cases = self.stats[field]
            if not dup_cases:
                continue

            print(f"\n[Field: {field}] - Found in {len(dup_cases)} modules:")
            print("~" * 80)
            # Limit output cases to 10 to keep it readable, but show count
            printed_cases = 0
            for module, dups in sorted(dup_cases.items()):
                if printed_cases >= 10:
                    remaining = len(dup_cases) - printed_cases
                    print(f"... and {remaining} more module cases for field '{field}' ...")
                    break

                dup_str = ", ".join([f"'{item}' (x{cnt})" for item, cnt in dups])
                print(f"  Module: {module}")
                print(f"    Duplicates: {dup_str}")
                printed_cases += 1
            print("~" * 80)
        print("=" * 80)


def main():
    parser = argparse.ArgumentParser(description="Audit SNAPI soong_api.zip for string array duplication.")
    parser.add_argument("-i", "--input", required=True, help="Path to the soong_api.zip package.")
    parser.add_argument("-f", "--fields", nargs="+", default=DEFAULT_AUDITED_FIELDS,
                        help="List of JSON array fields to audit for duplicates.")
    args = parser.parse_args()

    zip_path = args.input
    if not os.path.exists(zip_path):
        print(f"Error: Input zip file not found: {zip_path}", file=sys.stderr)
        sys.exit(1)

    auditor = DuplicationAuditor(args.fields)

    # Use temp directory to unpack and read JSON files
    with tempfile.TemporaryDirectory() as tmpdir:
        try:
            with zipfile.ZipFile(zip_path, 'r') as zf:
                # Extract only JSON files
                json_entries = [e for e in zf.namelist() if e.lower().endswith(".json")]
                if not json_entries:
                    print(f"Error: No JSON files found inside zip: {zip_path}", file=sys.stderr)
                    sys.exit(1)

                for entry in json_entries:
                    extracted_path = zf.extract(entry, tmpdir)
                    with open(extracted_path, "r", encoding="utf-8") as f:
                        try:
                            chunk_records = json.load(f)
                            if isinstance(chunk_records, list):
                                for record in chunk_records:
                                    auditor.audit_record(record)
                            else:
                                print(f"Warning: JSON {entry} does not contain a list of records. Skipping.", file=sys.stderr)
                        except json.JSONDecodeError as e:
                            print(f"Error: Failed to parse JSON from {entry}: {e}", file=sys.stderr)

        except zipfile.BadZipFile as e:
            print(f"Error: Invalid ZIP file: {zip_path}. {e}", file=sys.stderr)
            sys.exit(1)

    # Output final audited stats
    auditor.print_report()


if __name__ == "__main__":
    main()
