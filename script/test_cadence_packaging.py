#!/usr/bin/env python3
"""Script-only packaging tests; all bundle replacements use temporary fixtures."""

import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import plistlib
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parent.parent


def load(name, relative):
    spec = importlib.util.spec_from_file_location(name, ROOT / relative)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


metadata = load("cadence_metadata", "script/cadence_build_metadata.py")
bundle = load("cadence_bundle", "script/macos/install_cadence_bundle.py")


class PackagingTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="cadence-packaging-test-")
        self.root = Path(self.temp.name)
        self.value = {"version": "0.1.0+git.0123456789ab.dirty.abcdef012345",
                      "package_version": "0.1.0", "build_number": "42",
                      "git_commit": "0123456789abcdef0123456789abcdef01234567",
                      "source_id": "a" * 64, "dirty": True}

    def tearDown(self):
        self.temp.cleanup()

    def test_same_head_dirty_edits_produce_distinct_worker_versions(self):
        (self.root / "app").mkdir()
        (self.root / "app/Cargo.toml").write_text('[package]\nversion = "0.1.0"\n')
        with mock.patch.dict(os.environ, {}, clear=True), mock.patch.object(
            metadata, "git", side_effect=[b"0123456789abcdef\n", b"42\n", b"first edit", b""]
        ):
            first = metadata.generate(self.root)
        with mock.patch.dict(os.environ, {}, clear=True), mock.patch.object(
            metadata, "git", side_effect=[b"0123456789abcdef\n", b"42\n", b"second edit", b""]
        ):
            second = metadata.generate(self.root)
        self.assertEqual(first["git_commit"], second["git_commit"])
        self.assertNotEqual(first["version"], second["version"])

    def test_build_outputs_share_the_frozen_identity(self):
        plist_path = self.root / "Info.plist"
        with mock.patch.dict(os.environ, {"CADENCE_BUILD_METADATA": json.dumps(self.value)}), \
                mock.patch.object(sys, "argv", ["metadata", "--out-dir", str(self.root),
                                               "--plist-output", str(plist_path)]), \
                contextlib.redirect_stdout(io.StringIO()):
            metadata.main()
        info = plistlib.loads(plist_path.read_bytes())
        self.assertEqual(info["CadenceVersion"], self.value["version"])
        self.assertEqual(info["CFBundleShortVersionString"], "0.1.0")
        self.assertEqual(info["CFBundleVersion"], "42")
        self.assertEqual((self.root / "cadence-version.txt").read_text(), self.value["version"])
        self.assertEqual(json.loads((self.root / "cadence-build.json").read_text()), self.value)
        other = self.root / "external/Info.plist"
        metadata.write_plist(other, self.value)
        self.assertEqual(other.read_bytes(), plist_path.read_bytes())

    def test_changed_sources_block_packaging(self):
        changed = {**self.value, "source_id": "b" * 64}
        with mock.patch.dict(os.environ, {"CADENCE_BUILD_METADATA": json.dumps(self.value)}), \
                mock.patch.object(metadata, "generate", return_value=changed), \
                mock.patch.object(sys, "argv", ["metadata", "--check-source"]):
            with self.assertRaisesRegex(SystemExit, "sources changed"):
                metadata.main()

    def test_detached_head_still_emits_the_cargo_version(self):
        output = io.StringIO()
        with mock.patch.dict(os.environ, {"CADENCE_BUILD_METADATA": json.dumps(self.value)}), \
                mock.patch.object(metadata, "git", side_effect=[b".git/HEAD", b".git/index"]), \
                mock.patch.object(metadata.subprocess, "run", return_value=
                                  subprocess.CompletedProcess([], 1, stdout=b"")), \
                mock.patch.object(sys, "argv", ["metadata", "--cargo-env"]), \
                contextlib.redirect_stdout(output):
            metadata.main()
        self.assertIn("cargo:rustc-env=GIT_RELEASE_TAG=" + self.value["version"], output.getvalue())
        self.assertIn("cargo:rerun-if-env-changed=CADENCE_BUILD_METADATA", output.getvalue())

    def test_wrappers_preserve_arguments_through_relative_symlinks(self):
        app = self.root / "bundle with spaces/Cadence.app/Contents"
        executable = app / "MacOS/cadence"
        executable.parent.mkdir(parents=True)
        executable.write_text('#!/bin/bash\nprintf "%s\\0" "$@" > "$FORWARDED_ARGS_FILE"\n')
        executable.chmod(0o755)
        output = self.root / "arguments"
        env = {**os.environ, "FORWARDED_ARGS_FILE": str(output)}
        plain = app / "Resources/bin/cadence"
        control = app / "Resources/bin/cadence-control"
        subprocess.run(["bash", str(ROOT / "script/macos/create_cadence_wrapper"),
                        str(plain), "../../MacOS/cadence"], check=True)
        subprocess.run(["bash", str(ROOT / "script/macos/create_warpctrl_wrapper"),
                        str(control), "../../MacOS/cadence"], check=True)
        subprocess.run([str(plain), "file:///tmp/a%20b", "argument with spaces"], env=env, check=True)
        self.assertEqual(output.read_bytes(), b"file:///tmp/a%20b\0argument with spaces\0")
        link = self.root / "control-link"
        link.symlink_to(os.path.relpath(control, link.parent))
        subprocess.run([str(link), "tab", "create", "--instance", "inst 123"], env=env, check=True)
        self.assertEqual(output.read_bytes(), b"--warpctrl\0tab\0create\0--instance\0inst 123\0")

    def macho(self, info):
        payload = plistlib.dumps(info)
        header = struct.pack("<IiiIIIII", 0xfeedfacf, 0x100000c, 0, 2, 1, 152, 0, 0)
        segment = struct.pack("<II16sQQQQiiII", 0x19, 152, b"__TEXT", 0, 8192,
                              0, 184 + len(payload), 7, 5, 1, 0)
        section = struct.pack("<16s16sQQIIIIIIII", b"__info_plist", b"__TEXT", 0,
                              len(payload), 184, 0, 0, 0, 0, 0, 0, 0)
        return header + segment + section + payload

    def test_reads_embedded_plist_from_native_macho(self):
        metadata.write_plist(self.root / "Info.plist", self.value)
        info = plistlib.loads((self.root / "Info.plist").read_bytes())
        executable = self.root / "cadence"
        executable.write_bytes(self.macho(info))
        self.assertEqual(bundle.embedded_plists(executable), [info])

    def test_reads_embedded_plists_from_both_universal_slices(self):
        info = {"CadenceVersion": self.value["version"]}
        thin = self.macho(info)
        fat = struct.pack(">II", 0xcafebabe, 2)
        fat += struct.pack(">iiIII", 0x100000c, 0, 8192, len(thin), 13)
        fat += struct.pack(">iiIII", 0x1000007, 0, 16384, len(thin), 13)
        fat = fat.ljust(8192, b"\0") + thin
        fat = fat.ljust(16384, b"\0") + thin
        executable = self.root / "cadence-universal"
        executable.write_bytes(fat)
        self.assertEqual(bundle.embedded_plists(executable), [info, info])

    def test_stale_embedded_version_is_rejected(self):
        app = self.fixture("stale.app", b"")
        metadata.write_plist(app / "Contents/Info.plist", self.value)
        info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
        info["CadenceVersion"] = "stale"
        (app / "Contents/MacOS/cadence").write_bytes(self.macho(info))
        with self.assertRaisesRegex(ValueError, "Embedded and external plist differ at CadenceVersion"):
            bundle.verify_bundle(app, self.value["version"])

    def fixture(self, name, content):
        app = self.root / name
        (app / "Contents/MacOS").mkdir(parents=True)
        (app / "Contents/MacOS/cadence").write_bytes(content)
        (app / "Contents/Info.plist").write_bytes(plistlib.dumps(
            {"CFBundleIdentifier": "dev.local.Cadence", "CFBundleExecutable": "cadence",
             "CFBundlePackageType": "APPL", "CFBundleVersion": "42",
             "CFBundleShortVersionString": "0.1.0", "CadenceVersion": self.value["version"]}
        ))
        return app

    @unittest.skipUnless(sys.platform == "darwin", "Darwin atomic rename")
    def test_atomic_replacement_retains_new_bundle(self):
        source = self.fixture("candidate.app", b"new")
        target = self.fixture("installed.app", b"old")
        with mock.patch.object(bundle, "verify_bundle"):
            bundle.install_bundle(source, target, self.value["version"])
        self.assertEqual((target / "Contents/MacOS/cadence").read_bytes(), b"new")
        self.assertEqual(list(self.root.glob(".cadence-install-*")), [])

    @unittest.skipUnless(sys.platform == "darwin", "Darwin atomic rename")
    def test_failed_post_install_verification_restores_old_bundle(self):
        source = self.fixture("candidate.app", b"new")
        target = self.fixture("installed.app", b"old")

        def reject_installed(path, version):
            if path == target:
                raise ValueError("post-install verification failed")

        with mock.patch.object(bundle, "verify_bundle", side_effect=reject_installed):
            with self.assertRaisesRegex(ValueError, "post-install"):
                bundle.install_bundle(source, target, self.value["version"])
        self.assertEqual((target / "Contents/MacOS/cadence").read_bytes(), b"old")
        self.assertEqual(list(self.root.glob(".cadence-install-*")), [])

    @unittest.skipUnless(sys.platform == "darwin", "Darwin atomic rename")
    def test_new_install_verification_failure_restores_absent_destination(self):
        source = self.fixture("candidate.app", b"new")
        target = self.root / "not-installed.app"

        def reject_installed(path, version):
            if path == target:
                raise ValueError("post-install verification failed")

        with mock.patch.object(bundle, "verify_bundle", side_effect=reject_installed):
            with self.assertRaises(ValueError):
                bundle.install_bundle(source, target, self.value["version"])
        self.assertFalse(target.exists())

    @unittest.skipUnless(sys.platform == "darwin", "macOS signing tools")
    def test_real_signature_rejects_modified_resources(self):
        app = self.fixture("signed.app", b"")
        shutil.copyfile("/usr/bin/true", app / "Contents/MacOS/cadence")
        (app / "Contents/MacOS/cadence").chmod(0o755)
        resource = app / "Contents/Resources/fixture.txt"
        resource.parent.mkdir()
        resource.write_text("sealed")
        subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        bundle.verify_signature(app)
        resource.write_text("changed")
        with self.assertRaises(subprocess.CalledProcessError):
            bundle.verify_signature(app)


if __name__ == "__main__":
    unittest.main()
