"""run.py count|time ofcom|all: every program of bin/ on the public clips, in turn, on this one runner."""
import collections, glob, hashlib, json, os, re, resource, statistics as st, subprocess, sys, time
what, rules, clip = sys.argv[1:]
# One thread groups the frames the same way each time. With several, a total varies by some 3%.

count_threads = 1 if what == "count1" else 24
S = [s for s in "base main c6f xkeep xbound xnomap xwin".split() if os.path.exists("bin/" + s)]
S += sorted(set(os.listdir("bin")) - set(S))
os.makedirs("out", exist_ok=True)
CLIPS = [clip]
def args(s, clip, threads, html):
    o = ["--memory-mb", "40000"] if s == "base" else ["--memory", "40GB"]
    if rules == "ofcom": o += ["--standard", "ofcom-annex-1"] if s == "base" else ["--rule-set", "ofcom"]
    # The baseline has no --no-html.
    o += ["--html", f"out/{s}.html"] if html or s == "base" else ["--no-html"]
    return ["bin/" + s, "--threads", str(threads), *o, "--json", f"out/{s}.json", clip]
def child(cmd, **k):
    """Runs cmd and gives its exit code, its own use of the machine and its error text."""
    with open("out/err", "wb") as e: p = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=e, **k)
    _, status, use = os.wait4(p.pid, 0); p.returncode = os.waitstatus_to_exitcode(status)
    return p.returncode, use, open("out/err", "rb").read()
def normal(b): return re.sub(rb'"tool_version": *"[^"]*"', b"", b)
if what == "same":
    # The reports of every program but the baseline, byte for byte, at several numbers of threads.
    bad = 0; S = [s for s in S if s not in ("base", "main")]
    for clip in sorted(c for c in os.listdir(".") if c.endswith((".mp4", ".mov", ".mpg", ".webm", ".mkv"))):
        rate = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate", "-of", "csv=p=0", clip], capture_output=True, text=True).stdout.strip()
        for threads in (1, 2, 4, 24):
            H = {}
            for s in S:
                code, _, err = child(args(s, clip, threads, True))
                H[s] = (code, *(hashlib.sha256(normal(open(f"out/{s}.{e}", "rb").read())).hexdigest()[:12] for e in ("json", "html"))) if code in (0, 1) else ("FAILED", code, err[-300:])
            differ = [s for s in S if H[s] != H["c6f"] or H[s][0] == "FAILED"]; bad += len(differ)
            print("SAME" if not differ else "DIFFERENT", rules, clip, rate, threads, "threads", H["c6f"], {s: H[s] for s in differ} or "", flush=True)
    sys.exit(bad > 0)
if what.startswith("count"):
    for clip in CLIPS:
        short = "cut-" + clip
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", clip, "-t", "3", "-map", "0:v:0", "-c", "copy", short], check=True)
        T = {}; F = collections.defaultdict(dict)
        jobs = []
        for s in S:
            for g in glob.glob(f"out/cg-{s}*"): os.remove(g)
        def go(s):
            log = f"out/{s}.log"
            return subprocess.Popen(["valgrind", "--tool=callgrind", "--separate-threads=yes", f"--callgrind-out-file=out/cg-{s}", *args(s, short, count_threads, False)], env={**os.environ, "LD_PRELOAD": "./nomallopt.so"}, stdout=subprocess.DEVNULL, stderr=open(log, "w"))
        todo = list(S); live = {}
        width = 2 if rules == "all" else 3
        while todo or live:
            while todo and len(live) < width: s = todo.pop(0); live[s] = go(s)
            for s, p in list(live.items()):
                if p.poll() is not None: print(s, "exit", p.returncode, flush=True); del live[s]
            time.sleep(1)
        for s in S:
            per = {}
            for g in glob.glob(f"out/cg-{s}*"):
                names = {}; fn = None; skip = False; n = 0
                for l in open(g, errors="replace"):
                    c = l[0]
                    if l.startswith("fn="):
                        m = re.match(r"fn=\((\d+)\)(?: (.*))?", l)
                        if m[2]: names[m[1]] = m[2].strip()
                        fn = re.sub(r"'\d+$", "", names[m[1]]); fn = re.sub(r"\{closure#\d+\}", "{closure}", fn)
                    elif l.startswith(("cfn=", "cfni=")):
                        m = re.match(r"cfni?=\((\d+)\)(?: (.*))?", l)
                        if m[2]: names[m[1]] = m[2].strip()
                    elif l.startswith("calls="): skip = True
                    elif c in "0123456789+-*":
                        if skip: skip = False; continue
                        q = l.split()
                        if len(q) > 1 and fn: F[s][fn] = F[s].get(fn, 0) + int(q[1]); n += int(q[1])
                per[g] = n
                os.remove(g)
            T[s] = (sum(per.values()), max(per.values(), default=0))
        print(f"== {clip}, first 3 s, {rules}, {count_threads} threads: M instructions, all threads and the busiest")
        for s in S: print(f"{s:8} {T[s][0]/1e6:10.0f} {T[s][1]/1e6:9.0f}")
        ks = set().union(*(F[s] for s in S)); 
        def spread(k): v = [F[s].get(k, 0) for s in S]; return max(v) - min(v)
        print(" ".join(f"{s:>8}" for s in S))
        for k in sorted(ks, key=spread, reverse=True)[:60]: print(" ".join(f"{F[s].get(k,0)/1e6:8.0f}" for s in S), k.replace("seizurecheck_", "")[:150])
        sys.stdout.flush()
else:
    for clip in CLIPS:
        for threads in (4, 24, 1) if rules == "ofcom" else (4, 24):
            R = {s: [] for s in S}; H = {}
            def run(s):
                t = time.monotonic(); code, u, err = child(args(s, clip, threads, True)); w = time.monotonic() - t
                if code not in (0, 1): print("FAILED", s, code, err[-600:]); return None
                H[s] = (code, *(hashlib.sha256(normal(open(f"out/{s}.{e}", "rb").read())).hexdigest()[:12] for e in ("json", "html")))
                return (w, u.ru_utime, u.ru_stime, u.ru_minflt / 1e3, u.ru_nvcsw / 1e3, u.ru_nivcsw / 1e3, u.ru_maxrss / 1024)
            t = time.monotonic(); i = 0
            while time.monotonic() - t < 60 or i % len(S): run(S[i % len(S)]); i += 1
            for i in range(7 if rules == "ofcom" else 5):
                for s in S if i % 2 else S[::-1]:
                    r = run(s)
                    if r: R[s].append(r)
            print(f"== {clip}, {rules}, {threads} threads: median time, user, kernel, faults k, waits k, forced k, peak MiB; cpu against c6f pair by pair; exit, json, html")
            for s in S:
                if not R[s]: print(s, "no run"); continue
                m = [st.median(x[k] for x in R[s]) for k in range(7)]
                q = [100 * (x[1] + x[2]) / (y[1] + y[2]) for x, y in zip(R[s], R["c6f"])]
                print(f"{s:8}" + "".join(f"{v:9.2f}" for v in m) + f"  {st.median(q):6.1f}% ({min(q):.1f}-{max(q):.1f}) ", *H[s])
            sys.stdout.flush()
