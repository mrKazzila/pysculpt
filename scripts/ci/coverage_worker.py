"""Exercise the instrumented parser worker and let it flush its LLVM profile."""
import json
from pathlib import Path
import struct
import subprocess
import sys


def frame(*fields):
    return b"".join(struct.pack("<I", len(field)) + field for field in fields)


def exercise(binary):
    # communicate() writes both requests and closes stdin, giving run() a graceful EOF.
    invalid_source = b"def broken(:\n"
    result = subprocess.run(
        [binary, "--internal-parse-worker"], capture_output=True, timeout=30, check=True,
        input=(frame(b"coverage_valid", b"import os\nclass Example:\n    pass\n")
               + frame(b"coverage_invalid", invalid_source)),
    )
    decoder = json.JSONDecoder()
    scope, offset = decoder.raw_decode(result.stdout.decode())
    error = json.loads(result.stdout[offset:])
    if (result.stderr or scope["Ok"]["qualified_name"] != "coverage_valid"
            or [item["qualified_name"] for item in scope["Ok"]["classes"]] != ["Example"]):
        raise ValueError(f"Unexpected parser worker response: {result!r}")
    syntax = error["Err"]["Syntax"]
    if not syntax["message"] or not 0 <= syntax["range"]["start"] <= syntax["range"]["end"] <= len(invalid_source):
        raise ValueError(f"Unexpected parser worker syntax error: {error!r}")


if __name__ == "__main__":
    exercise(Path(sys.argv[1]).resolve(strict=True))
