#!/usr/bin/env python3
"""Independent, read-only black-box acceptance suite for pysculpt.
Run: python3 tests/acceptance/declaration_order.py /path/to/target/release/pysculpt
Uses only Python's standard library. No target Python source is executed.
"""
import argparse
from collections import Counter
from itertools import combinations
from pathlib import Path
import hashlib
import os
import random
import re
import subprocess
import tempfile
import time

# Canon groups are from STYLEGUIDE.md; witnesses are computed independently.
MODULE = [
    (0, 'import math'), (1, 'LIMIT = 3'), (1, 'type Key = str'),
    (1, 'class Failure(Exception): pass'), (2, 'class Status(Enum):\n    ON = 1'),
    (3, 'class Payload(TypedDict):\n    value: int'), (4, 'class Service: pass'),
    (5, 'async def run(): pass'), (6, 'def _helper(): pass'),
    (6, 'def __secret(): pass'), (7, "if __name__ == '__main__':\n    pass"),
]
CLASS = [
    (0, 'value: int = 0'), (0, 'LIMIT = 3'), (0, "__slots__ = ()"),
    (1, 'class Config: pass'), (2, 'def __init__(self): pass'),
    (2, 'def __post_init__(self): pass'), (3, 'def __repr__(self): return "x"'),
    (4, '@property\ndef amount(self): return 1'), (5, 'async def run(self): pass'),
    (6, 'def _helper(self): pass'), (6, 'def __secret(self): pass'),
    (7, '@classmethod\ndef _create(cls): pass'), (7, '@staticmethod\ndef __build(): pass'),
]
# Expected diagnostic location is the declaration line, not the decorator.
DIAG = re.compile(r'^(.+?):(\d+):(\d+): (PSC00[12])\b(.*)$', re.M)


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(content.encode('utf-8') if isinstance(content, str) else content)


def snapshot(root):
    return {str(p.relative_to(root)): (hashlib.sha256(p.read_bytes()).hexdigest(), p.stat().st_mode)
            for p in root.rglob('*') if p.is_file() and not p.is_symlink()}


def generated(blocks, prefix, indent, rule):
    lines = prefix.splitlines()
    expected = []
    declaration_lines = []
    for i, (rank, block) in enumerate(blocks):
        parts = block.splitlines()
        decl = next(j for j, part in enumerate(parts) if not part.startswith('@'))
        line = len(lines) + decl + 1
        # Independent quadratic oracle: a violation exists iff ANY preceding rank is larger.
        if any(previous > rank for previous, _ in blocks[:i]):
            max_rank = max(previous for previous, _ in blocks[:i])
            witness = next(j for j, (previous, _) in enumerate(blocks[:i]) if previous == max_rank)
            expected.append((line, rule, declaration_lines[witness]))
        declaration_lines.append(line)
        lines.extend(indent + part for part in parts)
        lines.append('')
    return '\n'.join(lines) + '\n', expected


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('binary', type=Path)
    ap.add_argument('--random', type=int, default=64, help='random permutations per scope (default: 64)')
    ap.add_argument('--seed', type=int, default=20261210)
    args = ap.parse_args()
    binary = args.binary.expanduser().resolve()
    if not binary.is_file() or not os.access(binary, os.X_OK):
        ap.error(f'not an executable file: {binary}')
    if args.random < 0:
        ap.error('--random must be nonnegative')
    rng = random.Random(args.seed)
    failures = []
    passed = 0
    skipped = 0
    started = time.monotonic()
    env = dict(os.environ, NO_COLOR='1')

    def run(cwd, *paths):
        return subprocess.run([str(binary), 'check', *map(str, paths), '--color', 'never'], cwd=cwd,
                              env=env, capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=60)

    def check(label, fn):
        nonlocal passed
        try:
            fn()
        except (AssertionError, OSError, subprocess.SubprocessError) as e:
            failures.append(label)
            print(f'FAIL {label}: {e}')
        else:
            passed += 1
            print(f'PASS {label}')

    def diagnostics(result):
        return Counter((Path(m[0]).name, int(m[1]), m[3]) for m in DIAG.findall(result.stdout))

    def expect(result, code, entries=(), stderr=None):
        assert result.returncode == code, f'exit {result.returncode} != {code}\n{result.stdout[:1800]}\n{result.stderr[:1800]}'
        actual, expected = diagnostics(result), Counter(entries)
        assert actual == expected, f'missing={expected-actual}; unexpected={actual-expected}\n{result.stdout[:1200]}'
        assert '\x1b[' not in result.stdout + result.stderr, 'unexpected ANSI escapes'
        if stderr is not None:
            assert bool(result.stderr.strip()) == stderr, f'unexpected stderr: {result.stderr[:1000]}'

    with tempfile.TemporaryDirectory(prefix='pysculpt-acceptance-') as tmp:
        root = Path(tmp)
        for scope, blocks, prefix, indent, rule in [
            ('module', MODULE, 'from enum import Enum\nfrom typing import TypedDict\n', '', 'PSC002'),
            ('class', CLASS, 'class Example:\n', '    ', 'PSC001'),
        ]:
            folder = root / scope
            folder.mkdir()
            cases = [blocks, list(reversed(blocks))]
            for a, b in combinations(blocks, 2):
                cases.extend([[a, b], [b, a]])
            for _ in range(args.random):
                cases.append(rng.sample(blocks, len(blocks)))
            expected = []
            for i, case in enumerate(cases):
                name = f'{scope}_{i:04d}.py'
                text, violations = generated(case, prefix, indent, rule)
                write(folder / name, text)
                expected.extend((name, line, rid, witness) for line, rid, witness in violations)
            def test_generated(folder=folder, expected=expected):
                before = snapshot(folder)
                first = run(folder, '.')
                expect(first, 1, [(name, line, rule) for name, line, rule, _ in expected], False)
                actual_witnesses = Counter()
                for path, line, _, rid, message in DIAG.findall(first.stdout):
                    match = re.search(r", line (\d+)\)", message)
                    assert match, f"missing witness line: {path}:{line}: {message}"
                    actual_witnesses[(Path(path).name, int(line), rid, int(match.group(1)))] += 1
                assert actual_witnesses == Counter(expected), f"incorrect witnesses: {Counter(expected)-actual_witnesses}"
                second = run(folder, '.')
                assert (first.stdout, first.stderr, first.returncode) == (second.stdout, second.stderr, second.returncode), 'nondeterministic output'
                assert before == snapshot(folder), 'source tree changed'
            check(f'{scope}: {len(cases)} generated files, {len(expected)} expected violations', test_generated)

        hand = root / 'handwritten'
        hand.mkdir()
        cases = [
            ('nested.py', 'class Outer:\n    def run(self): pass\n    class Inner:\n        def _a(self): pass\n        def a(self): pass\n', 1, [(3,'PSC001'),(5,'PSC001')]),
            ('enum_body.py', 'from enum import StrEnum as E\nclass State(E):\n    def run(self): pass\n    lower = "x"\n', 1, [(4,'PSC001')]),
            ('nested_enum.py', 'from enum import Enum\nclass Outer:\n    class State(Enum):\n        def run(self): pass\n        ACTIVE = 1\n', 1, [(5,'PSC001')]),
            ('schema.py', 'from pydantic import BaseModel as B\nclass Regular: pass\nclass Payload(B): pass\n', 1, [(3,'PSC002')]),
            ('dataclass.py', 'from dataclasses import dataclass\nclass Regular: pass\n@dataclass\nclass Record:\n    value: int\n', 0, []),
            ('shadow.py', 'from enum import Enum\nclass Regular: pass\nEnum = factory()\nclass Status(Enum): pass\n', 0, []),
            ('unknown.py', 'def _a(): pass\nregistry = build_registry()\ndef a(): pass\n', 1, [(3,'PSC002')]),
            ('conditional.py', 'def run():\n    class Local:\n        def _a(self): pass\n        def a(self): pass\nif enabled:\n    class Conditional:\n        def _a(self): pass\n        def a(self): pass\n', 0, []),
            ('property.py', 'class C:\n    @property\n    def x(self): return 1\n    @x.setter\n    def x(self, value): pass\n    def run(self): pass\n', 0, []),
            ('dunder.py', 'def _a(): pass\ndef __custom__(): pass\n', 0, []),
            ('enum_name_only.py', 'class Regular: pass\nclass FakeEnum: pass\n', 0, []),
            ('unicode.py', b'\xef\xbb\xbf' + 'class Класс:\r\n    def _проверка(self): pass\r\n    def запуск(self): pass\r\n'.encode(), 1, [(3,'PSC001')]),
            ('syntax.py', 'def broken(:\n', 2, []),
            ('encoding.py', b'# coding: latin-1\nname = "\xe9"\n', 2, []),
            ('empty.py', '', 0, []),
        ]
        for name, source, code, entries in cases:
            path = hand / name
            write(path, source)
            def test_one(path=path, code=code, entries=entries):
                before = path.read_bytes()
                result = run(hand, path.name)
                expect(result, code, [(path.name, line, rule) for line, rule in entries], code == 2)
                assert before == path.read_bytes(), 'source changed'
                if path.name == 'nested.py':
                    assert '[Outer]' in result.stdout and '[Outer.Inner]' in result.stdout, 'qualified scope missing'
            check(name, test_one)

        fs = root / 'filesystem'
        fs.mkdir()
        write(fs / '.git' / 'HEAD', 'ref: refs/heads/main\n')
        write(fs / '.gitignore', 'ignored/\n')
        write(fs / 'ok.py', 'def run(): pass\n')
        bad = 'def _a(): pass\ndef a(): pass\n'
        write(fs / 'ignored' / 'bad.py', bad)
        write(fs / '.venv' / 'venv.py', bad)
        write(fs / 'nested' / '.ignore', 'skip.py\n')
        write(fs / 'nested' / 'skip.py', bad)
        write(fs / 'nested' / 'space ю.py', bad)
        write(fs / 'not_python.txt', bad)
        write(fs / 'stub.pyi', bad)
        def test_discovery():
            before = snapshot(fs)
            expect(run(fs, '.'), 1, [('space ю.py', 2, 'PSC002')], False)
            expect(run(fs, 'ignored/bad.py'), 1, [('bad.py', 2, 'PSC002')], False)
            expect(run(fs, '.', 'nested/space ю.py', '.'), 1, [('space ю.py', 2, 'PSC002')], False)
            expect(run(fs), 1, [('space ю.py', 2, 'PSC002')], False)
            expect(run(fs, 'not_python.txt'), 2, [], True)
            expect(run(fs, 'stub.pyi'), 2, [], True)
            expect(run(fs, 'missing.py', 'nested/space ю.py'), 2, [('space ю.py', 2, 'PSC002')], True)
            assert before == snapshot(fs), 'source tree changed'
        check('discovery / ignore / explicit paths / duplicates / mixed errors', test_discovery)
        def test_links():
            try:
                (fs / 'loop').symlink_to(fs, target_is_directory=True)
                (fs / 'alias.py').symlink_to(fs / 'nested' / 'space ю.py')
            except OSError as e:
                return str(e)
            expect(run(fs, '.'), 1, [('space ю.py', 2, 'PSC002')], False)
            result = run(fs, 'alias.py', 'nested/space ю.py')
            assert result.returncode == 1 and sum(diagnostics(result).values()) == 1, result.stdout
            expect(run(fs, 'loop'), 2, [], True)
            return None
        def test_hardlink():
            try:
                os.link(fs / 'nested' / 'space ю.py', fs / 'hard.py')
            except OSError as e:
                return str(e)
            result = run(fs, 'hard.py', 'nested/space ю.py')
            assert result.returncode == 1 and sum(diagnostics(result).values()) == 1, result.stdout
            return None
        for label, fn in [('symbolic links and cycles', test_links), ('hardlink deduplication', test_hardlink)]:
            try:
                reason = fn()
                if reason:
                    skipped += 1
                    print(f'SKIP {label}: {reason}')
                else:
                    passed += 1
                    print(f'PASS {label}')
            except (AssertionError, OSError, subprocess.SubprocessError) as e:
                failures.append(label)
                print(f'FAIL {label}: {e}')

        def test_mixed():
            expect(run(hand, 'syntax.py', 'nested.py', 'empty.py'), 2,
                   [('nested.py', 3, 'PSC001'), ('nested.py', 5, 'PSC001')], True)
        check('mixed parse errors and ordering violations', test_mixed)

    print(f'\n{passed} passed, {len(failures)} failed, {skipped} skipped ({time.monotonic()-started:.2f}s)')
    return 1 if failures else 0


if __name__ == '__main__':
    raise SystemExit(main())
