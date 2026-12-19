// 陣営ごとに、マップのどこを最近見たか。長く誰も見ていない所ほど、敵が回り込んでいるかもしれない
use crate::bot::flat;
use crate::game::{ATTACK, DEFEND, Game, Phase};
use crate::math::{Camera, Vec3, v3};
use crate::player::SPEED;
use crate::scene::Scene;
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

const GAP: f32 = 2.5; // 調べる所の間隔
const BATCH: usize = 40; // 1 周に、陣営ごとに調べる所の数
const SIGHT: f32 = 40.0; // 見張れる遠さ
const SIDE: f32 = 0.55; // 見ているとみなす向きの幅（正面からの角度の余弦）
pub const HIGH: f32 = 1.2; // 調べる所の、床からの高さ

fn cell(p: Vec3) -> (i32, i32, i32) {
    let at = |v: f32, size: f32| libm::floorf(v / size) as i32;
    (at(p.x, GAP), at(p.z, GAP), at(p.y, 2.0))
}

#[derive(Default)]
pub struct Sweep {
    pub points: Vec<Vec3>,
    cells: BTreeMap<(i32, i32, i32), usize>, // 升ごとの、points の番号
    reach: [Vec<f32>; 2], // 攻撃側と防御側が、出発点から着ける秒数
    seen: [Vec<f32>; 2],  // 陣営ごとの、最後に見た時刻
    clock: f32,           // ラウンドが始まってからの秒数
    next: usize,
}

impl Sweep {
    pub fn new(game: &Game, scene: &Scene) -> Sweep {
        let nav = &game.nav;
        let mut cells = BTreeMap::new();
        let mut picked = Vec::new();
        for (i, node) in nav.nodes.iter().enumerate() {
            if !node.edge() && !cells.contains_key(&cell(node.at)) {
                cells.insert(cell(node.at), picked.len());
                picked.push(i);
            }
        }
        let points: Vec<Vec3> = picked.iter().map(|i| nav.nodes[*i].at).collect();
        // TDM はどこからでも出てくる
        let reach = [ATTACK, DEFEND].map(|side| {
            let spawn = if side == ATTACK { scene.attack.first() } else { scene.defend.first() };
            match spawn.filter(|_| !game.deathmatch()) {
                Some(spawn) => {
                    let far = nav.spread(spawn.at);
                    picked.iter().map(|i| far[*i] / SPEED).collect()
                }
                None => vec![0.0; points.len()],
            }
        });
        let seen = [vec![0.0; points.len()], vec![0.0; points.len()]];
        Sweep { points, cells, reach, seen, clock: 0.0, next: 0 }
    }

    pub fn reset(&mut self) {
        self.seen.iter_mut().for_each(|seen| seen.fill(0.0));
        self.clock = 0.0;
    }

    // p のある升の番号
    pub fn near(&self, p: Vec3) -> Option<usize> {
        self.cells.get(&cell(p)).copied()
    }

    // team の誰も、k を見ていない秒数。敵がまだ着けない所は 0
    pub fn stale(&self, team: usize, enemy: usize, k: usize) -> f32 {
        (self.clock - self.seen[team][k].max(self.reach[enemy][k])).max(0.0)
    }
}

impl Game {
    // 生きている人の目に入っている所を、少しずつ覚える
    pub(crate) fn survey(&mut self, scene: &Scene, seconds: f32) {
        if self.phase != Phase::Fight || self.sweep.points.is_empty() {
            return;
        }
        let mut sweep = core::mem::take(&mut self.sweep);
        sweep.clock += seconds;
        let count = sweep.points.len();
        let start = sweep.next;
        sweep.next = (start + BATCH) % count;
        for team in 0..2 {
            let eyes: Vec<(Vec3, Vec3)> = self.actors.iter().filter(|actor| actor.team == team && actor.alive() && actor.blind <= 0.3).map(|actor| {
                let eye = actor.player.eye();
                (eye, Camera::new(eye, actor.player.yaw, 0.0).forward)
            }).collect();
            for k in (start..start + BATCH.min(count)).map(|k| k % count) {
                let at = sweep.points[k] + v3(0.0, HIGH, 0.0);
                let seen = eyes.iter().any(|(eye, facing)| {
                    let to = at - *eye;
                    let far = flat(to);
                    far < SIGHT && (far < 1.0 || (to.x * facing.x + to.z * facing.z) > far * SIDE) && self.sees(scene, *eye, at)
                });
                if seen {
                    sweep.seen[team][k] = sweep.clock;
                }
            }
        }
        self.sweep = sweep;
    }
}
