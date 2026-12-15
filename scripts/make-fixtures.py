#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Generate the M2a ZIP fixtures used for manual acceptance.

No binary fixtures are committed: run this script and point the CLI at the
output directory, e.g.

    python scripts/make-fixtures.py --out .tmp/fixtures/zip
    cargo run -p ac-cli -- list .tmp/fixtures/zip/plain.zip

Everything is built with the Python standard library (zipfile for the plain
archive, hand-written ZIP records for raw names / ZipCrypto), so no 7-Zip or
pyzipper is required.  AES-256 fixtures need 7-Zip (`-mem=AES256`); when it is
missing the script prints a note instead of failing.
"""

from __future__ import annotations

import argparse
import binascii
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

DOS_TIME = 0
DOS_DATE = 0x0021  # 1980-01-01


def _local_header(name: bytes, flags: int, method: int, crc: int, comp: int, size: int) -> bytes:
    return struct.pack(
        "<IHHHHHIIIHH",
        0x04034B50,
        20,
        flags,
        method,
        DOS_TIME,
        DOS_DATE,
        crc,
        comp,
        size,
        len(name),
        0,
    ) + name


def _central_header(
    name: bytes, flags: int, method: int, crc: int, comp: int, size: int, offset: int
) -> bytes:
    return struct.pack(
        "<IHHHHHHIIIHHHHHII",
        0x02014B50,
        20,
        20,
        flags,
        method,
        DOS_TIME,
        DOS_DATE,
        crc,
        comp,
        size,
        len(name),
        0,
        0,
        0,
        0,
        0,
        offset,
    ) + name


def build_stored_zip(entries: list[tuple[bytes, bytes, int]]) -> bytes:
    """entries: (raw_name, payload, flags) with method=stored."""
    out = bytearray()
    central = bytearray()
    for name, payload, flags in entries:
        crc = binascii.crc32(payload) & 0xFFFFFFFF
        offset = len(out)
        out += _local_header(name, flags, 0, crc, len(payload), len(payload))
        out += payload
        central += _central_header(name, flags, 0, crc, len(payload), len(payload), offset)
    cd_offset = len(out)
    out += central
    out += struct.pack(
        "<IHHHHIIH",
        0x06054B50,
        0,
        0,
        len(entries),
        len(entries),
        len(central),
        cd_offset,
        0,
    )
    return bytes(out)


CRC_TABLE = []
for _i in range(256):
    _value = _i
    for _ in range(8):
        _value = (_value >> 1) ^ 0xEDB88320 if _value & 1 else _value >> 1
    CRC_TABLE.append(_value)


def _zipcrypto_keys(password: bytes) -> list[int]:
    keys = [0x12345678, 0x23456789, 0x34567890]

    def update(byte: int) -> None:
        keys[0] = CRC_TABLE[(keys[0] ^ byte) & 0xFF] ^ (keys[0] >> 8)
        keys[1] = (keys[1] + (keys[0] & 0xFF)) & 0xFFFFFFFF
        keys[1] = (keys[1] * 134775813 + 1) & 0xFFFFFFFF
        keys[2] = CRC_TABLE[(keys[2] ^ (keys[1] >> 24)) & 0xFF] ^ (keys[2] >> 8)

    for byte in password:
        update(byte)
    return keys


def _zipcrypto_encrypt(payload: bytes, password: bytes, check_byte: int) -> bytes:
    keys = _zipcrypto_keys(password)

    def stream_byte() -> int:
        temp = (keys[2] | 2) & 0xFFFF
        return ((temp * (temp ^ 1)) >> 8) & 0xFF

    def encrypt_byte(plain: int) -> int:
        cipher = plain ^ stream_byte()
        keys[0] = CRC_TABLE[(keys[0] ^ plain) & 0xFF] ^ (keys[0] >> 8)
        keys[1] = (keys[1] + (keys[0] & 0xFF)) & 0xFFFFFFFF
        keys[1] = (keys[1] * 134775813 + 1) & 0xFFFFFFFF
        keys[2] = CRC_TABLE[(keys[2] ^ (keys[1] >> 24)) & 0xFF] ^ (keys[2] >> 8)
        return cipher

    header = bytearray(os.urandom(11)) + bytes([check_byte])
    encrypted = bytes(encrypt_byte(byte) for byte in header)
    encrypted += bytes(encrypt_byte(byte) for byte in payload)
    return encrypted


def build_zipcrypto_zip(name: bytes, payload: bytes, password: bytes) -> bytes:
    crc = binascii.crc32(payload) & 0xFFFFFFFF
    encrypted = _zipcrypto_encrypt(payload, password, (crc >> 24) & 0xFF)
    flags = 0x0001  # encrypted
    offset = 0
    out = _local_header(name, flags, 0, crc, len(encrypted), len(payload)) + encrypted
    central = _central_header(name, flags, 0, crc, len(encrypted), len(payload), offset)
    cd_offset = len(out)
    out += central
    out += struct.pack("<IHHHHIIH", 0x06054B50, 0, 0, 1, 1, len(central), cd_offset, 0)
    return out


def _zipcrypto_roundtrip(archive: bytes, name: bytes, password: bytes, expected: bytes) -> None:
    """Sanity-check our own ZipCrypto output (encrypt -> decrypt)."""
    start = 30 + len(name)
    data = archive[start : start + 12 + len(expected)]
    keys = _zipcrypto_keys(password)
    plain = bytearray()
    for byte in data:
        temp = (keys[2] | 2) & 0xFFFF
        stream = ((temp * (temp ^ 1)) >> 8) & 0xFF
        decoded = byte ^ stream
        keys[0] = CRC_TABLE[(keys[0] ^ decoded) & 0xFF] ^ (keys[0] >> 8)
        keys[1] = (keys[1] + (keys[0] & 0xFF)) & 0xFFFFFFFF
        keys[1] = (keys[1] * 134775813 + 1) & 0xFFFFFFFF
        keys[2] = CRC_TABLE[(keys[2] ^ (keys[1] >> 24)) & 0xFF] ^ (keys[2] >> 8)
        plain.append(decoded)
    if bytes(plain[12:]) != expected:
        raise SystemExit("ZipCrypto roundtrip failed")


def make_plain(out: Path) -> None:
    with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("hello.txt", "hello world")
        archive.writestr("dir/nested.bin", b"a" * 10_000)
        archive.writestr("empty/", b"")


def make_aes256(out: Path) -> bool:
    seven_zip = shutil.which("7z") or shutil.which("7za")
    if not seven_zip:
        print("  [skip] aes256.zip: 7-Zip not found (AES-256 fixtures come from `cargo test`)")
        return False
    with tempfile.TemporaryDirectory() as tmp:
        payload = Path(tmp) / "aes.txt"
        payload.write_bytes(b"aes payload")
        result = subprocess.run(
            [seven_zip, "a", "-tzip", "-mem=AES256", "-psecret", str(out), str(payload)],
            capture_output=True,
            text=True,
            cwd=tmp,
        )
        if result.returncode != 0:
            print(f"  [skip] aes256.zip: 7-Zip failed: {result.stderr.strip()}")
            return False
    return True


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", default=".tmp/fixtures/zip", help="output directory")
    args = parser.parse_args()
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)

    make_plain(out_dir / "plain.zip")

    # GBK bytes for "中文.txt" with the UTF-8 flag cleared.
    gbk_name = "中文.txt".encode("gbk")
    (out_dir / "gbk-name.zip").write_bytes(build_stored_zip([(gbk_name, b"gbk payload", 0)]))
    (out_dir / "utf8-name.zip").write_bytes(
        build_stored_zip([("中文.txt".encode("utf-8"), b"utf8 payload", 0x0800)])
    )
    (out_dir / "cp437-name.zip").write_bytes(
        build_stored_zip([(b"caf\x82.txt", b"cp437 payload", 0)])
    )
    (out_dir / "entry-traversal.zip").write_bytes(
        build_stored_zip([(b"../../evil.txt", b"evil payload", 0)])
    )

    zipcrypto = build_zipcrypto_zip(b"secret.txt", b"zipcrypto payload", b"secret")
    _zipcrypto_roundtrip(zipcrypto, b"secret.txt", b"secret", b"zipcrypto payload")
    (out_dir / "zipcrypto.zip").write_bytes(zipcrypto)

    plain = (out_dir / "plain.zip").read_bytes()
    corrupt = bytearray(plain)
    eocd = corrupt.rfind(b"PK\x05\x06")
    if eocd >= 0:
        corrupt[eocd : eocd + 4] = b"XXXX"
    (out_dir / "corrupt-header.zip").write_bytes(bytes(corrupt))
    (out_dir / "truncated.zip").write_bytes(plain[: len(plain) // 3])

    has_aes = make_aes256(out_dir / "aes256.zip")

    print(f"fixtures written to {out_dir.resolve()}")
    for item in sorted(out_dir.iterdir()):
        print(f"  {item.name}  ({item.stat().st_size} bytes)")
    if not has_aes:
        print("note: AES-256 coverage lives in crates/ac-engine/tests/zip_read.rs")
    return 0


if __name__ == "__main__":
    sys.exit(main())


