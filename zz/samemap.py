"""samemap.py OLD NEW THREADS JOBS CLIP...: JSON and HTML of both programs, byte for byte apart from the version the program names (same number of places), under all six rule sets and each alone, in one pass and with memory for the parallel pass. JOBS comparisons at the same time."""
import concurrent.futures as cf, hashlib, itertools, os, subprocess, sys, tempfile, time
B="/work/target/zz/out/"
old,new,threads,jobs,*clips=sys.argv[1:]
def version(p): return subprocess.run([B+p,"--version"],capture_output=True).stdout.split()[1]
VERSION={p:version(p) for p in(old,new)}
SETS=[None,"itu-r-bt1702","ofcom","wcag-2-3-1","iso-9241-391","trace","nhk-jba"]
def one(program,clip,rules,memory,n):
    os.makedirs(n)
    o=["--threads",threads,"--memory",memory,"--json",n+"/r.json","--html",n+"/r.html"]+(["--rule-set",rules] if rules else [])
    p=subprocess.run([B+program,*o,clip],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
    if p.returncode not in(0,1): return p.returncode,p.stderr[-300:],0,[],()
    j,h=(open(f"{n}/r.{e}","rb").read() for e in("json","html"))
    v=VERSION[program]; seen=[x.count(v) for x in(j,h)]
    j,h=(x.replace(v,b"VERSION") for x in(j,h))
    return p.returncode,[hashlib.sha256(x).hexdigest() for x in(j,h)],j.count(b'"cell_pixels"'),seen,(j,h)
def where(x,y):
    n=next((i for i,(p,q) in enumerate(zip(x,y)) if p!=q),min(len(x),len(y)))
    return f"{len(x)} and {len(y)} bytes, first at {n}: {x[max(0,n-60):n+40]!r} / {y[max(0,n-60):n+40]!r}"
def pair(case):
    clip,rules,memory=case
    with tempfile.TemporaryDirectory(dir=".") as d: return case,one(old,clip,rules,memory,d+"/a"),one(new,clip,rules,memory,d+"/b")
bad=runs=maps=0; t=time.time()
with cf.ThreadPoolExecutor(int(jobs)) as pool:
    for case,a,b in pool.map(pair,itertools.product(clips,SETS,("3500MB","12000MB"))):
        runs+=1; maps+=a[2]
        if a[0] not in(0,1) or a!=b: bad+=1; print("DIFF",*case,a[:4],b[:4],*(where(x,y) for x,y in zip(a[4],b[4]) if x!=y),flush=True)
print("versions",VERSION,"places in the last pair",a[3],b[3]); print(f"RES {runs} comparisons, {bad} differ, {maps} maps in the old JSON, {time.time()-t:.0f} s")
