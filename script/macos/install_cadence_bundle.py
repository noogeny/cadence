#!/usr/bin/env python3
"""Verify and atomically replace a local Cadence.app bundle."""

import argparse
import ctypes
import hashlib
import os
from pathlib import Path
import plistlib
import shutil
import struct
import subprocess
import tempfile


def executable_digest(bundle):
    digest = hashlib.sha256()
    with (bundle / "Contents/MacOS/cadence").open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def verify_signature(bundle):
    subprocess.run(["codesign", "--verify", "--deep", "--strict", str(bundle)], check=True)


def embedded_plists(executable):
    data = executable.read_bytes()
    magic = data[:4]
    offsets = [0]
    if magic in [b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf"]:
        count = struct.unpack_from(">I", data, 4)[0]
        if not count:
            raise ValueError("Mach-O universal binary has no slices")
        arch_size, offset_type = (20, "I") if magic[-1] == 0xbe else (32, "Q")
        offsets = [struct.unpack_from(">" + offset_type, data, 16 + index * arch_size)[0]
                   for index in range(count)]
    results = []
    for offset in offsets:
        magic = data[offset:offset + 4]
        if magic not in [b"\xcf\xfa\xed\xfe", b"\xfe\xed\xfa\xcf"]:
            raise ValueError("Cadence executable must contain 64-bit Mach-O slices")
        endian = "<" if magic == b"\xcf\xfa\xed\xfe" else ">"
        count = struct.unpack_from(endian + "I", data, offset + 16)[0]
        cursor = offset + 32
        info = None
        for _ in range(count):
            command, size = struct.unpack_from(endian + "II", data, cursor)
            if size < 8 or cursor + size > len(data):
                raise ValueError("Invalid Mach-O load command")
            if command == 0x19:  # LC_SEGMENT_64
                sections = struct.unpack_from(endian + "I", data, cursor + 64)[0]
                for index in range(sections):
                    section = cursor + 72 + index * 80
                    if (data[section:section + 16].rstrip(b"\0") == b"__info_plist"
                            and data[section + 16:section + 32].rstrip(b"\0") == b"__TEXT"):
                        length = struct.unpack_from(endian + "Q", data, section + 40)[0]
                        start = offset + struct.unpack_from(endian + "I", data, section + 48)[0]
                        info = plistlib.loads(data[start:start + length].rstrip(b"\0"))
            cursor += size
        if info is None:
            raise ValueError("Cadence executable has no embedded Info.plist")
        results.append(info)
    return results


def verify_bundle(bundle, version):
    with (bundle / "Contents/Info.plist").open("rb") as source:
        info = plistlib.load(source)
    if info.get("CFBundleIdentifier") != "dev.local.Cadence" or info.get("CadenceVersion") != version:
        raise ValueError("Cadence bundle identity/version does not match the build")
    for embedded in embedded_plists(bundle / "Contents/MacOS/cadence"):
        for key in ["CFBundleIdentifier", "CFBundleExecutable", "CFBundleShortVersionString",
                    "CFBundleVersion", "CadenceVersion", "CadenceSourceId", "CadenceGitCommit"]:
            if embedded.get(key) != info.get(key):
                raise ValueError(f"Embedded and external plist differ at {key}")
    verify_signature(bundle)
    for name, expected in [("cadence", f"Cadence {version}"),
                           ("cadence-control", f"Cadence Control {version}")]:
        actual = subprocess.check_output(
            [str(bundle / "Contents/Resources/bin" / name), "--version"],
            text=True, timeout=15,
        ).strip()
        if actual != expected:
            raise ValueError(f"{name} version mismatch: {actual!r} != {expected!r}")


def rename_bundle(source, destination, swap=False):
    libc = ctypes.CDLL(None, use_errno=True)
    rename = libc.renamex_np
    rename.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint]
    rename.restype = ctypes.c_int
    # Darwin RENAME_SWAP exchanges existing names; RENAME_EXCL never overwrites a new install.
    if rename(os.fsencode(source), os.fsencode(destination), 2 if swap else 4) != 0:
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code), str(destination))


def install_bundle(source, destination, version):
    if destination.is_symlink():
        raise ValueError("Refusing to replace a symlink at the install destination")
    existed = destination.exists()
    if existed:
        with (destination / "Contents/Info.plist").open("rb") as previous:
            if plistlib.load(previous).get("CFBundleIdentifier") != "dev.local.Cadence":
                raise ValueError("Refusing to replace a different app")
    verify_bundle(source, version)
    expected_digest = executable_digest(source)
    staging = Path(tempfile.mkdtemp(prefix=".cadence-install-", dir=destination.parent))
    candidate = staging / "Cadence.app"
    cleanup = True
    try:
        subprocess.run(["ditto", str(source), str(candidate)], check=True)
        verify_bundle(candidate, version)
        rename_bundle(candidate, destination, swap=existed)
        try:
            verify_bundle(destination, version)
            if executable_digest(destination) != expected_digest:
                raise ValueError("Installed executable differs from the verified candidate")
        except BaseException:
            try:
                rename_bundle(destination, candidate, swap=existed)
            except BaseException as rollback_error:
                cleanup = False
                raise RuntimeError(f"Rollback failed; recovery bundle retained at {candidate}") from rollback_error
            raise
    finally:
        if cleanup:
            shutil.rmtree(staging)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--destination", type=Path)
    args = parser.parse_args()
    if args.destination:
        install_bundle(args.source, args.destination, args.version)
    else:
        verify_bundle(args.source, args.version)


if __name__ == "__main__":
    main()
