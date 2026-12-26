"""Content-addressed Git bundles; never execute corpus code."""
import hashlib
from pathlib import Path
import json
import shutil
import subprocess
import tempfile


def git(root, *args):
    return subprocess.run(["git", "-c", "core.hooksPath=/dev/null", *args], cwd=root,
                          check=True, capture_output=True, timeout=180).stdout


def checkout(repository, revision, root, cache):
    """Restore a verified bundle into a fresh checkout, or fetch the exact SHA."""
    identity = hashlib.sha256(repository.encode()).hexdigest()
    bundle = cache / identity / (revision + ".pack")
    root.mkdir()
    git(root, "init", "-q")
    hit = False
    try:
        manifest = json.loads(bundle.with_suffix(".json").read_text())
        data = bundle.read_bytes()
        if manifest != {"repository": repository, "revision": revision,
                        "sha256": hashlib.sha256(data).hexdigest()}:
            raise ValueError("corpus identity mismatch")
        subprocess.run(["git", "index-pack", "--stdin", "--strict"], cwd=root,
                       input=data, check=True, capture_output=True, timeout=180)
        (root / ".git" / "shallow").write_text(revision + "\n")
        hit = True
    except (OSError, ValueError, subprocess.SubprocessError):
        shutil.rmtree(root)
        root.mkdir()
        git(root, "init", "-q")
        git(root, "fetch", "--quiet", "--depth=1",
            "https://github.com/" + repository + ".git", revision)
    git(root, "checkout", "--quiet", "--detach", revision)
    if git(root, "rev-parse", "HEAD").decode().strip() != revision:
        raise ValueError("corpus revision mismatch")
    git(root, "fsck", "--full")
    if git(root, "status", "--porcelain", "--untracked-files=all"):
        raise ValueError("corpus working tree is not clean")
    if not hit:
        bundle.parent.mkdir(parents=True, exist_ok=True)
        data = git(root, "pack-objects", "--all", "--stdout")
        with tempfile.TemporaryDirectory(dir=bundle.parent) as temp:
            candidate = Path(temp) / "snapshot.pack"
            candidate.write_bytes(data)
            candidate.replace(bundle)
        bundle.with_suffix(".json").write_text(json.dumps({
            "repository": repository, "revision": revision,
            "sha256": hashlib.sha256(data).hexdigest()}))
    return hit
