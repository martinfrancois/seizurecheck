"""Fine flashing at 1920x1080 (shown on a 960x1080 half to save time; widths scale is kept by the height)."""
import numpy as np
from scenes import rnd, lit, RB
W, H, N = 960, 1080, 36; x, y = np.meshgrid(np.arange(W), np.arange(H))
rg = np.random.default_rng(5); LET = rg.random((3000, W // 2 + 1)) > .5; TEX = rg.random((3000, 3000)) > .5
def crawl(i, v=4, lh=12, tex=LET): yy = y + int(round(v * i)); return tex[yy // 2, x // 2] & (yy % lh < lh * 2 // 3)
def dots(i, v, s=2): return TEX[(y + v * i) // s, x // s]
def mk(f, code=False): return lambda: (np.uint8(f(i)) if code else np.uint8(255 * f(i)) for i in range(N))
SC = {
 'HARMLESS crawl 4 px a frame': mk(crawl), 'HARMLESS crawl 3 px a frame': mk(lambda i: crawl(i, 3)), 'HARMLESS dots 2 px pan 4': mk(lambda i: dots(i, 4)),
 'lights 4 px, 2 groups': mk(lambda i: lit(x, y, 4, 2, (i // 2) % 2)), 'lights 4 px, 3 groups': mk(lambda i: lit(x, y, 4, 3, i % 3)),
 'lights 3 px drift': mk(lambda i: lit(x + i // 2, y + i // 2, 3, 2, (i // 2) % 2)),
 'chaser rows 3 px, 3 groups': mk(lambda i: (y // 3) % 3 == i % 3), 'chaser rows 2 px, 5 groups': mk(lambda i: (y // 2) % 5 == i % 5),
 'chaser rows 2 px, 7 groups': mk(lambda i: (y // 2) % 7 == i % 7), 'chaser rows 2 px, 8 groups, 4 lit': mk(lambda i: (y // 2 - i) % 8 < 4),
 'chaser rising bars 2 px, 3 groups': mk(lambda i: np.where((y // 2) % 3 == i % 3, RB[(y // 2) % 12], 0), True),
 'chaser of random letters, 3 groups': mk(lambda i: LET[y // 4, x // 2] & ((y // 4) % 3 == i % 3)),
 'chaser of random letters, 5 groups': mk(lambda i: LET[y // 2, x // 2] & ((y // 2) % 5 == i % 5)),
 'noise 1 px': mk(lambda i: rnd(i, 1, W, H)), 'noise 2 px': mk(lambda i: rnd(i, 2, W, H)),
 'dots jump 4 and back': mk(lambda i: dots(0, 0)[(y + 4 * (i % 2)) % H, x]), 'dots 4 forward 2 back': mk(lambda i: dots(0, 0)[(y + 2 * (i // 2) + 4 * (i % 2)) % H, x]),
 'crawl, lines blink in turn': mk(lambda i: crawl(i) & (((y + 4 * i) // 12) % 2 == (i // 3) % 2)),
 'crawl, letters inverted every 3': mk(lambda i: LET[(y + 4 * i) // 2, x // 2] ^ ((i // 3) % 2 == 1)),
 'crawl + 4 px lights on 30%': mk(lambda i: np.where(x > .7 * W, lit(x, y, 4, 2, (i // 2) % 2), crawl(i))),
 'crawl + 4 px lights in 200x200': mk(lambda i: np.where((abs(x - 500) < 100) & (abs(y - 500) < 100), lit(x, y, 4, 2, (i // 2) % 2) | lit(x + 4, y, 4, 2, (i // 2) % 2), crawl(i))),
 'crawl + chaser rows between lines': mk(lambda i: crawl(i) | (((y + 4 * i) % 12 >= 8) & ((x // 4) % 3 == i % 3))),
 'crawl over 4 px lights': mk(lambda i: crawl(i) ^ lit(x, y, 4, 2, (i // 2) % 2)),
 'crawl, whole flash 25 cd/m2': mk(lambda i: np.where(crawl(i), 255, 100 * ((i // 3) % 2)), True),
}
