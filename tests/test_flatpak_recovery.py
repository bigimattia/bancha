#!/usr/bin/env python3
from pathlib import Path
from unittest import TestCase, main
from unittest.mock import patch
import importlib.util
import tempfile

root = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("recovery", root / ".github/scripts/flatpak-recovery.py")
recovery = importlib.util.module_from_spec(spec)
spec.loader.exec_module(recovery)


class RecoveryTest(TestCase):
    def setUp(self):
        self.jobs = [
            {"name": f"Build {v} x86_64", "conclusion": "failure" if v == "cosmic" else "success"}
            for v in recovery.VARIANTS
        ]
        self.artifacts = [
            {"name": f"flatpak-{v}", "expired": False, "size_in_bytes": 100}
            for v in recovery.VARIANTS
        ]

    def select(self, *changed):
        return recovery.select_reuse(changed, self.jobs, self.artifacts, "123")

    def test_only_cosmic_rebuilt_after_manifest_fix(self):
        self.assertEqual(self.select(recovery.WORKFLOW, "io.github.bigimattia.Bancha.COSMIC.yml"),
                         {"standard": "123", "gnome": "123", "kde": "123"})

    def test_shared_changes_invalidate_all_artifacts(self):
        for changed in ("core/src/lib.rs", "app/tauri.conf.json", "Cargo.lock", "bancha.module.yml"):
            self.assertEqual(self.select(changed), {})

    def test_distinct_edition_and_expired_artifact(self):
        self.artifacts[0]["expired"] = True
        self.assertEqual(self.select("gnome/extension.js"), {"kde": "123"})

    def test_missing_artifact_rebuilds_an_otherwise_green_job(self):
        self.artifacts.pop()
        self.assertEqual(self.select(), {"standard": "123", "gnome": "123"})

    def test_workflow_normalizes_only_cosmic_checks(self):
        raw = (root / recovery.WORKFLOW).read_text()
        old = raw.replace("grep -Fxq 'BANCHA_LOGIND=1'", "grep -Fxq 'OLD_COSMIC_CHECK'")
        changed = raw.replace("flatpak-builder libglib2.0-bin", "flatpak-builder libssl-dev libglib2.0-bin")
        self.assertEqual(recovery.shared_build_steps(raw), recovery.shared_build_steps(old))
        self.assertNotEqual(recovery.shared_build_steps(raw), recovery.shared_build_steps(changed))

    def test_assemble_checks_every_checksum_and_origin(self):
        origins = []
        def download(args, **_):
            origin, edition, folder = args[3], args[5].removeprefix("flatpak-"), Path(args[7])
            origins.append((edition, origin))
            folder.mkdir()
            for name in recovery.deliverables(edition, "0.3.0"):
                payload = folder / name
                payload.write_bytes(b"fixture")
                (folder / f"{name}.sha256").write_text(f"{recovery.sha256(payload)}  {name}\n")
        with tempfile.TemporaryDirectory() as temp, patch.object(recovery.subprocess, "run", side_effect=download):
            out = Path(temp, "out")
            recovery.assemble({"standard": "123", "gnome": "123", "kde": "123"}, "0.3.0", "126", out)
            self.assertEqual(len(list(out.iterdir())), 14)
            self.assertEqual(origins, [("standard", "123"), ("cosmic", "126"), ("gnome", "123"), ("kde", "123")])

    def test_corrupt_bundle_is_rejected(self):
        def download(args, **_):
            folder = Path(args[7])
            folder.mkdir()
            name = next(recovery.deliverables("standard", "0.3.0"))
            (folder / name).write_bytes(b"fixture")
            (folder / f"{name}.sha256").write_text(f"{'0' * 64}  {name}\n")
        with tempfile.TemporaryDirectory() as temp, patch.object(recovery.subprocess, "run", side_effect=download):
            with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                recovery.assemble({}, "0.3.0", "126", Path(temp, "out"))


if __name__ == "__main__":
    main()
