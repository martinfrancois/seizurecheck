import numpy as np, export as E
from attack import mk, x, y, lit, crawl
from export3 import R, tri
def g(i, v, around, one=True, two=True):
    p = (x >= 288) & (x < 480) & (y >= 384) & (y < 576); q = (x >= 480) & (x < 624) & (y >= 384) & (y < 528)
    out = np.where(crawl(i), 255, 0) if around else np.zeros(x.shape, int)
    s = np.where(R[(y + v * i) // 2, x // 2] < .5, 240 if (i // 3) % 2 else 224, 0)
    l = 255 * (lit(x, y, 4, 2, (i // 2) % 2) | lit(x + 4, y, 4, 2, (i // 2) % 2))
    return np.where(p, s if one else 0, np.where(q, l if two else 0, out))
E.SC.clear()
E.SC.update({'SPLIT G3 crawl, both patches': mk(lambda i: g(i, 4, True), True), 'SPLIT G3 control still': mk(lambda i: g(i, 0, False), True),
 'SPLIT G3 control dots only': mk(lambda i: g(i, 0, False, True, False), True), 'SPLIT G3 control lights only': mk(lambda i: g(i, 0, False, False, True), True)})
if __name__ == '__main__':
    for k in E.SC: print(E.one(k))
