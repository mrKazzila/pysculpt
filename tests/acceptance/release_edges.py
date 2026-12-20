"""Release-only probes. Run with python3 -B tests/acceptance/release_edges.py [-v]."""
import os
from pathlib import Path
import pty
import re
import select
import subprocess
import tempfile
import unittest

from helpers import snapshot


BINARY = Path(__file__).resolve().parents[2] / 'target/release/pysculpt'


class Release(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def put(self, name, data):
        p = self.root / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(data if isinstance(data, bytes) else data.encode())
        return p

    def scan(self, code, *paths):
        before = snapshot(self.root)
        run = subprocess.run([BINARY, 'check', *paths], cwd=self.root, capture_output=True,
                             text=True, timeout=30, env=dict(os.environ, NO_COLOR='1'))
        self.assertEqual(before, snapshot(self.root))
        self.assertEqual(run.returncode, code, (run.stdout[:600], run.stderr[:600]))
        return run

    def test_lambda_default_in_class_header(self):
        self.put('header.py', 'from enum import Enum, member\n'
                 'class E(Enum, metaclass=(lambda _=(member := staticmethod): type(Enum))()):\n'
                 '    @member\n'
                 '    def f(): pass\n'
                 '    A = 1\n')
        out = self.scan(1, 'header.py').stdout
        self.assertIn("header.py:5:5: PSC001 'A' (enum members) must precede "
                      "'f' (public methods, line 4) [E]", out)

    def test_positions(self):
        self.put('u.py', '\ufeff"é"; α = 0; import os\r\nclass Δ:\r\n\tdef _x(self): pass\r\n'
                 '\t@wrapper(\r\n\t    42)\r\n\tasync def μέλος(\r\n\t    self): pass\r\n')
        self.put('line.py', '\ufeffΩ = 2; import os\n')
        self.put('long.py', 'LIMIT = 1;' + ' ' * 100000 + 'import sys\n')
        out = self.scan(1).stdout
        self.assertNotIn(' ' * 1000, out)
        self.assertEqual([x for x in out.splitlines() if ': PSC' in x], [
            "line.py:1:8: PSC002 'os' (imports) must precede 'Ω' (constants, line 1)",
            "long.py:1:100011: PSC002 'sys' (imports) must precede 'LIMIT' (constants, line 1)",
            "u.py:6:2: PSC001 'μέλος' (public methods) must precede '_x' (protected methods, line 3) [Δ]",
        ])

    def test_error_recovery_and_execution_marker(self):
        self.put('side.py', 'open("IMPORTED", "w").close()\n')
        self.put('main.py', 'import side\nopen("EXECUTED", "w").close()\n')
        self.put('bad.py', b'# comment\n\xff')
        self.put('decl.py', b'# coding: cp1251\npass\n')
        self.put('parse.py', 'if !\n')
        self.put('order.py', 'def _p(): pass\ndef f(): pass\n')
        run = self.scan(2)
        self.assertRegex(run.stdout, r'Checked 3 of 6 Python files\.\nFound 1 violation\.\nFailed to process 3 files\.\n3 processing errors\.')
        self.assertEqual(re.findall(r'^(.*? error):', run.stderr, re.M),
                         ['bad.py: Encoding error', 'decl.py: Encoding error', 'parse.py:1:4: Parse error'])

    def test_stress(self):
        self.put('many.py', 'class Many:\n    @staticmethod\n    def last(): pass\n' +
                 ''.join(f'    def m{i}(self): pass\n' for i in range(3000)) +
                 ''.join(f'class C{i}: pass\n' for i in range(400)))
        depth = 30
        self.put('deep.py', ''.join(' '*i + f'class N{i}:\n' for i in range(depth)) +
                 ' '*depth + 'def _p(self): pass\n' + ' '*depth + 'def f(self): pass\n')
        out = self.scan(1).stdout
        self.assertIn('[' + '.'.join(f'N{i}' for i in range(depth)) + ']', out)
        self.assertEqual(out.count('(staticmethods, line 3) [Many]'), 3000)
        self.assertIn('Found 3001 violations.', out)

    def test_deep_class_limit_and_recovery(self):
        depth = 80
        self.put('deep.py', ''.join(' '*i + f'class N{i}:\n' for i in range(depth)) +
                 ' '*depth + 'def _p(self): pass\n' + ' '*depth + 'def f(self): pass\n')
        self.put('later.py', 'def _p(): pass\ndef f(): pass\n')
        run = self.scan(2)
        self.assertIn(
            'deep.py: File error: Source exceeds the combined nesting and indentation limit '
            'of 32 levels at line 34, column 1',
            run.stderr,
        )
        self.assertIn('later.py:2:1: PSC002', run.stdout)
        self.assertIn('Checked 1 of 2 Python files.', run.stdout)

    def test_discovery(self):
        self.assertIn('No Python files found.', self.scan(0).stdout)
        self.put('n/.gitignore', '*.py\n!keep.py\n')
        self.put('n/.ignore', 'omit*\n!omit.txt\n')
        for path in ['n/keep.py', 'n/drop.py', 'n/omit.py', '.hidden.py', '.hidden/a.py',
                     'venv/a.py', '.venv/a.py', '.git/a.py', '__pycache__/a.py', '.ruff_cache/a.py',
                     '.mypy_cache/a.py', '.pytest_cache/a.py', 'node_modules/a.py', 'environment/a.py']:
            self.put(path, 'def _p(): pass\ndef f(): pass\n')
        self.put('environment/pyvenv.cfg', '')
        (self.root/'broken.py').symlink_to('absent')
        self.assertIn('Checked 1 Python file.', self.scan(1, '.', str(self.root/'n/keep.py')).stdout)
        self.assertIn('n/keep.py:2:1:', self.scan(1).stdout)
        self.assertIn('Discovery error', self.scan(2, 'broken.py').stderr)

    def test_unreadable(self):
        for name in ['denied.py', 'closed/x.py']:
            self.put(name, 'pass\n')
        for name, kind in [('denied.py', 'Read'), ('closed', 'Discovery')]:
            before = snapshot(self.root)
            p = self.root/name
            original = p.stat().st_mode
            p.chmod(0)
            try:
                run = subprocess.run([BINARY, 'check', name], cwd=self.root, capture_output=True,
                                     timeout=30, text=True)
                self.assertEqual(p.stat().st_mode & 0o777, 0)
                self.assertEqual(run.returncode, 2)
                self.assertIn(f'{kind} error', run.stderr)
            finally:
                p.chmod(original)
            self.assertEqual(before, snapshot(self.root))

    def test_terminal(self):
        self.put('x.py', 'def _p(): pass\ndef f(): pass\n')
        before = snapshot(self.root)
        for setting, term, color in [('', 'xterm', True), ('1', 'xterm', False), ('', 'dumb', False)]:
            master, slave = pty.openpty()
            try:
                run = subprocess.run([BINARY, 'check', '.', 'missing'], cwd=self.root, stdout=slave,
                                     stderr=subprocess.PIPE, timeout=30, env=dict(os.environ, NO_COLOR=setting, TERM=term))
                self.assertEqual(run.returncode, 2)
                self.assertTrue(select.select([master], [], [], 2)[0])
                self.assertEqual(b'\x1b[' in os.read(master, 8192), color)
                self.assertNotIn(b'\x1b[', run.stderr)
            finally:
                os.close(master)
                os.close(slave)
            self.assertEqual(before, snapshot(self.root))

    def test_decorated_enum_member(self):
        self.put('input.py', 'import enum\nclass E(enum.Enum):\n    @enum.member\n'
                 '    def f(): pass\n    A = 1\n')
        self.scan(0)

    def test_enum_pairs(self):
        # Ordinary variables and constants cannot be Enum fields under RULES.md.
        blocks = [('__slots__ = ()', False), ('B = 2', False), ('class Inner: pass', True),
                  ('def __init__(self): pass', True), ('def __post_init__(self): pass', True),
                  ('def __repr__(self): pass', True), ('@property\ndef p(self): pass', True),
                  ('def f(self): pass', True), ('def _p(self): pass', True),
                  ('def __p(self): pass', True), ('@classmethod\ndef cm(cls): pass', True),
                  ('@staticmethod\ndef sm(): pass', True)]
        for idx, (block, later) in enumerate(blocks):
            for reverse in [False, True]:
                pair = [block, 'red = 1'] if reverse else ['red = 1', block]
                source = 'import enum\nclass E(enum.Enum):\n' + ''.join(
                    '    ' + line + '\n' for item in pair for line in item.splitlines())
                p = self.put(f'e{idx}_{reverse}.py', source)
                conflict = reverse and later
                run = self.scan(int(conflict), p.name)
                if conflict:
                    location = 3 + len(block.splitlines())
                    witness = location - 1
                    self.assertIn(f"{p.name}:{location}:5: PSC001 'red' (enum members)", run.stdout)
                    self.assertIn(f', line {witness}) [E]', run.stdout)
                    self.assertIn('Found 1 violation.', run.stdout)

    def test_overloads_and_accessors(self):
        self.put('service.py', """from typing import overload as ov
from builtins import staticmethod as static
class C:
    @static
    def last(): pass
    @ov
    def f(self, x: int): ...
    @ov
    def f(self, x: str): ...
    def f(self, x): pass
    def f(self): pass
    @property
    def x(self): pass
    @x.getter
    def x(self): pass
    @x.setter
    def x(self, value): pass
    @x.deleter
    def x(self): pass
""")
        out = self.scan(1).stdout
        actual = re.findall(r"^service.py:(\d+):5: PSC001 '([fx])' \(([^)]+)\) must precede "
                            r"'last' \(staticmethods, line 5\) \[C\]$", out, re.M)
        self.assertEqual(actual, [('7', 'f', 'public methods'), ('11', 'f', 'public methods')] +
                         [(str(n), 'x', 'properties') for n in (13, 15, 17, 19)])
        self.assertIn('Found 6 violations.', out)

    def test_classifier_boundaries(self):
        self.put('model.py', """from __future__ import annotations
from typing import Final as F, TypeAlias, TYPE_CHECKING
from abc import abstractmethod
from functools import cached_property
from enum import Enum as Base, member, nonmember
from pydantic import BaseModel as Schema
if TYPE_CHECKING:
    import other
class Outer:
    class Nested:
        class Payload(Schema):
            def _p(self): pass
            @abstractmethod
            async def f(self): pass
        class Failure(Exception):
            def _p(self): pass
            def f(self): pass
        class E(Base):
            _ignore_ = 'temp'
            def run(self): pass
            temp = 2
            _order_ = 'red'
            red = 1
            omitted = nonmember(3)
            wrapped = member(3)
            desc = property(get)
    @cached_property
    def _value(self): pass
    def regular(self): pass
    def regular(self): pass
class Enum: pass
class BaseModel: pass
class NotAnEnum(Enum): pass
class NotASchema(BaseModel): pass
def _late(): pass
implicit = list[int]
alias: TypeAlias = list[int]
dynamic: F = calculate()
""")
        out = self.scan(1).stdout
        self.assertEqual(re.findall(r"^model.py:(\d+):\d+: PSC00[12] '([^']+)'.*$", out, re.M),
                         [('14', 'f'), ('17', 'f'), ('23', 'red'), ('37', 'alias'), ('38', 'dynamic')])
        for scope in ['Outer.Nested.Payload', 'Outer.Nested.Failure', 'Outer.Nested.E']:
            self.assertIn('[' + scope + ']', out)

    def test_lambda_default_rebind(self):
        self.put('input.py', 'from enum import Enum\nf = lambda x=(Enum := object): x\n'
                 'class Regular: pass\nclass Other(Enum): pass\n')
        self.scan(0)

    def test_cr_cookie(self):
        self.put('input.py', b'# heading\rpass\r# coding: latin-1\r')
        self.scan(0)


if __name__ == '__main__':
    unittest.main()
