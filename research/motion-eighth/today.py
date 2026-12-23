import sys, time, numpy as np
from core import *
def spans(v, lim, fps, t0):
    o = []; on = np.array(v) > lim; i = 0
    while i < len(on):
        if on[i]:
            j = i
            while j + 1 < len(on) and on[j + 1]: j += 1
            o.append(f'{t0 + i / fps:.2f}-{t0 + j / fps:.2f}'); i = j + 1
        else: i += 1
    return ' '.join(o[:6]) + (' ...' if len(o) > 6 else '')
if __name__ == '__main__':
    p, t0 = sys.argv[1], float(sys.argv[2]) if len(sys.argv) > 2 else 0.
    w, h, f, _ = probe(p); f = 24. if 23.9 < f < 24.01 else f; A = []; F = None; T = time.time()
    for r in frames(p):
        L = lum(r); F = F or Flash(L.shape, f); A.append(F(L))
    A = np.array(A); m = A.max(0)
    print(f'{p.split("/")[-1]:42s} n={len(A)} ITU {m[0]:5.1f} [{spans(A[:,0],25,f,t0)}] WCAG {m[1]:5.1f} [{spans(A[:,1],25,f,t0)}] Trace {m[2]:5.1f} [{spans(A[:,2],0,f,t0)}] {time.time()-T:.0f}s')
