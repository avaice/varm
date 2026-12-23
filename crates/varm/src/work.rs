// 仕事を分ける相手。複数のコアを使えるかは OS によるので、外から渡してもらう
use alloc::alloc::{alloc_zeroed, handle_alloc_error};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::alloc::Layout;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, Ordering::AcqRel};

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

// 使い終わった作業場を 1 つだけ取っておき、次に使う棚。帯やページごとに確保して 0 で埋めると、その方が重い。
// 前に使った中身が残っているので、書いてから読むこと
pub(crate) struct Shelf<T: Blank>(AtomicPtr<T>);

// 全部のビットが 0 でも正しい値になる、数だけの型
pub(crate) unsafe trait Blank {}

impl<T: Blank> Default for Shelf<T> {
    fn default() -> Shelf<T> { Shelf(AtomicPtr::new(null_mut())) }
}

impl<T: Blank> Shelf<T> {
    pub fn take(&self) -> Box<T> {
        let kept = self.0.swap(null_mut(), AcqRel);
        // Safety: 棚にあるのは、put が置いた箱だけ。新しい箱は 0 で埋める（Blank）
        unsafe {
            if !kept.is_null() {
                return Box::from_raw(kept);
            }
            let layout = Layout::new::<T>();
            let made = alloc_zeroed(layout).cast::<T>();
            if made.is_null() { handle_alloc_error(layout) }
            Box::from_raw(made)
        }
    }

    pub fn put(&self, it: Box<T>) {
        let old = self.0.swap(Box::into_raw(it), AcqRel);
        if !old.is_null() {
            drop(unsafe { Box::from_raw(old) });
        }
    }
}

impl<T: Blank> Drop for Shelf<T> {
    fn drop(&mut self) {
        let kept = *self.0.get_mut();
        if !kept.is_null() {
            drop(unsafe { Box::from_raw(kept) });
        }
    }
}
