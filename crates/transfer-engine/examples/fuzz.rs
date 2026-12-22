//! Damages sound files in many ways and reads each one. A reader must answer every one with a file or a plain message:
//! never a panic, a hang, or memory out of proportion.
//!
//!     cargo run --release -p transfer-engine --example fuzz -- 50 [folder of more files]
//!
//! It starts from the files in tests/fixtures, each converted into every format it can become. Parts of archives and
//! compressed files are damaged inside as well, so the damage gets past the wrapping. The same number of the first
//! argument after a colon ("50:7") starts from another seed. A finding is kept in target/fuzz-found.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use transfer_engine::*;
use transfer_model::ReadOptions;

/// Counts what each thread asks for at once and holds, so a file that asks for too much is seen.
struct Counting;
thread_local! {
    static NOW: Cell<isize> = const { Cell::new(0) };
    static MOST: Cell<isize> = const { Cell::new(0) };
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let _ = NOW.try_with(|n| {
            n.set(n.get() + l.size() as isize);
            let _ = MOST.try_with(|m| m.set(m.get().max(n.get())));
        });
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let _ = NOW.try_with(|n| n.set(n.get() - l.size() as isize));
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static A: Counting = Counting;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn to(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn damage(b: &mut Vec<u8>, r: &mut Rng) {
    for _ in 0..1 + r.to(4) {
        if b.is_empty() {
            return;
        }
        // Headers are small and matter most, so half of the damage goes there.
        let span = if r.to(2) == 0 { b.len().min(600) } else { b.len() };
        let at = r.to(span);
        match r.to(9) {
            0 => b[at] ^= 1 << r.to(8),
            1 => b[at] = r.next() as u8,
            2 => {
                let v = [0i32, -1, i32::MAX, i32::MIN, 255, 65536, 1, 0x7f7f_7f7f][r.to(8)];
                let v = if r.to(2) == 0 { v.to_le_bytes() } else { v.to_be_bytes() };
                for (k, x) in v.iter().enumerate() {
                    if let Some(c) = b.get_mut(at + k) {
                        *c = *x;
                    }
                }
            }
            3 => {
                let v = [f64::NAN, f64::INFINITY, -1e308, 1e18, f64::MAX][r.to(5)].to_le_bytes();
                for (k, x) in v.iter().enumerate() {
                    if let Some(c) = b.get_mut(at + k) {
                        *c = *x;
                    }
                }
            }
            4 => b.truncate(at),
            5 => drop(b.drain(at..(at + 1 + r.to(40)).min(b.len()))),
            6 => {
                let piece = b[at..(at + 1 + r.to(200)).min(b.len())].to_vec();
                let to = r.to(b.len());
                b.splice(to..to, piece);
            }
            7 => {
                let n = 1 + r.to(20);
                let from = r.to(b.len());
                for k in 0..n {
                    if at + k < b.len() && from + k < b.len() {
                        b[at + k] = b[from + k];
                    }
                }
            }
            _ => {
                // Numbers written as text, as in XML and CSV.
                if let Some(d) = (at..b.len()).find(|k| b[*k].is_ascii_digit()) {
                    let big: &[u8] = [&b"99999999999"[..], b"-1", b"4294967296", b"1e400", b"", b"0"][r.to(6)];
                    b.splice(d..d + 1, big.iter().copied());
                }
            }
        }
    }
}

type Parts = Vec<(String, Vec<u8>)>;

fn unzip(b: &[u8]) -> Option<Parts> {
    let mut z = zip::ZipArchive::new(Cursor::new(b)).ok()?;
    let mut v = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).ok()?;
        let name = f.name().ok()?.to_string();
        let mut c = Vec::new();
        f.read_to_end(&mut c).ok()?;
        v.push((name, c));
    }
    Some(v)
}

fn zipped(p: &Parts) -> Option<Vec<u8>> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (n, b) in p {
        z.start_file(n.as_str(), zip::write::SimpleFileOptions::default()).ok()?;
        z.write_all(b).ok()?;
    }
    Some(z.finish().ok()?.into_inner())
}

struct Base {
    name: String,
    raw: Vec<u8>,
    parts: Option<Parts>,
    plain: Option<Vec<u8>>,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let first = args.next().unwrap_or_else(|| "50".into());
    let (secs, seed) = first.split_once(':').unwrap_or((&first, "1"));
    let (secs, seed): (u64, u64) = (secs.parse().expect("seconds"), seed.parse().expect("a seed"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let found = root.join("target/fuzz-found");
    std::fs::create_dir_all(&found).unwrap();
    let work = tempfile::tempdir().unwrap();
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("tests/fixtures")).unwrap().flatten().map(|f| f.path()).collect();
    if let Some(d) = args.next() {
        files.extend(std::fs::read_dir(d).unwrap().flatten().map(|f| f.path()).filter(|p| p.is_file()));
    }
    for (n, t) in [("talk.txt", "Ann: One.\nBo: Two \u{e9}.\nAnn: Three.\n"), ("talk.vtt", "WEBVTT\n\n00:01.000 --> 00:02.000\n<v Bo>Hello &amp; <i>you</i>\n"), ("talk.srt", "1\n00:00:01,000 --> 00:00:02,000\nBo: Hi\n"), ("codes.csv", "code,parent,definition,color\nCost,,What it costs,#ff0000\nFare,Cost,,\n")] {
        std::fs::write(work.path().join(n), t).unwrap();
        files.push(work.path().join(n));
    }
    let mut bases = Vec::new();
    let mut add = |p: &Path| {
        let raw = std::fs::read(p).unwrap();
        let plain = raw.starts_with(&[0x1f, 0x8b]).then(|| {
            let mut v = Vec::new();
            flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut v).unwrap();
            v
        });
        bases.push(Base { name: p.file_name().unwrap().to_string_lossy().into(), parts: raw.starts_with(b"PK").then(|| unzip(&raw)).flatten(), plain, raw });
    };
    for f in &files {
        add(f);
        let Ok(o) = open(f, None, &ReadOptions::default()) else { continue };
        for t in o.targets() {
            for v in if t == Format::Sas { vec![5, 8] } else { vec![8] } {
                let mut to = Target::new(t);
                to.write.xpt_version = v;
                to.write.choices.long_text = transfer_model::LongText::Cut;
                let out = work.path().join(format!("{}-{v}.{}", f.file_stem().unwrap().to_string_lossy(), t.ext()));
                if transfer(&o, &Selection::default(), &to, &out).is_ok() {
                    add(&out);
                }
            }
        }
    }
    println!("{} starting files", bases.len());

    let panics: Arc<Mutex<BTreeMap<String, u64>>> = Arc::default();
    let p = panics.clone();
    thread_local!(static HIT: Cell<bool> = const { Cell::new(false) });
    std::panic::set_hook(Box::new(move |i| {
        HIT.with(|h| h.set(true));
        let at = i.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let what = i.payload().downcast_ref::<String>().cloned().or_else(|| i.payload().downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        *p.lock().unwrap().entry(format!("{at} {}", what.chars().take(120).collect::<String>())).or_default() += 1;
    }));
    // The fuzzer has to see a fault before its silence means anything.
    let before = NOW.with(Cell::get);
    MOST.with(|m| m.set(before));
    drop(std::hint::black_box(Vec::<u8>::with_capacity(800_000_000)));
    assert!(MOST.with(Cell::get) - before >= 800_000_000, "memory is not seen");
    drop(std::panic::catch_unwind(|| panic!("planted")));
    assert!(HIT.with(Cell::get) && panics.lock().unwrap().len() == 1, "a panic is not seen");
    panics.lock().unwrap().clear();
    let runs = AtomicU64::new(0);
    let good = AtomicU64::new(0);
    let slow: Mutex<HashMap<String, (f64, f64)>> = Mutex::default();
    let running: Vec<Mutex<Option<(Instant, PathBuf)>>> = (0..14).map(|_| Mutex::new(None)).collect();
    let end = Instant::now() + Duration::from_secs(secs);
    let over = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|sc| {
        for (k, slot) in running.iter().enumerate() {
            let (bases, runs, good, slow, found, work) = (&bases, &runs, &good, &slow, &found, work.path());
            sc.spawn(move || {
                let mut r = Rng(seed.wrapping_mul(1_000_003) + k as u64);
                while Instant::now() < end {
                    let b = &bases[r.to(bases.len())];
                    let bytes = match (&b.parts, &b.plain) {
                        (Some(p), _) if r.to(8) > 0 => {
                            let mut p = p.clone();
                            let i = r.to(p.len());
                            damage(&mut p[i].1, &mut r);
                            zipped(&p).unwrap_or_default()
                        }
                        (_, Some(p)) if r.to(8) > 0 => {
                            let mut p = p.clone();
                            damage(&mut p, &mut r);
                            p
                        }
                        _ => {
                            let mut v = b.raw.clone();
                            damage(&mut v, &mut r);
                            v
                        }
                    };
                    let path = work.join(format!("t{k}-{}", b.name));
                    std::fs::write(&path, &bytes).unwrap();
                    *slot.lock().unwrap() = Some((Instant::now(), path.clone()));
                    HIT.with(|h| h.set(false));
                    let start = NOW.with(Cell::get);
                    MOST.with(|m| m.set(start));
                    let t0 = Instant::now();
                    if let Ok(o) = open(&path, None, &ReadOptions::default()) {
                        good.fetch_add(1, Ordering::Relaxed);
                        let t = o.targets();
                        if !t.is_empty() {
                            drop(check(&o, &Selection::default(), &Target::new(t[r.to(t.len())])));
                        }
                    }
                    let (took, most) = (t0.elapsed().as_secs_f64(), (MOST.with(Cell::get) - start) as f64 / 1e6);
                    *slot.lock().unwrap() = None;
                    let n = runs.fetch_add(1, Ordering::Relaxed);
                    let bad = HIT.with(Cell::get);
                    if bad || took > 5.0 || most > 700.0 {
                        std::fs::copy(&path, found.join(format!("{n}-{}", b.name))).unwrap();
                        if !bad {
                            slow.lock().unwrap().insert(format!("{n}-{}", b.name), (took, most));
                        }
                    }
                }
            });
        }
        // A reader that never comes back would hold the program open. It is named, and the program ends.
        sc.spawn(|| {
            while Instant::now() < end + Duration::from_secs(1) {
                std::thread::sleep(Duration::from_millis(500));
                for s in &running {
                    if let Some((t, p)) = &*s.lock().unwrap() {
                        if t.elapsed() > Duration::from_secs(20) {
                            drop(std::fs::copy(p, found.join(format!("hang-{}", p.file_name().unwrap().to_string_lossy()))));
                            println!("HANG {}", p.display());
                            std::process::exit(2);
                        }
                    }
                }
                if over.load(Ordering::Relaxed) {
                    break;
                }
            }
        });
    });
    println!("{} damaged files read, {} of them still sound enough to open", runs.load(Ordering::Relaxed), good.load(Ordering::Relaxed));
    let panics = panics.lock().unwrap();
    for (p, n) in panics.iter() {
        println!("PANIC {n} times at {p}");
    }
    let slow = slow.lock().unwrap();
    for (n, (t, m)) in slow.iter() {
        println!("HEAVY {n}: {t:.1} s, {m:.0} MB");
    }
    println!("{}", if panics.is_empty() && slow.is_empty() { "No panic, no hang and no runaway memory" } else { "FAILED" });
    std::process::exit(i32::from(!panics.is_empty() || !slow.is_empty()));
}
