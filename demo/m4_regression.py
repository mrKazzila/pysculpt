"""Portable release CLI contract tests; Python's JSON/TOML parsers are independent.
Run: python3 -B demo/m4_regression.py target/release/pysculpt[.exe]
"""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib
import unittest

BINARY = Path(sys.argv.pop(1)).resolve(strict=True)
REPO = Path(__file__).resolve().parents[1]
SOURCE = "def run(): pass\nclass Service:\n    def _helper(self): pass\n    def work(self): pass\n"
NAMES = {'PSC001': 'class-member-order', 'PSC002': 'module-member-order'}


def snapshot(root):
    return {str(p.relative_to(root)): (p.lstat().st_mode, os.readlink(p) if p.is_symlink()
            else hashlib.sha256(p.read_bytes()).hexdigest() if p.is_file() else None)
            for p in root.rglob('*')}


def call(root, *args):
    return subprocess.run([BINARY, *map(str, args)], cwd=root, capture_output=True,
                          encoding='utf-8', timeout=30)


def text_lines(report):
    result = []
    for hit in report['violations']:
        e = hit['element']
        suffix = f" [{hit['scope']}]" if hit['scope'] is not None else ''
        result.append(f"{hit['path']}:{e['line']}:{e['column']}: {hit['rule_id']} {hit['message']}{suffix}")
    return result


def contract(report):
    assert set(report) == {'schema_version', 'summary', 'violations', 'errors'}
    assert type(report['schema_version']) is int and report['schema_version'] == 1
    summary = report['summary']
    assert set(summary) == {'discovered_files', 'checked_files', 'failed_files', 'violation_count', 'error_count'}
    assert all(type(v) is int and v >= 0 for v in summary.values())
    assert summary['discovered_files'] == summary['checked_files'] + summary['failed_files']
    assert type(report['violations']) is list and type(report['errors']) is list
    assert summary['violation_count'] == len(report['violations'])
    assert summary['error_count'] == len(report['errors'])
    def position(item, optional=False):
        if optional and item['range'] is None:
            assert item['line'] is None and item['column'] is None
            return
        assert type(item['line']) is int and item['line'] >= 1
        assert type(item['column']) is int and item['column'] >= 1
        assert set(item['range']) == {'start', 'end'}
        assert all(type(v) is int for v in item['range'].values())
        assert 0 <= item['range']['start'] <= item['range']['end']
    for hit in report['violations']:
        assert set(hit) == {'rule_id', 'rule_name', 'path', 'scope', 'message', 'element', 'preceding'}
        assert NAMES[hit['rule_id']] == hit['rule_name']
        assert type(hit['path']) is str and type(hit['message']) is str
        assert hit['scope'] is None or type(hit['scope']) is str
        for key in ('element', 'preceding'):
            decl = hit[key]
            assert set(decl) == {'name', 'category', 'range', 'line', 'column'}
            assert decl['name'] is None or type(decl['name']) is str
            assert type(decl['category']) is str and ' ' not in decl['category']
            position(decl)
    for error in report['errors']:
        assert set(error) == {'kind', 'path', 'message', 'range', 'line', 'column'}
        assert error['kind'] in {'configuration', 'discovery', 'read', 'encoding', 'parse', 'file', 'execution'}
        assert error['path'] is None or type(error['path']) is str
        assert type(error['message']) is str and error['message']
        position(error, True)


class M4(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix='pysculpt-m4-')
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / 'space 雪'
        self.root.mkdir()
        # Stop ancestor configuration discovery without changing effective defaults.
        self.put('pysculpt.toml', '')

    def put(self, path, source):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(source.encode() if isinstance(source, str) else source)
        return file

    def check(self, code, *args, compare=True):
        before = snapshot(self.root)
        result = call(self.root, 'check', *args, '--output-format', 'json', '--color', 'always')
        self.assertEqual(result.returncode, code, result)
        self.assertEqual(result.stderr, '')
        self.assertNotIn('\x1b', result.stdout)
        report = json.loads(result.stdout)
        contract(report)
        again = call(self.root, 'check', *args, '--output-format', 'json', '--color', 'never')
        self.assertEqual((again.returncode, again.stdout, again.stderr), (result.returncode, result.stdout, result.stderr))
        if compare:
            text = call(self.root, 'check', *args, '--color', 'never')
            self.assertEqual(text.returncode, code)
            self.assertEqual([x for x in text.stdout.splitlines() if re.search(r': PSC00[12] ', x)], text_lines(report))
        self.assertEqual(before, snapshot(self.root))
        return report

    def test_clean_and_empty(self):
        report = self.check(0)
        self.assertEqual(report['summary'], dict(discovered_files=0, checked_files=0, failed_files=0, violation_count=0, error_count=0))
        self.put('clean.py', 'import os\nclass C: pass\ndef run(): pass\n')
        self.assertEqual(self.check(0)['summary']['checked_files'], 1)

    def test_both_rules_and_filters(self):
        self.put('case.py', SOURCE)
        hits = self.check(1)['violations']
        self.assertEqual([(h['rule_id'], h['element']['name'], h['preceding']['name']) for h in hits],
                         [('PSC002', 'Service', 'run'), ('PSC001', 'work', '_helper')])
        for rule in NAMES:
            selected = self.check(1, '--select', rule)['violations']
            self.assertEqual(selected, [h for h in hits if h['rule_id'] == rule])
            ignored = self.check(1, '--ignore', rule)['violations']
            self.assertEqual(ignored, [h for h in hits if h['rule_id'] != rule])
        self.assertEqual(self.check(0, '--ignore', 'PSC001,PSC002')['violations'], [])
        self.put('pysculpt.toml', '[lint]\nselect=[]\n')
        self.assertEqual(self.check(0)['violations'], [])

    def test_nested_enum(self):
        self.put('nested.py', 'from enum import Enum\nclass Outer:\n    class Inner:\n        def _a(self): pass\n        def a(self): pass\n    class E(Enum):\n        def f(self): pass\n        ON = 1\n')
        hits = self.check(1)['violations']
        self.assertEqual([(h['scope'], h['element']['name'], h['element']['category']) for h in hits],
                         [('Outer.Inner', 'a', 'public-methods'), ('Outer.E', 'ON', 'enum-members')])

    def test_custom_orders(self):
        self.put('case.py', SOURCE)
        defaults = call(self.root, 'init', '--stdout').stdout
        custom = defaults.replace('["classes"],\n    ["public-functions"]', '["public-functions"],\n    ["classes"]')
        custom = custom.replace('["public-methods"],\n    ["protected-methods", "private-methods"]',
                                '["protected-methods", "private-methods"],\n    ["public-methods"]')
        self.assertNotEqual(custom, defaults)
        self.put('pysculpt.toml', custom)
        self.assertEqual(self.check(0)['violations'], [])

    def test_processing_errors_and_counts(self):
        self.put('lint.py', SOURCE)
        self.put('good.py', 'pass\n')
        self.put('syntax.py', 'pass\rif !\r')
        self.put('encoding.py', b'\xff')
        self.put('cookie.py', '# coding: latin-1\n')
        report = self.check(2, '.', 'absent.py')
        self.assertEqual(report['summary'], dict(discovered_files=5, checked_files=2, failed_files=3, violation_count=2, error_count=4))
        self.assertEqual([(e['path'], e['kind']) for e in report['errors']],
                         [('absent.py', 'discovery'), ('cookie.py', 'encoding'), ('encoding.py', 'encoding'), ('syntax.py', 'parse')])
        error = report['errors'][-1]
        self.assertEqual((error['line'], error['column']), (2, 4))
        self.assertEqual(error['range'], {'start': 8, 'end': 9})

    def test_configuration_errors(self):
        for content in ['bad [', '[lint]\nselect=["PSC003"]', '[class]\norder=[]']:
            self.put('pysculpt.toml', content)
            report = self.check(2, 'missing.py')
            self.assertEqual(report['summary']['discovered_files'], 0)
            self.assertEqual(report['errors'][0]['kind'], 'configuration')
            self.assertTrue(Path(report['errors'][0]['path']).samefile(self.root / 'pysculpt.toml'))
        self.check(2, '--config', 'absent.toml')

    def test_unicode_bom_and_newlines(self):
        for newline in ['\n', '\r\n', '\r']:
            for bom in ['', '\ufeff']:
                source = bom + newline.join(["É = '雪'; import os", 'class Café:', '\tdef _p(self): pass', '\t@wrapper', '\tasync def vérifier(self): pass', ''])
                self.put('путь 雪.py', source)
                hits = self.check(1)['violations']
                self.assertEqual([(h['element']['line'], h['element']['column']) for h in hits], [(1, 10), (5, 2)])
                self.assertEqual(hits[1]['scope'], 'Café')
                for hit, expected, prior in zip(hits, ['import os', 'async def vérifier'], ['É', 'def _p']):
                    for key, fragment in [('element', expected), ('preceding', prior)]:
                        start = source.encode().index(fragment.encode())
                        self.assertEqual(hit[key]['range'], dict(start=start, end=start + len(fragment.encode())))
                    self.assertEqual(hit['path'], 'путь 雪.py')

    def test_unnamed_and_control_characters(self):
        self.put('case.py', 'A = 1\nimport a, b\n')
        hit = self.check(1)['violations'][0]
        self.assertIsNone(hit['element']['name'])
        self.assertEqual(hit['element']['category'], 'imports')
        if os.name != 'nt':
            self.put('escape\x1b.py', SOURCE)
            report = self.check(1, compare=False)
            self.assertIn('escape\x1b.py', [h['path'] for h in report['violations']])

    def test_argument_failures(self):
        for args in [('--output-format', 'xml'), ('--output-format', 'json', '--select', 'bad')]:
            result = call(self.root, 'check', *args)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(result.stdout, '')
            self.assertTrue(result.stderr)

    def test_auxiliary_without_valid_config(self):
        for config in ['', 'bad [']:
            self.put('pysculpt.toml', config)
            before = snapshot(self.root)
            rules = call(self.root, 'rules')
            self.assertEqual((rules.returncode, rules.stderr), (0, ''))
            lines = rules.stdout.splitlines()
            self.assertEqual(len(lines), 2)
            for line, (rule, name) in zip(lines, NAMES.items()):
                self.assertTrue(line.startswith(f'{rule} — {name}: '))
                self.assertGreater(len(line.split(': ', 1)[1]), 20)
                explanation = call(self.root, 'explain', rule)
                self.assertEqual(explanation.returncode, 0)
                self.assertIn(name, explanation.stdout)
                examples = re.findall(r'```python\n(.*?)\n```', explanation.stdout, re.S)
                self.assertEqual(len(examples), 2)
                with tempfile.TemporaryDirectory() as temp:
                    root = Path(temp)
                    (root/'pysculpt.toml').write_text('')
                    for index, example in enumerate(examples):
                        (root/'example.py').write_text(example)
                        checked = call(root, 'check', '--output-format', 'json')
                        self.assertEqual(checked.returncode, 1-index)
                        hits = json.loads(checked.stdout)['violations']
                        self.assertEqual([h['rule_id'] for h in hits], [rule] if index == 0 else [])
            unknown = call(self.root, 'explain', 'PSC003')
            self.assertEqual(unknown.returncode, 2)
            self.assertIn('PSC001', unknown.stderr)
            self.assertIn('PSC002', unknown.stderr)
            self.assertEqual(before, snapshot(self.root))

    def test_init_complete_and_equivalent(self):
        (self.root/'pysculpt.toml').unlink()
        self.put('case.py', SOURCE)
        before = snapshot(self.root)
        output = call(self.root, 'init', '--stdout')
        self.assertEqual((output.returncode, output.stderr), (0, ''))
        self.assertEqual(before, snapshot(self.root))
        generated = tomllib.loads(output.stdout)
        guide = (REPO/'docs/references/STYLEGUIDE.md').read_text()
        reference = tomllib.loads(re.search(r'```toml\n(.*?)```', guide, re.S)[1])['tool']['pysculpt']
        self.assertEqual(generated['module'], reference['module'])
        self.assertEqual(generated['class'], reference['class'])
        self.assertEqual(sum(len(g) for scope in ('module','class') for g in generated[scope]['order']), 25)
        self.assertEqual(generated['lint'], {'select': list(NAMES), 'ignore': []})
        self.assertEqual(generated['exclude'], [])
        baseline = self.check(1)
        created = call(self.root, 'init')
        self.assertEqual(created.returncode, 0)
        self.assertEqual((self.root/'pysculpt.toml').read_text(), output.stdout)
        self.assertEqual(self.check(1, '--config', 'pysculpt.toml'), baseline)
        before = snapshot(self.root)
        existing = call(self.root, 'init')
        self.assertEqual(existing.returncode, 2)
        self.assertIn('never overwritten', existing.stderr)
        self.assertEqual(snapshot(self.root), before)

    def test_init_malformed_pyproject_and_failed_creation(self):
        (self.root/'pysculpt.toml').unlink()
        pyproject = self.put('pyproject.toml', 'malformed [')
        self.assertEqual(call(self.root, 'init', '--stdout').returncode, 0)
        created = call(self.root, 'init')
        self.assertEqual(created.returncode, 0)
        self.assertIn('pyproject.toml', created.stderr)
        self.assertEqual(pyproject.read_bytes(), b'malformed [')
        (self.root/'pysculpt.toml').unlink()
        (self.root/'pysculpt.toml').mkdir()
        self.assertEqual(call(self.root, 'init').returncode, 2)
        self.assertTrue((self.root/'pysculpt.toml').is_dir())

    def test_links_and_physical_identity(self):
        target = self.put('z.py', SOURCE)
        os.link(target, self.root/'a.py')
        report = self.check(1, '.', str(target), './z.py')
        self.assertEqual(report['summary']['discovered_files'], 1)
        self.assertEqual({h['path'] for h in report['violations']}, {'a.py'})
        (self.root/'pysculpt.toml').unlink()
        config = self.put('original.toml', 'original')
        try:
            (self.root/'pysculpt.toml').symlink_to(config)
        except OSError as error:
            if os.name == 'nt' and error.winerror == 1314:
                self.skipTest(f'Windows symlink privilege unavailable: {error}')
            raise
        before = snapshot(self.root)
        self.assertEqual(call(self.root, 'init').returncode, 2)
        self.assertEqual(before, snapshot(self.root))
        config.unlink()
        self.assertEqual(call(self.root, 'init').returncode, 2)
        self.assertFalse(config.exists())

    def test_platform_paths_ignores_and_exclusions(self):
        self.put('pysculpt.toml', 'exclude=["generated/", "/src/skip.py"]')
        self.put('.gitignore', '*.ignored.py\n')
        self.put('src/.ignore', 'hidden.py\n')
        for path in ['src/keep 雪.py', 'src/skip.py', 'src/hidden.py', 'src/a.ignored.py', 'generated/g.py']:
            self.put(path, SOURCE)
        report = self.check(1, '.', str(self.root/'src'), 'src/../src')
        self.assertEqual(report['summary']['checked_files'], 1)
        self.assertEqual({h['path'] for h in report['violations']}, {str(Path('src')/'keep 雪.py')})
        self.assertEqual(self.check(1, 'src/skip.py')['summary']['checked_files'], 1)

    @unittest.skipIf(os.name == 'nt', 'POSIX permission modes do not model Windows ACLs')
    def test_permission_errors(self):
        path = self.put('denied.py', SOURCE)
        path.chmod(0)
        try:
            try:
                path.read_bytes()
            except PermissionError:
                result = call(self.root, 'check', '--output-format', 'json')
                self.assertEqual(result.returncode, 2)
                report = json.loads(result.stdout)
                contract(report)
                self.assertEqual(report['errors'][0]['kind'], 'read')
            else:
                self.skipTest('Permission enforcement unavailable (e.g. root user)')
        finally:
            path.chmod(0o600)
        (self.root/'pysculpt.toml').unlink()
        self.root.chmod(0o500)
        try:
            failed = call(self.root, 'init')
            self.assertEqual(failed.returncode, 2)
            self.assertFalse((self.root/'pysculpt.toml').exists())
        finally:
            self.root.chmod(0o700)


if __name__ == '__main__':
    unittest.main()
