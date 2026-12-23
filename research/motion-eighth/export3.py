import numpy as np, export as E, attack as A
from attack import mk, x, y, W, H
R = np.random.default_rng(9).random((3000, 3000)); Q = np.random.default_rng(10).random((3000, 3000)) < .5
def at(v): return (y + int(round(v))) // 2, x // 2
def tri(i, lo, hi, step):
    n = (hi - lo) // step; j = i % (2 * n); return hi - step * (j if j <= n else 2 * n - j)
f = lambda i: 240 if (i // 3) % 2 else 224
def c(i):
    a = at(4 * i); return np.where(R[a] < .5, np.where(Q[a], 255, tri(i, 213, 255, 14)), 0)
E.SC.clear()
E.SC.update({
 'FLICKER C pan, half the dots': mk(c, True),
 'FLICKER D pan 1.5, 240 and 224': mk(lambda i: np.where(R[at(1.5 * i)] < .5, f(i), 0), True),
 'FLICKER E pan, steps of 7': mk(lambda i: np.where(R[at(4 * i)] < .3, tri(i, 227, 255, 7), 0), True),
 'FLICKER F pan, a third of the frame': mk(lambda i: np.where(R[at(4 * i)] < .5, np.where(x < W // 3, f(i), 240), 0), True),
})
for k in E.SC: print(E.one(k))
