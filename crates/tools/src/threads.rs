// 複数のコアに仕事を分ける
use varm::work::Workers;
use std::sync::Mutex;

pub struct Threads(pub usize);

impl Threads {
    // 速いコアだけを使う。遅いコアが混じると、その終わりを待つことになる
    pub fn new() -> Threads {
        let fast = std::process::Command::new("sysctl").args(["-n", "hw.perflevel0.logicalcpu"]).output().ok();
        let fast = fast.and_then(|out| String::from_utf8(out.stdout).ok()?.trim().parse().ok());
        Threads(fast.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get())).clamp(1, 8))
    }
}

impl Workers for Threads {
    fn each<T: Send>(&self, items: Vec<T>, job: impl Fn(T) + Sync) {
        let items = Mutex::new(items.into_iter());
        let work = || loop {
            let item = items.lock().unwrap().next(); // 受け取ったら、すぐに次の人へ譲る
            let Some(item) = item else { break };
            job(item);
        };
        std::thread::scope(|scope| {
            for _ in 1..self.0 {
                scope.spawn(work);
            }
            work();
        });
    }
}
