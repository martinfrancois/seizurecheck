"""Idea 3: does the (low-passed) picture repeat along the motion? Zero-mean normalised correlation of a window with
itself 1.5 to 5 steps along the tile's motion, counted only after the correlation has dipped by half."""
import sys, numpy as np
import residue as Q
from core import *
def score(g, d, T, Wn, lo=1.5, hi=5.):
    """Per tile: highest correlation at lo..hi steps that follows a dip below half of it, either way along the motion."""
    H, W = g.shape; ny, nx = d.shape[:2]; out = np.zeros((ny, nx), np.float32)
    pad = 400; P = cv2.copyMakeBorder(g, pad, pad, pad, pad, cv2.BORDER_CONSTANT, value=float('nan'))
    for j in range(ny):
        for i in range(nx):
            v = d[j, i]; n = float(np.hypot(*v))
            if n < 1: continue
            cy, cx = min(H - 1, j * T + T / 2), min(W - 1, i * T + T / 2)
            y0, x0 = int(min(max(cy - Wn / 2, 0), H - Wn)), int(min(max(cx - Wn / 2, 0), W - Wn))
            a = g[y0:y0 + Wn, x0:x0 + Wn]; a = a - a.mean(); na = float((a * a).sum())
            if na < 25. * Wn * Wn: continue        # flatter than 5 code values rms: nothing that could repeat
            best = 0.
            for sg in (1, -1):
                low = 1.; st = max(.25, 1. / n)
                for s in np.arange(st, hi + 1e-6, st):
                    y, x = pad + y0 + int(round(sg * s * v[0])), pad + x0 + int(round(sg * s * v[1]))
                    if y < 0 or x < 0 or y + Wn > P.shape[0] or x + Wn > P.shape[1]: break
                    b = P[y:y + Wn, x:x + Wn]
                    if not np.isfinite(b[0, 0] + b[-1, -1] + b[0, -1] + b[-1, 0]): break
                    b = b - b.mean(); r = float((a * b).sum() / np.sqrt(na * float((b * b).sum()) + 1e-6)); low = min(low, r)
                    if s >= lo and low < r / 2: best = max(best, r)
            out[j, i] = best
    return out
if __name__ == '__main__':
    p = sys.argv[1]; a, b = float(sys.argv[2]), float(sys.argv[3]); T = 32
    ww, hh, f, _ = probe(p); f = 24. if 23.9 < f < 24.01 else f; R = round(.05 * ww); k = max(ww / 1920, hh / 1080)
    Ls = [lum(x) for x in frames(p, max(0, a - 1.2), b - a + 1.2)]
    G = [np.interp(L, BT1886, np.arange(256)).astype(np.float32) for L in Ls]
    F = Flash(Ls[0].shape, f); tr = []; over = np.zeros(Ls[0].shape, bool)
    for L in Ls: F(L); tr.append(np.where(F.tT != 0, F.tT, F.tB)); over |= F.mT | F.mB
    print(f'{p.split("/")[-1]} {a}-{b}')
    acc = {}
    for q in range(2, len(G), 3):
        t = (tr[q] != 0) & over
        if t.sum() < 2000: continue
        d = Q.tiles_motion(G[q], G[q - 1], T, R); w = cv2.copyMakeBorder(t.astype(np.float32), 0, -t.shape[0] % T, 0, -t.shape[1] % T, cv2.BORDER_CONSTANT)
        n = w.reshape(w.shape[0] // T, T, w.shape[1] // T, T).sum((1, 3))
        for lp in (0, 8, 16):
            g = cv2.blur(G[q], (max(1, round(lp * k)),) * 2) if lp else G[q]
            for Wn in (96, 160):
                acc.setdefault((lp, Wn), []).append((score(g, d, T, Wn), n))
    for (lp, Wn), v in acc.items():
        s = np.concatenate([x[0].ravel() for x in v]); n = np.concatenate([x[1].ravel() for x in v])
        print(f'  low pass {lp:2d} window {Wn:3d}  share of failing transitions in tiles repeating at r>' + '  '.join(f'{r}: {100*n[s>r].sum()/n.sum():4.0f}%' for r in (.3, .4, .5, .6, .7)), flush=True)
