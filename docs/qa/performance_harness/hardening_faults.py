from pathlib import Path
import subprocess as sp,sys,ctypes as ct,os,time,json,signal,hashlib
w=Path(sys.argv[1]).resolve();lib=ct.CDLL("/usr/lib/libproc.dylib")
for b in ["A","T"]:
 p=sp.Popen([w/"bin"/b,"check","--output-format","json"],cwd=w/"data/n10000",stdout=sp.PIPE,stderr=sp.PIPE)
 killed=None;deadline=time.monotonic()+5
 while p.poll() is None and time.monotonic()<deadline:
  ids=(ct.c_int*16)();lib.proc_listchildpids(p.pid,ids,64)
  for pid in ids:
   if pid:
    try:os.kill(pid,signal.SIGKILL);killed=pid
    except ProcessLookupError:continue
    break
  if killed:break
  time.sleep(.0001)
 out,err=p.communicate(timeout=10);doc=json.loads(out)
 assert killed and p.returncode==2 and len(doc["errors"])==1,(b,killed,p.returncode,doc)
 assert doc["summary"]["discovered_files"]==10000 and doc["summary"]["checked_files"]==9999 and doc["summary"]["failed_files"]==1
 assert not doc["violations"]
 print("SIGKILL recovery",b,doc["summary"],doc["errors"][0]["path"],flush=True)
ref=None
for b in ["A","T"]:
 r=sp.run([w/"bin"/b,"check","--output-format","json"],cwd=w/"budget-fixture",capture_output=True,timeout=30)
 if b=="A":ref=(r.returncode,r.stdout,r.stderr)
 else:assert ref==(r.returncode,r.stdout,r.stderr)
 print("JSON global budget",b,r.returncode,len(r.stdout),hashlib.sha256(r.stdout).hexdigest(),r.stderr.decode().strip())
