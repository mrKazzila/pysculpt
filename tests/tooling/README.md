# Tooling tests

## Purpose

These offline Python regression tests cover release preparation and distribution verification. Run them from the repository root.

## Contents

| Test file | Coverage |
| --- | --- |
| [test_release.py](test_release.py) | Versions, changelog, metadata, tag safeguards, and dispatch. |
| [test_verify_distribution.py](test_verify_distribution.py) | Platform selection, bundle validation, and error paths. |

## Usage

With Python 3.11+, run `just test-tooling` or `python3 -B -m unittest discover -s tests/tooling -p 'test_*.py'` from the repository root. Tests use fixtures and mocks; they do not tag, push, publish, or require release artifacts.
