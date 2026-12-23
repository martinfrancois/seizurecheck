import sys, numpy as np
from core import *
p = sys.argv[1]; S = [0, 12, 16, 24, 32, 48, 64, 96, 128]
_, _, f, _ = probe(p); f = 24. if 23.9 < f < 24.01 else f; F = None; R = []
for r in frames(p):
    L = lum(r); k = max(L.shape[1] / 1920, L.shape[0] / 1080)
    if F is None: F = [Flash(L.shape, f) for _ in S]
    row = []
    for s, q in zip(S, F):
        b = max(1, round(s * k)); row.append(q(cv2.blur(L, (b, b), borderType=cv2.BORDER_REFLECT_101) if s else L))
    R.append(row)
m = np.array(R).max(0)
print(f'{p.split("/")[-1]:14s}' + 'S     ' + ''.join(f'{s:7d}' for s in S) + ''.join(f'\n{"":14s}{n:6s}' + ''.join(f'{v:7.1f}' for v in m[:, i]) for i, n in enumerate(('ITU', 'WCAG', 'Trace'))), flush=True)
