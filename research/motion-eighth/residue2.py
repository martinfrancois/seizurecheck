"""Idea 2: share of the failing pixels' transitions that no backward and forward checked tile motion explains."""
import sys, numpy as np
from core import *
from concurrent.futures import ThreadPoolExecutor
LUM_TOL = float(sys.argv[5])  # code values, as in attempts 5 and 6
def tiles_motion(c, p, T, R):
    """Per tile the best shift d with c(x) = p(x + d), zero preferred on a tie, to a quarter pixel."""
    H, W = c.shape; ny, nx = -(-H // T), -(-W // T); M = 4
    P = cv2.copyMakeBorder(p, R + M + 1, R + M + 1, R + M + 1, R + M + 1, cv2.BORDER_REPLICATE)
    out = np.zeros((ny, nx, 2), np.float32)
    def one(k):
        j, i = divmod(k, nx); y0, x0 = max(0, j * T - M), max(0, i * T - M); y1, x1 = min(H, j * T + T + M), min(W, i * T + T + M)
        t = c[y0:y1, x0:x1]; h, w = t.shape; o = R + M + 1
        s = P[y0 + o - R:y1 + o + R, x0 + o - R:x1 + o + R]
        e = cv2.matchTemplate(s, t, cv2.TM_SQDIFF) / (h * w); z = e[R, R]; q = np.unravel_index(e.argmin(), e.shape)
        if z <= e[q] + 1: return
        dy, dx = q[0] - R, q[1] - R; best = (e[q], dy, dx)
        for fy in np.arange(-.75, .76, .25):
            for fx in np.arange(-.75, .76, .25):
                if fy == 0 and fx == 0: continue
                g = cv2.getRectSubPix(P, (w, h), (x0 + o + dx + fx + (w - 1) / 2, y0 + o + dy + fy + (h - 1) / 2))
                v = float(((g - t) ** 2).mean())
                if v < best[0]: best = (v, dy + fy, dx + fx)
        out[j, i] = best[1:]
    with ThreadPoolExecutor(4) as ex: list(ex.map(one, range(ny * nx)))
    return out
def dense(m, T, shape): return np.repeat(np.repeat(m, T, 0), T, 1)[:shape[0], :shape[1]]
def warp(p, d, k=1.):
    H, W = p.shape; yy, xx = np.mgrid[0:H, 0:W].astype(np.float32); X = xx + k * d[..., 1]; Y = yy + k * d[..., 0]
    o = cv2.remap(p, X, Y, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
    return o, (X < 0) | (Y < 0) | (X > W - 1) | (Y > H - 1)
if __name__ == '__main__':
    p = sys.argv[1]; a, b = float(sys.argv[2]), float(sys.argv[3]); T = int(sys.argv[4])
    ww, hh, f, _ = probe(p); f = 24. if 23.9 < f < 24.01 else f; R = round(.05 * ww)
    fr = [x.copy() for x in frames(p, a - 1.2 if a > 1.2 else 0, b - a + 1.2)]; Ls = [lum(x) for x in fr]
    G = [np.interp(L, BT1886, np.arange(256)).astype(np.float32) for L in Ls]
    F = Flash(Ls[0].shape, f); tr = []; over = np.zeros(Ls[0].shape, bool); area = 0
    for L in Ls:
        r = F(L); tr.append(np.where(F.tT != 0, F.tT, F.tB)); area = max(area, r[0]); over |= F.mT | F.mB
    n = u = out = 0; still = 0; S = []; mv = []
    for k in range(2, len(G)):
        t = (tr[k] != 0) & over
        if not t.any(): continue
        d = dense(tiles_motion(G[k], G[k - 1], T, R), T, G[k].shape)
        w1, o1 = warp(G[k - 1], d); w2, o2 = warp(G[k - 2], d, 2.)
        ok = (abs(w1 - G[k]) <= LUM_TOL) & (abs(w2 - G[k]) <= 2 * LUM_TOL) & (abs(d).max(2) > 0)
        nt = int(t.sum()); bad = int((t & ~ok & ~o1).sum()); n += nt; u += bad; out += int((t & o1).sum()); S.append(bad / nt)
        mv.append(np.median(d[t], 0))
    mv = np.array(mv)
    print(f'{p.split("/")[-1]:40s} {a}-{b} area {area:5.1f}  transitions {n:9d}  unexplained {100*u/max(n,1):5.1f}%  from outside {100*out/max(n,1):4.1f}%  per frame min/med/max {100*min(S):.0f}/{100*np.median(S):.0f}/{100*max(S):.0f}  median shift y {np.median(mv[:,0]):.2f} x {np.median(mv[:,1]):.2f}', flush=True)
