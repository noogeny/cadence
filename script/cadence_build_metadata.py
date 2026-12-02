#!/usr/bin/env python3
"""Generate one build identity for Cadence binaries and bundle metadata."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import subprocess
import tomllib


ROOT = Path(__file__).resolve().parent.parent
SOURCE_PATHS = ["app", "crates", "script", "resources", ".cargo", "Cargo.toml",
                "Cargo.lock", "rust-toolchain.toml"]


def git(root, *args):
    return subprocess.check_output(["git", *args], cwd=root)


def generate(root=ROOT):
    package_version = tomllib.loads((root / "app/Cargo.toml").read_text())["package"]["version"]
    commit = git(root, "rev-parse", "HEAD").decode().strip()
    count = git(root, "rev-list", "--count", "HEAD").decode().strip()
    diff = git(root, "diff", "--no-ext-diff", "--no-textconv", "--binary", "HEAD", "--",
               *SOURCE_PATHS)
    untracked = git(root, "ls-files", "--others", "--exclude-standard", "-z", "--",
                    *SOURCE_PATHS).split(b"\0")
    digest = hashlib.sha256(commit.encode() + b"\0" + diff)
    for name in sorted(filter(None, untracked)):
        path = root / os.fsdecode(name)
        content = os.fsencode(os.readlink(path)) if path.is_symlink() else path.read_bytes()
        digest.update(name + b"\0" + hashlib.sha256(content).digest())
    source_id = digest.hexdigest()
    release = os.environ.get("GIT_RELEASE_TAG") or package_version
    if not re.fullmatch(r"[A-Za-z0-9_.+-]+", release):
        raise ValueError("GIT_RELEASE_TAG must be a nonempty version identifier")
    version = f"{release}+git.{commit[:12]}"
    dirty = bool(diff or any(untracked))
    if dirty:
        version += f".dirty.{source_id[:12]}"
    return {"version": version, "package_version": package_version, "build_number": count,
            "git_commit": commit, "source_id": source_id, "dirty": dirty}


def metadata():
    frozen = os.environ.get("CADENCE_BUILD_METADATA")
    if frozen is None:
        return generate()
    value = json.loads(frozen)
    if not re.fullmatch(r"[A-Za-z0-9_.+-]+", value["version"]):
        raise ValueError("invalid frozen build version")
    if not re.fullmatch(r"[0-9]+", value["build_number"]):
        raise ValueError("invalid frozen build number")
    if not re.fullmatch(r"[0-9a-f]{64}", value["source_id"]):
        raise ValueError("invalid frozen source identity")
    return value


def write_plist(destination, value):
    with (ROOT / "script/macos/Cadence-Info.plist").open("rb") as source:
        plist = plistlib.load(source)
    plist.update(CFBundleShortVersionString=value["package_version"],
                 CFBundleVersion=value["build_number"], CadenceVersion=value["version"],
                 CadenceSourceId=value["source_id"], CadenceGitCommit=value["git_commit"])
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(plistlib.dumps(plist, sort_keys=False))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cargo-env", action="store_true")
    parser.add_argument("--out-dir", type=Path)
    parser.add_argument("--plist-output", type=Path)
    parser.add_argument("--check-source", action="store_true")
    parser.add_argument("--fresh", action="store_true")
    args = parser.parse_args()
    value = generate() if args.fresh else metadata()
    if args.check_source:
        if generate()["source_id"] != value["source_id"]:
            raise SystemExit("Cadence sources changed during the build; rebuild before packaging")
        return
    if args.out_dir:
        args.out_dir.mkdir(parents=True, exist_ok=True)
        (args.out_dir / "cadence-version.txt").write_text(value["version"])
        (args.out_dir / "cadence-build.json").write_text(json.dumps(value, indent=2) + "\n")
    if args.plist_output:
        write_plist(args.plist_output, value)
    if args.cargo_env:
        print(f"cargo:rustc-env=GIT_RELEASE_TAG={value['version']}")
        for variable in ["GIT_RELEASE_TAG", "CADENCE_BUILD_METADATA"]:
            print(f"cargo:rerun-if-env-changed={variable}")
        for relative in SOURCE_PATHS:
            if (ROOT / relative).exists():
                print(f"cargo:rerun-if-changed={ROOT / relative}")
        for name in ["HEAD", "index"]:
            path = Path(git(ROOT, "rev-parse", "--git-path", name).decode().strip())
            print(f"cargo:rerun-if-changed={path if path.is_absolute() else ROOT / path}")
        ref = subprocess.run(["git", "symbolic-ref", "-q", "HEAD"], cwd=ROOT,
                             stdout=subprocess.PIPE, check=False).stdout.decode().strip()
        if ref:
            path = Path(git(ROOT, "rev-parse", "--git-path", ref).decode().strip())
            print(f"cargo:rerun-if-changed={path if path.is_absolute() else ROOT / path}")
    else:
        print(json.dumps(value, sort_keys=True))


if __name__ == "__main__":
    main()
