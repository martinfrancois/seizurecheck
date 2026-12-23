"""Copy of seizurecheck's luminance flash count (ITU-R, WCAG window, Trace gate) for measuring, outside the detector."""
import os, subprocess, re
import numpy as np, cv2
from numba import njit, prange, set_num_threads
set_num_threads(int(os.environ.get('NT', '4'))); cv2.setNumThreads(2)
FF = os.environ['FF']
V = np.arange(256) / 255.
BT1886 = 200 * V ** 2.4
OFCOM = 200 * ((700 * V + 19) / 719) ** 2.2
SRGB = 200 * np.where(V <= 0.04045, V / 12.92, ((V + 0.055) / 1.055) ** 2.4)
WT = np.array([.2126, .7152, .0722])

def probe(p):
    e = subprocess.run([FF, '-hide_banner', '-i', p], capture_output=True, text=True).stderr
    l = [x for x in e.splitlines() if 'Video:' in x][0]
    w, h = map(int, re.search(r'[ ,](\d{2,5})x(\d{2,5})', l).groups())
    f = re.search(r'([\d.]+) fps', l); f = float(f.group(1)) if f else 25.
    return w, h, f, l

def frames(p, ss=None, t=None, matrix=None, scale=None):
    w, h, f, l = probe(p)
    cmd = [FF, '-v', 'error'] + (['-ss', str(ss)] if ss is not None else []) + ['-i', p, '-map', '0:v:0'] + (['-t', str(t)] if t else [])
    m = matrix or ('bt709' if ('bt709' in l or h > 576) else 'bt601')
    if scale: w, h = scale
    vf = f'scale={w}:{h}:in_color_matrix={m}:out_range=pc:flags=accurate_rnd+full_chroma_int' + ('+area' if scale else '+neighbor')
    r = subprocess.Popen(cmd + ['-vf', vf, '-fps_mode', 'passthrough', '-pix_fmt', 'rgb24', '-f', 'rawvideo', '-'], stdout=subprocess.PIPE)
    n = w * h * 3
    while len(b := r.stdout.read(n)) == n:
        yield np.frombuffer(b, np.uint8).reshape(h, w, 3)

def lum(rgb, curve=BT1886):
    a, b, c = ((curve * k).astype(np.float32) for k in WT)
    return a[rgb[..., 0]] + b[rgb[..., 1]] + c[rgb[..., 2]]

@njit(parallel=True, cache=True)
def turn(L, P, act, oth, d, out):
    """Turning-point detector: act is the extreme in the current direction, oth the opposite one."""
    h, w = L.shape
    for y in prange(h):
        for x in range(w):
            v = L[y, x]; out[y, x] = 0
            if d[y, x] == 0:
                if v > act[y, x]: act[y, x] = v
                if v < oth[y, x]: oth[y, x] = v
                if v == P[y, x]: continue
                if v - oth[y, x] >= 20 and oth[y, x] < 160: d[y, x] = 1; act[y, x] = v; out[y, x] = 1
                elif act[y, x] - v >= 20 and v < 160: d[y, x] = -1; oth[y, x] = act[y, x]; act[y, x] = v; out[y, x] = -1
            elif d[y, x] == 1:
                if v > act[y, x]:
                    act[y, x] = v; out[y, x] = 1
                elif act[y, x] - v >= 20 and v < 160: d[y, x] = -1; oth[y, x] = act[y, x]; act[y, x] = v; out[y, x] = -1
            else:
                if v < act[y, x]:
                    act[y, x] = v; out[y, x] = -1
                elif v - act[y, x] >= 20 and act[y, x] < 160: d[y, x] = 1; oth[y, x] = act[y, x]; act[y, x] = v; out[y, x] = 1

@njit(parallel=True, cache=True)
def look(L, H, n, out):
    """Bounded-history detector: H[0..n-1] are the earlier samples, newest first."""
    h, w = L.shape
    for y in prange(h):
        for x in range(w):
            v = L[y, x]; out[y, x] = 0
            if n == 0 or H[0, y, x] == v: continue
            lo = np.inf; hi = -np.inf
            for j in range(n):
                u = H[j, y, x]
                if u > v:
                    if lo < np.inf: break
                    hi = max(hi, u)
                elif u < v:
                    if hi > -np.inf: break
                    lo = min(lo, u)
            if lo < np.inf and v - lo >= 20 and lo < 160: out[y, x] = 1
            elif hi > -np.inf and hi - v >= 20 and v < 160: out[y, x] = -1

@njit(parallel=True, cache=True)
def push(tr, t, sec, ld, lt, ring, cnt):
    """Runs of one direction counted once, dated by their first member; cnt = runs younger than a second."""
    h, w = tr.shape; K = ring.shape[2]
    for y in prange(h):
        for x in range(w):
            s = tr[y, x]
            if s:
                if not (s == ld[y, x] and lt[y, x] > t - sec):
                    for k in range(K - 1, 0, -1): ring[y, x, k] = ring[y, x, k - 1]
                    ring[y, x, 0] = t
                ld[y, x] = s; lt[y, x] = t
            c = 0
            for k in range(K):
                if ring[y, x, k] > t - sec: c += 1
                else: break
            cnt[y, x] = c

class Count:
    def __init__(s, shape, fps, K=7):
        s.t = -1; s.fps = fps; s.sec = fps * (1 - 1e-9)  # half open: runs exactly a second old are out
        s.ld = np.zeros(shape, np.int8); s.lt = np.full(shape, -1e9); s.ring = np.full(shape + (K,), -1e9); s.cnt = np.zeros(shape, np.int8)
    def __call__(s, tr):
        s.t += 1; push(tr, float(s.t), s.sec, s.ld, s.lt, s.ring, s.cnt); return s.cnt

class Turn:
    def __init__(s): s.P = None
    def __call__(s, L):
        if s.P is None:
            s.act = L.copy(); s.oth = L.copy(); s.d = np.zeros(L.shape, np.int8); s.P = L; return np.zeros(L.shape, np.int8)
        o = np.empty(L.shape, np.int8); turn(L, s.P, s.act, s.oth, s.d, o); s.P = L; return o

class Look:
    def __init__(s, fps): s.H = []; s.n = int(.066 * fps + 1e-9) + 1
    def __call__(s, L):
        o = np.empty(L.shape, np.int8); H = np.stack(s.H) if s.H else np.empty((1,) + L.shape, np.float32)
        look(L, H, len(s.H), o); s.H = [L] + s.H[:s.n - 1]; return o

def windowmax(m, w, h):
    H, W = m.shape; w = min(w, W); h = min(h, H)
    I = cv2.integral(m.astype(np.uint8)); return (I[h:, w:] - I[:-h, w:] - I[h:, :-w] + I[:-h, :-w])

def fields(shape):
    H, W = shape; k = max(W / 1920, H / 1080); return (341 * k, 256 * k), (416 * k, 416 * k)

def gate(tr, field):
    """Trace proposal: a transition counts where a quarter of a window goes the same way in its frame (below 50 fps)."""
    w, h = int(np.ceil(field[0])), int(np.ceil(field[1])); out = np.zeros_like(tr); H, W = tr.shape
    for s in (1, -1):
        m = tr == s; q = windowmax(m, w, h) * 4 >= field[0] * field[1]
        if not q.any(): continue
        ww, hh = min(w, W), min(h, H)
        p = np.zeros((H, W), np.uint8); p[:q.shape[0], :q.shape[1]] = q
        # a pixel is admitted when a marked window position covers it
        a = cv2.dilate(p, np.ones((hh, ww), np.uint8), anchor=(ww - 1, hh - 1), borderType=cv2.BORDER_CONSTANT, borderValue=0) if ww * hh < 40000 else \
            (cv2.boxFilter(cv2.copyMakeBorder(p, hh - 1, 0, ww - 1, 0, cv2.BORDER_CONSTANT).astype(np.float32), -1, (ww, hh), anchor=(0, 0), normalize=False, borderType=cv2.BORDER_CONSTANT)[:H, :W] > .5)
        out[m & (a > 0)] = s
    return out

class Flash:
    """All readings of one luminance signal. area[] in percent: itu (frame), wcag (window), trace (admitted frame share)."""
    def __init__(s, shape, fps):
        s.T = Turn(); s.B = Look(fps); s.cT = Count(shape, fps); s.cB = Count(shape, fps); s.cG = Count(shape, fps); s.f = fields(shape); s.shape = shape
    def __call__(s, L):
        a = s.T(L); b = s.B(L); s.tT, s.tB = a, b
        s.mT = s.cT(a) > 6; s.mB = s.cB(b) > 6; g = gate(b, s.f[1]); s.mG = s.cG(g) > 6
        n = L.size; (w, h), _ = s.f
        wc = windowmax(s.mT, int(np.ceil(w)), int(np.ceil(h))).max() / (w * h) if s.mT.any() else 0.
        return 100 * max(s.mT.sum(), s.mB.sum()) / n, 100 * wc, 100 * s.mG.sum() / n
