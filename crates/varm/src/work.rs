// 仕事を分ける相手。複数のコアを使えるかは OS によるので、外から渡してもらう
use alloc::vec::Vec;

pub const BAND: usize = 16; // ひとまとまりで受け持つ行の数

pub trait Workers {
    // items を全部 job に渡し、終わるまで待つ。順番は決まっていない
    fn each<T: Send>(&self, items: Vec<T>, job: impl Fn(T) + Sync);
}

// 1 つのコアで順に行う
pub struct Alone;

impl Workers for Alone {
    fn each<T: Send>(&self, items: Vec<T>, job: impl Fn(T) + Sync) {
        items.into_iter().for_each(job);
    }
}
