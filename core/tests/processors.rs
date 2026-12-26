//! Checks the processors against SingleStepTests' recordings, if they're about:
//! MACSNES_65816_TESTS and MACSNES_SPC700_TESTS say where their v1 folders are.
//! (https://github.com/SingleStepTests/65816 and …/spc700)

use serde_json::Value;
use snes_core::{cpu, spc700};
use std::collections::HashMap;

#[derive(Default)]
struct Flat {
    ram: HashMap<u32, u8>,
    /// Address, value, and r, w or - for every cycle.
    seen: Vec<(u32, u8, char)>,
}
impl Flat {
    fn new(v: &Value) -> Flat {
        Flat { ram: v.as_array().unwrap().iter().map(|p| (p[0].as_u64().unwrap() as u32, p[1].as_u64().unwrap() as u8)).collect(), seen: vec![] }
    }
}
impl cpu::Bus for Flat {
    fn read(&mut self, a: u32) -> u8 {
        let v = self.ram.get(&a).copied().unwrap_or(0);
        self.seen.push((a, v, 'r'));
        v
    }
    fn write(&mut self, a: u32, v: u8) {
        self.ram.insert(a, v);
        self.seen.push((a, v, 'w'));
    }
    fn idle(&mut self) {
        self.seen.push((0, 0, '-'));
    }
    fn lines(&self) -> u8 {
        0
    }
    fn ack_nmi(&mut self) {}
}
impl spc700::Bus for Flat {
    fn read(&mut self, a: u16) -> u8 {
        cpu::Bus::read(self, a as u32)
    }
    fn write(&mut self, a: u16, v: u8) {
        cpu::Bus::write(self, a as u32, v);
    }
    fn idle(&mut self) {
        cpu::Bus::idle(self);
    }
}

fn ram_is(v: &Value, f: &Flat) -> bool {
    v.as_array().unwrap().iter().all(|p| f.ram.get(&(p[0].as_u64().unwrap() as u32)).copied().unwrap_or(0) == p[1].as_u64().unwrap() as u8)
}
fn files(var: &str) -> Vec<std::path::PathBuf> {
    let Ok(d) = std::env::var(var) else { return vec![] };
    let mut l: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    l.sort();
    l
}
/// How many of each file's to try.
fn most() -> usize {
    std::env::var("MACSNES_TESTS_EACH").ok().and_then(|v| v.parse().ok()).unwrap_or(1000)
}
fn run(var: &str, one: impl Fn(&Value) -> Result<(), String> + Sync) {
    let l = files(var);
    let bad = std::sync::Mutex::new(vec![]);
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| {
                while let Some(p) = l.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let tests: Vec<Value> = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
                    let wrong: Vec<_> = tests.iter().take(most()).filter_map(|t| one(t).err().map(|e| format!("{}: {e}", t["name"]))).collect();
                    if !wrong.is_empty() {
                        bad.lock().unwrap().push(format!("{}: {} wrong, such as {}", p.file_name().unwrap().to_string_lossy(), wrong.len(), wrong[0]));
                    }
                }
            });
        }
    });
    let mut bad = bad.into_inner().unwrap();
    bad.sort();
    assert!(bad.is_empty(), "{} of {} files:\n{}", bad.len(), l.len(), bad.join("\n"));
}

#[test]
fn the_65816() {
    run("MACSNES_65816_TESTS", |t| {
        let g = |s: &str, k: &str| t[s][k].as_u64().unwrap();
        let load = |s: &str| {
            let g = |k| g(s, k);
            let mut c = cpu::Cpu::default();
            (c.a, c.x, c.y, c.s, c.d, c.pc) = (g("a") as u16, g("x") as u16, g("y") as u16, g("s") as u16, g("d") as u16, g("pc") as u16);
            (c.db, c.pb, c.p, c.e) = (g("dbr") as u8, g("pbr") as u8, g("p") as u8, g("e") != 0);
            // (Emulation mode's stack is in page 1, wherever the test says it begins.)
            if c.e && s == "initial" { c.s = 0x100 | c.s & 0xFF; }
            c
        };
        let show = |c: &cpu::Cpu| format!("a{:04x} x{:04x} y{:04x} s{:04x} d{:04x} db{:02x} pb{:02x} pc{:04x} p{:02x} e{}", c.a, c.x, c.y, c.s, c.d, c.db, c.pb, c.pc, c.p, c.e as u8);
        let (mut c, want) = (load("initial"), load("final"));
        let mut f = Flat::new(&t["initial"]["ram"]);
        let cycles = t["cycles"].as_array().unwrap();
        // (A block move's cut off after a hundred cycles, wherever it is.)
        let block = matches!(f.ram.get(&c.at()), Some(0x44 | 0x54));
        while f.seen.is_empty() || block && f.seen.len() + 7 <= cycles.len() {
            c.step(&mut f);
        }
        if block && cycles.len() % 7 != 0 {
            return Ok(());
        }
        if show(&c) != show(&want) {
            return Err(format!("{} not {}", show(&c), show(&want)));
        }
        if !ram_is(&t["final"]["ram"], &f) {
            return Err("memory".into());
        }
        if matches!(f.seen.first(), Some((_, 0xCB | 0xDB, _))) {
            return Ok(());
        }
        // What every cycle was, by its flags: VDA, VPA, VPB and RWB.
        let cycle = |c: &Value| -> (u32, u8, char) {
            let k = c[2].as_str().unwrap();
            if !k.contains('d') && !k.contains('p') && !k.contains('v') { return (0, 0, '-') }
            (c[0].as_u64().unwrap() as u32, c[1].as_u64().unwrap_or(0) as u8, if k.contains('w') { 'w' } else { 'r' })
        };
        let want: Vec<_> = cycles.iter().map(cycle).collect();
        if want != f.seen { return Err(format!("cycles {:x?} not {:x?}", f.seen, want)) }
        Ok(())
    });
}

#[test]
fn the_spc700() {
    run("MACSNES_SPC700_TESTS", |t| {
        let load = |s: &str| {
            let g = |k: &str| t[s][k].as_u64().unwrap();
            spc700::Spc { a: g("a") as u8, x: g("x") as u8, y: g("y") as u8, sp: g("sp") as u8, pc: g("pc") as u16, psw: g("psw") as u8, stopped: false }
        };
        let show = |c: &spc700::Spc| format!("a{:02x} x{:02x} y{:02x} sp{:02x} pc{:04x} psw{:02x}", c.a, c.x, c.y, c.sp, c.pc, c.psw);
        let (mut c, want) = (load("initial"), load("final"));
        let mut f = Flat::new(&t["initial"]["ram"]);
        c.step(&mut f);
        if show(&c) != show(&want) {
            return Err(format!("{} not {}", show(&c), show(&want)));
        }
        if !ram_is(&t["final"]["ram"], &f) {
            return Err("memory".into());
        }
        if c.stopped {
            return Ok(());
        }
        let want: Vec<_> = t["cycles"].as_array().unwrap().iter().map(|c| match c[2].as_str().unwrap() {
            "wait" => (0, 0, '-'),
            k => (c[0].as_u64().unwrap() as u32, c[1].as_u64().unwrap_or(0) as u8, if k == "write" { 'w' } else { 'r' }),
        }).collect();
        // (A read whose value isn't used may be anywhere.)
        if want.len() != f.seen.len() || want.iter().zip(&f.seen).any(|(w, g)| (w.2 == 'w' || g.2 == 'w') && w != g) {
            return Err(format!("cycles {:x?} not {:x?}", f.seen, want));
        }
        Ok(())
    });
}
