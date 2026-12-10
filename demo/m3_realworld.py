"""Read-only real repository comparison; pass binary and repository paths."""
import hashlib
import subprocess
import sys
import tempfile
import time
import statistics
from pathlib import Path

binary = Path(sys.argv[1]).resolve(strict=True)
repo = Path(sys.argv[2]).resolve(strict=True)
revision = subprocess.check_output(['git','-C',str(repo),'rev-parse','HEAD'],text=True).strip()
with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    configs = {
        'no_config': None,
        'default': '',
        'equivalent': '[lint]\nselect = ["PSC001", "PSC002"]\nignore = []\n',
        'complete_default': '[module]\norder = [["imports"],["constants","type-aliases","exceptions"],["enums"],["schemas"],["classes"],["public-functions"],["protected-functions","private-functions"],["main-guard"]]\n[class]\norder = [["class-variables","constants","slots","enum-members"],["nested-classes"],["initializers","post-initializers"],["dunder-methods"],["properties"],["public-methods"],["protected-methods","private-methods"],["classmethods","staticmethods"]]\n[lint]\nselect = ["PSC001","PSC002"]\nignore = []\n',
        'class': '[class]\norder = [["class-variables", "constants", "slots", "enum-members"], ["nested-classes"], ["initializers", "post-initializers"], ["dunder-methods"], ["properties"], ["classmethods", "staticmethods"], ["public-methods"], ["protected-methods", "private-methods"]]\n',
        'module': '[module]\norder = [["imports"], ["constants", "type-aliases", "exceptions"], ["enums"], ["schemas"], ["public-functions"], ["classes"], ["protected-functions", "private-functions"], ["main-guard"]]\n',
        'psc001': '[lint]\nselect = ["PSC001"]\n',
        'psc002': '[lint]\nselect = ["PSC002"]\n',
        'exclude': 'exclude = ["migrations/", "generated/"]\n',
        'large_exclude': 'exclude = [' + ','.join(f'"absent-{n}/"' for n in range(100)) + ']\n',
    }
    outputs = {}
    for name, config in configs.items():
        path = root / f'{name}.toml'
        if config is not None:
            path.write_text(config, encoding='utf-8')
        timings = []
        for _ in range(3):
            start = time.perf_counter()
            options = [] if config is None else ['--config',str(path)]
            run = subprocess.run([binary,'check',str(repo),*options,'--color','never'],cwd=root,text=True,capture_output=True,timeout=120)
            timings.append(time.perf_counter() - start)
        assert run.returncode in (0,1) and not run.stderr, (name,run.returncode,run.stderr[:300])
        diagnostics = [line for line in run.stdout.splitlines() if ': PSC00' in line]
        outputs[name] = diagnostics
        print(name,run.returncode,len(diagnostics),hashlib.sha256(run.stdout.encode()).hexdigest(),f'median={statistics.median(timings):.3f}s')
    assert outputs['default'] == outputs['equivalent']
    assert outputs['default'] == outputs['complete_default'] == outputs['no_config']
    assert [x for x in outputs['default'] if ': PSC001 ' in x] == outputs['psc001']
    assert [x for x in outputs['default'] if ': PSC002 ' in x] == outputs['psc002']
    print('revision',revision,'PASS')
