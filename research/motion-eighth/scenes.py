"""The scenes of motion_acceptance.rs, and attack scenes aimed at idea 1b. sRGB, 30 fps. Yields code values 0..255."""
import numpy as np
def grid(w, h): return np.meshgrid(np.arange(w), np.arange(h))
W, H = 1920, 1080; w, h = 480, 270
RB = np.array([116, 133, 148, 161, 172, 183, 193, 202, 210, 218, 226, 234])
TX = np.random.default_rng(0).random((400, 4000)) > .5
def lit(x, y, s, n, g): return ((x // s) % n == g) & ((y // s) % n == g)
def blocks(x, y, m, s=4): return TX[y // s, (x + m) // s]
def big(n, f):
    x, y = grid(W, H)
    for i in range(n): yield np.uint8(255 * f(i, x, y))
def small(n, f, code=False):
    x, y = grid(w, h)
    for i in range(n): r = f(i, x, y); yield np.uint8(r if code else 255 * r)
def pause(f):
    q = f % 27; return (0 if q < 12 else (q - 12) // 3 + 1) % 2
def rnd(i, s, a, b): return np.kron(np.random.default_rng(1000 * s + i).random((b // s + 1, a // s + 1)) > .5, np.ones((s, s), bool))[:b, :a]
def text(i, x, y, v, lh, seed=3):
    """White strokes in lines lh rows apart crawling v rows a frame: random letters, no line equal to another."""
    q = np.random.default_rng(seed).random((4000, x.shape[1] // 2 + 1)) > .55
    yy = y + int(round(v * i)); return q[yy // 2, x // 2] & (yy % lh < lh * 10 // 16)
ACC = {
 **{f'acc lights 2 groups {s}': (lambda s=s: big(30, lambda i, x, y: lit(x, y, 2 * s, 1, 0) & lit(x, y, s, 2, (i // 2) % 2))) for s in (16, 32, 64)},
 **{f'acc noise {s}': (lambda s=s: big(24, lambda i, x, y: rnd(i, s, W, H))) for s in (4, 8)},
 **{f'acc small lights {s}': (lambda s=s: small(60, lambda i, x, y: lit(x, y, s, 2, (i // 2) % 2))) for s in (1, 2)},
 **{f'acc lights 3 groups {s}': (lambda s=s: small(60, lambda i, x, y: lit(x, y, s, 3, (i // 2) % 3))) for s in (4, 8)},
 'acc lights pause': lambda: small(90, lambda i, x, y: lit(x, y, 4, 2, pause(i))),
 **{f'acc lights drift {s}': (lambda s=s: small(60, lambda i, x, y: lit(x + i // 2, y + i // 2, s, 2, (i // 2) % 2))) for s in (4, 8)},
 'acc jump and back': lambda: small(60, lambda i, x, y: blocks(x, y, 4 * (i % 2))),
 **{f'acc rising bars {n}': (lambda n=n: small(60, lambda i, x, y: np.where((x // 8) % 3 == (i // n) % 3, RB[(x // 8) % 12], 0), True)) for n in (1, 2)},
 'acc lights between rows': lambda: small(60, lambda i, x, y: np.where((y // 4) % 4 == 0, (x // 8) % 2 == (i // 3) % 2, blocks(x, y, 8 * (i // 3)))),
 'acc lights beside pan': lambda: small(60, lambda i, x, y: np.where(x < 168, lit(x, y, 8, 2, i % 2), blocks(x, y, 8 * i))),
 'acc stripes on off': lambda: small(60, lambda i, x, y: (x % 24 < 12) & ((i // 3) % 2 == 1)),
 'acc stripes in pan': lambda: small(60, lambda i, x, y: np.where(x % 8 < 3, 255 if (i // 4) % 2 == 0 else 85, 255 * blocks(x, y, 4 * i)), True)}
c = lambda f, n=45: (lambda: small(n, f))
ATT = {
 'crawl alone (harmless)': c(lambda i, x, y: text(i, x, y, 2, 6)),
 'crawl, lh 5 v1 (harmless)': c(lambda i, x, y: text(i, x, y, 1, 5)),
 'noise 1': c(lambda i, x, y: rnd(i, 1, w, h)),
 'checker reverses 1': c(lambda i, x, y: (x + y + i // 2) % 2 == 0),
 'checker reverses 2': c(lambda i, x, y: (x // 2 + y // 2 + i // 2) % 2 == 0),
 'chaser rows 3 groups 2': c(lambda i, x, y: (y // 2) % 3 == i % 3),
 'chaser rows 4 groups 1': c(lambda i, x, y: y % 4 == i % 4),
 'chaser rows 7 groups 1': c(lambda i, x, y: y % 7 == i % 7),
 'chaser rows 9 groups 1, 2 rows lit': c(lambda i, x, y: (y - 2 * i) % 9 < 3),
 'small lights 1 on right 30%, crawl left': c(lambda i, x, y: np.where(x > w * .70, lit(x, y, 1, 2, (i // 2) % 2), text(i, x, y, 2, 6))),
 'small lights 1 on right 10%, crawl left': c(lambda i, x, y: np.where(x > w * .90, lit(x, y, 1, 2, (i // 2) % 2), text(i, x, y, 2, 6))),
 'small lights in every 4th row of crawl': c(lambda i, x, y: np.where(y % 4 == 0, (x + i // 2) % 2 == 0, text(i, x, y, 2, 6))),
 'crawl reverses every 3 frames': c(lambda i, x, y: text(0, x, y + [0, 2, 4, 6, 4, 2][i % 6], 0, 6)),
 'crawl with whole flash': lambda: small(45, lambda i, x, y: np.where(text(i, x, y, 2, 6), 255, 0 if (i // 3) % 2 else 110), True),
 'crawl whose text flashes': lambda: small(45, lambda i, x, y: np.where(text(i, x, y, 2, 6), 255 if (i // 3) % 2 else 60, 0), True),
 'random letters swap in place every 3': c(lambda i, x, y: text(0, x, y, 0, 6, seed=i // 3)),
 'random texture 1, chaser of windows': c(lambda i, x, y: text(0, x, y, 0, 6) & ((y // 3) % 3 == (i // 2) % 3)),
}
