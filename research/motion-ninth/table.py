"""table.py DIR A B: which failures of mode A are absent in mode B, per file and rule set."""
import json, sys, glob, os
d, a, b = sys.argv[1:4]
def key(f): return json.dumps({x: f.get(x) for x in ('kind', 'limit', 'start', 'end', 'area', 'clause')}, sort_keys=True)
for p in sorted(glob.glob(f'{d}/*.{a}.json')):
    n = p[:-len(a) - 6]; q = f'{n}.{b}.json'
    if not os.path.exists(q): print(os.path.basename(n), 'NO', b); continue
    A, B = json.load(open(p)), json.load(open(q)); out = []
    for r, s in zip(A['rule_sets'], B['rule_sets']):
        x, y = [key(f) for f in r['failures']], [key(f) for f in s['failures']]
        if not x and not y: continue
        out.append(f'{r["id"]} {len(x)}->{len(y)}' + (' CLEARS' if x and not y else '') + (' NEW' if set(y) - set(x) else ''))
    print(os.path.basename(n), '|', '; '.join(out) or 'passes')
