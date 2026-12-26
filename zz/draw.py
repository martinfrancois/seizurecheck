import subprocess
import numpy as np

def draw(name, width, height, bar, swap, back):
    ffmpeg = subprocess.Popen(
        ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "yuv420p",
         "-s", f"{width}x{height}", "-r", "25", "-i", "-", "-c:v", "libx264", "-qp", "0",
         "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709",
         "-color_range", "tv", name], stdin=subprocess.PIPE)
    count = 0

    def show(*parts):
        """Each part: from and to in percent of the width, and how far its stripes moved."""
        nonlocal count
        luma = np.full((height, width), 60 + count % 2, np.uint8)
        for left, right, shift in parts:
            x = np.arange(width * left // 100, width * right // 100)
            luma[:, x] = np.where((x + shift) // bar % 2, 120, 40)
        ffmpeg.stdin.write(luma.tobytes() + bytes([128]) * (width * height // 2))
        count += 1

    for i in range(336): show((0, 20, i))        # flows
    for i in range(18): show((0, 60, 336 + i))   # flows over more of the picture
    for i in range(75): show()
    at = 1000
    for i in range(60): at += 1; show((0, 22, at))   # moves
    for i in range(450):                             # rests for 18 seconds
        if swap and i == 390: at += bar              # light and dark change places once
        show((0, 22, at))
    for i in range(40):                              # moves on or back, beside other stripes
        at += -1 if back else 1
        show((0, 22, at), *([(22, 34, i // 4 % 2 * bar + 40 * bar)] if i else []))
    for i in range(25): show()
    ffmpeg.stdin.close()
    ffmpeg.wait()

draw("wrong-fail.mp4", 320, 180, 5, swap=False, back=False)
draw("wrong-pass.mp4", 960, 180, 16, swap=True, back=True)
