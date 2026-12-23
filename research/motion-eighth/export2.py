import numpy as np, export as E
from attack import mk, x, y
R = np.random.default_rng(9).random((3000, 3000))
def d(i, v, p): return R[(y + v * i) // 2, x // 2] < p
def tri(i, lo, hi, step):
    n = (hi - lo) // step; j = i % (2 * n); return hi - step * (j if j <= n else 2 * n - j)
E.SC.clear()
E.SC.update({
 'FLICKER A pan, 240 and 224': mk(lambda i: np.where(d(i, 4, .5), 240 if (i // 3) % 2 else 224, 0), True),
 'FLICKER A still, 240 and 224': mk(lambda i: np.where(d(i, 0, .5), 240 if (i // 3) % 2 else 224, 0), True),
 'FLICKER B pan, 255 to 213 in steps': mk(lambda i: np.where(d(i, 4, .3), tri(i, 213, 255, 14), 0), True),
 'FLICKER B still, 255 to 213 in steps': mk(lambda i: np.where(d(i, 0, .3), tri(i, 213, 255, 14), 0), True),
})
for k in E.SC: print(E.one(k))
