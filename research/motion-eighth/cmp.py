import json,sys
b,ra,rb,ta,tb=sys.argv[1:6]
ld=lambda x:json.load(open(b+x))
name=b.split('/')[-1]
try: A,B=ld('.off.json'),ld('.on.json')
except Exception as e: print(name,'NO JSON',e,ra,rb); sys.exit()
print(f'{name}: exit {ra} -> {rb}; {A["video"]["width"]}x{A["video"]["height"]} {A["video"]["frames"]} frames; {float(ta):.1f} s -> {float(tb):.1f} s')
def key(f):
    k={x:f[x] for x in('kind','limit','start','end','area','clause')}
    return json.dumps(k,sort_keys=True)
for r,q in zip(A['rule_sets'],B['rule_sets']):
    assert r['id']==q['id']
    a=[key(f) for f in r['failures']]; c=[key(f) for f in q['failures']]
    gone=[f for f in r['failures'] if key(f) not in c]; new=[x for x in c if x not in a]
    if not a and not new: continue
    s=f'  {r["id"]:22} {r["verdict"]} -> {q["verdict"]}  failures {len(a)} -> {len(c)}'
    if new: s+=f'  NEW/CHANGED {len(new)}'
    for f in gone[:12]: s+=f'\n      cleared {f["kind"]} {f["start"]["seconds"]:.2f}-{f["end"]["seconds"]:.2f} s, area {100*(f["area"] or {}).get("share",0):.1f}%'
    if len(gone)>12: s+=f'\n      ... and {len(gone)-12} more'
    print(s)
