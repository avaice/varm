pub fn data(path: &str) -> Option<Vec<u8>> {
    let full = format!("{}/target/testdata/{path}", env!("CARGO_MANIFEST_DIR"));
    let found = std::fs::read(full).ok();
    if found.is_none() {
        note(&format!("skipped: no {path} (run python3 tools/testdata.py)"));
    }
    found
}

/// target/testdata の下のディレクトリにあるファイル名
pub fn list(dir: &str) -> Vec<String> {
    let full = format!("{}/target/testdata/{dir}", env!("CARGO_MANIFEST_DIR"));
    let Ok(entries) = std::fs::read_dir(full) else {
        note(&format!("skipped: no {dir} (run python3 tools/testdata.py)"));
        return Vec::new();
    };
    let mut names: Vec<String> = entries.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// 通ったテストの出力は隠されるので、直接書く
pub fn note(message: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{message}");
}

/// xorshift。再現できるように種は固定で使う
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

/// 乱数で決めた大きさに区切る
pub fn random_chunks<'a>(data: &'a [u8], rng: &mut Rng, max: usize) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut rest = data;
    while !rest.is_empty() {
        let (head, tail) = rest.split_at((rng.below(max) + 1).min(rest.len()));
        out.push(head);
        rest = tail;
    }
    out
}
