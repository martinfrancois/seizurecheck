"""Both programs with 12 threads and the four pattern rule sets, and Ofcom alone, over the public footage."""
import json, os, resource, subprocess, sys, time
folder = sys.argv[1]
files = sorted((f for f in os.listdir(folder) if f.rsplit(".", 1)[-1] in ("mp4", "mov", "webm", "mkv", "ogv", "gif")),
               key=lambda f: os.path.getsize(os.path.join(folder, f)))
different = 0
print(len(files), "files", flush=True)
for name in files:
    for sets in ("ofcom,itu-r-bt1702,iso-9241-391,nhk-jba", "ofcom"):
        got = []
        for program in ("v070", "repaired"):
            start = time.time()
            run = subprocess.run([f"zz/{program}", "--threads", "12", "--memory", "40000MB", "--rule-set", sets, "--no-html", "--json", "-",
                                  os.path.join(folder, name)], capture_output=True, text=True)
            lines = sorted({l for l in run.stderr.splitlines() if l.startswith("ZZ")})
            got.append((run.returncode, run.stdout))
            print(f"{name} {sets.count(',') + 1} {program}: exit {run.returncode}, {time.time() - start:.0f} s, highest peak so far {resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss // 1024} MB", *lines,
                  *( [run.stderr[-300:]] if run.returncode not in (0, 1) else []), sep="\n    ", flush=True)
        if got[0] != got[1]:
            different += 1
            print("DIFFERENT", name, sets, flush=True)
            try:
                for a, b in zip(*(json.loads(g[1])["rule_sets"] for g in got)):
                    if a != b:
                        print("   ", a.get("id"), a["verdict"], len(a["failures"]), "->", b["verdict"], len(b["failures"]), flush=True)
            except ValueError as error:
                print("    no report:", error)
print("different:", different)
