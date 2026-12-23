"""The same attack with every pair of dots balanced exactly."""
import scenes9 as Z, export as E
from attack import mk, x, y
import numpy as np
def pair(i, s, v, ramp):
    a, b = (y + v * i) // s, x // s; g = (a + b) % 2 == 0
    if ramp: k = np.where(g, Z.TRI[i % 6], 3 - Z.TRI[i % 6]); l = 255 - 14 * k
    else: l = np.where(g ^ bool((i // 3) % 2), 240, 224)
    return np.where(Z.ON[a, b // 2], l, 0)
E.SC.clear()
for n, s, r in (('T6 pairs 2 px', 2, False), ('T7 pairs 2 px ramp', 2, True), ('T8 pairs 3 px', 3, False)): E.SC['TWINKLE ' + n] = mk(lambda i, s=s, r=r: pair(i, s, 4, r), True)
if __name__ == '__main__':
    for k in E.SC: print(E.one(k))
