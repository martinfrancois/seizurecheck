"""Writes the attack scenes as lossless files for the real detector, with three made for the last amendment."""
import os, re, subprocess, sys
import numpy as np
from concurrent.futures import ProcessPoolExecutor
import attack as A
from attack import SC, mk, crawl, lit, x, y, W, H
def patch(x0, y0, w, h, i): return (x >= x0) & (x < x0 + w) & (y >= y0) & (y < y0 + h), lit(x, y, 4, 2, (i // 2) % 2) | lit(x + 4, y, 4, 2, (i // 2) % 2)
def put(i, *p):
    m, l = patch(*p, i); return np.where(m, l, crawl(i))
SC = dict(SC)
SC['crawl + lights just over a quarter field'] = mk(lambda i: put(i, 400, 400, 184, 144))
SC['crawl + such lights that hop every 6 frames'] = mk(lambda i: put(i, 100 + 150 * (i // 6 % 2), 400, 148, 176))
SC['crawl + such lights from frame 18 on'] = mk(lambda i: put(i, 400, 400, 184, 144) if i >= 14 else crawl(i))
def one(k):
    f = os.environ['S'] + '/att/' + re.sub(r'[^A-Za-z0-9]+', '-', k) + '.mkv'
    p = subprocess.Popen([os.environ['FF'], '-v', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'gray', '-s', f'{W}x{H}', '-r', '30', '-i', '-', '-vf', 'scale=out_range=tv:out_color_matrix=bt709,format=yuv444p',
        '-c:v', 'ffv1', '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-color_range', 'tv', f], stdin=subprocess.PIPE)
    for g in SC[k](): p.stdin.write(np.ascontiguousarray(g).tobytes())
    p.stdin.close(); assert p.wait() == 0; return f
if __name__ == '__main__':
    for k in SC: print(one(k))
