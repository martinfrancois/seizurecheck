import sys, collections
rows=[l.rstrip('\n').split('\t') for l in open(sys.argv[1])]
skipped=collections.Counter(r[4] for r in rows if r[3]=='skipped')
data=[r for r in rows if r[3]!='skipped' and len(r)>=10]
print('analyses x rule sets:',len(data),' skipped analyses:',dict(skipped))
def v(x): return x.split('[')[0]
def kinds(x): return set(k for k in x.split('[',1)[1].rstrip(']').split(',') if k) if '[' in x else set()
stat=collections.defaultdict(collections.Counter)
examples=collections.defaultdict(list)
for r in data:
    name,size,count,rid,_,fr,af,_,bf,bd=r[:10]
    for variant,woven,fields in (('A',fr,af),('B',bf,bd)):
        if fields.startswith('error') or woven.startswith('error') or not fields or not woven:
            stat[(variant,rid)]['error']+=1; continue
        wv,fv=v(woven),v(fields)
        stat[(variant,rid)][f'{wv}/{fv}']+=1
        if wv=='fail' and fv=='pass':
            examples[(variant,rid)].append((name,size,count,woven,fields))
        if wv=='fail' and fv=='fail' and not kinds(woven)<=kinds(fields):
            stat[(variant,rid)]['fail/fail, kind only in frames']+=1
            examples[(variant,rid,'kind')].append((name,size,count,woven,fields))
for key in sorted(stat):
    print(key, dict(stat[key]))
for key in sorted(examples, key=str):
    print('==',key,len(examples[key]))
    for e in examples[key][:8]: print('   ',e)
