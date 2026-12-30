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
    try:
        output = result.stdout.decode()
        success, offset = decoder.raw_decode(output)
        error = json.loads(output[offset:])
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise ValueError(f"Invalid parser worker JSON: {result!r}") from exc
    if result.stderr:
        raise ValueError(f"Unexpected parser worker response: {result!r}")
    # A successful worker response contains the scope and suppression metadata.
    match success:
        case {"Ok": [{"qualified_name": "coverage_valid",
                      "classes": [{"qualified_name": "Example"}]}, dict()]}:
            pass
        case _:
            raise ValueError(f"Unexpected parser worker response: {success!r}")
    match error:
        case {"Err": {"Syntax": {"message": str() as message,
                                 "range": {"start": int() as start, "end": int() as end}}}}:
            if message and type(start) is int and type(end) is int and 0 <= start <= end <= len(invalid_source):
                return
    raise ValueError(f"Unexpected parser worker syntax error: {error!r}")


if __name__ == "__main__":
    exercise(Path(sys.argv[1]).resolve(strict=True))
