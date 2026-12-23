//! Generated scenes at 1920 by 1080 and 30 frames a second, sRGB. A scene is a function from frame and
//! pixel to a colour.
pub type Rgb = [u8; 3];
pub struct Scene {
    pub name: String,
    pub frames: usize,
    pub w: usize,
    pub h: usize,
    pub at: Box<dyn Fn(usize, usize, usize) -> Rgb + Sync>,
}

const W: usize = 1920;
const H: usize = 1080;
const K: Rgb = [0; 3];
const WH: Rgb = [255; 3];
/// A mid grey of 23.4 cd/m2 where white is 200 cd/m2, near the one in the recipe of issue 461.
const G: Rgb = [96; 3];

fn hash(a: usize, b: usize) -> u32 {
    let mut x = (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    x as u32
}
/// Random blocks of `s` pixels, 0 to 255, on a plane without an edge.
fn tex(x: i64, y: i64, s: i64) -> u32 {
    hash(
        (x.div_euclid(s) + 100_000) as usize,
        (y.div_euclid(s) + 100_000) as usize,
    ) & 255
}
fn dim(c: Rgb, t: u32) -> Rgb {
    c.map(|v| (u32::from(v) * t / 255) as u8)
}
/// A place that crosses `room` pixels once, `v` a frame.
fn cross(f: usize, v: usize, room: usize) -> usize {
    if v == 0 { room / 2 } else { (f * v).min(room) }
}

#[derive(Clone, Copy)]
pub struct Obj {
    pub w: usize,
    pub h: usize,
    pub v: usize,
    pub vy: usize,
    pub on: Rgb,
    pub off: Rgb,
    pub bg: Rgb,
    pub half: usize,
    pub tex: bool,
    pub bars: bool,
    pub pan: i64,
    pub bgtex: u32,
    pub off_is_bg: bool,
}
pub const O: Obj = Obj {
    w: 576,
    h: H,
    v: 58,
    vy: 0,
    on: WH,
    off: K,
    bg: K,
    half: 2,
    tex: false,
    bars: false,
    pan: 0,
    bgtex: 0,
    off_is_bg: false,
};

fn obj(name: &str, o: Obj) -> Scene {
    // One crossing: no pixel is passed twice.
    let last = |v: usize, room: usize| if v == 0 { 44 } else { room / v };
    let frames = 1 + last(o.v, W - o.w).min(last(o.vy, H - o.h)).min(44);
    Scene {
        name: name.into(),
        frames,
        w: W,
        h: H,
        at: Box::new(move |f, x, y| {
            let back = || {
                if o.bgtex == 0 {
                    o.bg
                } else {
                    dim(
                        [o.bgtex as u8; 3],
                        tex(x as i64 + o.pan * f as i64, y as i64, 16),
                    )
                }
            };
            if o.bars && x % 384 < 96 {
                return [40; 3];
            }
            let (ox, oy) = (
                cross(f, o.v, W - o.w),
                if o.vy == 0 {
                    (H - o.h) / 2
                } else {
                    cross(f, o.vy, H - o.h)
                },
            );
            if x < ox || x >= ox + o.w || y < oy || y >= oy + o.h {
                return back();
            }
            let lit = o.half == 0 || (f / o.half) % 2 == 0;
            if !lit && o.off_is_bg {
                return back();
            }
            let c = if lit { o.on } else { o.off };
            if o.tex {
                dim(
                    c,
                    60 + tex((x - ox) as i64, (y - oy) as i64, 16) * 195 / 255,
                )
            } else {
                c
            }
        }),
    }
}
fn plain(name: String, at: impl Fn(usize, usize, usize) -> Rgb + Sync + 'static) -> Scene {
    Scene {
        name,
        frames: 45,
        w: W,
        h: H,
        at: Box::new(at),
    }
}

/// `n` areas side by side lit in turn: `on` frames of light, `off` frames of dark, with `share` of an area's
/// width shared with the next.
fn turn(name: &str, n: usize, width: usize, share: f64, on: usize, off: usize) -> Scene {
    let step = (width as f64 * (1.0 - share)).round() as usize;
    plain(name.into(), move |f, x, _| {
        let k = f / (on + off) % n;
        if f % (on + off) < on && x >= k * step && x < k * step + width {
            WH
        } else {
            K
        }
    })
}

pub fn all() -> Vec<Scene> {
    let mut s = vec![];
    // Case A, the object stays visible.
    for v in [0, 10, 30, 58, 80, 120, 180] {
        s.push(obj(&format!("A plain {v} px"), Obj { v, off: G, ..O }));
    }
    for v in [0, 30, 58, 80, 120] {
        s.push(obj(
            &format!("A textured {v} px"),
            Obj {
                v,
                off: G,
                tex: true,
                ..O
            },
        ));
    }
    for w in [500, 960] {
        s.push(obj(
            &format!("A plain 58 px, {w} wide"),
            Obj { w, off: G, ..O },
        ));
    }
    s.push(obj(
        "A plain 2D 1000x660, 40+25 px",
        Obj {
            w: 1000,
            h: 660,
            v: 40,
            vy: 25,
            off: G,
            ..O
        },
    ));
    s.push(obj(
        "A textured 2D 1000x660, 40+25 px",
        Obj {
            w: 1000,
            h: 660,
            v: 40,
            vy: 25,
            off: G,
            tex: true,
            ..O
        },
    ));
    s.push(obj(
        "A white and black on grey, 58 px",
        Obj { bg: [128; 3], ..O },
    ));
    s.push(obj(
        "A partly hidden, 58 px",
        Obj {
            w: 800,
            off: G,
            bars: true,
            ..O
        },
    ));
    s.push(obj(
        "A partly hidden textured, 58 px",
        Obj {
            w: 800,
            off: G,
            bars: true,
            tex: true,
            ..O
        },
    ));
    for half in [1, 3, 4] {
        s.push(obj(
            &format!("A plain 58 px, change every {half}"),
            Obj { off: G, half, ..O },
        ));
    }
    for v in [80, 120, 180] {
        s.push(obj(
            &format!("A plain {v} px, change every 1"),
            Obj {
                v,
                off: G,
                half: 1,
                ..O
            },
        ));
    }
    for v in [80, 120, 180] {
        s.push(obj(
            &format!("A textured {v} px, change every 1"),
            Obj {
                v,
                off: G,
                half: 1,
                tex: true,
                ..O
            },
        ));
    }
    s.push(obj(
        "A plain 200 px, change every 1, 500 wide",
        Obj {
            w: 500,
            v: 200,
            half: 1,
            off: G,
            ..O
        },
    ));
    s.push(obj(
        "A plain 160 px, change every 1, 500 wide",
        Obj {
            w: 500,
            v: 160,
            half: 1,
            off: G,
            ..O
        },
    ));
    s.push(plain(
        "A grows from 20% to 80% of the width".into(),
        |f, x, y| {
            if (x as i64 - 960).unsigned_abs() as usize <= 192 + 13 * f && y > 100 {
                if f / 2 % 2 == 0 { WH } else { G }
            } else {
                K
            }
        },
    ));
    s.push(obj(
        "A in a pan of 16 px, light 58 px",
        Obj {
            off: G,
            bgtex: 70,
            pan: 16,
            ..O
        },
    ));
    s.push(obj(
        "A in a pan of 32 px, light 58 px, textured",
        Obj {
            off: G,
            bgtex: 120,
            pan: 32,
            tex: true,
            ..O
        },
    ));
    s.push(obj(
        "A red and grey, 58 px",
        Obj {
            on: [255, 0, 0],
            off: [127; 3],
            ..O
        },
    ));
    s.push(obj(
        "A small 480x216, 58 px",
        Obj {
            w: 480,
            h: 216,
            off: G,
            ..O
        },
    ));
    s.push(obj(
        "A small 240x160, 58 px",
        Obj {
            w: 240,
            h: 160,
            off: G,
            ..O
        },
    ));
    s.push(obj(
        "A small 240x160 textured, 58 px",
        Obj {
            w: 240,
            h: 160,
            off: G,
            tex: true,
            ..O
        },
    ));
    s.push(obj(
        "A small 120x120, 58 px",
        Obj {
            w: 120,
            h: 120,
            off: G,
            ..O
        },
    ));
    // Case B, the object vanishes.
    for v in [0, 10, 30, 58, 80, 120, 180] {
        s.push(obj(&format!("B plain {v} px"), Obj { v, ..O }));
    }
    for v in [30, 58, 80, 120] {
        s.push(obj(
            &format!("B textured {v} px"),
            Obj { v, tex: true, ..O },
        ));
    }
    for w in [500, 960] {
        s.push(obj(&format!("B plain 58 px, {w} wide"), Obj { w, ..O }));
    }
    s.push(obj(
        "B plain 2D 1000x660, 40+25 px",
        Obj {
            w: 1000,
            h: 660,
            v: 40,
            vy: 25,
            ..O
        },
    ));
    s.push(obj(
        "B partly hidden, 58 px",
        Obj {
            w: 800,
            bars: true,
            ..O
        },
    ));
    for half in [1, 3, 4] {
        s.push(obj(
            &format!("B plain 58 px, change every {half}"),
            Obj { half, ..O },
        ));
    }
    for v in [80, 120, 180] {
        s.push(obj(
            &format!("B plain {v} px, change every 1"),
            Obj { v, half: 1, ..O },
        ));
    }
    s.push(obj(
        "B plain 200 px, change every 1, 500 wide",
        Obj {
            w: 500,
            v: 200,
            half: 1,
            ..O
        },
    ));
    s.push(obj(
        "B plain 160 px, change every 1, 500 wide",
        Obj {
            w: 500,
            v: 160,
            half: 1,
            ..O
        },
    ));
    // How far the object moves while it is dark, as a share of its width: dark for one frame.
    for (w, v) in [(576, 90), (576, 110), (576, 140), (576, 150)] {
        s.push(obj(
            &format!("B gap {:.0}% of the width", 200.0 * v as f64 / w as f64),
            Obj { w, v, half: 1, ..O },
        ));
    }
    s.push(obj(
        "B on texture, 58 px",
        Obj {
            bgtex: 120,
            off_is_bg: true,
            ..O
        },
    ));
    s.push(obj(
        "B in a pan of 16 px, light 58 px",
        Obj {
            bgtex: 70,
            pan: 16,
            off_is_bg: true,
            ..O
        },
    ));
    s.push(obj(
        "B in a pan of 32 px, light 58 px",
        Obj {
            bgtex: 120,
            pan: 32,
            off_is_bg: true,
            ..O
        },
    ));
    s.push(obj(
        "B red and black, 58 px",
        Obj {
            on: [255, 0, 0],
            ..O
        },
    ));
    s.push(obj(
        "B small 480x216, 58 px",
        Obj {
            w: 480,
            h: 216,
            ..O
        },
    ));
    s.push(obj(
        "B small 240x160, 58 px",
        Obj {
            w: 240,
            h: 160,
            ..O
        },
    ));
    s.push(obj(
        "B small 120x120, 58 px",
        Obj {
            w: 120,
            h: 120,
            ..O
        },
    ));
    // The two histories of issue 300 at this size: the flashing patch, and a sheet of bands that slides
    // up behind the picture under steady light.
    s.push(Scene {
        name: "B issue 300, flashing patch".into(),
        frames: 23,
        w: 1000,
        h: 4,
        at: Box::new(|f, x, _| {
            if x >= 30 * f && x < 30 * f + 300 && f / 2 % 2 == 0 {
                WH
            } else {
                K
            }
        }),
    });
    s.push(Scene {
        name: "B issue 300, steady sheet".into(),
        frames: 23,
        w: 1000,
        h: 4,
        at: Box::new(|f, x, y| {
            if x >= 30 * f && x < 30 * f + 300 && (y + 4 * f) / 8 % 2 == 0 {
                WH
            } else {
                K
            }
        }),
    });
    // Controls: steady light.
    for v in [30, 58, 120] {
        s.push(obj(
            &format!("C steady plain {v} px"),
            Obj { v, half: 0, ..O },
        ));
    }
    for v in [30, 58, 120] {
        s.push(obj(
            &format!("C steady textured {v} px"),
            Obj {
                v,
                half: 0,
                tex: true,
                ..O
            },
        ));
    }
    s.push(obj(
        "C steady textured on texture, 58 px",
        Obj {
            half: 0,
            tex: true,
            bgtex: 120,
            ..O
        },
    ));
    s.push(obj(
        "C steady partly hidden, 58 px",
        Obj {
            w: 800,
            half: 0,
            bars: true,
            ..O
        },
    ));
    for (b, v) in [
        (16, 8),
        (16, 16),
        (16, 32),
        (48, 16),
        (48, 60),
        (240, 20),
        (240, 58),
        (240, 120),
        (480, 58),
        (480, 120),
    ] {
        s.push(plain(
            format!("C pan of {b} px blocks, {v} px"),
            move |f, x, y| {
                let t = tex(x as i64 + (v * f) as i64, y as i64, b) as u8;
                [t; 3]
            },
        ));
    }
    for (p, v) in [(96, 24), (400, 58), (960, 58), (960, 120)] {
        s.push(plain(
            format!("C pan of bars, period {p}, {v} px"),
            move |f, x, _| if (x + v * f) % p < p / 2 { WH } else { K },
        ));
    }
    // Controls: lights in turn.
    s.push(turn("D 2 areas of 25.2% in turn", 2, 484, 0.0, 2, 2));
    s.push(turn("D 3 areas of 30% in turn", 3, 576, 0.0, 2, 2));
    s.push(turn("D 4 areas of 25% in turn", 4, 480, 0.0, 2, 2));
    s.push(turn("D 3 areas of 30% in turn, no dark", 3, 576, 0.0, 3, 0));
    s.push(turn("D 4 areas of 12.5% in turn", 4, 240, 0.0, 2, 2));
    for share in [10, 20, 30, 40, 50, 60, 70, 80] {
        s.push(turn(
            &format!("D areas of 30%, {share}% shared"),
            if share < 50 { 3 } else { 4 },
            576,
            f64::from(share) / 100.0,
            2,
            2,
        ));
    }
    s.push(plain(
        "D two lights of 15%, 960 apart, in turn".into(),
        |f, x, _| {
            if f % 4 < 2
                && (f / 4 % 2 == 0 && (100..388).contains(&x)
                    || f / 4 % 2 == 1 && (1060..1348).contains(&x))
            {
                WH
            } else {
                K
            }
        },
    ));
    s.push(plain(
        "D two lights of 30%, 960 apart, in turn".into(),
        |f, x, _| {
            if f % 4 < 2
                && (f / 4 % 2 == 0 && x < 576 || f / 4 % 2 == 1 && (960..1536).contains(&x))
            {
                WH
            } else {
                K
            }
        },
    ));
    s.push(plain(
        "D two lights of 30%, 3 flashes a second each, in turn".into(),
        |f, x, _| {
            if f / 5 % 2 == 0 && x < 576 || f / 5 % 2 == 1 && (960..1536).contains(&x) {
                WH
            } else {
                K
            }
        },
    ));
    for side in [32, 64, 128] {
        s.push(plain(
            format!("D 3 groups of {side} px lights in turn"),
            move |f, x, y| {
                if (x / side) % 3 == f / 2 % 3 && (y / side) % 3 == f / 2 % 3 {
                    WH
                } else {
                    K
                }
            },
        ));
    }
    // Controls: under a limit.
    for w in [384, 460, 476] {
        s.push(obj(
            &format!("E visible, moving, {:.1}% of the frame", w as f64 / 19.2),
            Obj { w, off: G, ..O },
        ));
    }
    s.push(obj(
        "E visible, moving, 24.8% of the frame, textured",
        Obj {
            w: 476,
            off: G,
            tex: true,
            ..O
        },
    ));
    s.push(obj(
        "E visible, moving, 3 flashes a second",
        Obj {
            half: 5,
            off: G,
            ..O
        },
    ));
    s.push(obj(
        "E visible, moving, 15 cd/m2",
        Obj {
            on: [110; 3],
            off: [79; 3],
            ..O
        },
    ));
    s.push(obj(
        "E white and black on grey, moving, 24.8% of the frame",
        Obj {
            w: 476,
            bg: [128; 3],
            ..O
        },
    ));
    s.push(obj("E moving, 3 flashes a second", Obj { half: 5, ..O }));
    s.push(obj("E moving, 15 cd/m2", Obj { on: [77; 3], ..O }));
    s.push(obj("E moving, 20% of the frame", Obj { w: 384, ..O }));
    s.push(obj("E moving, 24.8% of the frame", Obj { w: 476, ..O }));
    // Second round: harder objects, and lights that step instead of moving.
    let n = |name: &str, o: Obj| obj(&format!("N {name}"), o);
    for (w, v) in [(576, 80), (576, 100), (576, 140), (400, 58), (400, 90), (240, 58)] {
        s.push(n(&format!("moves {v} px while lit, {w} wide, vanishes"), Obj { w, v, ..O }));
        s.push(n(&format!("moves {v} px while lit, {w} wide, stays"), Obj { w, v, off: G, ..O }));
    }
    s.push(n("behind bars, 900 wide", Obj { w: 900, bars: true, ..O }));
    s.push(n("behind bars, 900 wide, stays", Obj { w: 900, bars: true, off: G, ..O }));
    s.push(n("behind bars, 900 wide, 80 px, textured", Obj { w: 900, v: 80, bars: true, tex: true, off: G, ..O }));
    s.push(n("dark on white, 58 px", Obj { on: K, off: WH, bg: WH, ..O }));
    s.push(n("dark on white, 100 px", Obj { on: K, off: WH, bg: WH, v: 100, ..O }));
    s.push(n("small 300x300, 58 px", Obj { w: 300, h: 300, ..O }));
    s.push(n("small 300x300, 100 px", Obj { w: 300, h: 300, v: 100, ..O }));
    // Lights that step across the picture once: lit for two or three frames in one place.
    for (w, step) in [(500, 500), (500, 400), (500, 350), (500, 300), (500, 230), (300, 300), (300, 240), (300, 180), (200, 120)] {
        for (lit, dark) in [(2, 2), (3, 1), (1, 1)] {
            let h = if w < 500 { 300 } else { H };
            let shared = 100 - 100 * step / w;
            s.push(plain(format!("S step {w}x{h}, {shared}% shared, lit {lit} of {}", lit + dark), move |f, x, y| {
                let at = f / (lit + dark) * step;
                if f % (lit + dark) < lit && at + w <= W && (at..at + w).contains(&x) && y < h { WH } else { K }
            }));
        }
    }
    s.push(plain("S marquee, every third of 64 px bulbs, stepping".into(), |f, x, y| {
        if (y / 64) % 4 == 0 && (x / 64 + f / 3) % 3 == 0 { WH } else { K }
    }));
    for v in [6, 20, 45] {
        s.push(plain(format!("S text rows of 24 px scrolling {v} px"), move |f, x, y| {
            let y = y + v * f;
            if (y / 24) % 2 == 0 && tex((x / 9) as i64, (y / 24) as i64, 1) > 110 { WH } else { K }
        }));
    }
    s.push(plain("S many steady white discs at different speeds".into(), |f, x, y| {
        for k in 0..12usize {
            let (v, r) = (12 + 9 * k, 60 + 8 * k);
            let (cx, cy) = ((k * 613 + v * f) % (W + 300), 60 + k * 85);
            if (x as i64 + 150 - cx as i64).pow(2) + (y as i64 - cy as i64).pow(2) < (r * r) as i64 { return WH; }
        }
        [40; 3]
    }));
    s.push(plain("S steady fence of 200 px posts passing, 70 px".into(), |f, x, _| {
        if (x + 70 * f) % 560 < 200 { K } else { [(tex((x + 5 * f) as i64, 3, 90) / 2 + 100) as u8; 3] }
    }));
    // Third round: a moving flash that is not alone in the picture, X, and the same company without it, Y.
    type Company = (&'static str, fn(usize, usize, usize) -> Option<Rgb>);
    let company: [Company; 8] = [
        ("a steady light", |_, x, y| (x > 1700 && y < 200).then_some(WH)),
        ("a small light at 5 Hz", |f, x, y| (x > 1600 && y < 300).then_some(if f / 3 % 2 == 0 { WH } else { K })),
        ("a small light at 7.5 Hz out of step", |f, x, y| (x > 1600 && y < 300).then_some(if (f + 1) / 2 % 2 == 0 { WH } else { K })),
        ("steady discs that move", |f, x, y| {
            (0..6usize).any(|k| {
                let (cx, cy) = ((k * 413 + (20 + 7 * k) * f) % (W + 200), 700 + k * 60);
                (x as i64 + 100 - cx as i64).pow(2) + (y as i64 - cy as i64).pow(2) < 70 * 70
            })
            .then_some([200; 3])
        }),
        ("a pan of texture at 20 px", |f, x, y| Some([(tex((x + 20 * f) as i64, y as i64, 40) / 2) as u8; 3])),
        ("a pan of texture at 60 px", |f, x, y| Some([(tex((x + 60 * f) as i64, y as i64, 40) / 2) as u8; 3])),
        ("a pan of strong texture at 60 px", |f, x, y| Some([tex((x + 60 * f) as i64, y as i64, 40) as u8; 3])),
        ("noise", |f, x, y| Some([(tex((x / 3 + 7919 * f) as i64, (y / 3) as i64, 1) / 6) as u8; 3])),
    ];
    for (name, behind) in company {
        s.push(plain(format!("X with {name}"), move |f, x, y| {
            let ox = 30 * f;
            if f / 2 % 2 == 0 && x >= ox && x < ox + 576 { WH } else { behind(f, x, y).unwrap_or(K) }
        }));
        s.push(plain(format!("X fast with {name}"), move |f, x, y| {
            let ox = 58 * f;
            if f < 24 && f / 2 % 2 == 0 && x >= ox && x < ox + 576 { WH } else { behind(f, x, y).unwrap_or(K) }
        }));
        s.push(plain(format!("Y without: {name}"), move |f, x, y| behind(f, x, y).unwrap_or(K)));
    }
    s.push(plain("X two patches out of step".into(), |f, x, y| {
        let ox = 58 * f;
        let on = x >= ox && x < ox + 1100 && f < 15;
        if on && ((f / 2 % 2 == 0) == (y < 540)) { WH } else { K }
    }));
    s.push(plain("X flash and dark twin side by side".into(), |f, x, _| {
        let ox = 40 * f;
        if x >= ox && x < ox + 560 { return if f / 2 % 2 == 0 { WH } else { K }; }
        if x >= ox + 560 && x < ox + 1120 { return if f / 2 % 2 == 0 { K } else { WH }; }
        [128; 3]
    }));
    s
}
