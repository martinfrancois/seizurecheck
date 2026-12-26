# pans2.py: pans over steady stripes whose period is not a whole number of pixels, near one to three periods a frame.
import random
r=random.Random(2077); out=["none@60 pass alias 24.6 14.1 23.5 25 8","none@50 pass alias 25.6 17.1 24.5 25 8"]
while len(out)<960:
    p=round(r.uniform(18,40),1); w=round(p*r.uniform(.35,.7),1)
    if w<7: continue
    v=round(p*r.choice((1,1,1,2,3))+r.uniform(-4,4),1); f=r.choice((24,25,30,50,60))
    case=f"alias {v} {w} {p} {r.choice((20,25,30,60))} {r.choice((6,8,10,12))}" if r.random()<.85 else f"random {v} {w} {p} {r.choice((25,60))}"
    out.append(f"{'x264-18' if r.random()<.15 else 'none'}@{f} pass {case}")
print("\n".join(out))
