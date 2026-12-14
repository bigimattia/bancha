#!/usr/bin/env python3
"""Plan a Flatpak recovery and combine only verified, compatible bundles."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile

VARIANTS = ("standard", "cosmic", "gnome", "kde")
WORKFLOW = ".github/workflows/flatpak-release.yml"
# Unknown paths are shared build inputs. Only the files below and the explicit
# edition-specific inputs can change without invalidating unrelated editions.
NON_BUILD = {
    WORKFLOW,
    ".github/scripts/flatpak-recovery.py",
    "tests/test_flatpak_recovery.py",
    "README.md",
}


def run(*args):
    return subprocess.check_output(args, text=True)


def gh_pages(endpoint, key):
    pages = json.loads(run("gh", "api", "--paginate", "--slurp", endpoint))
    return [item for page in pages for item in page[key]]


def affecting_editions(path):
    if path in NON_BUILD:
        return ()
    for variant in VARIANTS[1:]:
        if (path.startswith(f"{variant}/")
                or path == f"io.github.bigimattia.Bancha.{variant.upper()}.yml"
                or (variant == "cosmic" and path == "bancha-cosmic-setup.sh")):
            return (variant,)
    return VARIANTS


def build_job(workflow):
    match = re.search(r"^  build:\n(.*?)(?=^  \w+:|\Z)", workflow, re.M | re.S)
    if not match:
        raise ValueError("Cannot identify the Flatpak build job.")
    return match[1]


def shared_build_steps(workflow):
    # Reuse across edits to the orchestrator, not edits to the shared build
    # recipe. A COSMIC-only metadata assertion can change independently.
    build = build_job(workflow)
    if "\n    steps:\n" not in build:
        raise ValueError("Cannot identify the shared Flatpak build steps.")
    steps = build.split("\n    steps:\n", 1)[1]
    return re.sub(
        r"(            grep -Fxq 'X-CosmicApplet=true'\n).*?(?=^          elif )",
        r"\1",
        steps,
        flags=re.M | re.S,
    ).strip()


def select_reuse(paths, jobs, artifacts, source_run):
    stale = {edition for path in paths for edition in affecting_editions(path)}
    green = {j["name"] for j in jobs if j.get("conclusion") == "success"}
    kept = {a["name"] for a in artifacts if not a.get("expired", True) and a.get("size_in_bytes", 0) > 0}
    return {
        edition: source_run
        for edition in VARIANTS
        if edition not in stale and f"Build {edition} x86_64" in green and f"flatpak-{edition}" in kept
    }


def verified_origin(source_run):
    if not re.fullmatch(r"[1-9][0-9]{0,18}", source_run) or source_run == os.environ["GITHUB_RUN_ID"]:
        raise ValueError("Supply the numeric ID of an earlier Flatpak build.")
    repo = os.environ["GITHUB_REPOSITORY"]
    endpoint = f"repos/{repo}/actions/runs/{source_run}"
    source = json.loads(run("gh", "api", endpoint))
    if (source.get("event") != "workflow_dispatch"
            or source.get("status") != "completed"
            or source.get("path", "").split("@", 1)[0] != WORKFLOW
            or (source.get("head_repository") or {}).get("full_name") != repo):
        raise ValueError("The source must be a completed manual run of this workflow in this repository.")
    sha = source["head_sha"]
    target = os.environ["GITHUB_SHA"]
    if not re.fullmatch(r"[0-9a-f]{40}", sha):
        raise ValueError("Invalid source commit.")
    if subprocess.run(("git", "merge-base", "--is-ancestor", sha, target)).returncode:
        raise ValueError("The source commit is not an ancestor of the target commit.")
    return endpoint, source, sha, target


def plan(source_run):
    if not source_run:
        return {}
    endpoint, _, sha, target = verified_origin(source_run)
    previous_recipe = run("git", "show", f"{sha}:{WORKFLOW}")
    current_recipe = Path(WORKFLOW).read_text()
    if shared_build_steps(previous_recipe) != shared_build_steps(current_recipe):
        print("Shared Flatpak build steps changed: rebuilding all editions.")
        return {}
    paths = run("git", "diff", "--name-only", "-z", "--no-renames", sha, target).split("\0")
    jobs = gh_pages(f"{endpoint}/jobs?filter=latest&per_page=100", "jobs")
    artifacts = gh_pages(f"{endpoint}/artifacts?per_page=100", "artifacts")
    return select_reuse(filter(None, paths), jobs, artifacts, source_run)


def deliverables(edition, version):
    prefix = "bancha" if edition == "standard" else f"bancha-{edition}"
    yield f"{prefix}-{version}-x86_64.flatpak"
    if edition != "standard":
        yield f"{prefix}-setup.sh"


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verified_pair(folder, name):
    payload, checksum = folder / name, folder / f"{name}.sha256"
    for member in (payload, checksum):
        info = member.lstat()
        if not stat.S_ISREG(info.st_mode) or info.st_size == 0:
            raise ValueError(f"Invalid release asset: {member.name}.")
    if checksum.stat().st_size != len(name) + 67:
        raise ValueError(f"Malformed checksum for {name}.")
    if checksum.read_text() != f"{sha256(payload)}  {name}\n":
        raise ValueError(f"Flatpak release checksum mismatch for {name}.")
    return payload, checksum


def verify_release_assets(folder, version):
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Invalid release version.")
    names = [name for edition in VARIANTS for name in deliverables(edition, version)]
    expected = {item for name in names for item in (name, f"{name}.sha256")}
    if {member.name for member in folder.iterdir()} != expected:
        raise ValueError("The artifact does not contain exactly the expected release files.")
    for name in names:
        verified_pair(folder, name)


def promote(source_run, version, output):
    endpoint, source, sha, target = verified_origin(source_run)
    if source.get("conclusion") != "success":
        raise ValueError("Promotion requires a successful workflow run.")
    paths = run("git", "diff", "--name-only", "-z", "--no-renames", sha, target).split("\0")
    if any(path not in NON_BUILD for path in filter(None, paths)):
        raise ValueError("Build inputs changed after the source run; do not promote these bundles.")
    if build_job(run("git", "show", f"{sha}:{WORKFLOW}")) != build_job(Path(WORKFLOW).read_text()):
        raise ValueError("The Flatpak build job changed after the source run.")
    jobs = gh_pages(f"{endpoint}/jobs?filter=latest&per_page=100", "jobs")
    if not any(j.get("name") == "Assemble and verify all four Flatpaks"
               and j.get("conclusion") == "success" for j in jobs):
        raise ValueError("The source run did not successfully verify the complete set.")
    artifacts = gh_pages(f"{endpoint}/artifacts?per_page=100", "artifacts")
    matches = [a for a in artifacts if a.get("name") == "bancha-flatpaks"
               and a.get("expired") is False and a.get("size_in_bytes", 0) > 0]
    if len(matches) != 1:
        raise ValueError("Expected one available bancha-flatpaks artifact from the source run.")
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp, "promoted")
        subprocess.run(
            ("gh", "run", "download", source_run, "--name", "bancha-flatpaks", "--dir", str(folder)),
            check=True,
        )
        verify_release_assets(folder, version)
        shutil.copytree(folder, output)
    print(f"Promoted all four verified Flatpaks from run {source_run}; no build.")


def assemble(reused, version, current_run, output):
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Invalid release version.")
    if (set(reused) - set(VARIANTS)
            or any(not re.fullmatch(r"[1-9][0-9]{0,18}", run_id) for run_id in (*reused.values(), current_run))):
        raise ValueError("Invalid artifact origins.")
    output.mkdir()
    with tempfile.TemporaryDirectory() as tmp:
        for edition in VARIANTS:
            origin = reused.get(edition, current_run)
            folder = Path(tmp, edition)
            subprocess.run(
                ("gh", "run", "download", origin, "--name", f"flatpak-{edition}", "--dir", str(folder)),
                check=True,
            )
            for name in deliverables(edition, version):
                payload, checksum = verified_pair(folder, name)
                shutil.copyfile(payload, output / name)
                shutil.copyfile(checksum, output / checksum.name)
            print(f"{edition}: verified artifact from run {origin}")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("command", choices=("plan", "assemble"))
    args = cli.parse_args()
    promotion = os.environ.get("PROMOTE_RUN_ID", "")
    if args.command == "plan":
        reuse = os.environ.get("REUSE_RUN_ID", "")
        if promotion and reuse:
            raise ValueError("Choose promote_run_id or reuse_run_id, not both.")
        reused = {} if promotion else plan(reuse)
        build = [] if promotion else [edition for edition in VARIANTS if edition not in reused]
        with open(os.environ["GITHUB_OUTPUT"], "a") as out:
            print(f"build={json.dumps(build, separators=(',', ':'))}", file=out)
            print(f"reused={json.dumps(reused, separators=(',', ':'))}", file=out)
        print(f"Rebuild: {', '.join(build) or 'none'}; reuse: {', '.join(reused) or 'none'}.")
    else:
        version = json.loads(Path("app/tauri.conf.json").read_text())["version"]
        output = Path("release-assets")
        if promotion:
            promote(promotion, version, output)
        else:
            assemble(json.loads(os.environ["REUSED"]), version, os.environ["GITHUB_RUN_ID"], output)
