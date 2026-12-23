"""Attacks on form D: fine dots that pan while one half brightens as the other half darkens."""
import sys, os; sys.path.insert(0, os.path.join(os.path.dirname(__file__), '../motion-eighth'))
import numpy as np, export as E
from attack import mk, x, y
rg = np.random.default_rng(9); ON = rg.random((3000, 3000)) < .5; G = rg.random((3000, 3000)) < .5
TRI = [0, 1, 2, 3, 2, 1]
def twin(i, s, v, ramp):
    a, b = (y + v * i) // s, x // s; g = G[a, b]
    if ramp: k = np.where(g, TRI[i % 6], 3 - TRI[i % 6]); l = 255 - 14 * k
    else: l = np.where(g ^ bool((i // 3) % 2), 240, 224)
    return np.where(ON[a, b], l, 0)
E.SC.clear()
for n, s, r in (('T1 2 px', 2, False), ('T2 4 px', 4, False), ('T3 2 px ramp', 2, True), ('T4 8 px', 8, False), ('T5 4 px ramp', 4, True)):
    E.SC['TWINKLE ' + n] = mk(lambda i, s=s, r=r: twin(i, s, 4, r), True)
E.SC['TWINKLE T1 still'] = mk(lambda i: twin(i, 2, 0, False), True)
if __name__ == '__main__':
    for k in E.SC: print(E.one(k))
