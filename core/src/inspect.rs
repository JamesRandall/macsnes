//! The machine described as JSON, for the debugger and for agents; and its video memory as pictures.

use crate::board::{Coprocessor, BUTTONS, PORTS};
use crate::cart::Cart;
use crate::console::Console;
use crate::debug;
use crate::dsp::{ATTACK, DECAY, RELEASE, SUSTAIN};
use crate::names;
use crate::ppu::Ppu;
use serde_json::{json, Value};

fn letters(p: u8, names: &str) -> String {
    names.chars().enumerate().map(|(i, c)| if p >> (7 - i) & 1 != 0 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect()
}

pub fn registers(c: &Console) -> Value {
    let z = &c.cpu;
    let s = &c.board.apu.spc;
    let r = |n: &str, v: u32, bits: u32| json!({"name": n, "value": v, "bits": bits});
    json!({
        "pc": z.at(), "emulation": z.e, "flags": letters(z.p, "nvmxdizc"), "p": z.p, "m8": z.m8(), "x8": z.x8(), "waiting": z.waiting, "stopped": z.stopped, "instructions": z.instructions, "interrupts": z.interrupts,
        "main": [r("PC", z.at(), 24), r("A", z.a as u32, 16), r("X", z.x as u32, 16), r("Y", z.y as u32, 16), r("S", z.s as u32, 16), r("D", z.d as u32, 16), r("DB", z.db as u32, 8), r("P", z.p as u32, 8)],
        "sound": [r("SPC_PC", s.pc as u32, 16), r("SPC_A", s.a as u32, 8), r("SPC_X", s.x as u32, 8), r("SPC_Y", s.y as u32, 8), r("SPC_SP", s.sp as u32, 8), r("SPC_PSW", s.psw as u32, 8)],
        "soundFlags": letters(s.psw, "nvpbhizc"),
        "coprocessor": match &c.board.chip {
            Coprocessor::Gsu(g) => json!({"name": "SuperFX", "running": g.running(), "pc": (g.pbr as u32) << 16 | g.r[15] as u32, "registers": (0..16).map(|i| r(&format!("R{i}"), g.r[i] as u32, 16)).chain([r("SFR", g.sfr as u32, 16), r("ROMBR", g.rombr as u32, 8), r("RAMBR", g.rambr as u32, 8), r("SCBR", g.scbr as u32, 8), r("SCMR", g.scmr as u32, 8)]).collect::<Vec<_>>()}),
            Coprocessor::Sa1(s) => {
                let z = &s.cpu;
                json!({"name": "SA-1", "running": s.running(), "pc": z.at(), "registers": [r("PC", z.at(), 24), r("A", z.a as u32, 16), r("X", z.x as u32, 16), r("Y", z.y as u32, 16), r("S", z.s as u32, 16), r("D", z.d as u32, 16), r("DB", z.db as u32, 8), r("P", z.p as u32, 8)]})
            }
            Coprocessor::Dsp1(d) => json!({"name": "DSP-1", "running": false, "command": d.command, "commands": d.commands, "registers": []}),
            Coprocessor::None => Value::Null,
        },
    })
}

pub fn hardware(c: &Console) -> Value {
    let b = &c.board;
    let p = &b.ppu;
    let r = &p.regs;
    let mode = p.mode();
    let layers = |v: u8| ["BG1", "BG2", "BG3", "BG4", "Sprites"].iter().enumerate().filter(|(i, _)| v >> i & 1 != 0).map(|x| *x.1).collect::<Vec<_>>();
    let picture = json!({
        "mode": mode, "bg3Priority": r[5] & 8 != 0, "brightness": r[0] & 15, "forcedBlank": p.forced_blank(), "vblank": p.blank, "line": p.line, "lines": b.lines(), "dot": b.dot(), "frame": b.frame_number,
        "width": b.frame.width, "height": b.frame.height, "pal": b.pal, "refresh": b.refresh_rate(), "interlaced": p.interlaced, "hires": p.hires,
        "vramAddress": p.vram_address(), "cgramAddress": p.cgram_address(), "oamAddress": p.oam_address(),
        "mainScreen": layers(r[0x2C]), "subScreen": layers(r[0x2D]), "mosaic": {"size": (r[6] >> 4) + 1, "layers": layers(r[6] & 15)},
        "window1": [r[0x26], r[0x27]], "window2": [r[0x28], r[0x29]], "windowedMain": layers(r[0x2E]), "windowedSub": layers(r[0x2F]),
        "maths": {
            "adds": if r[0x30] & 2 != 0 { "the sub screen" } else { "a fixed colour" }, "subtracts": r[0x31] & 0x80 != 0, "halves": r[0x31] & 0x40 != 0, "layers": layers(r[0x31] & 0x1F), "backdrop": r[0x31] & 0x20 != 0,
            "fixed": Ppu::rgb(p.fixed), "directColour": r[0x30] & 1 != 0,
        },
        "spritesOver": p.range_over, "spriteTilesOver": p.time_over, "hidden": p.hidden,
    });
    let backgrounds: Vec<Value> = (0..4).filter(|i| p.depth(*i) > 0).map(|i| {
        let g = &p.bg[i];
        let large = r[5] >> (4 + i) & 1 != 0;
        json!({
            "number": i + 1, "colours": 1 << p.depth(i), "main": r[0x2C] >> i & 1 != 0, "sub": r[0x2D] >> i & 1 != 0, "hidden": p.hidden >> i & 1 != 0,
            "map": (g.map as u16 & 0xFC) << 8 & 0x7FFF, "size": [if g.map & 1 != 0 { 64 } else { 32 }, if g.map & 2 != 0 { 64 } else { 32 }], "tiles": (g.tiles as u16 & 15) << 12 & 0x7FFF, "tileSize": if large { 16 } else { 8 },
            "scroll": if mode == 7 && i == 0 { [p.m7hofs, p.m7vofs] } else { [g.hofs as i16, g.vofs as i16] },
        })
    }).collect();
    let (small, big) = (p.sprite_size(false), p.sprite_size(true));
    let sprites = json!({"small": [small.0, small.1], "large": [big.0, big.1], "tiles": (r[1] as u16 & 7) << 13 & 0x7FFF, "gap": ((r[1] as u16 >> 3 & 3) + 1) << 12, "main": r[0x2C] & 16 != 0, "sub": r[0x2D] & 16 != 0});
    let dma: Vec<Value> = b.channels.iter().enumerate().map(|(i, d)| json!({
        "channel": i, "hdma": b.regs[12] >> i & 1 != 0, "control": d.control, "mode": d.control & 7, "toA": d.control & 0x80 != 0, "indirect": d.control & 0x40 != 0,
        "register": 0x2100 + d.to as u32, "name": names::hardware(0x2100 + d.to as u32), "address": (d.bank as u32) << 16 | d.from as u32, "count": d.count, "table": (d.bank as u32) << 16 | d.table as u32, "lines": d.lines,
    })).collect();
    let copies: Vec<Value> = b.last_dma.iter().map(|(line, channel, to, from, count)| json!({"line": line, "channel": channel, "register": 0x2100 + *to as u32, "name": names::hardware(0x2100 + *to as u32), "address": from, "count": count})).collect();
    let word = |i: usize| b.regs[i] as u16 | (b.regs[i + 1] as u16 & 1) << 8;
    let interrupts = json!({
        "nmi": b.regs[0] & 0x80 != 0, "irq": (["off", "every line", "once a frame", "once a frame, at a dot"][(b.regs[0] >> 4 & 3) as usize]), "h": word(7), "v": word(9), "pending": b.irq_flag,
        "autoJoypad": b.regs[0] & 1 != 0, "fastROM": b.regs[13] & 1 != 0,
    });
    let pads: Vec<Value> = b.ports.iter().map(|p| {
        let held: Vec<&str> = if p.kind == 2 { [(1, "left"), (2, "right")].iter().filter(|x| p.buttons & x.0 != 0).map(|x| x.1).collect() } else { (0..12).filter(|i| p.buttons >> i & 1 != 0).map(|i| BUTTONS[i]).collect() };
        json!({"kind": PORTS[(p.kind as usize).min(2)], "buttons": held})
    }).collect();
    let s = &b.apu.sound;
    let d = &s.dsp;
    let signed = |i: usize| d.regs[i] as i8;
    let bit = |r: usize, i: usize| d.regs[r] >> i & 1 != 0;
    let voices: Vec<Value> = d.voices.iter().enumerate().map(|(i, v)| {
        let g = &d.regs[i * 16..];
        let pitch = (g[2] as u16 | (g[3] as u16) << 8) & 0x3FFF;
        json!({
            "voice": i, "phase": match v.mode { ATTACK => "attack", DECAY => "decay", SUSTAIN => "sustain", RELEASE if v.envelope > 0 => "release", _ => "off" }, "level": v.envelope, "volume": [g[0] as i8, g[1] as i8],
            "pitch": pitch, "hz": pitch as f64 * 32000.0 / 4096.0, "sample": g[4], "address": v.address, "adsr": [g[5], g[6]], "gain": g[7], "output": v.output,
            "noise": bit(0x3D, i), "modulated": i > 0 && bit(0x2D, i), "echo": bit(0x4D, i), "muted": d.muted >> i & 1 != 0,
        })
    }).collect();
    let sound = json!({
        "voices": voices, "volume": [signed(0x0C), signed(0x1C)], "echoVolume": [signed(0x2C), signed(0x3C)], "echoFeedback": signed(0x0D), "echoAddress": (d.regs[0x6D] as u32) << 8, "echoMilliseconds": (d.regs[0x7D] & 15) as u32 * 16,
        "filter": (0..8).map(|i| signed(i * 16 + 15)).collect::<Vec<_>>(), "samples": (d.regs[0x5D] as u32) << 8, "muted": d.regs[0x6C] & 0x40 != 0, "reset": d.regs[0x6C] & 0x80 != 0,
        "fromCPU": s.from_cpu, "toCPU": s.to_cpu, "bootROM": s.boot_visible, "timers": s.timers.iter().map(|t| json!({"on": t.enabled, "target": t.target, "counter": t.counter})).collect::<Vec<_>>(),
        "registers": d.regs.to_vec(),
    });
    json!({
        "picture": picture, "backgrounds": backgrounds, "mode7": {"a": p.m7[0], "b": p.m7[1], "c": p.m7[2], "d": p.m7[3], "x": p.m7x, "y": p.m7y, "h": p.m7hofs, "v": p.m7vofs}, "sprites": sprites,
        "dma": dma, "copies": copies, "interrupts": interrupts, "pads": pads, "sound": sound,
        "coprocessor": debug::coprocessor(b).map(|(n, pc, on)| json!({"name": n, "pc": pc, "running": on})),
    })
}

pub fn cart(c: &Cart) -> Value {
    json!({
        "title": c.title, "region": c.region_name(), "pal": c.pal(), "layout": c.layout_name(), "fast": c.fast, "chip": c.chip.name(), "supported": !matches!(c.chip, crate::cart::Chip::Other(_)), "size": c.rom.len(), "ram": c.ram, "battery": c.battery,
        "code": c.code, "maker": c.maker, "version": c.version, "checksum": c.checksum, "checksumOK": c.sound, "id": format!("{:08x}", c.id),
    })
}

pub fn sprites(c: &Console) -> Value {
    let p = &c.board.ppu;
    (0..128).map(|n| {
        let (x, y, tile, attr, large) = p.sprite(n);
        let (w, h) = p.sprite_size(large);
        json!({
            "number": n, "x": x, "y": y, "width": w, "height": h, "tile": tile as u32 | (attr as u32 & 1) << 8, "address": p.sprite_tile(tile, attr, 0, 0), "palette": attr >> 1 & 7, "priority": attr >> 4 & 3, "flipX": attr & 0x40 != 0, "flipY": attr & 0x80 != 0,
            "visible": x > -(w as i32) && x < 256 && ((y as u16) < p.height() || y as u16 + h > 256),
        })
    }).collect()
}

const CLEAR: u32 = 0;

/// A pixel of a character: `at` is its first word.
fn dot(v: &[u16; 0x8000], at: usize, depth: u8, x: usize, y: usize) -> u8 {
    (0..depth as usize / 2).fold(0, |c, p| {
        let w = v[(at + p * 8 + y) & 0x7FFF] >> (7 - x);
        c | ((w & 1 | (w >> 8 & 1) << 1) << (p * 2)) as u8
    })
}

/// Video memory as a picture: `tiles`, `map`, `sprites`, `sprite`, `palette` or `screen`. RGBA, clear where there's nothing.
pub fn picture(c: &Console, what: &str, a: &Value) -> Result<(usize, usize, Vec<u32>), String> {
    let p = &c.board.ppu;
    let v = &p.vram;
    let number = |k: &str, or: u64| a[k].as_u64().unwrap_or(or) as usize;
    let colour = |i: usize| Ppu::rgb(p.cgram[i & 255]);
    let put = |out: &mut Vec<u32>, w: usize, x: usize, y: usize, c: u32| if x < w { if let Some(o) = out.get_mut(y * w + x) { *o = c } };
    Ok(match what {
        "screen" => (c.board.frame.width, c.board.frame.height, c.board.frame.pixels.clone()),
        "palette" => (16, 16, (0..256).map(colour).collect()),
        "tiles" => {
            let depth = number("depth", 4) as u8;
            if !matches!(depth, 2 | 4 | 7 | 8) {
                return Err("The depth’s 2, 4 or 8 bits; or 7 for mode 7’s.".into());
            }
            let (at, palette) = (number("address", 0), number("palette", 0));
            let columns = number("columns", 16).clamp(1, 64);
            let rows = number("rows", 32).clamp(1, 128);
            let base = if depth >= 7 { 0 } else { palette << depth };
            let w = columns * 8;
            let mut out = vec![CLEAR; w * rows * 8];
            for t in 0..columns * rows {
                for i in 0..64 {
                    let (x, y) = (i % 8, i / 8);
                    let k = if depth == 7 { (v[(at + t * 64 + i) & 0x7FFF] >> 8) as u8 } else { dot(v, at + t * depth as usize * 4, depth, x, y) };
                    if k != 0 {
                        put(&mut out, w, t % columns * 8 + x, t / columns * 8 + y, colour(base + k as usize));
                    }
                }
            }
            (w, rows * 8, out)
        }
        "map" => {
            let n = number("bg", 1);
            if !(1..=4).contains(&n) || p.depth(n - 1) == 0 {
                return Err(format!("There’s no background {n} in mode {}.", p.mode()));
            }
            let i = n - 1;
            if p.mode() == 7 {
                return Ok((1024, 1024, (0..1024 * 1024).map(|k| {
                    let (x, y) = (k % 1024, k / 1024);
                    let t = v[y / 8 * 128 + x / 8] as usize & 255;
                    let c = v[t * 64 + y % 8 * 8 + x % 8] >> 8;
                    if c == 0 { CLEAR } else { colour(c as usize) }
                }).collect()));
            }
            let (g, depth) = (&p.bg[i], p.depth(i));
            let large = p.regs[5] >> (4 + i) & 1 != 0;
            let (tw, th) = (if large || matches!(p.mode(), 5 | 6) { 16 } else { 8 }, if large { 16 } else { 8 });
            let (cols, rows) = (if g.map & 1 != 0 { 64 } else { 32 }, if g.map & 2 != 0 { 64 } else { 32 });
            let w = cols * tw;
            let mut out = vec![CLEAR; w * rows * th];
            let tiles = (g.tiles as usize & 15) << 12;
            let first = if p.mode() == 0 { i * 32 } else { 0 };
            for (ty, tx) in (0..rows).flat_map(|y| (0..cols).map(move |x| (y, x))) {
                let e = p.map_word(g, tx as u16, ty as u16) as usize;
                let base = if depth == 8 { 0 } else { first + ((e >> 10 & 7) << depth) };
                for (y, x) in (0..th).flat_map(|y| (0..tw).map(move |x| (y, x))) {
                    let (fx, fy) = (if e & 0x4000 != 0 { tw - 1 - x } else { x }, if e & 0x8000 != 0 { th - 1 - y } else { y });
                    let t = ((e & 0x3FF) + fx / 8 + fy / 8 * 16) & 0x3FF;
                    let k = dot(v, tiles + t * depth as usize * 4, depth, fx % 8, fy % 8);
                    if k != 0 {
                        put(&mut out, w, tx * tw + x, ty * th + y, colour(base + k as usize));
                    }
                }
            }
            (w, rows * th, out)
        }
        "sprite" | "sprites" => {
            let one = |out: &mut Vec<u32>, wide: usize, n: usize, ox: usize, oy: usize| {
                let (_, _, tile, attr, large) = p.sprite(n);
                let (w, h) = p.sprite_size(large);
                for (y, x) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
                    let (fx, fy) = (if attr & 0x40 != 0 { w - 1 - x } else { x }, if attr & 0x80 != 0 { h - 1 - y } else { y });
                    let k = dot(v, p.sprite_tile(tile, attr, fx / 8, fy / 8), 4, fx as usize % 8, fy as usize % 8);
                    if k != 0 {
                        put(out, wide, ox + x as usize, oy + y as usize, colour(128 + (attr as usize >> 1 & 7) * 16 + k as usize));
                    }
                }
            };
            if what == "sprite" {
                let n = number("number", 0) & 127;
                let (w, h) = p.sprite_size(p.sprite(n).4);
                let mut out = vec![CLEAR; w as usize * h as usize];
                one(&mut out, w as usize, n, 0, 0);
                (w as usize, h as usize, out)
            } else {
                // All 128, sixteen to a row, each in as much room as the largest takes.
                let (s, l) = (p.sprite_size(false), p.sprite_size(true));
                let (cw, ch) = (s.0.max(l.0) as usize, s.1.max(l.1) as usize);
                let mut out = vec![CLEAR; cw * 16 * ch * 8];
                (0..128).for_each(|n| one(&mut out, cw * 16, n, n % 16 * cw, n / 16 * ch));
                (cw * 16, ch * 8, out)
            }
        }
        _ => return Err(format!("There’s no picture of “{what}”: it’s screen, tiles, map, sprites, sprite or palette.")),
    })
}
