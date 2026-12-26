import 'just/main.just'
import? '.maintainer/local.just'

[private]
default:
    @just --list

# Run focused benchmark infrastructure regression checks
[group('quality')]
test-benchmark-tooling:
    python3 -B -m unittest discover -s tests/tooling -p 'test_benchmark_cache.py'
    python3 -B -m unittest discover -s tests/tooling -p 'test_ci.py'
