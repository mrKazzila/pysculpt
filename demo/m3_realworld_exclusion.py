"""Compare a matching FastStream exclusion against the baseline and subtree."""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

binary=Path(sys.argv[1]).resolve(strict=True)
repo=Path(sys.argv[2]).resolve(strict=True)
revision=subprocess.check_output(['git','-C',str(repo),'rev-parse','HEAD'],text=True).strip()
assert revision=='7489680b7c048fb80cd393bc3cdee6add677f0f9',revision

def run(path,config):
    result=subprocess.run([binary,'check',str(path),'--config',str(config),'--color','never'],text=True,capture_output=True,timeout=120)
    assert result.returncode in (0,1) and not result.stderr,result
    lines=[line for line in result.stdout.splitlines() if ': PSC00' in line]
    checked=int(re.search(r'Checked (\d+) Python files?',result.stdout)[1])
    return checked,lines

with tempfile.TemporaryDirectory() as temp:
    root=Path(temp)
    default=root/'default.toml'
    default.write_text('')
    excluded=root/'excluded.toml'
    excluded.write_text('exclude=["tests/"]\n')
    before=run(repo,default)
    subtree=run(repo/'tests',default)
    after=run(repo,excluded)
    expected=[line for line in before[1] if '/tests/' not in line]
    assert subtree[0]>0 and len(subtree[1])>0
    assert after[0]==before[0]-subtree[0],(before[0],subtree[0],after[0])
    assert after[1]==expected,(len(expected),len(after[1]))
    print('revision',revision,'baseline',before[0],len(before[1]),'tests',subtree[0],len(subtree[1]),'excluded',after[0],len(after[1]),'PASS')
