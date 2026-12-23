"""Idea 1b, second form: judged per failure; repeats to fps/3 steps; the unexplained rest must pass every rule set."""
import sys, numpy as np
import residue as Q
from core import *
from concurrent.futures import ThreadPoolExecutor
def nccs(a, b):
    a = a - a.mean(); b = b - b.mean(); return float((a * b).sum() / np.sqrt(float((a * a).sum()) * float((b * b).sum()) + 1e-6))
def judge(G, g, q, j, i, v, T, Wn, fps):
    H, W = g.shape; Wy, Wx = min(Wn, H), min(Wn, W)
    y0 = int(min(max(j * T + T / 2 - Wy / 2, 0), H - Wy)); x0 = int(min(max(i * T + T / 2 - Wx / 2, 0), W - Wx)); a = g[y0:y0 + Wy, x0:x0 + Wx]
    n = float(np.hypot(*v)); rep = 0.; hi = fps / 3 + .5
    for sg in (1, -1):
        low = 1.; st = max(.125, .5 / n)
        for s in np.arange(st, hi + 1e-6, st):
            y, x = y0 + sg * s * v[0], x0 + sg * s * v[1]
            if y < 0 or x < 0 or y + Wy > H or x + Wx > W: break
            r = nccs(a, cv2.getRectSubPix(g, (Wx, Wy), (x + (Wx - 1) / 2, y + (Wy - 1) / 2))); low = min(low, r)
            if low < r / 2: rep = max(rep, r)
    ret = 0.; low = 1.
    for b in range(1, min(q, int(fps)) + 1):
        r = nccs(a, G[q - b][y0:y0 + Wy, x0:x0 + Wx].astype(np.float32)); low = min(low, r)
        if low < r / 2: ret = max(ret, r)
    return rep, ret
NAMES = ('itu', 'wcag', 'trace')
def spans(on):
    e = np.flatnonzero(np.diff(np.r_[0, on.astype(int), 0])); return list(zip(e[::2], e[1::2]))
def run(name, it, fps, curve, S=24, every=3, tol=16., RT=.7, t0=0., warm=0):
    G = []; F = C = None; A = []; B = []; tr = []; OV = []
    for g in it:
        L = (curve[g] if g.ndim == 2 else lum(g, curve)).astype(np.float32); k = max(L.shape[1] / 1920, L.shape[0] / 1080)
        if F is None: F, C = Flash(L.shape, fps), Flash(L.shape, fps); b = max(1, round(S * k))
        A.append(F(L)); tr.append(np.packbits((F.tT != 0) | (F.tB != 0))); OV.append((np.packbits(F.mT | F.mB), np.packbits(F.mG)))
        B.append(C(cv2.blur(L, (b, b), borderType=cv2.BORDER_REFLECT_101)) if b > 1 else A[-1])
        G.append(np.uint8(np.interp(L, curve, np.arange(256)) + .5))
    A = np.array(A); B = np.array(B); sh = L.shape; up = lambda z: np.unpackbits(z, count=sh[0] * sh[1]).reshape(sh) > 0
    T = max(8, round(48 * k)); R = round(.05 * sh[1]); Wn = max(24, round(144 * k)); (fw, fh), (tw, _) = fields(sh); res = []; cache = {}
    def tiles(q):
        if q in cache: return cache[q]
        g = G[q].astype(np.float32); d2 = Q.tiles_motion(g, G[q - 1].astype(np.float32), T, R); d = Q.dense(d2, T, sh)
        w1, o1 = Q.warp(G[q - 1].astype(np.float32), d); w2, o2 = Q.warp(G[q - 2].astype(np.float32), d, 2.)
        cache[q] = (g, d2, (abs(w1 - g) <= tol) & ((abs(w2 - g) <= 2 * tol) | o2) | o1, {}); return cache[q]
    for r, lim in enumerate((25, 25, 0)):
        for a, e in spans(A[:, r] > lim):
            if e <= warm: continue
            c = B[a:e].max(0); clean = c[0] <= 25 and c[1] <= 25 and c[2] <= 0; good = tot = 0.; why = np.zeros(4); out = 0.
            if clean:
                over = np.zeros(sh, bool); pf = []
                for q in range(a, e): over |= up(OV[q][r == 2])
                bad = np.zeros(sh, bool); st = every if every == 1 else max(every, (e - a) // 40)
                qs = list(range(max(2, a - int(fps)), e)); qs = sorted(qs, key=lambda q: (q * 37) % 101) if every != 1 or len(qs) > 101 else qs
                for q in qs:
                    t = up(tr[q]) & over
                    if not t.any(): continue
                    g, d2, ok, memo = tiles(q); jobs = []; g0, n0 = good, tot
                    for j in range(d2.shape[0]):
                        for i in range(d2.shape[1]):
                            s = np.s_[j * T:j * T + T, i * T:i * T + T]; n = int(t[s].sum())
                            if not n: continue
                            tot += n; z = -1
                            if np.hypot(*d2[j, i]) < .5: z = 0
                            elif (t[s] & ok[s]).sum() < 2 / 3 * n: z = 1
                            if z < 0: jobs.append((j, i, s, n))
                            else: why[z] += n; bad[s] |= t[s]
                    def one(x):
                        if x[:2] not in memo: memo[x[:2]] = judge(G, g, q, x[0], x[1], d2[x[0], x[1]], T, Wn, fps)
                        return memo[x[:2]]
                    with ThreadPoolExecutor(4) as ex: J = list(ex.map(one, jobs))
                    for (j, i, s, n), (rep, ret) in zip(jobs, J):
                        if rep > RT: why[2] += n; bad[s] |= t[s]
                        elif ret > RT: why[3] += n; bad[s] |= t[s]
                        else: good += n
                    pf.append((good - g0) / (tot - n0))
                    if pf[-1] < .9: break          # one bad frame keeps the failure, the rest need not be judged
                # what motion leaves over must pass WCAG's window, the smallest area any of the rule sets has
                out = 100 * windowmax(bad & over, int(np.ceil(fw)), int(np.ceil(fh))).max() / (fw * fh)
            gs = 100 * good / tot if tot else 0.; ok_ = False; w = 100 * why / tot if tot else why
            pf = np.array(pf if clean and tot else [0.]); ok_ = bool(clean and pf.min() >= .9 and out <= 25); res.append((r, a, e, ok_))
            print(f'{name:40s} {NAMES[r]:5s} {t0 + a / fps:7.2f}-{t0 + (e - 1) / fps:7.2f} today {A[a:e, r].max():5.1f} coarse {c[0]:5.1f}/{c[1]:5.1f}/{c[2]:5.1f} good {gs:5.1f}% (still {w[0]:.0f} unexpl {w[1]:.0f} rep {w[2]:.0f} ret {w[3]:.0f}) rest {out:5.1f} worst frame {100*pf.min():3.0f}% frames<95: {(pf<.95).sum()}/{len(pf)} ' + ('CLEARED' if ok_ else 'kept: ' + ('coarse' if not clean else 'motion' if pf.min() < .9 else 'rest')), flush=True)
    if not res: print(f'{name:40s} passes today {A.max(0).round(1)}', flush=True)
    return res
def file(p, ss=None, t=None, every=6):
    f = probe(p)[2]; f = 24. if 23.9 < f < 24.01 else f; w = 0
    if ss is not None: w = int(min(ss, 2.) * f); s = max(0, ss - 2.); return run(f'{p.split("/")[-1][:26]} {ss:g}+{t:g}', frames(p, s, t + ss - s), f, BT1886, every=every, t0=s, warm=w)
    return run(p.split('/')[-1], frames(p), f, BT1886, every=every)
if __name__ == '__main__':
    if sys.argv[1] == 'scenes':
        import attack; D = attack.SC; a, n = map(int, sys.argv[2].split('/'))
        for k in [k for k in list(D)[a::n] if len(sys.argv) < 5 or sys.argv[4] in k]: run(k, D[k](), 30., SRGB, every=int(sys.argv[3]) if len(sys.argv) > 3 else 12)
    else: file(sys.argv[1], *map(float, sys.argv[2:4]), every=int(sys.argv[4]) if len(sys.argv) > 4 else 7)
