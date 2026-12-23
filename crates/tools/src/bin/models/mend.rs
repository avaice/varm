// 絵の中の穴を、同じ絵のほかの所にある小片で埋める。
// 粗い絵から順に、穴のまわりと一番よく合う小片を探しては重ねる（PatchMatch と呼ばれる探し方）。布のひだや編み目の続きを、にじませずに作れる
use super::parallel::parallel;

const HALF: usize = 3; // 小片は 7 画素四方
const SPOTS: usize = (HALF * 2 + 1) * (HALF * 2 + 1);
const NONE: u32 = u32::MAX;
const RISE: f32 = 60.0; // 高さの違う所から取ることを、どれだけ避けるか。帯や裾の線を、まっすぐ続ける

pub struct Sheet {
    pub wide: usize,
    pub tall: usize,
    pub colors: Vec<[f32; 3]>,
    pub inside: Vec<bool>, // 絵のある所
    pub hole: Vec<bool>,   // そのうち、色がなくて埋める所
    pub avoid: Vec<bool>,  // 小片を取らず、縁の色も合わせない所
}

// 決まった種から、ばらばらの数を作る
struct Dice(u64);

impl Dice {
    fn new(a: usize, b: usize) -> Dice {
        Dice((a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (b as u64).wrapping_mul(0xD1B5_4A32_D192_ED03))
    }

    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut v = self.0;
        v = (v ^ v >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        v = (v ^ v >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((v ^ v >> 31) % limit.max(1) as u64) as usize
    }

    fn around(&mut self, reach: usize) -> isize {
        self.below(reach * 2 + 1) as isize - reach as isize
    }
}

impl Sheet {
    fn half(&self) -> Sheet {
        let (wide, tall) = (self.wide / 2, self.tall / 2);
        let mut out = Sheet { wide, tall, colors: vec![[0.0; 3]; wide * tall], inside: vec![false; wide * tall], hole: vec![false; wide * tall], avoid: vec![false; wide * tall] };
        for i in 0..wide * tall {
            let four = [0, 1, self.wide, self.wide + 1].map(|k| i / wide * 2 * self.wide + i % wide * 2 + k);
            let known: Vec<usize> = four.into_iter().filter(|k| self.inside[*k] && !self.hole[*k]).collect();
            out.inside[i] = four.iter().filter(|k| self.inside[**k]).count() > 1;
            out.hole[i] = out.inside[i] && known.len() < 3;
            out.avoid[i] = four.iter().any(|k| self.avoid[*k]);
            for k in &known {
                (0..3).for_each(|c| out.colors[i][c] += self.colors[*k][c] / known.len() as f32);
            }
        }
        out
    }

    // 初めは、同じ行の左右の色をなだらかにつなぐ。使える色のない行では、一番近い行の色を使う
    fn guess(&mut self) {
        let known: Vec<Vec<usize>> = (0..self.tall).map(|y| (0..self.wide).filter(|x| {
            let i = y * self.wide + x;
            self.inside[i] && !self.hole[i] && !self.avoid[i]
        }).collect()).collect();
        for i in (0..self.colors.len()).filter(|i| self.hole[*i]).collect::<Vec<_>>() {
            let (x, y) = (i % self.wide, i / self.wide);
            let Some(row) = (0..self.tall).filter(|row| !known[*row].is_empty()).min_by_key(|row| row.abs_diff(y)) else { return };
            let next = known[row].partition_point(|k| *k < x);
            let (a, b) = (known[row][next.saturating_sub(1)], *known[row].get(next).unwrap_or(&known[row][next.saturating_sub(1)]));
            let t = if a >= x || a == b { 0.0 } else { (x - a) as f32 / (b - a) as f32 };
            let [a, b] = [a, b].map(|x| self.colors[row * self.wide + x]);
            self.colors[i] = [0, 1, 2].map(|c| a[c] * (1.0 - t) + b[c] * t);
        }
    }

    // 穴の縁からの、およその深さ（画素）
    fn depth(&self) -> Vec<f32> {
        let mut far: Vec<f32> = self.hole.iter().map(|hole| if *hole { 1e6 } else { 0.0 }).collect();
        for back in [false, true] {
            for n in 0..far.len() {
                let i = if back { far.len() - 1 - n } else { n };
                let (x, y) = (i % self.wide, i / self.wide);
                for (dx, dy, step) in [(1, 0, 1.0), (0, 1, 1.0), (1, 1, 1.414), (-1isize, 1isize, 1.414)] {
                    let (dx, dy) = if back { (dx, dy) } else { (-dx, -dy) };
                    let (Some(x), Some(y)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else { continue };
                    if x < self.wide && y < self.tall {
                        far[i] = far[i].min(far[y * self.wide + x] + step);
                    }
                }
            }
        }
        far
    }

    // 穴を埋める。小片は、上下 reach 画素までの所から取る。spread は、同じ所ばかりから取らないようにする強さ
    pub fn fill(&mut self, reach: usize, spread: f32) {
        let mut sheets = vec![self.half()];
        while sheets.len() < 4 && sheets.last().unwrap().wide > 80 {
            sheets.push(sheets.last().unwrap().half());
        }
        let last = sheets.last_mut().unwrap();
        last.guess();
        let mut found: Option<(Vec<u32>, usize)> = None;
        for level in (0..sheets.len()).rev() {
            let rounds = [4, 6, 12][level.min(2)];
            let sheet = &mut sheets[level];
            let best = sheet.settle(found.take(), (reach >> (level + 1)).max(2), rounds, spread, false);
            let (small, wide) = (sheets[level].colors.clone(), sheets[level].wide);
            let tall = sheets[level].tall;
            let next = if level > 0 { &mut sheets[level - 1] } else { &mut *self };
            for i in (0..next.colors.len()).filter(|i| next.hole[*i]) {
                let (x, y) = ((i % next.wide / 2).min(wide - 1), (i / next.wide / 2).min(tall - 1));
                next.colors[i] = small[y * wide + x];
            }
            found = Some((best, wide));
        }
        self.settle(found, reach, 3, spread, true);
    }

    // 1 つの細かさで、小片を探しては重ねることを繰り返す。before は、半分の細かさで見つけた小片
    fn settle(&mut self, before: Option<(Vec<u32>, usize)>, reach: usize, rounds: usize, spread: f32, last: bool) -> Vec<u32> {
        let (wide, tall) = (self.wide, self.tall);
        let offsets: [isize; SPOTS] = std::array::from_fn(|k| (k / (HALF * 2 + 1)) as isize * wide as isize - (HALF * wide) as isize + (k % (HALF * 2 + 1)) as isize - HALF as isize);
        let fits = |i: usize| (HALF..wide - HALF).contains(&(i % wide)) && (HALF..tall - HALF).contains(&(i / wide));
        let every = |i: usize, test: &dyn Fn(usize) -> bool| fits(i) && offsets.iter().all(|o| test((i as isize + o) as usize));
        let good: Vec<bool> = (0..wide * tall).map(|i| every(i, &|k| self.inside[k] && !self.hole[k] && !self.avoid[k])).collect();
        let target: Vec<bool> = (0..wide * tall).map(|i| self.inside[i] && fits(i) && offsets.iter().any(|o| self.hole[(i as isize + o) as usize])).collect();
        let rows: Vec<Vec<u32>> = (0..tall).map(|y| (y * wide..(y + 1) * wide).filter(|i| good[*i]).map(|i| i as u32).collect()).collect();
        let depth = self.depth();
        let sure: Vec<f32> = depth.iter().map(|far| 1.3f32.powf(-far.min(40.0))).collect();
        // もとからある色ほど、合わせるときに重くみる
        let weight: Vec<f32> = (0..wide * tall).map(|i| if self.hole[i] { 0.6 } else if self.inside[i] && !self.avoid[i] { 1.0 } else { 0.0 }).collect();
        let total: Vec<f32> = (0..wide * tall).map(|i| if target[i] { offsets.iter().map(|o| weight[(i as isize + o) as usize]).sum::<f32>().max(1.0) } else { 1.0 }).collect();
        let count = target.iter().filter(|t| **t).count();
        if count == 0 || rows.iter().all(Vec::is_empty) {
            return vec![NONE; wide * tall];
        }
        // 行ごとの、小片を取る上下の広さ。使える小片が少なければ、広げる
        let sums: Vec<usize> = std::iter::once(0).chain(rows.iter().scan(0, |sum, row| { *sum += row.len(); Some(*sum) })).collect();
        let reach: Vec<usize> = (0..tall).map(|y| (reach..tall).find(|r| sums[(y + r + 1).min(tall)] - sums[y.saturating_sub(*r)] >= wide / 2).unwrap_or(tall)).collect();
        let near = |t: usize, s: usize| good[s] && (s / wide).abs_diff(t / wide) <= reach[t / wide];
        let anywhere = |t: usize, dice: &mut Dice| {
            (0..12).find_map(|_| {
                let y = (t / wide) as isize + dice.around(reach[t / wide]);
                let row = rows.get(usize::try_from(y).ok()?)?;
                (!row.is_empty()).then(|| row[dice.below(row.len())])
            }).unwrap_or(NONE)
        };
        let mut best: Vec<u32> = (0..wide * tall).map(|t| {
            if !target[t] {
                return NONE;
            }
            let old = before.as_ref().and_then(|(best, small)| {
                let (x, y) = ((t % wide / 2).min(small - 1), (t / wide / 2).min(best.len() / small - 1));
                let s = best[y * small + x] as usize;
                let s = if s == NONE as usize { return None } else { (s / small * 2 + t / wide % 2) * wide + s % small * 2 + t % wide % 2 };
                (s < good.len() && near(t, s)).then_some(s as u32)
            });
            old.unwrap_or_else(|| anywhere(t, &mut Dice::new(t, 7)))
        }).collect();
        let mut used = vec![0.0f32; wide * tall];
        let ideal = count as f32 / good.iter().filter(|g| **g).count() as f32;
        for round in 0..rounds {
            let colors = &self.colors;
            let apart = |t: usize, s: usize, limit: f32| -> f32 {
                let all = total[t];
                let rise = ((s / wide) as f32 - (t / wide) as f32) / reach[t / wide] as f32;
                let mut sum = (RISE * rise * rise + spread * (used[s] / ideal).min(4.0)) * all;
                for (k, o) in offsets.iter().enumerate() {
                    let (a, b) = ((t as isize + o) as usize, (s as isize + o) as usize);
                    let (p, q) = (colors[a], colors[b]);
                    let (r, g, b) = (p[0] - q[0], p[1] - q[1], p[2] - q[2]);
                    sum += weight[a] * (r * r + g * g + b * b);
                    if k % 7 == 6 && sum > limit * all {
                        return f32::MAX;
                    }
                }
                sum / all
            };
            let mut costs: Vec<f32> = parallel(tall, |y| (y * wide..(y + 1) * wide).map(|t| if best[t] == NONE { f32::MAX } else { apart(t, best[t] as usize, f32::MAX) }).collect::<Vec<_>>()).concat();
            for sweep in 0..3 {
                let old = &best;
                let found = parallel(tall, |y| (y * wide..(y + 1) * wide).map(|t| {
                    let (mut spot, mut cost) = (old[t], costs[t]);
                    if !target[t] {
                        return (spot, cost);
                    }
                    let mut dice = Dice::new(t, round * 16 + sweep + 100);
                    let mut test = |s: isize| {
                        if s >= 0 && (s as usize) < good.len() && near(t, s as usize) && s as u32 != spot {
                            let new = apart(t, s as usize, cost);
                            if new < cost {
                                (spot, cost) = (s as u32, new);
                            }
                        }
                    };
                    // となりの小片が見つけた所の、続き
                    for step in [1, -1, wide as isize, -(wide as isize), 4, -4, 4 * wide as isize, -4 * wide as isize] {
                        let n = t as isize + step;
                        if n >= 0 && (n as usize) < old.len() && old[n as usize] != NONE {
                            test(old[n as usize] as isize - step);
                        }
                    }
                    let mut span = wide / 2;
                    let from = old[t];
                    while span > 0 && from != NONE {
                        let s = from as isize + dice.around(span) + dice.around(span.min(reach[t / wide])) * wide as isize;
                        test(s);
                        span /= 2;
                    }
                    for _ in 0..3 {
                        let s = anywhere(t, &mut dice);
                        if s != NONE {
                            test(s as isize);
                        }
                    }
                    (spot, cost)
                }).collect::<Vec<_>>()).concat();
                (best, costs) = found.into_iter().unzip();
            }
            // 小片ごとの、使われた回数
            if spread > 0.0 {
                used.fill(0.0);
                for s in best.iter().filter(|s| **s != NONE) {
                    offsets.iter().for_each(|o| used[(*s as isize + o) as usize] += 1.0 / SPOTS as f32);
                }
            }
            // 重なる小片の色を、よく合う物ほど重くして混ぜる。最後は、ほとんど一番よい物だけにして、ぼやけさせない
            let mut some: Vec<f32> = costs.iter().copied().filter(|c| *c < f32::MAX).collect();
            some.sort_unstable_by(f32::total_cmp);
            let usual = some.get(some.len() * 3 / 4).copied().unwrap_or(1.0) + 1.0;
            let sharp = if last && round + 1 == rounds { 8.0 } else { 1.0 };
            let new = parallel(tall, |y| (y * wide..(y + 1) * wide).map(|q| {
                if !self.hole[q] {
                    return self.colors[q];
                }
                let (mut sum, mut all) = ([0.0; 3], 0.0);
                for o in offsets {
                    let t = q as isize - o;
                    if t < 0 || t as usize >= best.len() || best[t as usize] == NONE || !target[t as usize] {
                        continue;
                    }
                    let t = t as usize;
                    let color = self.colors[(best[t] as isize + o) as usize];
                    let w = sure[t] * (-costs[t] / usual * sharp).exp() + 1e-12;
                    (0..3).for_each(|c| sum[c] += color[c] * w);
                    all += w;
                }
                if all > 0.0 { sum.map(|v| v / all) } else { self.colors[q] }
            }).collect::<Vec<_>>()).concat();
            self.colors = new;
        }
        best
    }
}
