# pans3.py: pans over steady stripes in groups of equal ones, near one to three periods a frame.
import random
r=random.Random(3077); out=["none@60 pass group 22.2 14 20 10 195","none@60 pass group 17.8 12 20 15 195","none@50 pass group 22.2 14 20 10 195","none@60 pass group 22.2 14 20 10 240","none@60 pass group 42.4 14 20 10 195"]
while len(out)<720:
    p=r.randrange(16,41); w=round(p*r.uniform(.35,.7))
    if w<7: continue
    v=round(p*r.choice((1,1,1,2,3))+r.uniform(-4.5,4.5),1); f=r.choice((24,25,30,50,60))
    out.append(f"{'x264-18' if r.random()<.15 else 'none'}@{f} pass group {v} {w} {p} {r.choice((2,3,4,5,8,10,15,20))} {r.choice((195,195,225,240))}")
print("\n".join(out))
