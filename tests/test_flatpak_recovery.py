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


class PromoteTest(TestCase):
    def setUp(self):
        self.origin = ("source", {"conclusion": "success"}, "from", "to")
        self.paths = recovery.WORKFLOW + "\0README.md\0"
        self.workflow = (root / recovery.WORKFLOW).read_text()
        self.jobs = [{"name": "Assemble and verify all four Flatpaks", "conclusion": "success"}]
        self.artifacts = [{"name": "bancha-flatpaks", "expired": False, "size_in_bytes": 100}]
        self.downloads = []
        self.extra = False
        self.corrupt = False

    def fake_run(self, *args):
        return self.paths if args[1] == "diff" else self.workflow

    def fetch(self, args, **_):
        self.downloads.append(args[3:6])
        folder = Path(args[7])
        folder.mkdir()
        for v in recovery.VARIANTS:
            for name in recovery.deliverables(v, "0.3.0"):
                data = folder / name
                data.write_bytes(b"fixture")
                digest = "0" * 64 if self.corrupt else recovery.sha256(data)
                (folder / f"{name}.sha256").write_text(f"{digest}  {name}\n")
        if self.extra:
            (folder / "unexpected.flatpak").touch()

    def promote(self, out):
        with patch.object(recovery, "verified_origin", return_value=self.origin), \
                patch.object(recovery, "run", side_effect=self.fake_run), \
                patch.object(recovery, "gh_pages", side_effect=[self.jobs, self.artifacts]), \
                patch.object(recovery.subprocess, "run", side_effect=self.fetch):
            recovery.promote("123", "0.3.0", out)

    def test_promote_downloads_only_the_verified_set(self):
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp, "out")
            self.promote(out)
            self.assertEqual(len(list(out.iterdir())), 14)
            self.assertEqual(self.downloads, [("123", "--name", "bancha-flatpaks")])

    def test_changed_source_is_rejected_without_downloading(self):
        self.paths += "core/src/lib.rs\0"
        self.rejected("inputs changed")
        self.assertEqual(self.downloads, [])

    def test_edited_workflow_build_job_is_rejected(self):
        self.workflow = self.workflow.replace("timeout-minutes: 50", "timeout-minutes: 49")
        self.rejected("build job changed")

    def test_missing_assembly_is_rejected(self):
        self.jobs = []
        self.rejected("successfully verify")

    def test_expired_artifact_is_rejected(self):
        self.artifacts[0]["expired"] = True
        self.rejected("one available")

    def test_extra_file_is_rejected(self):
        self.extra = True
        self.rejected("exactly the expected")

    def test_corrupt_checksum_is_rejected(self):
        self.corrupt = True
        self.rejected("checksum mismatch")

    def rejected(self, message):
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp, "out")
            with self.assertRaisesRegex(ValueError, message):
                self.promote(out)
            self.assertFalse(out.exists())


if __name__ == "__main__":
    main()
