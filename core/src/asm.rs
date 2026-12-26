//! An assembler for the 65816 and the SPC700: enough for patching a program
//! as it runs, and for writing whole ones.
//!
//! What it makes of a source file is a LoROM cartridge. `Start`, `Nmi`, `Irq`
//! and `Brk` are where the processor goes for each.

use crate::cpu::{M, X};
use crate::disasm::{self, Mode};
use crate::expr::{self, Scope};
use std::collections::HashMap;
use std::path::Path;

pub struct Line {
    pub address: u32,
    pub bytes: Vec<u8>,
    pub source: String,
    pub file: usize,
    pub line: u32,
}

#[derive(Default)]
pub struct Program {
    pub lines: Vec<Line>,
    /// Name, value, and whether it's somewhere rather than a number.
    pub labels: Vec<(String, u32, bool)>,
    pub files: Vec<String>,
    pub title: String,
    /// Kilobytes of memory kept on the cartridge.
    pub ram: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Arch { Main, Sound }

struct Names<'a> {
    labels: &'a HashMap<String, (u32, bool)>,
    outside: &'a dyn Scope,
    at: u32,
    scope: &'a str,
    index: Option<u32>,
    /// The first name asked for.
    first: std::cell::RefCell<Option<String>>,
    missing: std::cell::RefCell<Option<String>>,
    /// The first time through, names that aren't known yet are let by.
    lenient: bool,
}
impl Scope for Names<'_> {
    fn name(&self, n: &str) -> Option<i64> {
        if let (Some(i), "i" | "I") = (self.index, n) {
            return Some(i as i64);
        }
        if n == "pc" {
            return Some(self.at as i64);
        }
        let l = n.to_lowercase();
        let key = if l.starts_with('.') { format!("{}{l}", self.scope) } else { l };
        if let Some(v) = self.labels.get(&key) {
            self.first.borrow_mut().get_or_insert(key);
            return Some(v.0 as i64);
        }
        // (Not registers: `a` and `x` are never what's meant.)
        if n.len() > 2 {
            if let Some(v) = self.outside.name(n) {
                return Some(v);
            }
        }
        if let Some(v) = crate::names::address(n) {
            return Some(v as i64);
        }
        self.missing.replace(Some(n.into()));
        // (Somewhere further on, in the same bank.)
        self.lenient.then_some((self.at & 0xFF_0000 | 0xFFFF) as i64)
    }
    fn read(&self, a: u32, n: u32) -> u32 {
        self.outside.read(a, n)
    }
}

struct Pass<'a> {
    labels: HashMap<String, (u32, bool)>,
    order: Vec<String>,
    outside: &'a dyn Scope,
    at: u32,
    /// How far what it's running at is from where it's put.
    shift: u32,
    arch: Arch,
    p: u8,
    patch: bool,
    lenient: bool,
    scope: String,
    title: String,
    ram: u32,
    rows: Vec<(u32, Vec<u8>)>,
    unknown: bool,
    /// Which of a table's being worked out.
    index: Option<u32>,
    first: Option<String>,
    places: std::collections::HashSet<String>,
}

/// Splits at commas that aren't inside anything.
fn split(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut quote, mut from) = (vec![], 0, None, 0);
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, ',') if depth == 0 => {
                out.push(s[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    if !s[from..].trim().is_empty() || !out.is_empty() {
        out.push(s[from..].trim());
    }
    out
}
fn uncomment(l: &str) -> &str {
    let mut quote = None;
    for (i, c) in l.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, ';') => return &l[..i],
            _ => {}
        }
    }
    l
}
/// How many digits a plain hex number's written with.
fn digits(s: &str) -> usize {
    match s.trim().strip_prefix('$') {
        Some(h) if !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()) => h.len(),
        _ => 0,
    }
}
fn inside(s: &str, open: char, close: char) -> Option<&str> {
    s.strip_prefix(open)?.strip_suffix(close).map(str::trim).filter(|x| {
        // (Not "(a) + (b)".)
        let mut depth = 0;
        x.chars().all(|c| { if c == open { depth += 1 } else if c == close { depth -= 1 } depth >= 0 })
    })
}

impl Pass<'_> {
    fn eval(&mut self, e: &str) -> Result<i64, String> {
        let e = e.trim();
        // <, > and ^ are the low, high and bank bytes.
        for (c, by) in [('<', 0), ('>', 8), ('^', 16)] {
            if let Some(r) = e.strip_prefix(c) {
                return Ok(self.eval(r)? >> by & 0xFF);
            }
        }
        let n = Names { labels: &self.labels, outside: self.outside, at: self.at.wrapping_add(self.shift), scope: &self.scope, index: self.index, first: Default::default(), missing: Default::default(), lenient: self.lenient };
        let v = expr::eval(e, &n);
        let (missing, first) = (n.missing.take().is_some(), n.first.take());
        if missing {
            self.unknown = true;
        }
        self.first = first;
        v
    }
    /// Somewhere in memory: so what it's called by is the name of a place.
    fn place(&mut self, e: &str) -> Result<i64, String> {
        let v = self.eval(e)?;
        if let Some(n) = self.first.take() {
            self.places.insert(n);
        }
        Ok(v)
    }
    fn fits(&self, v: i64, bytes: u32) -> Result<(), String> {
        // (Sums come out as 32 bits, whatever their sign.)
        let v = if v > i32::MAX as i64 { v as u32 as i32 as i64 } else { v };
        let top = 1i64 << (8 * bytes);
        if self.lenient || (-(top / 2)..top).contains(&v) { Ok(()) } else { Err(format!("{v} doesn’t fit in {bytes} byte{}.", if bytes == 1 { "" } else { "s" })) }
    }

    fn label(&mut self, n: &str, v: u32, place: bool) -> Result<(), String> {
        let l = n.to_lowercase();
        if !l.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '.') || !l[1..].chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("“{n}” won’t do as a name."));
        }
        let key = if l.starts_with('.') { format!("{}{l}", self.scope) } else {
            if place {
                self.scope = l.clone();
            }
            l
        };
        let name = if n.starts_with('.') { key.clone() } else { n.to_string() };
        if self.order.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
            return Err(format!("“{n}” is there twice."));
        }
        self.order.push(name);
        self.labels.insert(key, (v, place));
        Ok(())
    }

    fn statement(&mut self, s: &str) -> Result<Vec<u8>, String> {
        let (word, rest) = s.split_once(char::is_whitespace).map_or((s, ""), |(a, b)| (a, b.trim()));
        let w = word.to_lowercase();
        let w = w.trim_start_matches('.');
        let args = split(rest);
        let one = |a: &[&str]| -> Result<String, String> { if a.len() == 1 { Ok(a[0].into()) } else { Err(format!("“{w}” needs one thing after it.")) } };
        Ok(match w {
            "org" => {
                self.at = self.eval(&one(&args)?)? as u32 & 0xFF_FFFF;
                self.shift = 0;
                vec![]
            }
            // Code that'll be moved somewhere else before it runs.
            "base" => {
                self.shift = (self.eval(&one(&args)?)? as u32).wrapping_sub(self.at);
                vec![]
            }
            "endbase" => {
                self.shift = 0;
                vec![]
            }
            "arch" => {
                self.arch = match rest.to_lowercase().as_str() { "65816" => Arch::Main, "spc700" => Arch::Sound, _ => return Err("It’s “arch 65816” or “arch spc700”.".into()) };
                vec![]
            }
            "a8" => { self.p |= M; vec![] }
            "a16" => { self.p &= !M; vec![] }
            "i8" => { self.p |= X; vec![] }
            "i16" => { self.p &= !X; vec![] }
            "title" => {
                self.title = rest.trim_matches('"').into();
                vec![]
            }
            "sram" => {
                self.ram = self.eval(&one(&args)?)? as u32;
                vec![]
            }
            "db" | "dw" | "dl" | "byte" | "word" | "long" => {
                let n = match w { "db" | "byte" => 1, "dw" | "word" => 2, _ => 3 };
                let mut out = vec![];
                for a in args {
                    if n == 1 && a.len() > 2 && a.starts_with('"') && a.ends_with('"') {
                        out.extend(a[1..a.len() - 1].bytes());
                        continue;
                    }
                    let v = self.eval(a)?;
                    // (An address will do as a word: its bank's left off.)
                    if n == 1 {
                        self.fits(v, 1)?;
                    }
                    out.extend(&v.to_le_bytes()[..n]);
                }
                out
            }
            "ds" | "fill" => {
                let n = self.eval(args.first().ok_or("How many?")?)?;
                if !(0..=0x1_0000).contains(&n) {
                    return Err("That’s too many.".into());
                }
                let v = args.get(1).map_or(Ok(0), |a| self.eval(a))?;
                vec![v as u8; n as usize]
            }
            // tabw COUNT, SOMETHING: that many, of an expression with `i` in it.
            "tabb" | "tabw" => {
                if args.len() != 2 {
                    return Err("It needs how many, and what, with “i” in it.".into());
                }
                let n = self.eval(args[0])?.clamp(0, 8192) as u32;
                let mut out = vec![];
                for i in 0..n {
                    self.index = Some(i);
                    let v = self.eval(args[1]);
                    self.index = None;
                    out.extend(&v?.to_le_bytes()[..if w == "tabb" { 1 } else { 2 }]);
                }
                out
            }
            "align" => {
                let n = self.eval(&one(&args)?)?.max(1) as u32;
                vec![0; ((n - self.at.wrapping_add(self.shift) % n) % n) as usize]
            }
            "rgb" => {
                let mut out = vec![];
                for a in args {
                    let v = self.eval(a)?;
                    out.extend((((v >> 19 & 31) | (v >> 11 & 31) << 5 | (v >> 3 & 31) << 10) as u16).to_le_bytes());
                }
                out
            }
            // sine COUNT, SIZE [, MIDDLE]: once round, as bytes; or as words.
            "sine" | "sinew" => {
                if args.len() < 2 {
                    return Err("It needs how many, and how big.".into());
                }
                let (n, size) = (self.eval(args[0])?.clamp(1, 4096), self.eval(args[1])? as f64);
                let middle = args.get(2).map_or(Ok(0), |a| self.eval(a))?;
                (0..n).flat_map(|i| {
                    let v = (((i as f64 / n as f64) * std::f64::consts::TAU).sin() * size).round() as i64 + middle;
                    v.to_le_bytes()[..if w == "sine" { 1 } else { 2 }].to_vec()
                }).collect()
            }
            // Rows of pixels, a digit each: collected until there's something else.
            "gfx2" | "gfx4" | "gfx8" | "gfx7" => {
                let planes = match w { "gfx2" => 2, "gfx4" => 4, _ => w[3..].parse().unwrap() };
                let row: Vec<u8> = rest.trim_matches('"').chars().map(|c| if c == '.' { Some(0) } else { c.to_digit(36).map(|d| d as u8) }).collect::<Option<_>>().ok_or("Pixels are digits, letters after 9, or dots.")?;
                if row.is_empty() || row.len() % 8 != 0 {
                    return Err("A row’s eight pixels, or a multiple of it.".into());
                }
                self.rows.push((planes, row));
                vec![]
            }
            _ => match self.arch { Arch::Main => self.main(w, rest)?, Arch::Sound => self.sound(w, rest)? },
        })
    }

    /// The rows so far, as characters.
    fn characters(&mut self) -> Result<Vec<u8>, String> {
        let rows = std::mem::take(&mut self.rows);
        let Some((planes, first)) = rows.first() else { return Ok(vec![]) };
        let wide = first.len();
        if rows.len() % 8 != 0 || rows.iter().any(|r| r.1.len() != wide || r.0 != *planes) {
            return Err("The rows of pixels before this aren’t in eights, or aren’t all as long.".into());
        }
        let mut out = vec![];
        for block in rows.chunks(8) {
            for t in 0..wide / 8 {
                if *planes == 7 {
                    out.extend(block.iter().flat_map(|r| &r.1[t * 8..t * 8 + 8]));
                    continue;
                }
                for pair in (0..*planes).step_by(2) {
                    for r in block {
                        for p in [pair, pair + 1] {
                            out.push(r.1[t * 8..t * 8 + 8].iter().fold(0, |v, c| v << 1 | c >> p & 1));
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    fn main(&mut self, w: &str, args: &str) -> Result<Vec<u8>, String> {
        let (name, size) = match w.rsplit_once('.') {
            Some((n, "b")) => (n, 1),
            Some((n, "w")) => (n, 2),
            Some((n, "l")) => (n, 3),
            _ => (w, 0),
        };
        let name = match name { "blt" => "bcc", "bge" => "bcs", "tas" => "tcs", "tsa" => "tsc", "tad" => "tcd", "tda" => "tdc", "swa" => "xba", "ina" => "inc", "dea" => "dec", n => n };
        let ops: Vec<(u8, Mode)> = (0..=255u8).filter(|o| disasm::name(*o) == name).map(|o| (o, disasm::mode(o))).collect();
        if ops.is_empty() {
            return Err(format!("There’s no “{name}” instruction."));
        }
        let find = |m: &[Mode]| m.iter().find_map(|m| ops.iter().find(|o| o.1 == *m)).copied();
        let a = args.trim();
        let low = a.to_lowercase();
        let wrong = || format!("“{name}” can’t be used like that.");
        let emit = |op: u8, v: i64, n: usize| { let mut b = vec![op]; b.extend(&v.to_le_bytes()[..n]); b };
        use Mode::*;
        if a.is_empty() || low == "a" {
            if let Some((op, m)) = find(&[Implied, Accumulator]) {
                if m == Implied && low == "a" {
                    return Err(wrong());
                }
                return Ok(vec![op]);
            }
            return find(&[Immediate8]).filter(|_| matches!(name, "brk" | "cop" | "wdm")).map(|o| vec![o.0, 0]).ok_or(format!("“{name}” needs something after it."));
        }
        if let Some(v) = a.strip_prefix('#') {
            if name == "pea" {
                return self.main(w, v);
            }
            let (op, m) = find(&[ImmediateM, ImmediateX, Immediate8]).ok_or_else(wrong)?;
            let value = self.eval(v)?;
            let mut n = if size > 0 { size.min(2) } else { m.size(self.p) };
            if self.patch && size == 0 && m != Immediate8 && matches!(digits(v), 2 | 4) {
                n = digits(v) as u32 / 2;
            }
            if m == Immediate8 {
                n = 1;
            }
            self.fits(value, n)?;
            match name { "rep" => self.p &= !(value as u8 & 0x30), "sep" => self.p |= value as u8 & 0x30, _ => {} }
            return Ok(emit(op, value, n as usize));
        }
        let here = self.at.wrapping_add(self.shift);
        if let Some((op, m)) = find(&[Relative, RelativeLong]) {
            let t = self.eval(a)?;
            let n = if m == Relative { 1 } else { 2 };
            let off = (t as u32).wrapping_sub(here + n + 1) as u16 as i16 as i64;
            if n == 1 && !self.lenient && !(-128..128).contains(&off) {
                return Err(format!("It’s too far to branch: {off} bytes."));
            }
            return Ok(emit(op, off, n as usize));
        }
        let parts = split(a);
        if let Some((op, _)) = find(&[Block]) {
            let [from, to] = parts[..] else { return Err("It needs the bank it’s from, and the bank it’s going to.".into()) };
            // (A bank, or something in it.)
            let mut bank = |e: &str| self.eval(e).map(|v| if v > 0xFF { (v >> 16) as u8 } else { v as u8 });
            return Ok(vec![op, bank(to)?, bank(from)?]);
        }
        let index = parts.get(1).map(|s| s.to_lowercase());
        let index = index.as_deref();
        if parts.len() > 2 {
            return Err(wrong());
        }
        // In brackets
        if let Some(i) = inside(parts[0], '[', ']') {
            let v = self.place(i)?;
            let (op, m) = match index { None => find(&[IndirectLong, JumpIndirectLong]), Some("y") => find(&[IndirectLongY]), _ => None }.ok_or_else(wrong)?;
            if m != JumpIndirectLong {
                self.fits(v, 1)?;
            }
            return Ok(emit(op, v, m.size(0) as usize));
        }
        if let Some(i) = inside(parts[0], '(', ')') {
            let inner = split(i);
            let second = inner.get(1).map(|s| s.to_lowercase());
            let m = match (second.as_deref(), index) {
                (None, None) => find(&[Indirect, JumpIndirect]),
                (None, Some("y")) => find(&[IndirectY]),
                (Some("x"), None) => find(&[IndirectX, JumpIndirectX]),
                (Some("s"), Some("y")) => find(&[StackY]),
                _ => None,
            };
            if let Some((op, m)) = m {
                let v = self.place(inner[0])?;
                let n = m.size(0);
                if n == 1 {
                    self.fits(v, 1)?;
                }
                return Ok(emit(op, v, n as usize));
            }
            if index.is_some() {
                return Err(wrong());
            }
        }
        let v = self.place(parts[0])?;
        let modes = match index {
            None => [Direct, Absolute, Long],
            Some("x") => [DirectX, AbsoluteX, LongX],
            Some("y") => [DirectY, AbsoluteY, AbsoluteY],
            Some("s") => {
                self.fits(v, 1)?;
                return find(&[Stack]).map(|o| emit(o.0, v, 1)).ok_or_else(wrong);
            }
            _ => return Err(wrong()),
        };
        if let Some((op, _)) = find(&[Push16]) {
            return Ok(emit(op, v, 2));
        }
        let want = match size {
            0 => match digits(parts[0]) {
                1 | 2 => 1,
                3 | 4 => 2,
                5 | 6 => 3,
                _ if (0..0x100).contains(&v) => 1,
                // (Something in the same bank, or in every bank.)
                _ if v < 0x1_0000 || v as u32 >> 16 == here >> 16 || v as u32 >> 16 == 0x7E && v & 0xFFFF < 0x2000 => 2,
                _ if matches!(name, "jsr" | "jmp") => return Err("That’s in another bank: it needs “jsl” or “jml”.".into()),
                _ => 3,
            },
            n => n,
        };
        // As short as it can be, but no shorter than it was asked to be.
        for (i, m) in modes.iter().enumerate().skip(want as usize - 1) {
            if let Some((op, _)) = find(&[*m]) {
                return Ok(emit(op, v, i + 1));
            }
        }
        if want > 1 && size == 0 {
            if let Some((op, _)) = find(&[modes[1]]) {
                return Ok(emit(op, v, 2));
            }
        }
        Err(wrong())
    }

    fn sound(&mut self, w: &str, args: &str) -> Result<Vec<u8>, String> {
        let a: String = args.chars().filter(|c| !c.is_whitespace()).collect();
        let here = self.at.wrapping_add(self.shift);
        let mut why = None;
        let mut known = false;
        for op in 0..=255u8 {
            let t = disasm::spc_template(op);
            let (name, args) = t.split_once(' ').unwrap_or((t, ""));
            if name != w {
                continue;
            }
            known = true;
            let Some(got) = fit(args, &a) else { continue };
            // Which bit it is is part of the instruction.
            let mut out = vec![op];
            let mut ok = true;
            for c in disasm::spc_order(args) {
                let e = &got.iter().find(|g| g.0 == c).unwrap().1;
                let (e, bit) = if c == 'b' { e.rsplit_once('.').map_or((e.as_str(), "0"), |x| x) } else { (e.as_str(), "") };
                let v = match self.eval(e) {
                    Ok(v) => v,
                    Err(x) => {
                        why = Some(x);
                        ok = false;
                        break;
                    }
                };
                match c {
                    'a' => out.extend(&v.to_le_bytes()[..2]),
                    'b' => out.extend((v as u16 & 0x1FFF | bit.parse::<u16>().unwrap_or(0) << 13).to_le_bytes()),
                    'r' => {
                        // (It's from the end of the instruction, and it's always the last byte.)
                        let off = (v as u32).wrapping_sub(here + out.len() as u32 + 1) as u16 as i16;
                        if !self.lenient && !(-128..128).contains(&off) {
                            return Err(format!("It’s too far to branch: {off} bytes."));
                        }
                        out.push(off as u8);
                    }
                    _ => {
                        if c != 'u' {
                            // (The second direct page will do as the first.)
                            self.fits(if c == 'i' { v } else { v & 0xFF | v & !0x1FF }, 1)?;
                        }
                        out.push(v as u8);
                    }
                }
            }
            if ok {
                return Ok(out);
            }
        }
        Err(why.unwrap_or(if known { format!("“{w}” can’t be used like that.") } else { format!("The SPC700 has no “{w}” instruction.") }))
    }
}

/// Whether some operands are of a template's shape, and what's in its places.
fn fit(t: &str, a: &str) -> Option<Vec<(char, String)>> {
    let Some(c) = t.chars().next() else { return a.is_empty().then(Vec::new) };
    if !"dsiarbu".contains(c) {
        let f = a.chars().next()?;
        return if f.eq_ignore_ascii_case(&c) { fit(&t[1..], &a[f.len_utf8()..]) } else { None };
    }
    // As much as leaves the rest fitting. (And not what's plainly something else.)
    for end in (1..=a.len()).rev().filter(|e| a.is_char_boundary(*e)) {
        let e = &a[..end];
        if e.starts_with(['#', '!', '[', '(', '/']) || e.contains(',') || ["a", "x", "y", "ya", "sp", "psw", "c"].contains(&e.to_lowercase().as_str()) || c != 'b' && e.to_lowercase().ends_with("+x") || e.to_lowercase().ends_with("+y") {
            continue;
        }
        if let Some(mut r) = fit(&t[1..], &a[end..]) {
            r.insert(0, (c, e.into()));
            return Some(r);
        }
    }
    None
}

/// A line of source, and where it's from.
struct Source {
    file: usize,
    line: u32,
    text: String,
    /// What `incbin` had it bring in.
    data: Option<Vec<u8>>,
}

/// Reads a file's lines, and those of whatever it includes.
fn gather(p: &Path, files: &mut Vec<String>, out: &mut Vec<Source>, depth: u32) -> Result<(), String> {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if depth > 8 {
        return Err(format!("“{}” includes itself.", name(p)));
    }
    let b = std::fs::read(p).map_err(|e| format!("“{}” can’t be read: {e}.", name(p)))?;
    let file = files.len();
    files.push(p.to_string_lossy().into());
    for (i, l) in String::from_utf8_lossy(&b).lines().enumerate() {
        let t = uncomment(l).trim();
        let (word, rest) = t.split_once(char::is_whitespace).unwrap_or((t, ""));
        let other = || p.parent().unwrap_or(Path::new("")).join(rest.trim().trim_matches('"'));
        let mut s = Source { file, line: i as u32 + 1, text: l.into(), data: None };
        match word.to_lowercase().as_str() {
            "include" => {
                gather(&other(), files, out, depth + 1)?;
                continue;
            }
            "incbin" => s.data = Some(std::fs::read(other()).map_err(|e| format!("“{}” can’t be read: {e}.", name(&other())))?),
            _ => {}
        }
        out.push(s);
    }
    Ok(())
}

/// Assembles a whole program.
pub fn assemble_file(p: &Path, outside: &dyn Scope) -> Result<Program, String> {
    let (mut files, mut lines) = (vec![], vec![]);
    gather(p, &mut files, &mut lines, 0)?;
    passes(&lines, files, 0x8000, 0x30, false, outside)
}

/// Assembles some source, from an address. `p` is how wide the registers are to begin with; `patch` that it's a few instructions and not a program.
pub fn assemble(source: &str, file: &str, at: u32, p: u8, patch: bool, outside: &dyn Scope) -> Result<Program, String> {
    let lines: Vec<Source> = source.lines().enumerate().map(|(i, l)| Source { file: 0, line: i as u32 + 1, text: l.into(), data: None }).collect();
    passes(&lines, vec![file.into()], at, p, patch, outside)
}

fn passes(source: &[Source], files: Vec<String>, at: u32, p: u8, patch: bool, outside: &dyn Scope) -> Result<Program, String> {
    let mut labels = HashMap::new();
    let mut last = 0;
    for n in 0..12 {
        let mut s = Pass { labels, order: vec![], outside, at, shift: 0, arch: Arch::Main, p, patch, lenient: n == 0, scope: String::new(), title: String::new(), ram: 0, rows: vec![], unknown: false, index: None, first: None, places: Default::default() };
        let before = s.labels.clone();
        let mut out = Program { files: files.clone(), ..Program::default() };
        for l in source {
            let e = |e: String| match (source.len(), l.file) {
                (1, _) => e,
                (_, 0) => format!("Line {}: {e}", l.line),
                (_, f) => format!("{}, line {}: {e}", files[f].rsplit('/').next().unwrap(), l.line),
            };
            let mut rest = uncomment(&l.text).trim();
            if !rest.to_lowercase().starts_with("gfx") && !rest.is_empty() && !s.rows.is_empty() {
                let b = s.characters().map_err(e)?;
                let from = s.at;
                s.at = s.at.wrapping_add(b.len() as u32);
                out.lines.push(Line { address: from, bytes: b, source: String::new(), file: l.file, line: 0 });
            }
            // A name: with a colon, or a sign to say what it is.
            let word = rest.split([' ', '\t', ':', '=']).next().unwrap_or("");
            let after = rest[word.len()..].trim_start();
            if !word.is_empty() && after.starts_with(':') {
                let v = s.at.wrapping_add(s.shift);
                s.label(word, v, true).map_err(e)?;
                rest = after[1..].trim();
            } else if !word.is_empty() && (after.starts_with('=') && !after.starts_with("==") || after.to_lowercase().starts_with("equ ")) {
                let x = if after.starts_with('=') { &after[1..] } else { &after[4..] };
                let v = s.eval(x).map_err(e)?;
                s.label(word, v as u32, false).map_err(e)?;
                continue;
            }
            if rest.is_empty() {
                continue;
            }
            let here = s.at;
            let b = match &l.data {
                Some(d) => d.clone(),
                None => s.statement(rest).map_err(e)?,
            };
            if b.is_empty() {
                continue;
            }
            if (here & 0xFFFF) as usize + b.len() > 0x1_0000 {
                return Err(e("It’s gone past the end of the bank.".into()));
            }
            s.at = here & 0xFF_0000 | (here + b.len() as u32) & 0xFFFF;
            out.lines.push(Line { address: here, bytes: b, source: rest.trim().into(), file: l.file, line: l.line });
        }
        if !s.rows.is_empty() {
            let b = s.characters()?;
            out.lines.push(Line { address: s.at, bytes: b, source: String::new(), file: 0, line: 0 });
        }
        let end = out.lines.iter().map(|l| l.bytes.len()).sum::<usize>();
        let settled = n > 0 && s.labels == before && end == last;
        last = end;
        labels = s.labels;
        if settled {
            out.labels = s.order.iter().map(|o| { let v = labels[&o.to_lowercase()]; (o.clone(), v.0, v.1 || s.places.contains(&o.to_lowercase()) && !(0x2000..0x7E_0000).contains(&v.0)) }).collect();
            (out.title, out.ram) = (s.title, s.ram);
            return Ok(out);
        }
    }
    Err("It never settles: something’s size depends on where it is, and where it is on its size.".into())
}

impl Program {
    pub fn label(&self, n: &str) -> Option<u32> {
        self.labels.iter().find(|l| l.0.eq_ignore_ascii_case(n)).map(|l| l.1)
    }

    /// Makes a cartridge of it.
    pub fn rom(&self) -> Result<Vec<u8>, String> {
        let start = self.label("Start").ok_or("There’s no “Start” in it, to say where it begins.")?;
        let mut rom = vec![0u8; 0x8000];
        let mut used = vec![false; 0x8000];
        for l in &self.lines {
            for (i, b) in l.bytes.iter().enumerate() {
                let a = l.address + i as u32;
                if a & 0x8000 == 0 || a >> 16 & 0x7F > 0x3F {
                    return Err(format!("Line {}: ${a:06X} isn’t in the cartridge: it’s from $8000 to $FFFF of each bank.", l.line));
                }
                let at = ((a >> 16 & 0x7F) << 15 | a & 0x7FFF) as usize;
                if at >= rom.len() {
                    let n = (at + 1).next_power_of_two();
                    rom.resize(n, 0);
                    used.resize(n, false);
                }
                if std::mem::replace(&mut used[at], true) {
                    return Err(format!("Line {}: something’s already at ${a:06X}.", l.line));
                }
                rom[at] = *b;
            }
        }
        if used[0x7FB0..0x8000].iter().any(|u| *u) {
            return Err("$FFB0 to $FFFF is where the cartridge says what it is: nothing else can go there.".into());
        }
        let h = &mut rom[0x7FC0..0x8000];
        let title: Vec<u8> = self.title.bytes().filter(|b| (32..127).contains(b)).chain(std::iter::repeat(b' ')).take(21).collect();
        h[..21].copy_from_slice(&title);
        h[0x15] = 0x30;
        h[0x16] = if self.ram > 0 { 2 } else { 0 };
        h[0x18] = if self.ram > 0 { self.ram.next_power_of_two().trailing_zeros() as u8 } else { 0 };
        h[0x19] = 1;
        let stop = self.label("Brk").unwrap_or(start);
        for (at, name) in [(0x24, "Cop"), (0x26, "Brk"), (0x2A, "Nmi"), (0x2E, "Irq"), (0x34, "Cop"), (0x3A, "Nmi"), (0x3C, "Start"), (0x3E, "Irq")] {
            let v = self.label(name).unwrap_or(stop) as u16;
            h[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
        let size = rom.len();
        rom[0x7FD7] = (size / 1024).trailing_zeros() as u8;
        rom[0x7FDC..0x7FE0].copy_from_slice(&[0xFF, 0xFF, 0, 0]);
        let sum = rom.iter().fold(0u16, |s, b| s.wrapping_add(*b as u16));
        rom[0x7FDC..0x7FDE].copy_from_slice(&(!sum).to_le_bytes());
        rom[0x7FDE..0x7FE0].copy_from_slice(&sum.to_le_bytes());
        Ok(rom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::Nothing;

    #[test]
    fn everything_there_and_back() {
        // Every instruction of both processors, taken apart and put together again.
        for p in [0u8, 0x30] {
            for op in 0..=255u8 {
                let bytes = [op, 0x34, 0x92, 0x7F];
                let i = disasm::disassemble(0x01_8000, p, 0, &|a| bytes[(a & 3) as usize], &|_| None);
                let r = assemble(&i.text, "", 0x01_8000, p, true, &Nothing).unwrap_or_else(|e| panic!("{op:02X} {}: {e}", i.text));
                assert_eq!(r.lines[0].bytes, i.bytes, "{op:02X} {}", i.text);
            }
        }
        for op in 0..=255u8 {
            let bytes = [op, 0x34, 0x12, 0x7F];
            let i = disasm::disassemble_spc(0x400, &|a| bytes[(a & 3) as usize]);
            let r = assemble(&format!(" arch spc700\n{}", i.text), "", 0x400, 0, true, &Nothing).unwrap_or_else(|e| panic!("{op:02X} {}: {e}", i.text));
            assert_eq!(r.lines[0].bytes, i.bytes, "{op:02X} {}", i.text);
        }
    }

    #[test]
    fn a_program() {
        let s = "
        title \"TEST\"
        org $8000
Count = 3
Start:  clc
        xce
        rep #$30
        lda #Count
        ldx #Table
.loop:  dec a
        bne .loop
        lda Table,x
        sta.l $7E2000
        jsl Far
        bra Start
Table:  dw Count, <$1234, Start
        gfx2 \"01230123\"
        gfx2 \"........\"
        gfx2 \"........\"
        gfx2 \"........\"
        gfx2 \"........\"
        gfx2 \"........\"
        gfx2 \"........\"
        gfx2 \"33333333\"
After:  db \"Hi\", 5
        org $018000
Far:    rtl";
        let p = assemble(s, "t.s", 0, 0x30, false, &Nothing).unwrap();
        let all: Vec<u8> = p.lines.iter().flat_map(|l| l.bytes.clone()).collect();
        assert_eq!(all[..15], [0x18, 0xFB, 0xC2, 0x30, 0xA9, 3, 0, 0xA2, 0x1A, 0x80, 0x3A, 0xD0, 0xFD, 0xBD, 0x1A]);
        assert_eq!(p.label("After"), Some(0x801A + 6 + 16));
        let r = p.rom().unwrap();
        assert_eq!((r.len(), r[0x8000], r[0x20], r[0x21]), (0x1_0000, 0x6B, 0x55, 0x33));
        let c = crate::cart::Cart::new(&r).unwrap();
        assert!(c.sound && c.title == "TEST");
        for bad in ["lda", "frob $12", "lda ($12", "bra $9000", "ldx #$123,y", "lda nowhere"] {
            assert!(assemble(bad, "", 0x8000, 0x30, true, &Nothing).is_err(), "{bad}");
        }
    }
}
