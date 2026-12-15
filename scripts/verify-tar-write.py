#!/usr/bin/env python3
"""Independent verification of ArchiveKit TAR / TAR.GZ / GZ output.

Two modes:
  --tar <archive> --root <dir>   every member is compared (SHA-256) with <dir>/<member>
  --gz  <archive> --name <name> --root <dir>  the single member must equal <dir>/<name>

Uses only the Python standard library (tarfile / gzip), i.e. an implementation
completely independent of the Rust code under test.
"""
import argparse
import hashlib
import io
import sys
import tarfile


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read_file(path: str) -> bytes:
    with open(path, "rb") as handle:
        return handle.read()


def verify_tar(archive: str, root: str) -> int:
    files = 0
    dirs = 0
    failures = 0
    with tarfile.open(archive, "r:gz" if archive.lower().endswith((".gz", ".tgz")) else "r:") as tar:
        for member in tar.getmembers():
            if member.isdir():
                dirs += 1
                continue
            if not member.isfile():
                print(f"unexpected member type: {member.name}")
                failures += 1
                continue
            extracted = tar.extractfile(member)
            if extracted is None:
                print(f"cannot read member: {member.name}")
                failures += 1
                continue
            actual = sha256(extracted.read())
            expected_path = root.rstrip("/\\") + "/" + member.name
            try:
                expected = sha256(read_file(expected_path))
            except OSError as err:
                print(f"missing fixture file {expected_path}: {err}")
                failures += 1
                continue
            if actual != expected:
                print(f"hash mismatch: {member.name}")
                failures += 1
            files += 1
    print(f"python tarfile: {files} files, {dirs} dirs, {failures} failures")
    return 1 if failures else 0


def verify_gz(archive: str, name: str, root: str) -> int:
    import gzip

    with gzip.open(archive, "rb") as handle:
        actual = sha256(handle.read())
    expected = sha256(read_file(root.rstrip("/\\") + "/" + name))
    if actual != expected:
        print("hash mismatch: gz payload")
        return 1
    print("python gzip: payload identical (SHA-256)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--tar")
    parser.add_argument("--gz")
    parser.add_argument("--name")
    parser.add_argument("--root", required=True)
    args = parser.parse_args()
    if args.tar:
        return verify_tar(args.tar, args.root)
    if args.gz:
        if not args.name:
            parser.error("--name is required with --gz")
        return verify_gz(args.gz, args.name, args.root)
    parser.error("pass --tar or --gz")
    return 2


if __name__ == "__main__":
    sys.exit(main())