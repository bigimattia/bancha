#!/usr/bin/env python3
"""Exercise the host-side COSMIC installer without a real Flatpak installation."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest

SOURCE = Path(__file__).resolve().parents[1] / "bancha-cosmic-setup.sh"
ID = "io.github.bigimattia.Bancha"
ENTRY = ID + ".Applet.desktop"


class SetupTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self.data = self.root / "data"
        self.dest = self.data / "applications" / ENTRY
        self.deploy = self.root / "deployment"
        self.internal = self.deploy / "files/share/applications" / ENTRY
        self.internal.parent.mkdir(parents=True)
        self.internal.write_text("X-CosmicApplet=true\n")
        binary = self.deploy / "files/bin/bancha-cosmic"
        binary.parent.mkdir()
        binary.touch(mode=0o755)
        self.export = self.deploy / "export/share/applications" / ENTRY
        self.export.parent.mkdir(parents=True)
        self.export.write_text("Name=Bancha\n")
        self.env = dict(os.environ, XDG_DATA_HOME=str(self.data), HOME=str(self.root),
                        PATH=f"{self.bin}:/usr/bin:/bin", DEPLOY=str(self.deploy),
                        SCOPES="--system", LOG=str(self.root / "commands"))
        self.stub("id", "echo 1000")
        self.stub("flatpak", """
case "$1" in
    info) case " $SCOPES " in *" $2 "*) printf '%s\\n' "$DEPLOY";; *) exit 1;; esac ;;
    install) printf '%s\\n' "$@" > "$LOG" ;;
    *) exit 2 ;;
esac
""")

    def stub(self, name, body):
        path = self.bin / name
        path.write_text("#!/bin/sh\n" + body + "\n")
        path.chmod(0o755)

    def invoke(self, *args, ok=True):
        result = subprocess.run(["sh", SOURCE, *args], env=self.env, capture_output=True, text=True)
        self.assertEqual(result.returncode == 0, ok, result.stderr)
        return result

    def test_scoped_launcher_idempotent_and_removable(self):
        self.invoke()
        self.assertIn("run --system --socket=inherit-wayland-socket --command=bancha-cosmic", self.dest.read_text())
        inode = self.dest.stat().st_ino
        self.invoke()
        self.assertEqual(self.dest.stat().st_ino, inode)
        self.invoke("--unregister")
        self.assertFalse(self.dest.exists())

    def test_existing_manual_launcher_untouched(self):
        self.dest.parent.mkdir(parents=True)
        data = f"X-CosmicApplet=true\nExec=/usr/bin/flatpak run --system --socket=inherit-wayland-socket --command=bancha-cosmic {ID}\n"
        self.dest.write_text(data)
        self.invoke()
        self.invoke("--unregister", ok=False)
        self.assertEqual(self.dest.read_text(), data)

    def test_export_with_inherit_does_not_require_local_file(self):
        self.invoke()
        self.export.write_text("X-CosmicApplet=true\n")
        (self.deploy / "metadata").write_text("[Context]\nsockets=inherit-wayland-socket;wayland;\n")
        self.invoke()
        self.assertFalse(self.dest.exists())

    def test_two_installs_require_explicit_scope(self):
        self.env["SCOPES"] = "--user --system"
        self.invoke(ok=False)
        self.invoke("--user")
        self.assertIn("run --user --socket=inherit-wayland-socket", self.dest.read_text())

    def test_missing_applet_is_rejected(self):
        self.internal.unlink()
        self.invoke(ok=False)
        self.assertFalse(self.dest.exists())

    def test_install_then_register(self):
        bundle = self.root / "Bancha cosmic.flatpak"
        bundle.touch()
        self.env["SCOPES"] = "--user"
        self.invoke("--install", str(bundle))
        self.assertEqual((self.root / "commands").read_text().splitlines(),
                         ["install", "--user", "--bundle", str(bundle)])
        self.assertTrue(self.dest.exists())

    def test_unknown_launcher_and_symlink_are_untouched(self):
        self.dest.parent.mkdir(parents=True)
        target = self.root / "unmanaged"
        target.write_text("# Managed by bancha-cosmic-setup\n")
        self.dest.symlink_to(target)
        self.invoke(ok=False)
        self.invoke("--unregister", ok=False)
        self.assertTrue(self.dest.is_symlink())
        self.assertTrue(target.exists())


if __name__ == "__main__":
    unittest.main()
