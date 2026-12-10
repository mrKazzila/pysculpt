"""Remaining M3 black-box acceptance checks; pass rebuilt release binary."""

import hashlib
import os
import random
import re
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

BIN = Path(sys.argv[1]).resolve(strict=True)
SRC = 'def run(): pass\nclass Service:\n    def _helper(self): pass\n    def work(self): pass\n'
CLASS = 'class-variables constants slots enum-members nested-classes initializers post-initializers dunder-methods properties public-methods protected-methods private-methods classmethods staticmethods'.split()
DIAG = re.compile(r'^(.+?):(\d+):(\d+): (PSC00[12]) .([^\']+). \([^)]+\) must precede .([^\']+). \([^)]+, line (\d+)\)(?: \[([^]]+)\])?', re.M)
count = {}


def tick(area):
    count[area] = count.get(area, 0) + 1


def call(cwd, args):
    return subprocess.run([BIN, 'check', *map(str, args), '--color', 'never'], cwd=cwd, capture_output=True, text=True, timeout=15)


def ids(result):
    return {match[4] for match in DIAG.finditer(result.stdout)}


def expect(cwd, args, wanted, area):
    result = call(cwd, args)
    assert result.returncode == (1 if wanted else 0), (area, args, result)
    assert ids(result) == wanted and not result.stderr, (area, args, ids(result), wanted, result)
    tick(area)
    return result


def bad(cwd, args, needle, area):
    result = call(cwd, args)
    assert result.returncode == 2 and not result.stdout and needle in result.stderr, (area, args, result)
    tick(area)


def snapshot(root):
    output = {}
    for path in sorted(root.rglob('*')):
        relative = str(path.relative_to(root))
        metadata = path.lstat()
        value = (stat.S_IMODE(metadata.st_mode), metadata.st_mode & stat.S_IFMT(metadata.st_mode))
        if path.is_symlink():
            value += ('link', os.readlink(path))
        elif path.is_file():
            value += ('file', hashlib.sha256(path.read_bytes()).hexdigest())
        else:
            value += ('dir',)
        output[relative] = value
    return output


def schema(root):
    (root/'case.py').write_text(SRC)
    config = root/'manual.toml'
    invalid = [
        ('duplicate key', 'exclude=[]\nexclude=[]\n', 'TOML'),
        ('duplicate table', '[lint]\n[lint]\n', 'TOML'),
        ('unknown top', 'mystery=1\n', 'mystery'),
        ('unknown lint', '[lint]\nmystery=1\n', 'mystery'),
        ('unknown module', '[module]\nmystery=1\n', 'mystery'),
        ('unknown class', '[class]\nmystery=1\n', 'mystery'),
        ('unexpected nested', '[lint.extra]\na=1\n', 'extra'),
        ('scalar exclude', 'exclude="x"\n', 'exclude'),
        ('scalar lint', 'lint=1\n', 'lint'),
        ('bad exclude element', 'exclude=[1]\n', 'exclude'),
        ('bad select element', '[lint]\nselect=[1]\n', 'select'),
        ('case rule', '[lint]\nselect=["psc001"]\n', 'select'),
        ('case category', '[module]\norder=[["Imports"]]\n', 'order'),
    ]
    for name, body, needle in invalid:
        config.write_text(body)
        bad(root, ['case.py','--config',config], needle, 'schema')
    for body, wanted in [('', {'PSC001','PSC002'}), ('[lint]\n', {'PSC001','PSC002'}), ('lint = {select=["PSC001"]}\n', {'PSC001'}), ('[lint]\nselect=["PSC001"]\n', {'PSC001'}), ('[lint]\nselect=[]\n', set())]:
        config.write_text(body)
        expect(root, ['case.py','--config',config], wanted, 'schema_valid')
    pyproject = root/'pyproject.toml'
    pyproject.write_text('[tool.other]\na=1\n[project]\nname="example"\n')
    bad(root, ['case.py','--config',pyproject], 'tool.pysculpt', 'schema')
    pyproject.write_text('[tool.other]\na=1\n[tool.pysculpt.lint]\nselect=["PSC001"]\n')
    expect(root, ['case.py','--config',pyproject], {'PSC001'}, 'schema_valid')
    config.write_text('[lint]\nselect=[]\n[module]\norder=[["imports"]]\n')
    bad(root, ['case.py','--config',config], 'module.order', 'schema')


def cli(root):
    (root/'case.py').write_text(SRC)
    config = root/'manual.toml'
    config.write_text('')
    valid = [
        (['--select','PSC001','--select','PSC002'], {'PSC001','PSC002'}),
        (['--select','PSC001,PSC002'], {'PSC001','PSC002'}),
        (['--select','PSC001,PSC001'], {'PSC001'}),
        (['--ignore','PSC001','--ignore','PSC002'], set()),
        (['--ignore','PSC001,PSC002'], set()),
        (['--ignore','PSC001,PSC001'], {'PSC002'}),
    ]
    for args,want in valid:
        expect(root,['case.py','--config',config,*args],want,'cli')
    for args in [['--select','PSC001,BOGUS'], ['--ignore','PSC002,BOGUS'], ['--select'], ['--ignore'], ['--select',''], ['--ignore',''], ['--select',' PSC001'], ['--config']]:
        result = call(root,['case.py',*args])
        assert result.returncode == 2 and result.stderr and not ids(result), (args,result)
        tick('cli_error')
    for path in (root/'no.txt',root):
        if path.suffix:
            path.write_text('')
        bad(root,['case.py','--config',path], 'Configuration', 'cli_error')
    other = root/'other.toml'
    other.write_text('[lint]\nselect=["PSC001"]\n')
    result = call(root,['case.py','--config',config,'--config',other])
    assert result.returncode == 2 and not result.stdout and '--config' in result.stderr, result
    tick('cli_error')


def paths(root):
    base = root/'unicode space Ω'
    leaf = base/'parent'/'child'
    leaf.mkdir(parents=True)
    (leaf/'case.py').write_text(SRC)
    (base/'pysculpt.toml').write_text('[lint]\nselect=["PSC001"]\n')
    (base/'parent'/'pysculpt.toml').write_text('[lint]\nselect=["PSC002"]\n')
    expect(leaf,['case.py'],{'PSC002'},'paths')
    explicit = base/'manual Ω.toml'
    explicit.write_text('[lint]\nselect=["PSC001"]\n')
    expect(leaf,['case.py','--config','../../manual Ω.toml'],{'PSC001'},'paths')
    expect(leaf,['case.py','--config',explicit],{'PSC001'},'paths')
    outsider = root/'outside'
    outsider.mkdir()
    (outsider/'case.py').write_text(SRC)
    expect(leaf,['case.py',outsider/'case.py','--config',explicit],{'PSC001'},'paths')
    (leaf/'pysculpt.toml').write_text('[lint]\nselect=["PSC001"]\n')
    expect(leaf,['case.py'],{'PSC001'},'paths')
    (leaf/'pysculpt.toml').unlink()
    # cwd.ancestors() is finite and includes '/', without writing to it.
    assert list(leaf.parents)[-1] == Path('/')
    tick('root_logic')


def exclusions(root):
    a,b = root/'project-a',root/'project-b'
    rels = ['src/a.py','migrations/m.py','nested/migrations/n.py','generated/g.py','nested/generated/h.py','src/important.py']
    for project in (a,b):
        for rel in rels:
            path=project/rel
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_text(SRC)
    all_files = {str((project/rel).resolve()) for project in (a,b) for rel in rels}
    patterns = {
        'migrations': {'migrations/m.py','nested/migrations/n.py'},
        'migrations/': {'migrations/m.py','nested/migrations/n.py'},
        'migrations/**': {'migrations/m.py'},
        '/migrations/**': {'migrations/m.py'},
        '**/migrations/**': {'migrations/m.py','nested/migrations/n.py'},
        'generated/*.py': {'generated/g.py'},
        '**/generated/*.py': {'generated/g.py','nested/generated/h.py'},
        '*.py': set(rels),
    }
    for pattern, excluded in patterns.items():
        (a/'pysculpt.toml').write_text('exclude=["'+pattern+'"]\n')
        result=call(a,[a,b])
        found={str((a/m[1]).resolve()) for m in DIAG.finditer(result.stdout)}
        outside = excluded if '/' not in pattern.rstrip('/') else set()
        want = all_files - {str((a/rel).resolve()) for rel in excluded} - {str((b/rel).resolve()) for rel in outside}
        assert found==want and result.returncode==(1 if want else 0) and not result.stderr,(pattern,found^want,result)
        tick('exclusions')
    (a/'pysculpt.toml').write_text('exclude=["*.py"]\n')
    result=call(a,[a/'src'/'a.py',a/'src'])
    assert {str((a/m[1]).resolve()) for m in DIAG.finditer(result.stdout)}=={str((a/'src'/'a.py').resolve())}
    tick('exclusions')


def discovery(root):
    root.mkdir(exist_ok=True)
    (root/'pysculpt.toml').write_text('exclude=["configskip/"]\n')
    for rel in ['keep/a.py','nested/ignored.py','nested/reincluded.py','nested/more/ignored.py','configskip/x.py','.venv/hidden.py']:
        path=root/rel
        path.parent.mkdir(parents=True,exist_ok=True)
        path.write_text(SRC)
    (root/'.gitignore').write_text('nested/ignored.py\n')
    (root/'nested'/'.ignore').write_text('*.py\n!reincluded.py\nmore/\n')
    result=call(root,['.'])
    found={m[1] for m in DIAG.finditer(result.stdout)}
    assert found=={'keep/a.py','nested/reincluded.py'},(found,result)
    tick('discovery_rules')
    result=call(root,['nested/ignored.py','configskip/x.py','.venv/hidden.py'])
    found={m[1] for m in DIAG.finditer(result.stdout)}
    assert found=={'nested/ignored.py','configskip/x.py','.venv/hidden.py'},(found,result)
    tick('discovery_rules')
    (root/'link.py').symlink_to(root/'keep'/'a.py')
    (root/'broken.py').symlink_to(root/'missing.py')
    (root/'directory_link').symlink_to(root/'keep',target_is_directory=True)
    os.link(root/'keep'/'a.py',root/'hard.py')
    before=snapshot(root)
    result=call(root,['keep/a.py','link.py','hard.py','keep','keep/a.py','broken.py'])
    found={m[1] for m in DIAG.finditer(result.stdout)}
    assert len(found)==1 and result.returncode==2 and 'broken.py' in result.stderr,(found,result)
    assert before==snapshot(root)
    tick('discovery_rules')
    result=call(root,['directory_link'])
    assert result.returncode==2 and not ids(result) and 'directory' in result.stderr.lower(),result
    tick('discovery_rules')


def deterministic(root):
    (root/'pysculpt.toml').write_text('[lint]\nselect=["PSC001","PSC002"]\nignore=[]\n')
    (root/'good.py').write_text('import os\n')
    (root/'violation.py').write_text(SRC)
    (root/'syntax.py').write_text('def broken(:\n')
    (root/'encoding.py').write_bytes(b'\xff')
    (root/'unsupported.pyi').write_text('x: int\n')
    (root/'no_execute.py').write_text('open("pysculpt_execution_marker", "w").write("executed")\n')
    args=['good.py','violation.py','syntax.py','encoding.py','missing.py','unsupported.pyi','no_execute.py']
    before=snapshot(root)
    baseline=call(root,args)
    assert baseline.returncode==2 and ids(baseline)=={'PSC001','PSC002'} and baseline.stderr
    for _ in range(4):
        run=call(root,args)
        assert (run.returncode,run.stdout,run.stderr)==(baseline.returncode,baseline.stdout,baseline.stderr)
        tick('determinism')
    assert snapshot(root)==before
    (root/'pysculpt.toml').write_text('[lint]\nignore=[]\nselect=["PSC002","PSC001"]\n')
    equivalent=call(root,args)
    assert (equivalent.returncode,equivalent.stdout,equivalent.stderr)==(baseline.returncode,baseline.stdout,baseline.stderr)
    tick('determinism')
    stable=snapshot(root)
    call(root,args)
    assert snapshot(root)==stable
    assert not (root/'pysculpt_execution_marker').exists()
    tick('read_only')


def nested(root):
    source='''from enum import Enum, member, nonmember
class Outer:
    def work(self): pass
    class Mid:
        def inner(self): pass
        class Deep:
            def deepest(self): pass
            value = 1
        value = 1
    class Status(Enum):
        def method(self): pass
        A = 1
        @member
        def B(): return 2
        @nonmember
        def helper(self): pass
    value = 1
class Other:
    def other(self): pass
    value = 1
'''
    (root/'nested.py').write_text(source)
    rng=random.Random(31003)
    for _ in range(50):
        shuffled=CLASS[:]
        rng.shuffle(shuffled)
        groups=[]
        for category in shuffled:
            if not groups or rng.randrange(3)==0:
                groups.append([])
            groups[-1].append(category)
        ranks={c:i for i,g in enumerate(groups) for c in g}
        config='[class]\norder=['+','.join('['+','.join('"'+c+'"' for c in group)+']' for group in groups)+']\n'
        (root/'pysculpt.toml').write_text(config)
        scopes={
          'Outer':[('work','public-methods',3,5),('Mid','nested-classes',4,5),('Status','nested-classes',10,5),('value','class-variables',17,5)],
          'Outer.Mid':[('inner','public-methods',5,9),('Deep','nested-classes',6,9),('value','class-variables',9,9)],
          'Outer.Mid.Deep':[('deepest','public-methods',7,13),('value','class-variables',8,13)],
          'Outer.Status':[('method','public-methods',11,9),('A','enum-members',12,9),('B','enum-members',14,9),('helper','public-methods',16,9)],
          'Other':[('other','public-methods',19,5),('value','class-variables',20,5)],
        }
        wanted=[]
        for scope,items in scopes.items():
            top=-1
            witness=None
            for name,category,line,col in items:
                rank=ranks[category]
                if rank<top:
                    wanted.append((line,col,'PSC001',name,witness[0],witness[1],scope))
                elif rank>top:
                    top=rank
                    witness=(name,line)
        result=call(root,['nested.py'])
        got=[(int(m[2]),int(m[3]),m[4],m[5],m[6],int(m[7]),m[8] or '') for m in DIAG.finditer(result.stdout)]
        assert sorted(got)==sorted(wanted) and result.returncode==(1 if wanted else 0) and not result.stderr,(wanted,got,result)
        tick('nested')


def main():
    with tempfile.TemporaryDirectory() as temp:
        root=Path(temp)
        for label,function in [('schema',schema),('cli',cli),('paths',paths),('exclusions',exclusions),('discovery',discovery),('deterministic',deterministic),('nested',nested)]:
            path=root/label
            path.mkdir()
            function(path)
    print(count)


if __name__=='__main__':
    main()
