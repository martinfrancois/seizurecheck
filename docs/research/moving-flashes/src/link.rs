//! Changes linked by overlap. The changes of one frame that touch and go the same way form an area. It
//! continues the last area that changed the other way when more than a share of each lies in the other.
use crate::count::critical;

struct Area {
    cells: Vec<u32>,
    dir: i8,
    t: f64,
    /** Times and sizes of the changes in the row, newest first. */
    chain: Vec<(f64, f32)>,
    taken: bool,
}

pub struct Linker {
    share: f32,
    need: f32,
    limit: usize,
    least: f32,
    past: Vec<(f64, Vec<f32>)>,
    areas: Vec<Area>,
}

impl Linker {
    /// `share` of the areas in common, `need` in cd/m2, `limit` of changes a second, `least` area in pixels.
    pub fn new(share: f32, need: f32, limit: usize, least: f32) -> Self {
        Self {
            share,
            need,
            limit,
            least,
            past: vec![],
            areas: vec![],
        }
    }
    pub fn push(&mut self, l: &[f32], t: f64, gw: usize, gh: usize, w: &[f32]) -> (Vec<bool>, f32) {
        let d = self.dirs(l, t);
        self.link(&d, t, gw, gh, w)
    }
    /// The direction of the change each cell makes at this frame: by the critical difference against a
    /// frame at most 66 ms old or the one before those, and still moving that way.
    pub fn dirs(&mut self, l: &[f32], t: f64) -> Vec<i8> {
        let keep = self.past.partition_point(|p| p.0 < t - 0.066);
        self.past.drain(..keep.saturating_sub(1));
        let mut d = vec![0i8; l.len()];
        if let Some((_, before)) = self.past.last() {
            for i in 0..l.len() {
                // A tenth of the critical difference, so that rounding does not count as moving on.
                let now = l[i] - before[i];
                if now.abs() < 0.1 * self.need {
                    continue;
                }
                if self
                    .past
                    .iter()
                    .any(|p| (l[i] - p.1[i]) * now > 0.0 && critical(p.1[i], l[i], self.need))
                {
                    d[i] = if now > 0.0 { 1 } else { -1 };
                }
            }
        }
        self.past.push((t, l.to_vec()));
        d
    }
    /// From the direction of the change each cell makes at this frame. Returns the marked cells and the
    /// sum of the smallest areas in the chains, in pixels.
    pub fn link(&mut self, d: &[i8], t: f64, gw: usize, gh: usize, w: &[f32]) -> (Vec<bool>, f32) {
        let mut label = vec![0u32; gw * gh];
        let mut fresh: Vec<Area> = vec![];
        let mut stack = vec![];
        for s in 0..d.len() {
            if d[s] == 0 || label[s] != 0 {
                continue;
            }
            let id = fresh.len() as u32 + 1;
            let mut cells = vec![];
            stack.push(s);
            label[s] = id;
            while let Some(i) = stack.pop() {
                cells.push(i as u32);
                let (y, x) = (i / gw, i % gw);
                for ny in y.saturating_sub(1)..(y + 2).min(gh) {
                    for nx in x.saturating_sub(1)..(x + 2).min(gw) {
                        let j = ny * gw + nx;
                        if label[j] == 0 && d[j] == d[s] {
                            label[j] = id;
                            stack.push(j);
                        }
                    }
                }
            }
            fresh.push(Area {
                cells,
                dir: d[s],
                t,
                chain: vec![],
                taken: false,
            });
        }
        self.areas.retain(|a| a.t > t - 1.0 + 1e-9);
        let size = |c: &[u32]| c.iter().map(|&i| w[i as usize]).sum::<f32>();
        let mut hit = vec![0.0f32; fresh.len() + 1];
        let sizes: Vec<f32> = fresh.iter().map(|f| size(&f.cells)).collect();
        // The chain that keeps the most changes in the last second, and of equal ones the newest.
        let mut from: Vec<Option<(usize, usize, f64)>> = vec![None; fresh.len()];
        for (k, a) in self.areas.iter().enumerate() {
            let mine = size(&a.cells);
            for h in &mut hit {
                *h = 0.0;
            }
            for &c in &a.cells {
                hit[label[c as usize] as usize] += w[c as usize];
            }
            for (j, f) in fresh.iter().enumerate() {
                if f.dir != a.dir
                    && hit[j + 1] > self.share * mine
                    && hit[j + 1] > self.share * sizes[j]
                {
                    let live = a.chain.iter().filter(|c| c.0 > t - 1.0 + 1e-9).count();
                    if from[j].is_none_or(|(_, l, at)| (live, a.t) > (l, at)) {
                        from[j] = Some((k, live, a.t));
                    }
                }
            }
        }
        // The change of the last 66 ms in the same direction that this one goes on from.
        let mut goes_on: Vec<Option<(usize, f32)>> = vec![None; fresh.len()];
        for (k, a) in self.areas.iter().enumerate() {
            if a.taken || t - a.t > 0.07 {
                continue;
            }
            let mine = size(&a.cells);
            for h in &mut hit {
                *h = 0.0;
            }
            for &c in &a.cells {
                hit[label[c as usize] as usize] += w[c as usize];
            }
            for (j, f) in fresh.iter().enumerate() {
                let h = hit[j + 1];
                if f.dir == a.dir
                    && h > self.share * mine
                    && h > self.share * sizes[j]
                    && goes_on[j].is_none_or(|g| h > g.1)
                {
                    goes_on[j] = Some((k, h));
                }
            }
        }
        for (j, f) in fresh.iter_mut().enumerate() {
            if let Some((k, _)) = goes_on[j] {
                // Its time and the changes before it stay, and its area is the larger of the two.
                let a = &mut self.areas[k];
                a.taken = true;
                f.chain = a.chain.clone();
                if size(&a.cells) > sizes[j] {
                    f.cells = a.cells.clone();
                } else {
                    f.chain[0].1 = sizes[j];
                }
                continue;
            }
            f.chain.push((t, sizes[j]));
            if let Some((k, ..)) = from[j] {
                self.areas[k].taken = true;
                f.chain
                    .extend(self.areas[k].chain.iter().take(self.limit).copied());
            }
        }
        self.areas
            .extend(fresh.into_iter().filter(|a| size(&a.cells) >= self.least));
        let mut marked = vec![false; gw * gh];
        let mut least = 0.0;
        for a in &self.areas {
            if a.taken {
                continue;
            }
            let live = a.chain.iter().filter(|c| c.0 > t - 1.0 + 1e-9);
            if live.clone().count() > self.limit {
                least += live.map(|c| c.1).fold(f32::MAX, f32::min);
                for &c in &a.cells {
                    marked[c as usize] = true;
                }
            }
        }
        (marked, least)
    }
}
