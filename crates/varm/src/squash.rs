// 焼いた光を、ファイルに入れる間だけ小さくする。
// 明るさを 2% 刻み、色みを 1/64 刻みにして、まわりの点から予想した値との差を、よく出る値ほど短い符号（rANS）にする
use crate::baked::{BLOCK, SHIFTS, cells, points};
use crate::light::{expand, squeeze};
use crate::math::v3;
use crate::scene::Face;
use alloc::vec;
use alloc::vec::Vec;

const RATIO: f32 = 1.02; // 明るさの 1 段
const FLOOR: f32 = 0.01; // これより暗い所は、明るさの違いをそのままの幅で刻む
const TINTS: f32 = 64.0;
const SYMBOLS: usize = 512; // 差の種類
const TABLES: usize = 27; // 方向 × 明るさと色み × まわりの荒れ具合
const BITS: u32 = 12; // 出やすさの合計
const LOW: u32 = 1 << 23; // 符号の状態の下限

type Point = [i32; 9]; // 3 方向の、明るさと色み 2 つ

struct Scale([f32; SYMBOLS]);

impl Scale {
    fn new() -> Scale {
        let mut value = FLOOR;
        Scale(core::array::from_fn(|_| {
            let now = value;
            value *= RATIO;
            now
        }))
    }

    fn split(&self, color: u32) -> [i32; 3] {
        let [r, g, b] = expand(color);
        let sum = r + g + b + FLOOR;
        let above = self.0.partition_point(|v| *v < sum).clamp(1, SYMBOLS - 1);
        let level = if sum - self.0[above - 1] < self.0[above] - sum { above - 1 } else { above };
        let tint = |v: f32| (v / self.0[level] * TINTS + 0.5) as i32;
        [level as i32, tint(r), tint(b)]
    }

    fn join(&self, v: &[i32]) -> u32 {
        let sum = self.0[v[0] as usize % SYMBOLS];
        let (r, b) = (v[1] as f32 / TINTS * sum, v[2] as f32 / TINTS * sum);
        squeeze(v3(r, (sum - FLOOR - r - b).max(0.0), b))
    }
}

// 左、上、左上の点からの予想
fn guess(list: &[Point], i: usize, wide: usize, part: usize) -> i32 {
    match (i % wide > 0, i >= wide) {
        (false, false) => 0,
        (true, false) => list[i - 1][part],
        (false, true) => list[i - wide][part],
        _ => {
            let (a, b, c) = (list[i - 1][part], list[i - wide][part], list[i - wide - 1][part]);
            (a + b - c).clamp(a.min(b), a.max(b))
        }
    }
}

// 差を読み書きする表の番号。前の点や、同じ点の 1 つ目の方向が荒れていれば、差も大きい
fn table(part: usize, first: &Point, last: &Point) -> usize {
    let near = if part < 3 { last[part] } else { first[part % 3] };
    part * 3 + near.unsigned_abs().min(2) as usize
}

// 差を -256〜255 に収める
fn wrap(v: i32) -> i32 {
    (v + 256 & 511) - 256
}

// face のまとまりごとの (横, 縦) の点の数。shifts は点の粗さ
fn sizes(face: &Face, shifts: impl Iterator<Item = u32>) -> Option<Vec<(usize, usize)>> {
    let (wide, tall) = (cells(face.width), cells(face.height));
    let columns = wide.div_ceil(BLOCK);
    let count = tall.div_ceil(BLOCK) * columns;
    let sizes: Vec<(usize, usize)> = shifts.take(count).take_while(|shift| *shift <= SHIFTS).enumerate().map(|(i, shift)| (points(wide, i % columns, shift), points(tall, i / columns, shift))).collect();
    (sizes.len() == count).then_some(sizes)
}

// 表 1 つ分の、出やすさの合計を 1 << BITS に揃える
fn level(counts: &[u32]) -> Vec<u16> {
    let total: u64 = counts.iter().map(|v| *v as u64).sum();
    let mut out: Vec<u16> = counts.iter().map(|v| if *v == 0 { 0 } else { ((*v as u64) << BITS).div_ceil(total.max(1)).min((1 << BITS) - 1) as u16 }).collect();
    if total == 0 {
        (out[0], out[1]) = (1 << (BITS - 1), 1 << (BITS - 1));
    }
    loop {
        let gap = (1i32 << BITS) - out.iter().map(|v| *v as i32).sum::<i32>();
        let Some(most) = (0..out.len()).max_by_key(|i| out[*i]).filter(|_| gap != 0) else { return out };
        // 1 種類しか出ない表でも、合計を揃えるために 2 種類にする
        if gap > 0 && out[most] as i32 + gap >= 1 << BITS {
            out[(most + 1) % SYMBOLS] = gap as u16;
        } else {
            out[most] = (out[most] as i32 + gap).max(out[most] as i32 / 2).max(1) as u16;
        }
    }
}

// blocks は、face.light の順に並んだまとまり
pub fn write(faces: &[Face], blocks: &[u32], list: &[u32]) -> Vec<u8> {
    let scale = Scale::new();
    let mut symbols: Vec<(u8, u16)> = Vec::with_capacity(list.len() * 3);
    let mut counts = vec![[0u32; SYMBOLS]; TABLES];
    let mut values: Vec<Point> = Vec::new();
    for face in faces {
        let blocks = &blocks[face.light..];
        for ((wide, tall), block) in sizes(face, blocks.iter().map(|block| block & 7)).unwrap_or_default().into_iter().zip(blocks) {
            let first = (block >> 3) as usize * 3;
            values.clear();
            let mut last = Point::default();
            for (i, colors) in list[first..first + wide * tall * 3].chunks_exact(3).enumerate() {
                let mut value = Point::default();
                (0..3).for_each(|k| value[k * 3..k * 3 + 3].copy_from_slice(&scale.split(colors[k])));
                let mut gaps = Point::default();
                for part in 0..9 {
                    gaps[part] = wrap(value[part] - guess(&values, i, wide, part));
                    let (table, symbol) = (table(part, &gaps, &last), (gaps[part] & 511) as usize);
                    counts[table][symbol] += 1;
                    symbols.push((table as u8, symbol as u16));
                }
                values.push(value);
                last = gaps;
            }
        }
    }

    let mut out: Vec<u8> = Vec::new();
    let mut tables = Vec::new();
    for counts in &counts {
        let parts = level(counts);
        parts.iter().for_each(|v| out.extend(v.to_le_bytes()));
        let mut sum = 0u32;
        tables.push(parts.iter().map(|part| {
            let from = sum;
            sum += *part as u32;
            (*part as u32, from)
        }).collect::<Vec<_>>());
    }
    // 後ろから符号にすると、前から読める
    let (mut state, mut bytes) = (LOW, Vec::new());
    for (table, symbol) in symbols.iter().rev() {
        let (part, start) = tables[*table as usize][*symbol as usize];
        while state >= (LOW >> BITS << 8) * part {
            bytes.push(state as u8);
            state >>= 8;
        }
        state = (state / part << BITS) + state % part + start;
    }
    out.extend(state.to_le_bytes());
    out.extend(bytes.iter().rev());
    out
}

#[derive(Clone, Copy, Default)]
struct Slot {
    symbol: u16,
    part: u16,
    from: u16, // この値の枠の中で何番目か
}

// shifts は、face の順に並んだまとまりの粗さ
pub fn read(faces: &[Face], shifts: &[u8], data: &[u8]) -> Option<(Vec<u32>, Vec<u32>)> {
    let (head, data) = data.split_at_checked(TABLES * SYMBOLS * 2)?;
    let mut slots = Vec::with_capacity(TABLES << BITS);
    for (i, part) in head.chunks_exact(2).enumerate() {
        let part = u16::from_le_bytes([part[0], part[1]]);
        slots.extend((0..part).map(|from| Slot { symbol: (i % SYMBOLS) as u16, part, from }));
        if i % SYMBOLS == SYMBOLS - 1 && slots.len() != (i / SYMBOLS + 1) << BITS {
            return None;
        }
    }
    let (state, data) = data.split_at_checked(4)?;
    let mut state = u32::from_le_bytes(state.try_into().ok()?);
    let mut data = data.iter();
    let scale = Scale::new();
    let mut total = 0;
    for face in faces {
        total += sizes(face, shifts.get(face.light..)?.iter().map(|shift| *shift as u32))?.iter().map(|(wide, tall)| wide * tall * 3).sum::<usize>();
    }
    let (mut blocks, mut list) = (Vec::with_capacity(shifts.len()), Vec::with_capacity(total));
    let mut values: Vec<Point> = Vec::new();
    for face in faces {
        if face.light != blocks.len() {
            return None;
        }
        let shifts = shifts.get(face.light..)?;
        for ((wide, tall), shift) in sizes(face, shifts.iter().map(|shift| *shift as u32))?.into_iter().zip(shifts) {
            blocks.push((list.len() / 3) as u32 * 8 | *shift as u32);
            values.clear();
            let mut last = Point::default();
            for i in 0..wide * tall {
                let (mut value, mut gaps) = (Point::default(), Point::default());
                for part in 0..9 {
                    let slot = slots[table(part, &gaps, &last) << BITS | (state & ((1 << BITS) - 1)) as usize];
                    state = slot.part as u32 * (state >> BITS) + slot.from as u32;
                    while state < LOW {
                        state = state << 8 | *data.next()? as u32;
                    }
                    gaps[part] = wrap(slot.symbol as i32);
                    // 差は 512 で一周しているので、値も戻す。戻さないと、次の予想が書いたときとずれる
                    value[part] = guess(&values, i, wide, part) + gaps[part] & 511;
                }
                list.extend([0, 3, 6].map(|k| scale.join(&value[k..k + 3])));
                values.push(value);
                last = gaps;
            }
        }
    }
    Some((blocks, list))
}

#[cfg(test)]
mod tests {
    use super::*;

    // 真っ暗な点、影のふち、日なたの点がどう並んでも、まわりの色が崩れない
    #[test]
    fn darkness_next_to_sunlight() {
        let face = Face { points: vec![], normal: v3(0.0, 1.0, 0.0), distance: 0.0, origin: v3(0.0, 0.0, 0.0), s: v3(1.0, 0.0, 0.0), t: v3(0.0, 0.0, 1.0), width: 2.0, height: 2.0, texture: 0, uv: [0.0; 4], emit: v3(0.0, 0.0, 0.0), light: 0 };
        let (wide, tall) = (points(32, 0, 0), points(32, 0, 0));
        let mut dice = 1u32;
        let list: Vec<u32> = (0..wide * tall).flat_map(|_| {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let sun = [0.0, 0.02, 0.2, 1.0][(dice >> 30) as usize];
            [squeeze(v3(16.0 * sun, 12.8 * sun, 8.8 * sun)); 3]
        }).collect();
        let faces = [face];
        let (_, back) = read(&faces, &[0], &write(&faces, &[0], &list)).unwrap();
        for (a, b) in list.iter().zip(&back) {
            for (a, b) in expand(*a).into_iter().zip(expand(*b)) {
                assert!((a - b).abs() <= a * 0.1 + 0.02, "{a} {b}");
            }
        }
    }
}
