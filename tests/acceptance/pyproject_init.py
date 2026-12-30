"""Independent release tests for the pyproject initialization amendment.
Usage: python3 -B tests/acceptance/pyproject_init.py target/release/pysculpt[.exe] -v
"""
from concurrent.futures import ThreadPoolExecutor
from helpers import text_snapshot as snapshot
import json
import os
from pathlib import Path
import signal
import stat
import subprocess
import sys
import tempfile
import tomllib
import unittest

BINARY = Path(sys.argv.pop(1)).resolve(strict=True)
SOURCE = 'def run(): pass\nclass Service:\n    def _p(self): pass\n    def work(self): pass\n'


def call(root, *args, **kwargs):
    return subprocess.run([BINARY, *args], cwd=root, capture_output=True, timeout=30, **kwargs)


class PyprojectInit(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix='pysculpt-pyproject-')
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)/'Unicode 雪 space'
        self.root.mkdir()
        self.target = self.root/'pyproject.toml'

    def reject(self, needle):
        before = snapshot(self.root)
        result = call(self.root, 'init', '--pyproject')
        self.assertEqual(result.returncode, 2, result)
        self.assertEqual(result.stdout, b'')
        self.assertIn(needle.encode(), result.stderr)
        self.assertEqual(snapshot(self.root), before)

    def test_existing_content_and_line_endings(self):
        fixtures = [
            '', '# comment without trailing newline',
            '# heading\n[project] # preserved\nname  = "雪" # Unicode\nversion="1.2.3"\n',
            '[tool]\n# tools follow\n[tool.ruff]\nline-length = 99\n[tool.pytest.ini_options]\naddopts="-q"',
            '[tool.ruff]\nline-length=100\n[project]\nname="project"\n',
            '[tool]\nruff={line-length=101}\nother={values=[1, 2, 3]}\n',
            'tool.ruff.line-length = 102\n',
            '# mixed\r\n[project]\nname="mixed"\r\n',
        ]
        for original in fixtures:
            for crlf in [False, True]:
                with self.subTest(original=original, crlf=crlf):
                    data = original.encode()
                    if crlf:
                        data = data.replace(b'\r\n', b'\n').replace(b'\n', b'\r\n')
                    self.target.write_bytes(data)
                    parsed = tomllib.loads(data.decode())
                    result = call(self.root, 'init', '--pyproject')
                    self.assertEqual(result.returncode, 0, result)
                    self.assertEqual(result.stderr, b'')
                    after = self.target.read_bytes()
                    self.assertTrue(after.startswith(data))
                    added = after[len(data):]
                    if b'\r\n' in data and b'\n' not in data.replace(b'\r\n', b''):
                        self.assertNotIn(b'\n', added.replace(b'\r\n', b''))
                    else:
                        self.assertNotIn(b'\r', added)
                    complete = tomllib.loads(after.decode())
                    defaults = complete['tool'].pop('pysculpt')
                    expected = tomllib.loads(call(self.root, 'init', '--stdout').stdout.decode())
                    self.assertEqual(defaults, expected)
                    if 'tool' not in parsed:
                        self.assertEqual(complete.pop('tool'), {})
                    self.assertEqual(complete, parsed)
                    checked = call(self.root, 'check', '--config', 'pyproject.toml', '--output-format', 'json')
                    self.assertEqual(checked.returncode, 0, checked)
                    self.assertEqual(json.loads(checked.stdout)['errors'], [])
                    self.assertEqual({p.name for p in self.root.iterdir()}, {'pyproject.toml'})

    def test_namespace_conflicts(self):
        for text, needle in [
            ('[tool.pysculpt]', 'already exists'),
            ('[tool.pysculpt.lint]\nselect=[]', 'already exists'),
            ('tool.pysculpt={}', 'already exists'),
            ('[tool]\npysculpt={lint={select=[]}}', 'already exists'),
            ('tool={pysculpt={}}', 'already exists'),
            ('[tool]\npysculpt=1', 'already exists'),
            ('[[tool.pysculpt]]\nvalue=1', 'already exists'),
            ('tool="string"', 'tool must be a table'),
            ('tool=[]', 'tool must be a table'),
            ('[[tool]]\nname="entry"', 'tool must be a table'),
            ('tool={ruff={}}', 'conflicts'),
            ('tool={}', 'conflicts'),
            ('[project\n', 'invalid TOML'),
            ('[tool]\n[tool]', 'invalid TOML'),
        ]:
            with self.subTest(text=text):
                self.target.write_text(text, encoding='utf-8')
                self.reject(needle)

    def test_missing_and_no_ancestor_search(self):
        parent = self.root.parent/'pyproject.toml'
        parent.write_bytes(b'[project]\nname="parent"\n')
        self.reject('existing regular pyproject.toml')
        self.assertEqual(parent.read_bytes(), b'[project]\nname="parent"\n')

    def test_standalone_conflicts(self):
        self.target.write_text('[project]\nname="p"')
        standalone = self.root/'pysculpt.toml'
        standalone.write_bytes(b'')
        self.reject('pysculpt.toml already exists')
        standalone.unlink()
        standalone.mkdir()
        self.reject('pysculpt.toml already exists')

    def test_symlinks(self):
        other = self.root/'original.toml'
        other.write_bytes(b'# retained\n')
        try:
            self.target.symlink_to(other)
        except OSError as error:
            if os.name == 'nt' and error.winerror == 1314:
                self.skipTest(f'Symlink privilege unavailable: {error}')
            raise
        self.reject('symbolic link')
        self.target.unlink()
        self.target.symlink_to(self.root/'missing.toml')
        self.reject('symbolic link')
        self.target.unlink()
        self.target.write_bytes(b'# retained\n')
        (self.root/'pysculpt.toml').symlink_to(self.root/'absent.toml')
        self.reject('pysculpt.toml already exists')

    def test_directory_target(self):
        self.target.mkdir()
        self.reject('regular file')

    def test_stdout_in_every_configuration_state(self):
        baseline = None
        for text in [None, 'bad [', '[tool.pysculpt]', 'tool={pysculpt={}}']:
            if text is not None:
                self.target.write_text(text)
                (self.root/'pysculpt.toml').write_text('malformed [')
            before = snapshot(self.root)
            standalone = call(self.root, 'init', '--stdout')
            namespaced = call(self.root, 'init', '--pyproject', '--stdout')
            for result in [standalone, namespaced]:
                self.assertEqual((result.returncode, result.stderr), (0, b''))
            self.assertEqual(tomllib.loads(standalone.stdout.decode()),
                             tomllib.loads(namespaced.stdout.decode())['tool']['pysculpt'])
            if baseline is None:
                baseline = (standalone.stdout, namespaced.stdout)
            self.assertEqual((standalone.stdout, namespaced.stdout), baseline)
            self.assertEqual(before, snapshot(self.root))

    def test_formats_match_implicit_defaults(self):
        (self.root/'case.py').write_text(SOURCE)
        baseline = {}
        for format in ['text', 'json']:
            result = call(self.root, 'check', '--output-format', format, '--color', 'never')
            self.assertEqual(result.returncode, 1, result)
            baseline[format] = result.stdout
        source = (self.root/'case.py').read_bytes()
        self.assertEqual(call(self.root, 'init').returncode, 0)
        standalone = (self.root/'pysculpt.toml').read_bytes()
        again = call(self.root, 'init')
        self.assertEqual(again.returncode, 2)
        self.assertEqual((self.root/'pysculpt.toml').read_bytes(), standalone)
        for config in ['pysculpt.toml', 'pyproject.toml']:
            if config == 'pyproject.toml':
                (self.root/'pysculpt.toml').unlink()
                self.target.write_bytes(b'[project]\nname="example"\n')
                result = call(self.root, 'init', '--pyproject')
                self.assertEqual(result.returncode, 0, result)
            for format in ['text', 'json']:
                for explicit in [[], ['--config', config]]:
                    result = call(self.root, 'check', '--output-format', format, '--color', 'never', *explicit)
                    self.assertEqual((result.returncode, result.stdout, result.stderr), (1, baseline[format], b''))
        self.reject('already exists')
        self.assertEqual((self.root/'case.py').read_bytes(), source)

    def test_file_permissions(self):
        for mode in ([0o600, 0o640, 0o750] if os.name != 'nt' else [0o600]):
            with self.subTest(mode=oct(mode)):
                self.target.write_bytes(b'[project]\nname="p"')
                self.target.chmod(mode)
                before = self.target.stat()
                result = call(self.root, 'init', '--pyproject')
                self.assertEqual(result.returncode, 0, result)
                after = self.target.stat()
                self.assertEqual(stat.S_IMODE(after.st_mode), stat.S_IMODE(before.st_mode))
                if os.name != 'nt':
                    self.assertEqual((after.st_uid, after.st_gid), (before.st_uid, before.st_gid))
        self.target.chmod(0o400)
        try:
            self.reject('read-only')
        finally:
            self.target.chmod(0o600)

    def test_concurrent_initializers(self):
        self.target.write_bytes(b'# original\n')
        with ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(lambda _: call(self.root, 'init', '--pyproject'), range(2)))
        self.assertEqual(sorted(r.returncode for r in results), [0, 2], results)
        final = self.target.read_bytes()
        self.assertTrue(final.startswith(b'# original\n'))
        self.assertEqual(final.count(b'[tool.pysculpt]'), 1)
        tomllib.loads(final.decode())
        self.assertEqual({p.name for p in self.root.iterdir()}, {'pyproject.toml'})

    def test_locked_file(self):
        self.target.write_bytes(b'# original\n')
        with self.target.open('r+b') as handle:
            if os.name == 'nt':
                import msvcrt
                msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
            # Avoid reading a Windows locked file through another handle.
            result = call(self.root, 'init', '--pyproject')
            self.assertEqual(result.returncode, 2, result)
            self.assertIn(b'lock', result.stderr)
        self.assertEqual(self.target.read_bytes(), b'# original\n')
        self.assertEqual({p.name for p in self.root.iterdir()}, {'pyproject.toml'})

    @unittest.skipIf(os.name == 'nt', 'POSIX directory modes do not model Windows ACLs')
    def test_unwritable_directory(self):
        if os.geteuid() == 0:
            self.skipTest('Permission enforcement unavailable as root')
        self.target.write_bytes(b'# original\n')
        self.root.chmod(0o500)
        try:
            self.reject('Permission denied')
        finally:
            self.root.chmod(0o700)

    @unittest.skipIf(os.name == 'nt', 'RLIMIT_FSIZE fault injection requires POSIX')
    def test_write_failure_cleans_temp_and_preserves_original(self):
        import resource
        self.target.write_bytes(b'# original\n')
        before = snapshot(self.root)
        def limit_writes():
            signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
            resource.setrlimit(resource.RLIMIT_FSIZE, (1, 1))
        env = os.environ.copy()
        # This process cannot write a complete LLVM profile under RLIMIT_FSIZE.
        if profile := env.get('PYSCULPT_COVERAGE_FSIZE_PROFILE'):
            env['LLVM_PROFILE_FILE'] = profile
        result = call(self.root, 'init', '--pyproject', preexec_fn=limit_writes, env=env)
        self.assertEqual(result.returncode, 2, result)
        self.assertIn(b'File too large', result.stderr)
        self.assertEqual(snapshot(self.root), before)

    @unittest.skipUnless(sys.platform == 'darwin', 'macOS extended ACL refusal')
    def test_extended_acl_is_not_silently_lost(self):
        self.target.write_bytes(b'# original\n')
        user = subprocess.check_output(['id', '-un'], text=True).strip()
        subprocess.run(['chmod', '+a', f'user:{user} allow read', str(self.target)], check=True)
        before_acl = subprocess.check_output(['ls', '-le', str(self.target)])
        self.reject('extended ACL')
        self.assertEqual(subprocess.check_output(['ls', '-le', str(self.target)]), before_acl)


    @unittest.skipUnless(sys.platform.startswith('linux'), 'Linux POSIX ACL refusal')
    def test_linux_extended_acl_is_not_silently_lost(self):
        import shutil
        if shutil.which('setfacl') is None or shutil.which('getfacl') is None:
            self.skipTest('setfacl/getfacl unavailable on this Linux filesystem test runner')
        self.target.write_bytes(b'# original\n')
        uid = str(os.getuid())
        subprocess.run(['setfacl', '-m', f'u:{uid}:rw', str(self.target)], check=True)
        before_acl = subprocess.check_output(['getfacl', '-p', str(self.target)])
        self.reject('extended ACL')
        self.assertEqual(subprocess.check_output(['getfacl', '-p', str(self.target)]), before_acl)

    @unittest.skipUnless(os.name == 'nt', 'Windows DACL preservation')
    def test_windows_dacl_preservation(self):
        self.target.write_bytes(b'# original\n')
        path = str(self.target).replace("'", "''")
        def powershell(script):
            return subprocess.check_output(['powershell', '-NoProfile', '-NonInteractive', '-Command',
                                            '$ErrorActionPreference="Stop"; ' + script])
        # Protect the existing DACL from inheritance, keeping its current entries.
        powershell(f"$a=Get-Acl -LiteralPath '{path}'; $a.SetAccessRuleProtection($true,$true); Set-Acl -LiteralPath '{path}' -AclObject $a")
        before_acl = powershell(f"(Get-Acl -LiteralPath '{path}').Sddl")
        result = call(self.root, 'init', '--pyproject')
        self.assertEqual(result.returncode, 0, result)
        self.assertEqual(powershell(f"(Get-Acl -LiteralPath '{path}').Sddl"), before_acl)


if __name__ == '__main__':
    unittest.main()
