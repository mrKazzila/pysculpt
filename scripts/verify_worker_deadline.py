"""Stop a disposable checker worker and verify deadline and same-run recovery."""
import ctypes
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time


def child_reader(parent):
    if sys.platform == "darwin":
        lib = ctypes.CDLL("/usr/lib/libproc.dylib")
        buffer = (ctypes.c_int * 8)()

        def macos_children():
            count = lib.proc_listchildpids(parent, buffer, ctypes.sizeof(buffer))
            return list(buffer[:count])
        return macos_children

    children = Path(f"/proc/{parent}/task/{parent}/children")
    return lambda: [int(pid) for pid in children.read_text().split()]


def verify_deadline(binary):
    with tempfile.TemporaryDirectory(prefix="pysculpt-worker-") as directory:
        root = Path(directory)
        (root / "pysculpt.toml").write_text("")
        for number in range(512):
            (root / f"{number:04}.py").write_text("value = 1\n")
        process = subprocess.Popen(
            [binary, "check", ".", "--output-format", "json"], cwd=root,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        )
        stopped = None
        try:
            children = child_reader(process.pid)
            deadline = time.monotonic() + 4
            while process.poll() is None and time.monotonic() < deadline:
                for pid in children():
                    if sys.platform == "linux":
                        limits = Path(f"/proc/{pid}/limits")
                        try:
                            entries = limits.read_text().splitlines()
                        except FileNotFoundError:
                            continue
                        address_space = next(
                            line.split() for line in entries
                            if line.startswith("Max address space")
                        )
                        if address_space[3:5] != ["536870912", "536870912"]:
                            continue
                    try:
                        os.kill(pid, signal.SIGSTOP)
                    except ProcessLookupError:
                        continue
                    stopped = pid
                    break
                if stopped is not None:
                    break
                time.sleep(0.001)
            output, error = process.communicate(timeout=20)
            assert stopped is not None, "No worker observed"
            report = json.loads(output)
            assert process.returncode == 2, (process.returncode, error, report)
            assert report["summary"]["checked_files"] == 511, report
            failure, = report["errors"]
            assert "deadline" in failure["message"], failure
        finally:
            if process.poll() is None:
                if stopped is not None:
                    try:
                        os.kill(stopped, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                process.kill()
                process.communicate()
    print("Installed worker deadline and recovery passed")


if __name__ == "__main__":
    verify_deadline(Path(sys.argv[1]).absolute())
