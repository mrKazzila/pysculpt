# Release verification

GitHub Actions runs these scripts from the repository root.

| Script | Interface |
| --- | --- |
| [verify_distribution.py](verify_distribution.py) | `python -B -m scripts.verification.verify_distribution <target> --dist dist` selects the native archive and wheel, then checks their contents and CLI behavior. |
| [verify_release_build.sh](verify_release_build.sh) | Uses `gh`, `jq`, `RUN_ID`, and the GitHub Actions checkout identity to download and validate `bundle/` and write `release-notes.md`. |
| [verify_worker_deadline.py](verify_worker_deadline.py) | Provides the worker deadline and recovery check for macOS and Linux distribution verification. |
