"""Read-only text/JSON/default/filter equivalence on a local Python repository."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve(strict=True)
repo = Path(sys.argv[2]).resolve(strict=True)
revision = subprocess.check_output(['git', '-C', str(repo), 'rev-parse', 'HEAD'], text=True).strip()


def snapshot():
    result = {}
    for directory, dirs, files in os.walk(repo, followlinks=False):
        dirs[:] = [d for d in dirs if d != '.git']
        for name in dirs + files:
            path = Path(directory)/name
            mode = path.lstat().st_mode
            value = os.readlink(path) if path.is_symlink() else hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else None
            result[str(path.relative_to(repo))] = (mode, value)
    return result


def run(root, *args):
    result = subprocess.run([binary, *map(str, args)], cwd=root, capture_output=True, encoding='utf-8', timeout=120)
    assert result.returncode in (0, 1) and not result.stderr, result
    return result


def lines(report):
    return [f"{v['path']}:{v['element']['line']}:{v['element']['column']}: {v['rule_id']} {v['message']}" +
            (f" [{v['scope']}]" if v['scope'] is not None else '') for v in report['violations']]


before = snapshot()
with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    # The input scope remains the entire external repository; configs live outside it.
    generated = run(root, 'init', '--stdout').stdout
    config = root/'default.toml'
    config.write_text(generated, encoding='utf-8')
    text = run(root, 'check', repo, '--color', 'never')
    raw = run(root, 'check', repo, '--output-format', 'json')
    report = json.loads(raw.stdout)
    assert lines(report) == [x for x in text.stdout.splitlines() if re.search(r': PSC00[12] ', x)]
    for format in ['text', 'json']:
        implicit = text if format == 'text' else raw
        explicit = run(root, 'check', repo, '--output-format', format, '--color', 'never', '--config', config)
        assert (explicit.returncode, explicit.stdout) == (implicit.returncode, implicit.stdout)
    for rule in ['PSC001', 'PSC002']:
        selected = json.loads(run(root, 'check', repo, '--output-format', 'json', '--select', rule).stdout)
        expected = [v for v in report['violations'] if v['rule_id'] == rule]
        assert selected['violations'] == expected
        selected_text = run(root, 'check', repo, '--select', rule, '--color', 'never')
        assert lines(selected) == [x for x in selected_text.stdout.splitlines() if re.search(r': PSC00[12] ', x)]
        ignored = json.loads(run(root, 'check', repo, '--output-format', 'json', '--ignore', rule).stdout)
        assert ignored['violations'] == [v for v in report['violations'] if v['rule_id'] != rule]
    result = {'revision': revision, 'scope': str(repo), 'summary': report['summary'],
              'rules': {r: sum(v['rule_id'] == r for v in report['violations']) for r in ['PSC001','PSC002']},
              'text_sha256': hashlib.sha256(text.stdout.encode()).hexdigest(),
              'equivalence': 'PASS', 'source_preservation': 'PASS'}
assert snapshot() == before
print(json.dumps(result, indent=2))
