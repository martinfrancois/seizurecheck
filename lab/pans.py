# pans.py: many pans over steady stripes, "<encoding>@<fps> pass <case>", the same list every time.
import random
r=random.Random(1077); out=[]
for w in (7,10):
    for f,v in ((60,42.2),(60,37.8),(60,62.4),(60,22.2)): out.append(f"none@{f} pass alias {v} {w} 20 60 10")
while len(out)<1500:
    f=r.choice((15,24,25,30,50,60)); v=round(r.uniform(2,70),1); w=r.choice((7,8,10,12)); k=r.random()
    case=(f"alias {v} {w} 20 {r.choice((25,30,60))} {r.choice((6,8,10,14,20))}" if k<.7 else f"random {v} {w} 20 {r.choice((25,60))}")
    out.append(f"{'x264-18' if r.random()<.15 else 'none'}@{f} pass {case}")
print("\n".join(out))
