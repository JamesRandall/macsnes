//! Names for addresses: programs' own, symbol files', the hardware's, and where source lines are.

use crate::names;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Default)]
pub struct Symbols {
    /// By where they really are: see `fold`. The last named wins.
    by_address: BTreeMap<u32, (String, u32)>,
    by_name: HashMap<String, u32>,
    pub files: Vec<String>,
    /// Address, file, line; in order. Line 0 ends some code.
    lines: Vec<(u32, u32, u32)>,
    /// Whether the cartridge's banks are 64K, so $C08000 is $008000 too.
    pub hirom: bool,
}

impl Symbols {
    pub fn new(hirom: bool) -> Symbols {
        Symbols { hirom, ..Symbols::default() }
    }
    /// One address for the places that are the same place.
    fn fold(&self, a: u32) -> u32 {
        let (bank, o) = (a >> 16 & 0xFF, a & 0xFFFF);
        if bank & 0x7F < 0x40 && o < 0x2000 {
            return 0x7E_0000 | o;
        }
        let bank = if (0x80..0xFE).contains(&bank) { bank & 0x7F } else { bank };
        let bank = if self.hirom && (0x40..0x7E).contains(&bank) && o >= 0x8000 { bank & 0x3F } else { bank };
        bank << 16 | o
    }

    pub fn len(&self) -> usize {
        self.by_name.len()
    }
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
    pub fn clear(&mut self) {
        *self = Symbols { hirom: self.hirom, ..Symbols::default() };
    }
    pub fn add(&mut self, name: &str, address: u32) {
        self.by_name.insert(name.to_lowercase(), address);
        self.by_address.insert(self.fold(address), (name.into(), address));
    }
    pub fn address(&self, name: &str) -> Option<u32> {
        // (A C compiler's names have an underscore before them.)
        let l = name.to_lowercase();
        self.by_name.get(&l).or_else(|| self.by_name.get(&format!("_{l}"))).copied().or_else(|| names::address(name))
    }
    pub fn exact(&self, a: u32) -> Option<&str> {
        self.by_address.get(&self.fold(a)).map(|s| s.0.as_str())
    }
    /// A name of its own, or the hardware's.
    pub fn label(&self, a: u32) -> Option<String> {
        self.exact(a).map(String::from).or_else(|| names::hardware(a))
    }
    /// The symbol an address is in, where that is, and how far in.
    pub fn at(&self, a: u32) -> Option<(&str, u32, u32)> {
        let a = self.fold(a);
        let (from, n) = self.by_address.range(a & 0xFF_0000..=a).next_back()?;
        // (Memory's names are for small things.)
        let most = if a >= 0x7E_0000 { 0x100 } else { 0x1000 };
        (a - from < most).then_some((n.0.as_str(), n.1, a - from))
    }
    /// "main", "main+$14".
    pub fn describe(&self, a: u32) -> Option<String> {
        names::hardware(a).or_else(|| self.at(a).map(|(s, _, off)| if off == 0 { s.into() } else { format!("{s}+${off:X}") }))
    }
    pub fn name(&self, a: u32) -> String {
        self.describe(a).unwrap_or(format!("${a:06X}"))
    }

    pub fn search(&self, text: &str, max: usize) -> Vec<(String, u32)> {
        let t = text.to_lowercase();
        let mut v: Vec<(String, u32)> = self.by_address.values().cloned().chain(names::all()).filter(|s| s.0.to_lowercase().contains(&t)).collect();
        v.sort_by_key(|s| (s.0.to_lowercase() != t, !s.0.to_lowercase().starts_with(&t), s.1));
        v.truncate(max);
        v
    }

    pub fn line(&self, a: u32) -> Option<(&str, u32)> {
        let a = self.fold(a);
        let i = self.lines.partition_point(|l| l.0 <= a);
        let l = self.lines[..i].last()?;
        (l.2 != 0).then(|| (self.files[l.1 as usize].as_str(), l.2))
    }
    /// The first address of a line, or the next with any code.
    pub fn line_address(&self, file: &str, line: u32) -> Option<(u32, u32)> {
        let tail = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or(p).to_lowercase();
        let exact: Vec<u32> = (0..self.files.len() as u32).filter(|&i| self.files[i as usize] == file).collect();
        let files = if exact.is_empty() { (0..self.files.len() as u32).filter(|&i| tail(&self.files[i as usize]) == tail(file)).collect() } else { exact };
        self.lines.iter().filter(|l| files.contains(&l.1) && l.2 >= line && l.2 < line + 20).min_by_key(|l| (l.2, l.0)).map(|l| (l.0, l.2))
    }

    /// Lines of source: where each is, how long, its file, and its number.
    fn take_lines(&mut self, mut v: Vec<(u32, u32, u32, u32)>) {
        for l in v.iter_mut() {
            l.0 = self.fold(l.0);
        }
        v.sort();
        let mut end = None;
        for (at, length, file, line) in v {
            if let Some(e) = end.filter(|e| *e < at) {
                self.lines.push((e, 0, 0));
            }
            self.lines.push((at, file, line));
            end = Some(at + length);
        }
        if let Some(e) = end {
            self.lines.push((e, 0, 0));
        }
        self.lines.sort_by_key(|l| (l.0, l.2 != 0));
    }

    /// Takes in what's known of a program that's been assembled here.
    pub fn take(&mut self, p: &crate::asm::Program) {
        for (n, a, place) in &p.labels {
            // (A constant has a value but isn't the name of a place.)
            if *place {
                self.add(n, *a);
            } else {
                self.by_name.insert(n.to_lowercase(), *a);
            }
        }
        let base = self.files.len() as u32;
        self.files.extend(p.files.iter().cloned());
        self.take_lines(p.lines.iter().filter(|l| l.line > 0).map(|l| (l.address, l.bytes.len() as u32, base + l.file as u32, l.line)).collect());
    }

    /// Reads a symbol file: WLA's or Asar's, ca65's debugging information, or a name and an address to a line however it's put.
    /// Says how many names and lines there were.
    pub fn load(&mut self, path: &Path) -> Result<(usize, usize), String> {
        let b = std::fs::read(path).map_err(|e| e.to_string())?;
        let t = String::from_utf8_lossy(&b);
        let before = (self.len(), self.lines.len());
        if t.starts_with("version\tmajor=") || t.starts_with("version major=") {
            self.debug_file(&t);
        } else {
            self.plain(&t);
        }
        if (self.len(), self.lines.len()) == before && before.0 == 0 {
            return Err("There are no symbols in it.".into());
        }
        Ok((self.len() - before.0, self.lines.len() - before.1))
    }

    fn plain(&mut self, t: &str) {
        let base = self.files.len() as u32;
        let (mut section, mut files, mut lines) = (String::new(), HashMap::new(), vec![]);
        for l in t.lines() {
            let l = l.split(';').next().unwrap().trim();
            if l.starts_with('[') && l.ends_with(']') {
                section = l.trim_matches(['[', ']']).to_lowercase();
                continue;
            }
            match section.as_str() {
                "source files" => {
                    let mut w = l.splitn(3, ' ');
                    if let (Some(Ok(n)), Some(_), Some(name)) = (w.next().map(|n| u32::from_str_radix(n, 16)), w.next(), w.next()) {
                        files.insert(n, base + files.len() as u32);
                        self.files.push(name.trim().into());
                    }
                }
                "addr-to-line mapping" => {
                    let hex = |s: &str| u32::from_str_radix(s, 16).ok();
                    let read = || {
                        let (a, l) = l.split_once(' ')?;
                        let ((b, o), (f, n)) = (a.split_once(':')?, l.trim().split_once(':')?);
                        Some((hex(b)? << 16 | hex(o)?, *files.get(&hex(f)?)?, hex(n)?))
                    };
                    if let Some(x) = read() {
                        lines.push(x);
                    }
                }
                "" | "labels" | "symbols" | "definitions" => {
                    if let Some((n, a)) = parse(l) {
                        if section == "definitions" { self.by_name.insert(n.to_lowercase(), a); } else { self.add(&n, a) }
                    }
                }
                _ => {}
            }
        }
        // (It doesn't say how long they are: up to the next, or an instruction.)
        lines.sort();
        let v = (0..lines.len()).map(|i| {
            let gap = lines.get(i + 1).map_or(4, |n| n.0 - lines[i].0);
            (lines[i].0, if gap <= 4 { gap } else { 4 }, lines[i].1, lines[i].2)
        }).collect();
        self.take_lines(v);
    }

    /// What ld65 writes with --dbgfile: a line for each thing, of numbers that refer to each other.
    fn debug_file(&mut self, t: &str) {
        type Row<'a> = HashMap<&'a str, &'a str>;
        let mut all: HashMap<&str, Vec<Row>> = HashMap::new();
        for l in t.lines() {
            let Some((kind, rest)) = l.split_once(['\t', ' ']) else { continue };
            let (mut row, mut quoted, mut from) = (Row::new(), false, 0);
            for (i, c) in rest.char_indices().chain([(rest.len(), ',')]) {
                match c {
                    '"' => quoted = !quoted,
                    ',' if !quoted => {
                        if let Some((k, v)) = rest[from..i].split_once('=') {
                            row.insert(k, v.trim_matches('"'));
                        }
                        from = i + 1;
                    }
                    _ => {}
                }
            }
            all.entry(kind).or_default().push(row);
        }
        let number = |r: &Row, k: &str| r.get(k).and_then(|v| match v.strip_prefix("0x") { Some(h) => u32::from_str_radix(h, 16).ok(), None => v.parse().ok() });
        let table = |k: &str| all.get(k).map_or(&[][..], |v| &v[..]);
        let segments: HashMap<u32, u32> = table("seg").iter().filter_map(|r| Some((number(r, "id")?, number(r, "start")?))).collect();
        let spans: HashMap<u32, (u32, u32)> = table("span").iter().filter_map(|r| Some((number(r, "id")?, (segments.get(&number(r, "seg")?)? + number(r, "start")?, number(r, "size")?)))).collect();
        let mut files = HashMap::new();
        for r in table("file") {
            if let (Some(id), Some(n)) = (number(r, "id"), r.get("name")) {
                files.insert(id, self.files.len() as u32);
                self.files.push(n.to_string());
            }
        }
        for r in table("sym") {
            if let (Some(n), Some(v)) = (r.get("name"), number(r, "val")) {
                if r.get("type") == Some(&"lab") { self.add(n, v) } else { self.by_name.insert(n.to_lowercase(), v); }
            }
        }
        let mut lines = vec![];
        for r in table("line") {
            // (Type 1 is C, whose lines are the ones wanted; the assembly it became has the same places.)
            let (Some(f), Some(n)) = (number(r, "file").and_then(|f| files.get(&f)), number(r, "line")) else { continue };
            for s in r.get("span").unwrap_or(&"").split('+').filter_map(|s| spans.get(&s.parse().ok()?)) {
                if s.1 > 0 {
                    lines.push((s.0, s.1, *f, n));
                }
            }
        }
        self.take_lines(lines);
    }
}

/// A line with a name and an address.
fn parse(l: &str) -> Option<(String, u32)> {
    let w: Vec<&str> = l.split([' ', '\t', '=', ',']).filter(|w| !w.is_empty()).collect();
    let hex = |h: &str| u32::from_str_radix(h, 16).ok().filter(|v| *v <= 0xFF_FFFF);
    let marked = |w: &str| {
        // "00:8000", "$8000", "0x8000"
        if let Some((b, o)) = w.trim_start_matches('$').split_once(':') {
            return if b.len() <= 4 && o.len() == 4 { Some(hex(b)? << 16 | hex(o)?) } else { None };
        }
        hex(w.strip_prefix('$').or(w.strip_prefix("0x"))?.trim_end_matches(':'))
    };
    let bare = |w: &str| if (4..=8).contains(&w.len()) { hex(w) } else { None };
    let named = |w: &str| {
        let n = w.trim_end_matches(':');
        let n = n.strip_prefix('.').filter(|_| l.starts_with("al ")).unwrap_or(n);
        (n.starts_with(|c: char| c.is_ascii_alphabetic() || "_@.:".contains(c)) && n.len() > 1 && !matches!(n.to_lowercase().as_str(), "equ" | "abs" | "al")).then(|| n.to_string())
    };
    let i = w.iter().position(|w| marked(w).is_some()).or_else(|| w.iter().position(|w| bare(w).is_some() && w.starts_with(|c: char| c.is_ascii_digit()))).or_else(|| w.iter().rposition(|w| bare(w).is_some()))?;
    let a = marked(w[i]).or_else(|| bare(w[i]))?;
    let n = w.iter().enumerate().filter(|(k, _)| *k != i).find_map(|(_, w)| named(w))?;
    Some((n, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_symbols() {
        for (l, n, a) in [("00:8000 Start", "Start", 0x8000), ("7E:0010 player_x", "player_x", 0x7E_0010), ("al 008123 .main", "main", 0x8123), ("main = $C08000", "main", 0xC0_8000), ("00008010 loop", "loop", 0x8010), ("Reset 80FF", "Reset", 0x80FF)] {
            assert_eq!(parse(l), Some((n.into(), a)), "{l}");
        }
        assert_eq!(parse("nothing here"), None);
    }

    #[test]
    fn files_of_symbols() {
        let d = std::env::temp_dir().join(format!("macsnes-symbols-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let write = |n: &str, t: &str| { std::fs::write(d.join(n), t).unwrap(); d.join(n) };
        let mut s = Symbols::default();
        let p = write("a.sym", "; made by asar\n[labels]\n00:8000 Reset\n00:8010 Loop\n[source files]\n0000 12345678 game.asm\n[addr-to-line mapping]\n00:8000 0000:0000000A\n00:8002 0000:0000000B\n");
        assert_eq!(s.load(&p).unwrap().0, 2);
        assert_eq!((s.line(0x80_8001), s.line(0x9000), s.line_address("game.asm", 11)), (Some(("game.asm", 10)), None, Some((0x8002, 11))));
        assert_eq!(s.describe(0x80_8012).as_deref(), Some("Loop+$2"));
        s.clear();
        let p = write("b.dbg", "version\tmajor=2,minor=0\nfile\tid=0,name=\"main.s\",size=10,mtime=0x0,mod=0\nline\tid=0,file=0,line=7,span=1\nseg\tid=0,name=\"CODE\",start=0x008000,size=0x0010,addrsize=absolute,type=ro\nspan\tid=1,seg=0,start=4,size=3\nsym\tid=0,name=\"main\",addrsize=absolute,size=1,scope=0,def=0,ref=1,val=0x8004,seg=0,type=lab\n");
        s.load(&p).unwrap();
        assert_eq!((s.address("main"), s.line(0x8005), s.line(0x8007)), (Some(0x8004), Some(("main.s", 7)), None));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
