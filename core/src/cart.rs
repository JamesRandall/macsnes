//! Cartridges: what files come wrapped in, what the ROM's header says, and
//! where everything on the cartridge goes.

use std::io::Read;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Layout {
    LoRom,
    HiRom,
    ExHiRom,
    ExLoRom,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Chip {
    None,
    Dsp1,
    SuperFx,
    Sa1,
    /// One there's no emulation of.
    Other(&'static str),
}
impl Chip {
    pub fn name(self) -> &'static str {
        match self {
            Chip::None => "",
            Chip::Dsp1 => "DSP-1",
            Chip::SuperFx => "SuperFX",
            Chip::Sa1 => "SA-1",
            Chip::Other(n) => n,
        }
    }
}

#[derive(Clone)]
pub struct Cart {
    pub rom: Vec<u8>,
    pub layout: Layout,
    pub chip: Chip,
    pub fast: bool,
    pub ram: usize,
    pub battery: bool,
    pub title: String,
    pub code: String,
    pub region: u8,
    pub maker: String,
    pub version: u8,
    pub checksum: u16,
    /// Whether what's in it adds up to what it says.
    pub sound: bool,
    pub header: usize,
    /// A number that's different for every ROM.
    pub id: u32,
}

const REGIONS: [&str; 18] = ["Japan", "North America", "Europe", "Scandinavia", "Finland", "Denmark", "France", "Netherlands", "Spain", "Germany", "Italy", "China", "Indonesia", "South Korea", "World", "Canada", "Brazil", "Australia"];
const BIGGEST: usize = 16 << 20;

fn word(b: &[u8], at: usize) -> u16 {
    b[at] as u16 | (b[at + 1] as u16) << 8
}

/// How much what's here looks like a header, for the layout that would have it here.
fn score(rom: &[u8], at: usize, modes: &[u8]) -> i32 {
    if rom.len() < at + 0x40 {
        return -100;
    }
    let h = &rom[at..];
    let mut n = 0;
    if modes.contains(&(h[0x15] & 0x2F)) {
        n += 4;
    }
    if word(h, 0x1C) ^ word(h, 0x1E) == 0xFFFF && word(h, 0x1C) != 0 && word(h, 0x1C) != 0xFFFF {
        n += 6;
    }
    if h[..21].iter().all(|c| (32..127).contains(c) || *c >= 0xA0) {
        n += 3;
    }
    if h[0x17] >= 7 && h[0x17] <= 13 {
        n += 1;
    }
    if h[0x18] <= 8 {
        n += 1;
    }
    if h[0x19] < 20 {
        n += 1;
    }
    let reset = word(h, 0x3C);
    if reset < 0x8000 {
        return n - 12;
    }
    // What it starts with is usually one of these.
    let op = rom.get(at & !0x7FFF | reset as usize & 0x7FFF).copied().unwrap_or(0);
    n + match op {
        0x78 | 0x18 | 0x38 | 0x9C | 0x4C | 0x5C | 0xC2 | 0xE2 | 0xAD | 0xAE | 0xAC | 0xA9 | 0xA2 | 0xA0 | 0x20 | 0x22 | 0x80 | 0x4B | 0xEA => 5,
        0x00 | 0xFF | 0xDB | 0x42 | 0x02 => -5,
        _ => 0,
    }
}

impl Cart {
    pub fn open(path: &Path) -> Result<Cart, String> {
        let b = std::fs::read(path).map_err(|e| format!("“{}” can’t be read: {e}.", path.file_name().unwrap_or_default().to_string_lossy()))?;
        Cart::new(&b)
    }

    /// From a file's bytes: a ROM, or a ZIP or gzip with one in.
    pub fn new(b: &[u8]) -> Result<Cart, String> {
        let b = unwrap(b)?;
        // Copiers put 512 bytes of their own at the start.
        let rom = if b.len() % 1024 == 512 { &b[512..] } else { &b[..] };
        if rom.len() < 0x8000 {
            return Err("It’s too small to be a Super Nintendo ROM.".into());
        }
        if rom.len() > BIGGEST {
            return Err("It’s too big to be a Super Nintendo ROM.".into());
        }
        let all = [
            (Layout::LoRom, 0x7FC0, score(rom, 0x7FC0, &[0x20, 0x22, 0x23, 0x24])),
            (Layout::HiRom, 0xFFC0, score(rom, 0xFFC0, &[0x21, 0x2A])),
            (Layout::ExHiRom, 0x40_FFC0, score(rom, 0x40_FFC0, &[0x25]) + 2),
            (Layout::ExLoRom, 0x40_7FC0, score(rom, 0x40_7FC0, &[0x20, 0x22]) - 2),
        ];
        let best = all.iter().fold(all[0], |a, b| if b.2 > a.2 { *b } else { a });
        // (Home-made ones often don't say anything. They're nearly always the first sort, if they start at all.)
        if best.2 < 0 {
            return Err("It doesn’t look like a Super Nintendo ROM: there’s nothing in it to say where to start.".into());
        }
        let (mut layout, at, _) = best;
        let h = &rom[at..at + 0x40];
        let kind = h[0x16];
        let new = h[0x1A] == 0x33;
        let extra = |i: usize| rom[at - 0x10 + i];
        let title = tidy(&h[..21]);
        let chip = match (kind & 15, kind >> 4) {
            (0..=2, _) => Chip::None,
            (_, 0) => match title.as_str() {
                "DUNGEON MASTER" => Chip::Other("DSP-2"),
                "SD\u{ff76}\u{ff9e}\u{ff9d}\u{ff80}\u{ff9e}\u{ff91}GX" => Chip::Other("DSP-3"),
                t if t.starts_with("TOP GEAR 3000") || t.starts_with("PLANETS CHAMP") => Chip::Other("DSP-4"),
                _ => Chip::Dsp1,
            },
            (_, 1) => Chip::SuperFx,
            (_, 2) => Chip::Other("OBC-1"),
            (_, 3) => Chip::Sa1,
            (_, 4) => Chip::Other("S-DD1"),
            (_, 5) => Chip::Other("S-RTC"),
            (_, 0xE) => Chip::Other("Super Game Boy"),
            (_, 0xF) => match extra(0x0F) { 0 => Chip::Other("SPC7110"), 1 => Chip::Other("ST010"), 2 => Chip::Other("ST018"), 0x10 => Chip::Other("Cx4"), _ => Chip::Other("one-off") },
            _ => Chip::None,
        };
        if matches!(chip, Chip::Sa1 | Chip::SuperFx) {
            layout = Layout::LoRom;
        }
        let mut ram = if h[0x18] == 0 || h[0x18] > 9 { 0 } else { 1024usize << h[0x18] };
        if chip == Chip::SuperFx {
            // (Older ones don't say. They've 32K.)
            let n = if new { extra(0x0D) } else { 5 };
            ram = 1024 << n.clamp(5, 7);
        }
        let sum = checksum(rom);
        let checksum = word(h, 0x1E);
        Ok(Cart {
            layout, chip, fast: h[0x15] & 0x10 != 0, ram,
            battery: ram > 0 && matches!(kind & 15, 2 | 5 | 6 | 9 | 10),
            code: if new { rom[at - 14..at - 10].iter().filter(|c| c.is_ascii_alphanumeric()).map(|c| *c as char).collect() } else { String::new() },
            maker: if new { rom[at - 16..at - 14].iter().map(|c| if c.is_ascii_alphanumeric() { *c as char } else { ' ' }).collect::<String>().trim().into() } else { format!("{:02X}", h[0x1A]) },
            title, region: h[0x19], version: h[0x1B], checksum, sound: sum == checksum, header: at,
            id: rom.iter().fold(0x811C_9DC5u32, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193)),
            rom: rom.to_vec(),
        })
    }

    pub fn region_name(&self) -> &'static str {
        REGIONS.get(self.region as usize).copied().unwrap_or("Unknown")
    }
    /// Whether it's from somewhere with 50 Hz televisions.
    pub fn pal(&self) -> bool {
        matches!(self.region, 2..=12 | 17)
    }
    pub fn layout_name(&self) -> &'static str {
        match self.layout { Layout::LoRom => "LoROM", Layout::HiRom => "HiROM", Layout::ExHiRom => "ExHiROM", Layout::ExLoRom => "ExLoROM" }
    }

    /// Where in the file a place in the ROM's space is: it repeats, in the way the address lines make it.
    pub fn mirror(&self, mut at: usize) -> usize {
        let mut size = self.rom.len();
        let mut base = 0;
        let mut mask = 1 << 23;
        while at >= size {
            while at & mask == 0 {
                mask >>= 1;
            }
            at -= mask;
            if size > mask {
                size -= mask;
                base += mask;
            }
            mask >>= 1;
        }
        base + at
    }

    /// Where an address on the console is in the ROM, and in the RAM: for the layouts that stay put.
    pub fn place(&self, bank: u8, a: u16) -> Place {
        let (b, off) = (bank as usize, a as usize);
        let half = b & 0x7F;
        let ram = |i: usize| if self.ram > 0 { Place::Ram(i & (self.ram - 1)) } else { Place::Nothing };
        match self.chip {
            Chip::Sa1 => return Place::Nothing,
            Chip::SuperFx => return match (half, off) {
                (0..=0x3F, 0x8000..) => Place::Rom(half << 15 | off & 0x7FFF),
                (0..=0x3F, 0x6000..=0x7FFF) => ram(off & 0x1FFF),
                (0x40..=0x5F, _) => Place::Rom((half & 0x1F) << 16 | off),
                (0x70..=0x71, _) => ram((half & 1) << 16 | off),
                _ => Place::Nothing,
            },
            Chip::Dsp1 => match (self.layout, half, off) {
                (Layout::HiRom, 0..=0x1F, 0x6000..=0x7FFF) => return Place::Chip(off >= 0x7000),
                (Layout::LoRom, 0x20..=0x3F, 0x8000..) if self.rom.len() <= 0x10_0000 => return Place::Chip(off >= 0xC000),
                (Layout::LoRom, 0x60..=0x6F, 0..=0x7FFF) if self.rom.len() > 0x10_0000 => return Place::Chip(off >= 0x4000),
                _ => {}
            },
            _ => {}
        }
        match self.layout {
            Layout::LoRom | Layout::ExLoRom => {
                if off < 0x8000 {
                    return if half >= 0x70 && self.ram > 0 { ram((half & 15) << 15 | off) } else if half >= 0x40 { Place::Rom(self.mirror(half << 15 | off)) } else { Place::Nothing };
                }
                let high = if self.layout == Layout::ExLoRom && b < 0x80 { 0x40_0000 } else { 0 };
                Place::Rom(high | half << 15 | off & 0x7FFF)
            }
            Layout::HiRom | Layout::ExHiRom => {
                if half < 0x40 && off < 0x8000 {
                    return if off >= 0x6000 && (half >= 0x20 || self.layout == Layout::ExHiRom) { ram((half & 0x1F) << 13 | off & 0x1FFF) } else { Place::Nothing };
                }
                let high = if self.layout == Layout::ExHiRom && b < 0x80 { 0x40_0000 } else { 0 };
                Place::Rom(high | (half & 0x3F) << 16 | off)
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    Nothing,
    Rom(usize),
    Ram(usize),
    /// The DSP-1: its status, or its data.
    Chip(bool),
}

/// All of it added up. The part past the last power of two counts as many times as it'd fit.
fn checksum(rom: &[u8]) -> u16 {
    let add = |b: &[u8]| b.iter().fold(0u32, |s, b| s.wrapping_add(*b as u32));
    let whole = if rom.len().is_power_of_two() { rom.len() } else { rom.len().next_power_of_two() / 2 };
    let rest = &rom[whole..];
    let times = if rest.is_empty() { 0 } else { (whole / rest.len().next_power_of_two()) as u32 };
    add(&rom[..whole]).wrapping_add(add(rest).wrapping_mul(times)) as u16
}

fn tidy(b: &[u8]) -> String {
    let s: String = b.iter().map(|c| match c { 32..=126 => *c as char, 0xA1..=0xDF => char::from_u32(0xFF61 + *c as u32 - 0xA1).unwrap(), _ => ' ' }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a file's name is one a ROM might have.
pub fn is_rom_name(n: &str) -> bool {
    let l = n.to_lowercase();
    [".sfc", ".smc", ".swc", ".fig", ".bs"].iter().any(|e| l.ends_with(e))
}

fn unwrap(b: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    if b.starts_with(&[0x1F, 0x8B]) {
        let mut out = vec![];
        flate2::read::GzDecoder::new(b).take(BIGGEST as u64 + 1024).read_to_end(&mut out).map_err(|_| "It’s compressed, but damaged.")?;
        return Ok(out.into());
    }
    if b.starts_with(b"PK\x03\x04") {
        return unzip(b).map(Into::into);
    }
    if b.starts_with(b"7z\xBC\xAF") {
        return Err("It’s a 7-Zip archive: take the ROM out of it first.".into());
    }
    Ok(b.into())
}

/// The ROM in a ZIP: the first file that's called one, or else the biggest.
fn unzip(b: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "The ZIP’s damaged.".to_string();
    let le = |at: usize, n: usize| b.get(at..at + n).map(|b| b.iter().rev().fold(0usize, |v, b| v << 8 | *b as usize)).ok_or_else(bad);
    let end = (0..=b.len().saturating_sub(22)).rev().take(70_000).find(|i| b[*i..].starts_with(b"PK\x05\x06")).ok_or_else(bad)?;
    let (n, mut at) = (le(end + 10, 2)?, le(end + 16, 4)?);
    let mut best: Option<(bool, usize, usize, usize, usize)> = None;
    for _ in 0..n {
        if b.get(at..at + 4) != Some(b"PK\x01\x02") {
            return Err(bad());
        }
        let (method, packed, size, name, local) = (le(at + 10, 2)?, le(at + 20, 4)?, le(at + 24, 4)?, le(at + 28, 2)?, le(at + 42, 4)?);
        let text = String::from_utf8_lossy(b.get(at + 46..at + 46 + name).ok_or_else(bad)?).to_string();
        at += 46 + name + le(at + 30, 2)? + le(at + 32, 2)?;
        let is = is_rom_name(&text);
        if !text.ends_with('/') && best.is_none_or(|x| (is, size) > (x.0, x.2)) {
            best = Some((is, packed, size, method, local));
        }
    }
    let (_, packed, size, method, local) = best.ok_or("There’s nothing in the ZIP.")?;
    let from = local + 30 + le(local + 26, 2)? + le(local + 28, 2)?;
    let d = b.get(from..from + packed).ok_or_else(bad)?;
    match method {
        0 => Ok(d.to_vec()),
        8 => {
            let mut v = vec![];
            flate2::read::DeflateDecoder::new(d).take(size.min(BIGGEST + 1024) as u64).read_to_end(&mut v).map_err(|_| bad())?;
            Ok(v)
        }
        _ => Err("The ZIP’s compressed in a way that isn’t supported.".into()),
    }
}
