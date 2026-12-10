"""Independent M3 black-box stress checks. Run with the rebuilt release binary."""

import itertools
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

BINARY = Path(sys.argv[1]).resolve(strict=True)
MODULE = 'imports constants type-aliases exceptions enums schemas classes public-functions protected-functions private-functions main-guard'.split()
CLASS = 'class-variables constants slots enum-members nested-classes initializers post-initializers dunder-methods properties public-methods protected-methods private-methods classmethods staticmethods'.split()
SOURCE = 'def run(): pass\nclass Service:\n    def _helper(self): pass\n    def work(self): pass\n'
MOD_SOURCE = 'def first(): pass\nclass Middle: pass\nVALUE = 1\nimport os\n'
CLS_SOURCE = 'class Outer:\n    def work(self): pass\n    def __init__(self): pass\n    class Inner: pass\n    value = 1\n'
DIAG = re.compile(r'^.+?:(\d+):(\d+): (PSC00[12]) .([\w]+). \(([^)]+)\) must precede .([\w]+). \([^)]+, line (\d+)\)(?: \[([^]]+)\])?', re.M)


def run(cwd, source, config='', args=()):
    (cwd / 'case.py').write_text(source, encoding='utf-8')
    (cwd / 'manual.toml').write_text(config, encoding='utf-8')
    return subprocess.run([BINARY, 'check', 'case.py', '--config', 'manual.toml', '--color', 'never', *args], cwd=cwd, text=True, capture_output=True, timeout=10)


def groups(categories, rng):
    shuffled = categories[:]
    rng.shuffle(shuffled)
    result = []
    for item in shuffled:
        if not result or rng.randrange(3) == 0:
            result.append([])
        result[-1].append(item)
    return result


def toml_order(scope, order):
    return f'[{scope}]\norder = [\n' + ''.join('  [' + ', '.join(f'"{x}"' for x in group) + '],\n' for group in order) + ']\n'


def expected(names, ranks, lines, rule, scope=''):
    maximum = -1
    preceding = None
    result = []
    for name, category, line, col in names:
        rank = ranks[category]
        if rank < maximum:
            result.append((line, col, rule, name, preceding[0], preceding[2], scope))
        elif rank > maximum:
            maximum, preceding = rank, (name, category, line, col)
    return result


def observed(output):
    return [(int(m[1]), int(m[2]), m[3], m[4], m[6], int(m[7]), m[8] or '') for m in DIAG.finditer(output)]


def main():
    counters = {'orders': 0, 'order_fixtures': 0, 'matrix': 0, 'invalid': 0, 'discovery': 0}
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        for seed, scope, cats, source, names, rule, label in [
            (31001, 'module', MODULE, MOD_SOURCE, [('first','public-functions',1,1),('Middle','classes',2,1),('VALUE','constants',3,1),('os','imports',4,1)], 'PSC002', ''),
            (31002, 'class', CLASS, CLS_SOURCE, [('work','public-methods',2,5),('__init__','initializers',3,5),('Inner','nested-classes',4,5),('value','class-variables',5,5)], 'PSC001', 'Outer'),
        ]:
            rng = random.Random(seed)
            for index in range(100):
                order = groups(cats, rng)
                ranks = {category: rank for rank, group in enumerate(order) for category in group}
                result = run(root, source, toml_order(scope, order))
                want = expected(names, ranks, None, rule, label)
                got = observed(result.stdout)
                # The import declaration reports its bound module name.
                assert got == want, (scope, index, want, got, result.stdout, result.stderr)
                assert result.returncode == (1 if want else 0) and not result.stderr
                counters['orders'] += 1
                counters['order_fixtures'] += 1
        subsets = [None, [], ['PSC001'], ['PSC002'], ['PSC001','PSC002']]
        cli = [None, ['PSC001'], ['PSC002'], ['PSC001','PSC002']]
        for cs, ci, ls, li in itertools.product(subsets, subsets, cli, cli):
            lint = ''
            if cs is not None or ci is not None:
                lint = '[lint]\n'
                if cs is not None:
                    lint += 'select = ' + repr(cs).replace("'", '"') + '\n'
                if ci is not None:
                    lint += 'ignore = ' + repr(ci).replace("'", '"') + '\n'
            args = []
            if ls is not None:
                args += ['--select', ','.join(ls)]
            if li is not None:
                args += ['--ignore', ','.join(li)]
            result = run(root, SOURCE, lint, args)
            selected = set(ls if ls is not None else cs if cs is not None else ['PSC001','PSC002'])
            ignored = set(li if li is not None else ci if ci is not None else [])
            enabled = selected - ignored
            want = [('PSC002','Service'),('PSC001','work')]
            want = [item for item in want if item[0] in enabled]
            got = [(item[2],item[3]) for item in observed(result.stdout)]
            assert got == want and result.returncode == (1 if want else 0) and not result.stderr, (cs,ci,ls,li,got,want,result)
            counters['matrix'] += 1
        for scope,cats in [('module',MODULE),('class',CLASS)]:
            for bad in [cats[:-1], cats[:-2], cats + [cats[0]], cats[:-1] + [cats[0]], cats[:-1] + ['bogus'], cats[:-1] + [next(x for x in (CLASS if scope == 'module' else MODULE) if x not in cats)]]:
                result = run(root, SOURCE, toml_order(scope, [bad]) + '[lint]\nselect = []\n')
                assert result.returncode == 2 and 'Configuration' in result.stderr and not result.stdout, (scope,bad,result)
                counters['invalid'] += 1
            for raw in ['[]', '[[]]', '["imports"]', '[[1]]']:
                result = run(root, SOURCE, f'[{scope}]\norder = {raw}\n[lint]\nselect = []\n')
                assert result.returncode == 2 and result.stderr and not result.stdout, (scope,raw,result)
                counters['invalid'] += 1
        # A selected file is distinguished by whether PSC001 or PSC002 remains.
        tree = root / 'tree'
        leaf = tree / 'parent' / 'child'
        leaf.mkdir(parents=True)
        (leaf / 'case.py').write_text(SOURCE, encoding='utf-8')
        (tree / 'pysculpt.toml').write_text('[lint]\nselect = ["PSC001"]\n', encoding='utf-8')
        (tree / 'parent' / 'pyproject.toml').write_text('[tool.other]\na = 1\n', encoding='utf-8')
        def check(cwd, args, expected, code=1):
            result = subprocess.run([BINARY,'check',*args,'--color','never'],cwd=cwd,text=True,capture_output=True,timeout=10)
            got = {x[2] for x in observed(result.stdout)}
            assert got == expected and result.returncode == code, (cwd,args,expected,got,result)
            counters['discovery'] += 1
        check(leaf,['case.py'],{'PSC001'})
        (leaf / 'pysculpt.toml').write_text('[lint]\nselect = ["PSC002"]\n', encoding='utf-8')
        check(leaf,['case.py'],{'PSC002'})
        (leaf / 'pyproject.toml').write_text('[tool.pysculpt.lint]\nselect = ["PSC001"]\n', encoding='utf-8')
        check(leaf,['case.py'],{'PSC002'})
        (leaf / 'pysculpt.toml').unlink()
        check(leaf,['case.py'],{'PSC001'})
        (leaf / 'pyproject.toml').write_text('invalid = [\n',encoding='utf-8')
        check(leaf,['case.py','--config',str(tree/'pysculpt.toml')],{'PSC001'})
        result = subprocess.run([BINARY,'check','case.py','--color','never'],cwd=leaf,text=True,capture_output=True)
        assert result.returncode == 2 and 'pyproject.toml' in result.stderr and not result.stdout
        counters['discovery'] += 1
        check(leaf,['case.py','--config',str(tree/'pysculpt.toml')],{'PSC001'})
        # All paths use the invocation's config, even when outside its tree.
        check(tree,['parent/child/case.py',str(leaf/'case.py')],{'PSC001'})
        workspace = root / 'workspace'
        a = workspace / 'project-a'
        b = workspace / 'project-b'
        for project in (a,b):
            for sub in ('src','migrations','generated','nested/migrations'):
                path = project / sub
                path.mkdir(parents=True)
                (path / 'case.py').write_text(SOURCE,encoding='utf-8')
        def files(pattern, paths, cwd=a):
            (a/'pysculpt.toml').write_text('exclude = ["'+pattern+'"]\n',encoding='utf-8')
            result = subprocess.run([BINARY,'check',*map(str,paths),'--color','never'],cwd=cwd,text=True,capture_output=True,timeout=10)
            assert result.returncode in (0,1) and not result.stderr, (pattern,result)
            counters['discovery'] += 1
            return result.stdout
        for pattern in ('migrations','migrations/','migrations/**','/migrations/**','**/migrations/**','generated/*.py','**/generated/*.py','*.py'):
            output = files(pattern,[a,b])
            if pattern in ('migrations','migrations/'):
                assert '/migrations/case.py:' not in output, (pattern,output)
            if pattern == '*.py':
                assert 'PSC00' not in output
        assert 'PSC001' in files('*.py',[a/'src'/'case.py'])
        for bad in ('!important.py','[broken'):
            (a/'pysculpt.toml').write_text('exclude = ["'+bad+'"]\n',encoding='utf-8')
            result = subprocess.run([BINARY,'check','src','--color','never'],cwd=a,text=True,capture_output=True)
            assert result.returncode == 2 and result.stderr and not result.stdout, (bad,result)
            counters['invalid'] += 1
        print(counters)


if __name__ == '__main__':
    main()
