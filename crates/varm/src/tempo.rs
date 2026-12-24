// 1 枚にかかった時間から、描く細かさと、1 枚の間に作る面の絵の量を決める。
// 重い場面では少し粗く描いて拡大し、いつも同じ速さで動くようにする
const GOAL: f32 = 15.6;  // 1 枚の時間の上限（ms）。60 FPS なら 16.7 ms で、その中に OS の分の余裕を残す
const CALM: f32 = 0.80;  // GOAL のこの割合より軽い間が続いたら、細かく戻す
const FULL: usize = 16;  // 描く細かさの段。FULL で実寸
const LEAST: usize = 5;
// 面の絵を作る量（画素）の下限と上限。1 万画素で 0.2 ms ほど。動きながらでも、見える所の 98% を上限で、85% を下限で、
// 本当の細かさにできる。下限をこれより下げるより、描く大きさを少し下げる方が、きれいに見える
const TEXELS: (usize, usize) = (30_000, 100_000);

pub struct Tempo {
    share: usize,
    texels: usize,
    mean: f32, // 最近の 1 枚の時間（ms）
    wait: u32, // 変えた効果が出るまで待つ枚数
    calm: u32, // 軽い枚数の続いた数
}

impl Default for Tempo {
    fn default() -> Tempo { Tempo { share: FULL, texels: TEXELS.1, mean: 0.0, wait: 0, calm: 0 } }
}

impl Tempo {
    // 描く大きさの、縦と横の割合
    pub fn share(&self) -> f32 {
        self.share as f32 / FULL as f32
    }

    pub fn texels(&self) -> usize {
        self.texels
    }

    // 1 枚に ms かかった
    pub fn spent(&mut self, ms: f32) {
        // 重くなったらすぐに、軽くなったらゆっくり変える。読み込みなどで 1 枚だけ長くかかった分は、大きく数えない
        let ms = ms.min(GOAL * 2.5);
        self.mean += (ms - self.mean) * if ms > self.mean { 0.25 } else { 0.08 };
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        if self.mean > GOAL {
            self.calm = 0;
            if self.texels > TEXELS.0 {
                self.texels = (self.texels / 2).max(TEXELS.0);
                self.wait = 4;
            } else if self.share > LEAST {
                // 描く時間の 2 / 3 くらいが、画素の数に比例する
                let over = (self.mean / GOAL - 1.0) * FULL as f32 * 0.75;
                self.share = self.share.saturating_sub((over as usize).clamp(1, 4)).max(LEAST);
                self.mean = GOAL * 0.92;
                self.wait = 16;
            }
        } else if self.mean < GOAL * CALM {
            self.calm += 1;
            if self.calm >= 45 && self.share < FULL {
                self.share += 1;
                (self.calm, self.wait) = (0, 16);
            } else if self.calm >= 8 && self.share == FULL && self.texels < TEXELS.1 {
                self.texels = (self.texels * 5 / 4).min(TEXELS.1);
                (self.calm, self.wait) = (0, 4);
            }
        } else {
            self.calm = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 実寸で cost ms かかる場面を続けたときの、最後の細かさと 1 枚の時間。描く時間の 3 割は、細かさによらない
    fn settle(tempo: &mut Tempo, cost: f32, frames: usize) -> (f32, f32) {
        let mut last = 0.0;
        for _ in 0..frames {
            last = cost * (0.3 + 0.7 * tempo.share() * tempo.share()) + tempo.texels() as f32 / 50_000.0;
            tempo.spent(last);
        }
        (tempo.share(), last)
    }

    #[test]
    fn light_scene_keeps_the_full_size() {
        let mut tempo = Tempo::default();
        assert_eq!(settle(&mut tempo, 10.0, 600).0, 1.0);
        assert_eq!(tempo.texels(), TEXELS.1);
    }

    #[test]
    fn heavy_scene_gets_coarser_until_it_fits_and_comes_back() {
        let mut tempo = Tempo::default();
        let (share, ms) = settle(&mut tempo, 24.0, 300);
        assert!(share < 1.0 && share > 0.5 && ms <= GOAL, "{share} {ms}");
        // 落ち着いたら、行ったり来たりしない
        let (again, _) = settle(&mut tempo, 24.0, 600);
        assert_eq!(share, again);
        assert_eq!(settle(&mut tempo, 8.0, 1200).0, 1.0);
    }
}
