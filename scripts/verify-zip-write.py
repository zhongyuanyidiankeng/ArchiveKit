#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Independent interop check of an ArchiveKit ZIP (M2b) with the Python stdlib.

Usage: python scripts/verify-zip-write.py <archive.zip> <expected-root>

`expected-root` is the source directory whose *name* is the archive root
(e.g. .../payload -> entries "payload/...").

Checks (any mismatch -> exit 1):
  * per-entry CRC via zipfile.testzip()
  * entry set == source tree (files), empty directories preserved as entries
  * per-file SHA-256 of the decompressed bytes
  * UTF-8 name flag (APPNOTE bit 11) set for non-ASCII names, clear for ASCII
  * ".jpg" entry stored (M2b smart Stored), not recompressed
"""

from __future__ import annotations

import hashlib
import sys
import zipfile
from pathlib import Path


def snapshot(root: Path) -> tuple[dict[str, str], set[str]]:
    files: dict[str, str] = {}
    dirs: set[str] = set()
    for path in sorted(root.rglob("*")):
        rel = path.relative_to(root).as_posix()
        if path.is_dir():
            dirs.add(rel)
        else:
            files[rel] = hashlib.sha256(path.read_bytes()).hexdigest()
    return files, dirs


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: python scripts/verify-zip-write.py <archive.zip> <expected-root>")
        return 2
    archive = Path(sys.argv[1])
    expected = Path(sys.argv[2])
    if not archive.is_file():
        print(f"FAIL: archive not found: {archive}")
        return 1
    if not expected.is_dir():
        print(f"FAIL: expected root not found: {expected}")
        return 1

    prefix = expected.name
    source_files, source_dirs = snapshot(expected)
    failures: list[str] = []

    with zipfile.ZipFile(archive) as zf:
        corrupt = zf.testzip()
        if corrupt is not None:
            failures.append(f"CRC failure in {corrupt}")
        infos = zf.infolist()
        names = {info.filename for info in infos}

        for rel, digest in sorted(source_files.items()):
            entry = f"{prefix}/{rel}"
            if entry not in names:
                failures.append(f"missing entry {entry}")
                continue
            data = zf.read(entry)
            if hashlib.sha256(data).hexdigest() != digest:
                failures.append(f"content hash mismatch: {entry}")

        for rel in sorted(source_dirs):
            entry = f"{prefix}/{rel}/"
            if entry not in names:
                failures.append(f"missing directory entry {entry} (empty dir lost?)")

        for info in infos:
            non_ascii = any(ord(ch) > 127 for ch in info.filename)
            flagged = bool(info.flag_bits & 0x0800)
            if non_ascii and not flagged:
                failures.append(f"UTF-8 flag missing for {info.filename}")
            if not non_ascii and flagged:
                failures.append(f"unexpected UTF-8 flag for {info.filename}")

        jpg = next((info for info in infos if info.filename.endswith(".jpg")), None)
        if jpg is None:
            failures.append("no .jpg entry to check smart Stored")
        else:
            if jpg.compress_type != zipfile.ZIP_STORED:
                failures.append(f".jpg not Stored (method {jpg.compress_type})")
            if jpg.compress_size != jpg.file_size:
                failures.append(".jpg was recompressed")

        entry_count = len(infos)

    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print(
        f"python zipfile: PASS ({entry_count} entries, "
        f"{len(source_files)} files, {len(source_dirs)} dirs, CRC ok)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())