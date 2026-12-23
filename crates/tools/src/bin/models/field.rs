// 点ごとの値を、値のない所へなだらかに広げる。細かい升目に値がなければ、だんだん粗い升目の値を使う
use std::collections::HashMap;
use varm::math::Vec3;

const CELL: f32 = 0.006; // 一番細かい升目の大きさ（m）
const STEPS: usize = 6; // まわり 20cm ほどまで広げる

type Cells = HashMap<[i32; 3], [f32; 4]>; // 値の和と、その重さ

pub struct Field(Vec<Cells>);

impl Field {
    pub fn new(points: impl Iterator<Item = (Vec3, [f32; 3])>) -> Field {
        Field::within(points, STEPS)
    }

    // count が少ないほど、値を近くまでしか広げない（4 なら 5cm ほど）
    pub fn within(points: impl Iterator<Item = (Vec3, [f32; 3])>, count: usize) -> Field {
        let mut steps = vec![Cells::new()];
        for (p, value) in points {
            add(steps[0].entry([p.x, p.y, p.z].map(|v| (v / CELL).floor() as i32)).or_default(), value, 1.0);
        }
        for step in 1..count {
            let mut wide = Cells::new();
            for (key, [a, b, c, all]) in &steps[step - 1] {
                // 点の多い升目に引きずられないように、どの升目も同じ重さにする
                add(wide.entry(key.map(|v| v >> 1)).or_default(), [a, b, c].map(|v| v / all), all.min(1.0));
            }
            steps.push(wide);
        }
        Field(steps)
    }

    // 点 p での値。近くに値がなければ None
    pub fn at(&self, p: Vec3) -> Option<[f32; 3]> {
        let (mut out, mut left) = ([0.0; 4], 1.0);
        for (step, cells) in self.0.iter().enumerate() {
            let size = CELL * (1 << step) as f32;
            let at = [p.x, p.y, p.z].map(|v| v / size - 0.5);
            let (low, part) = (at.map(|v| v.floor() as i32), at.map(|v| v - v.floor()));
            let mut sum = [0.0; 4];
            for corner in 0..8 {
                let bit = |k: usize| corner >> k & 1;
                if let Some([a, b, c, all]) = cells.get(&[0, 1, 2].map(|k| low[k] + bit(k))) {
                    let near: f32 = (0..3).map(|k| if bit(k) == 1 { part[k] } else { 1.0 - part[k] }).product();
                    add(&mut sum, [a, b, c].map(|v| v / all), all.min(1.0) * near);
                }
            }
            // 点は面の上に並ぶので、升目の半分に値があれば十分
            let share = (sum[3] * 2.0).min(1.0) * left;
            if share > 0.0 {
                add(&mut out, [sum[0], sum[1], sum[2]].map(|v| v / sum[3]), share);
                left -= share;
            }
        }
        (out[3] > 1e-3).then(|| [out[0], out[1], out[2]].map(|v| v / out[3]))
    }
}

fn add(sum: &mut [f32; 4], value: [f32; 3], weight: f32) {
    (0..3).for_each(|k| sum[k] += value[k] * weight);
    sum[3] += weight;
}
