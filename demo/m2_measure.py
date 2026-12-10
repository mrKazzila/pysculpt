"""Unix release benchmark. Pass the binary and optionally exported Git trees."""
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import statistics
import subprocess
import sys
import tempfile
import time


def snapshot(root):
    entries = {}
    for p in root.rglob('*'):
        mode = p.lstat().st_mode
        if p.is_symlink():
            value = os.readlink(p)
        elif p.is_file():
            value = hashlib.sha256(p.read_bytes()).digest()
        else:
            value = None
        entries[p.relative_to(root)] = (mode, value)
    return entries


def timeout(*_):
    raise TimeoutError('release process exceeded 60 seconds')


def measure(binary, root, repetitions):
    runs = []
    baseline = None
    for _ in range(repetitions):
        before = snapshot(root)
        with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
            start = time.perf_counter()
            with subprocess.Popen([binary, 'check', '--color', 'never'], cwd=root,
                                  stdout=out, stderr=err) as proc:
                signal.alarm(60)
                try:
                    _, status, usage = os.wait4(proc.pid, 0)
                    proc.returncode = os.waitstatus_to_exitcode(status)
                except TimeoutError:
                    proc.kill()
                    raise
                finally:
                    signal.alarm(0)
            elapsed = time.perf_counter() - start
            out.seek(0)
            err.seek(0)
            result = (proc.returncode, out.read(), err.read())
        assert before == snapshot(root), root
        if baseline is None:
            baseline = result
        assert result == baseline and result[0] in (0, 1, 2), root
        runs.append((elapsed, usage.ru_maxrss))
    output = result[1].decode()
    files = [p for p in before if p.suffix == '.py' and not (root/p).is_symlink()]
    print(json.dumps(dict(name=root.name, py=len(files), bytes=sum((root/p).stat().st_size for p in files),
                          first=runs[0][0], median=statistics.median(t for t, _ in runs[1:] or runs),
                          rss=max(r for _, r in runs), exit=result[0], counts=output.split('Checked ')[-1],
                          psc1=output.count(': PSC001 '), psc2=output.count(': PSC002 '),
                          sample=re.findall(r'^.*: PSC00[12] .*$', output, re.M)[:2],
                          errors=result[2].decode()[:1000])), flush=True)


def main():
    binary = Path(sys.argv[1]).resolve()
    signal.signal(signal.SIGALRM, timeout)
    with tempfile.TemporaryDirectory() as tmp:
        for name, count, source in [
            ('small', 1, 'def f(): pass\n'),
            ('large', 1, 'def _first(): pass\n' + ''.join(f'def f{i}(): pass\n' for i in range(5000))),
            ('hundreds', 300, 'class A: pass\n'),
            ('thousands', 3000, 'class A: pass\n'),
        ]:
            root = Path(tmp)/name
            for i in range(count):
                p = root/str(i//50)/f'{i}.py'
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text(source)
            measure(binary, root, 6)
    for project in sys.argv[2:]:
        measure(binary, Path(project), 6 if Path(project).name == 'faststream' else 1)


if __name__ == '__main__':
    main()
