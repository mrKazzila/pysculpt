"""Content-addressed Git object packs; never execute corpus code."""
import hashlib
import re
from pathlib import Path
import json
import shutil
import subprocess
import tempfile


def definitions(path):
    projects = json.loads(path.read_text())
    if not isinstance(projects, list) or not 1 <= len(projects) <= 30:
        raise ValueError("invalid corpus list")
    for project in projects:
        if not isinstance(project, dict):
            raise ValueError("invalid corpus entry")
        for field, pattern in (("name", r"[A-Za-z0-9 -]{1,60}"),
                               ("repository", r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+"),
                               ("revision", r"[a-f0-9]{40}")):
            if not isinstance(project.get(field), str) or not re.fullmatch(pattern, project[field]):
                raise ValueError("invalid corpus identity")
    return projects


def git(root, *args):
    return subprocess.run(["git", "-c", "core.hooksPath=/dev/null", *args], cwd=root,
                          check=True, capture_output=True, timeout=180).stdout


def checkout(repository, revision, root, cache):
    """Restore a verified object pack into a fresh checkout, or fetch the exact SHA."""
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
        (root / ".git" / "shallow").write_text(revision + "\n")
        subprocess.run(["git", "index-pack", "--stdin", "--strict"], cwd=root,
                       input=data, check=True, capture_output=True, timeout=180)
        git(root, "cat-file", "-e", revision + "^{commit}")
        git(root, "fsck", "--full")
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


def main():
    import argparse
    import re
    import time
    parser = argparse.ArgumentParser()
    parser.add_argument("repository")
    parser.add_argument("revision")
    parser.add_argument("cache", type=Path)
    args = parser.parse_args()
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", args.repository) or not re.fullmatch(r"[a-f0-9]{40}", args.revision):
        parser.error("invalid corpus identity")
    start = time.monotonic()
    bundle = args.cache / hashlib.sha256(args.repository.encode()).hexdigest() / (args.revision + ".pack")
    try:
        restored = bundle.exists() or bundle.with_suffix(".json").exists()
    except OSError:
        # Reporting must not prevent checkout's existing recovery path.
        restored = None
    with tempfile.TemporaryDirectory() as directory:
        hit = checkout(args.repository, args.revision, Path(directory) / "source", args.cache)
    if hit:
        validation = "VALID"
    elif restored is None:
        validation = "Unavailable"
    else:
        validation = "INVALID" if restored else "Not restored"
    print(json.dumps({"hit": hit, "seconds": time.monotonic() - start,
                      "bytes": sum(p.stat().st_size for p in args.cache.rglob("*") if p.is_file()),
                      "validation": validation}))


if __name__ == "__main__":
    main()
