import os
from pathlib import Path
import subprocess
import tempfile
import unittest

SETUP = Path(__file__).resolve().parents[1] / "bancha-setup.sh"


class UniversalSetup(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        bin_dir = self.root / "bin"
        bin_dir.mkdir()
        self.log = self.root / "log"
        self.bundle = self.root / "bancha.flatpak"
        self.bundle.touch()
        self.env = {
            **os.environ,
            "PATH": f"{bin_dir}:{os.environ['PATH']}",
            "FIXTURE": str(self.root),
        }
        self.write(bin_dir / "id", "#!/bin/sh\necho 1000\n")
        self.write(bin_dir / "flatpak", """#!/bin/sh
set -eu
case "$1" in
    info)
        test -d "$FIXTURE/$2" || exit 1
        printf '%s\n' "$FIXTURE/$2"
        ;;
    install)
        mkdir -p "$FIXTURE/$2"
        echo "install $2" >> "$FIXTURE/log"
        ;;
    *) exit 2 ;;
esac
""")
        for scope in ("--user", "--system"):
            for desktop in ("cosmic", "gnome", "kde"):
                dest = self.root / "_templates" / scope / "files/share/bancha/setup" / (desktop + ".sh")
                self.write(dest, f'#!/bin/sh\necho "{desktop} $1" >> "$FIXTURE/log"\n')

    def write(self, dest, content):
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(content)
        dest.chmod(0o755)

    def deploy(self, scope):
        (self.root / "_templates" / scope).rename(self.root / scope)

    def execute(self, desktop, *args, succeeds=True):
        result = subprocess.run(
            ["/bin/sh", str(SETUP), *args],
            env={**self.env, "XDG_CURRENT_DESKTOP": desktop},
            capture_output=True, text=True,
        )
        self.assertEqual(result.returncode == 0, succeeds, result.stdout + result.stderr)
        return result

    def test_selects_first_supported_desktop_only(self):
        self.deploy("--user")
        self.execute("pop:COSMIC:GNOME")
        self.execute("ubuntu:GNOME")
        self.execute("KDE")
        self.assertEqual(self.log.read_text().splitlines(), ["cosmic --user", "gnome --user", "kde --user"])

    def test_detects_scope_and_updates_without_uninstall(self):
        self.deploy("--system")
        self.execute("KDE", "--install", str(self.bundle))
        self.assertEqual(self.log.read_text().splitlines(), ["install --system", "kde --system"])

    def test_existing_two_scopes_need_explicit_choice(self):
        self.deploy("--user")
        self.deploy("--system")
        self.execute("GNOME", succeeds=False)
        self.assertFalse(self.log.exists())
        self.execute("GNOME", "--system", "--desktop", "cosmic")
        self.assertEqual(self.log.read_text().strip(), "cosmic --system")

    def test_unknown_desktop_leaves_existing_applets_alone(self):
        self.deploy("--user")
        self.execute("NotCOSMIC:Hyprland")
        self.execute("GNOME", "--desktop", "none")
        self.assertFalse(self.log.exists())

    def test_old_bundle_reports_missing_universal_setup(self):
        (self.root / "--user").mkdir()
        result = self.execute("GNOME", succeeds=False)
        self.assertIn("0.3.2", result.stderr)


if __name__ == "__main__":
    unittest.main()
