"""Byte equivalence and Unix output contracts; run after paired timings."""
from pathlib import Path
import subprocess as sp, sys, os, json, hashlib, pty, errno, tomllib
w=Path(sys.argv[1]).resolve()
bins=sys.argv[2:] or ["A","T"]
root=w/"hardening-fixtures"; root.mkdir(exist_ok=True)
src="from enum import Enum\nclass Ω:\n    class E(Enum):\n        X=1\n    def _z(self): pass\n    def a(self): pass\nimport os\n"
for name,ending,bom in [("lf","\n",False),("crlf","\r\n",False),("cr","\r",False),("bom","\n",True)]:
 (root/(name+".py")).write_bytes((("\ufeff" if bom else "")+src.replace("\n",ending)).encode())
(root/"bad.py").write_bytes(b"def syntax(\n")
(root/"encoding.py").write_bytes(b"\xff")
(root/"size.py").write_bytes(b"#"*(8*1024*1024+1))
def run(b,args,**kw): return sp.run([w/"bin"/b,"check",*args],cwd=root,capture_output=True,**kw)
cfg=tomllib.loads(sp.check_output([w/"bin/A","init","--stdout"]).decode())
(root/"custom.toml").write_text("".join(f"[{k}]\norder = "+json.dumps(list(reversed(cfg[k]["order"])))+"\n" for k in ("module","class")))
before={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in root.glob("*.py")}
for order in [[],["--config","custom.toml"]]:
 for rules in [[],["--select","PSC001"],["--select","PSC002"],["--ignore","PSC001,PSC002"]]:
  for mode in ["text","json"]:
   args=["--color","never","--output-format",mode,*order,*rules]
   a=run("A",args)
   for b in bins:
    r=run(b,args); assert (r.returncode,r.stdout,r.stderr)==(a.returncode,a.stdout,a.stderr),(b,args,r.stderr)
assert before=={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in root.glob("*.py")}
print("text/JSON bytes, ordering, locations, rules, custom orders, Unicode/BOM/LF/CRLF/CR, errors, source preservation OK")
# A small diagnostic fits the 8 KiB buffer: a closed reader fails at explicit flush.
for b in bins:
 rd,wr=os.pipe();os.close(rd)
 r=sp.run([w/"bin"/b,"check","lf.py","--color","never"],cwd=root,stdout=wr,stderr=sp.PIPE);os.close(wr)
 assert r.returncode==2 and b"Execution error:" in r.stderr,(b,r.returncode,r.stderr)
 r=sp.run([w/"bin"/b,"check","lf.py"],cwd=root,stdout=sp.DEVNULL,stderr=sp.PIPE,preexec_fn=lambda:os.close(1))
 # Rust may reopen fd 1 at startup; only record closed-fd behavior, don't assume EBADF.
 print("closed fd",b,r.returncode,r.stderr.decode().strip())
print("broken pipe (flush failure) exit 2 and stderr OK")
def terminal(b):
 master,slave=pty.openpty()
 env=dict(os.environ,TERM="xterm");env.pop("NO_COLOR",None)
 p=sp.Popen([w/"bin"/b,"check","lf.py","--color","auto"],cwd=root,stdout=slave,stderr=sp.PIPE,env=env);os.close(slave);out=bytearray()
 while True:
  try:
   data=os.read(master,65536)
   if not data:break
   out.extend(data)
  except OSError as e:
   if e.errno==errno.EIO:break
   raise
 os.close(master);err=p.communicate()[1];return p.returncode,bytes(out),err
a=terminal("A"); assert b"\x1b[1;31m" in a[1]
for b in bins: assert terminal(b)==a,b
print("PTY: auto colors, complete diagnostics and summary match A")

for corpus in sorted((w/"data").iterdir()):
 if not corpus.is_dir():continue
 for mode in ["text","json"]:
  args=["check","--color","never","--output-format",mode]
  ref=sp.run([w/"bin/A",*args],cwd=corpus,capture_output=True)
  for b in bins:
   r=sp.run([w/"bin"/b,*args],cwd=corpus,capture_output=True)
   assert (r.returncode,r.stdout,r.stderr)==(ref.returncode,ref.stdout,ref.stderr),(corpus,b,mode)
print("all timed corpora: separate stdout/stderr and status match in text and JSON")
# This historical dense input exceeds the file-wide token budget.
budget=w/"budget-fixture";budget.mkdir(exist_ok=True)
(budget/"a.py").write_text("def _first(): pass\n"+"".join(f"def f{i}(): pass\n" for i in range(120000)))
ref=None
for b in bins:
 r=sp.run([w/"bin"/b,"check","--color","never"],cwd=budget,capture_output=True)
 result=(r.returncode,r.stdout,r.stderr)
 if b=="A":ref=result
 if b=="T":assert result==ref
 print("budget",b,r.returncode,len(r.stdout),hashlib.sha256(r.stdout).hexdigest(),r.stderr.decode().strip())
