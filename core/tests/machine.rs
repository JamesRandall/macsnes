//! The whole machine, run from the programs that come with it and from small ones made here.

use serde_json::{json, Value};
use snes_core::asm;
use snes_core::cart::{Cart, Layout, Place};
use snes_core::console::{Console, Region, Stop};
use snes_core::expr::Nothing;
use snes_core::session::Session;
use std::path::PathBuf;
use std::sync::Arc;

fn program(n: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/programs").join(n).to_string_lossy().into()
}
fn session(n: &str) -> Session {
    Session::new(&json!({"path": program(n)})).unwrap()
}
fn ask(s: &mut Session, name: &str, a: Value) -> Value {
    s.command(name, &a).unwrap_or_else(|e| panic!("{name}: {e}"))
}
fn frames(s: &mut Session, n: u64) {
    let end = s.console.board.frame_number + n;
    while s.console.board.frame_number < end {
        s.run(10_000_000);
    }
}
/// Runs until the debugger stops it, and says why.
fn until(s: &mut Session) -> Value {
    for _ in 0..600 {
        if s.run(10_000_000) == Stop::Debugger {
            return ask(s, "stop_reason", Value::Null);
        }
    }
    panic!("it never stopped");
}
/// A machine running a small program: everything's off, and it's native, with 8-bit A and 16-bit X and Y.
fn small(source: &str) -> Console {
    Console::new(Arc::new(Cart::new(&rom(source)).unwrap()), Region::Ntsc).unwrap()
}
fn rom(source: &str) -> Vec<u8> {
    let s = format!(" org $8000\nStart: sei\n clc\n xce\n rep #$38\n ldx #$1FFF\n txs\n sep #$20\n stz $10\n stz $12\n{source}\nDone: bra Done\nBrk: rti\n");
    asm::assemble(&s, "test.s", 0x8000, 0x30, false, &Nothing).unwrap().rom().unwrap()
}
fn go(c: &mut Console, frames: u32) {
    (0..frames).for_each(|_| { c.run(u64::MAX); });
    c.settle();
}

#[test]
fn the_same_every_time() {
    for n in ["Hello.asm", "Flying.asm", "Bricks.asm"] {
        let run = || {
            let mut s = session(n);
            for f in 0..200u16 {
                s.input(0, 1, if f > 60 { 1 | (f / 20 % 2) << 6 } else { 0 }, 0, 0);
                frames(&mut s, 1);
            }
            assert!(!s.console.crashed && s.console.board.apu.sound.dsp.output.iter().any(|v| *v != 0), "{n}");
            assert!(s.console.board.frame.pixels.iter().any(|p| *p != s.console.board.frame.pixels[0]), "{n} has a picture");
            (s.console.save_state(), s.console.board.frame.pixels.clone(), std::mem::take(&mut s.console.board.apu.sound.dsp.output))
        };
        assert!(run() == run(), "{n}");
    }
}

#[test]
fn states_go_back_to_where_they_were() {
    let mut s = session("Flying.asm");
    frames(&mut s, 40);
    let state = s.console.save_state();
    s.input(0, 1, 1, 0, 0);
    frames(&mut s, 30);
    let (after, picture) = (s.console.save_state(), s.console.board.frame.pixels.clone());
    s.load_state(&state).unwrap();
    s.input(0, 1, 1, 0, 0);
    frames(&mut s, 30);
    assert!(s.console.save_state() == after && s.console.board.frame.pixels == picture);
    // Ones that are no good are turned down, and nothing's changed.
    let mut bad = after.clone();
    bad.truncate(5000);
    assert!(s.load_state(&bad).is_err() && s.console.save_state() == after);
    assert!(s.load_state(b"nonsense").is_err());
    let other = session("Hello.asm").console.save_state();
    assert!(s.load_state(&other).unwrap_err().contains("different cartridge"));
}

#[test]
fn going_back() {
    let mut s = session("Flying.asm");
    for f in 0..240u16 {
        s.input(0, 1, 1 | (f / 30 % 2) << 7, 0, 0);
        frames(&mut s, 1);
    }
    let (now, state, picture) = (s.console.board.now, s.console.save_state(), s.console.board.frame.pixels.clone());
    let line = ask(&mut s, "timeline", Value::Null);
    assert!(line["snapshots"].as_array().unwrap().len() >= 7);
    ask(&mut s, "rewind", json!({"seconds": 2}));
    assert!(s.console.seconds() < now as f64 / s.console.board.hz() as f64 - 1.9);
    // And forward again: exactly, what was held and all.
    ask(&mut s, "go_to", json!({"at": now}));
    assert!(s.console.board.now == now && s.console.save_state() == state, "it's all as it was");
    assert!(s.console.board.frame.pixels == picture, "and so's the picture");

    // An instruction at a time.
    let ran = |s: &Session| s.console.cpu.instructions + s.console.cpu.interrupts;
    let before = ran(&s);
    ask(&mut s, "step", json!({"kind": "into", "count": 25}));
    until(&mut s);
    assert_eq!(ran(&s), before + 25);
    let there = (s.console.cpu.at(), s.console.cpu.a, s.console.board.now);
    ask(&mut s, "step", json!({"kind": "into"}));
    until(&mut s);
    ask(&mut s, "back", Value::Null);
    assert_eq!((s.console.cpu.at(), s.console.cpu.a, s.console.board.now), there);

    // Back to when something was last written.
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "Speed"}));
    frames(&mut s, 0);
    let r = ask(&mut s, "reverse_continue", Value::Null);
    assert!(r["reason"]["text"].as_str().unwrap().contains("to Speed"), "{r}");
    assert!(s.console.board.now < there.2);
}

/// What's changed from outside is part of the past too.
#[test]
fn going_back_over_a_change() {
    let mut s = session("Bricks.asm");
    frames(&mut s, 60);
    s.run(150_000); // (Not just as there's an NMI.)
    ask(&mut s, "assemble", json!({"address": "$7E8000", "source": "rep #$30\nlda #0\nloop: inc a\nbra loop", "write": true}));
    ask(&mut s, "set_register", json!({"name": "pc", "value": "$7E8000"}));
    ask(&mut s, "step", json!({"kind": "into", "count": 20}));
    until(&mut s);
    let (at, a) = (s.console.cpu.at(), s.console.cpu.a);
    assert_eq!((at, a), (0x7E8005, 9));
    ask(&mut s, "back", json!({"count": 2}));
    assert_eq!((s.console.cpu.at(), s.console.cpu.a), (0x7E8005, 8));
    ask(&mut s, "back", json!({"count": 18}));
    assert_eq!(s.console.cpu.at(), 0x7E8000);
}

#[test]
fn breakpoints() {
    let mut s = session("Bricks.asm");
    // Its symbols and lines are known, from having been assembled.
    let b = ask(&mut s, "add_breakpoint", json!({"address": "NewWall"}));
    assert!(b["file"].as_str().unwrap().ends_with("Bricks.asm") && b["place"] == "NewWall");
    let r = until(&mut s);
    assert_eq!((r["breakpoint"].clone(), r["text"].clone()), (b["id"].clone(), json!("Reached NewWall")));
    // Where it was called from. (NewGame runs on into it.)
    let calls = ask(&mut s, "call_stack", Value::Null);
    let names: Vec<&str> = calls.as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names[0], "NewWall");
    assert!(names[1].starts_with("Main.new") || names[1].starts_with("main.was"), "{names:?}");
    // Going on doesn't stop at the same place again.
    ask(&mut s, "delete_breakpoint", json!({"all": true}));

    // Memory, from the processor and from DMA.
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "BallY+1", "condition": "GoY != 0"}));
    assert!(until(&mut s)["text"].as_str().unwrap().contains(" wrote $"));
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    ask(&mut s, "add_breakpoint", json!({"kind": "write", "address": "OAMDATA"}));
    assert!(until(&mut s)["text"].as_str().unwrap().starts_with("DMA wrote $"));
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    // The same place by another address.
    ask(&mut s, "add_breakpoint", json!({"kind": "access", "address": "$000020", "length": 2}));
    let t = until(&mut s)["text"].as_str().unwrap().to_string();
    assert!(t.contains("BallX"), "{t}");
    ask(&mut s, "delete_breakpoint", json!({"all": true}));

    // A log point doesn't stop it; ignoring lets it pass; a line of the picture; an interrupt.
    ask(&mut s, "add_breakpoint", json!({"address": "Ball", "log": "at {b[BallX+1]} {a:x}"}));
    ask(&mut s, "add_breakpoint", json!({"address": "Ball", "ignore": 3}));
    let from = s.console.board.frame_number;
    until(&mut s);
    assert!((3..=4).contains(&(s.console.board.frame_number - from)));
    assert_eq!(ask(&mut s, "log", Value::Null)["lines"].as_array().unwrap().len(), 4);
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    ask(&mut s, "add_breakpoint", json!({"kind": "scanline", "address": 100}));
    until(&mut s);
    assert_eq!(s.console.board.ppu.line, 100);
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    ask(&mut s, "add_breakpoint", json!({"kind": "interrupt", "source": "nmi"}));
    until(&mut s);
    assert_eq!((s.console.board.ppu.line, s.console.cpu.at()), (225, s.symbols.address("Nmi").unwrap()));
    for bad in [json!({"address": "nowhere"}), json!({"address": 0x2100}), json!({"address": "Main", "condition": "a +"}), json!({"kind": "odd"})] {
        assert!(s.command("add_breakpoint", &bad).is_err(), "{bad}");
    }
}

#[test]
fn stepping() {
    let mut s = session("Bricks.asm");
    ask(&mut s, "add_breakpoint", json!({"address": "Main"}));
    until(&mut s);
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    let mut step = |k: &str| {
        ask(&mut s, "step", json!({"kind": k}));
        until(&mut s);
        let v = ask(&mut s, "status", Value::Null);
        let pc = v["pc"].as_u64().unwrap();
        (v["place"].as_str().unwrap_or("").to_string(), ask(&mut s, "source_line", json!({"address": pc}))["line"].as_u64().unwrap_or(0), s.console.cpu.s)
    };
    let (_, line, sp) = step("line");
    let (p, next, _) = step("line_over");
    assert!(p.starts_with("Main+") && next == line + 1);
    // Over a call, and into and out of one.
    let mut at = step("over");
    while !matches!(at.1, 52) {
        at = step("line_over");
        assert_eq!(at.2, sp);
    }
    let (p, ..) = step("into");
    assert_eq!(p, "Copy");
    let (p, l, s2) = step("out");
    assert!(p.starts_with("Main+") && l == 53 && s2 == sp, "{p} {l}");
    ask(&mut s, "step", json!({"kind": "scanline", "line": 30}));
    until(&mut s);
    assert_eq!(s.console.board.ppu.line, 30);
    let f = s.console.board.frame_number;
    ask(&mut s, "step", json!({"kind": "frame"}));
    until(&mut s);
    assert_eq!(s.console.board.frame_number, f + 1);
    ask(&mut s, "step", json!({"kind": "to", "address": "Ball"}));
    until(&mut s);
    assert_eq!(s.symbols.describe(s.console.cpu.at()).unwrap(), "Ball");
}

#[test]
fn looking_and_changing() {
    let mut s = session("Hello.asm");
    frames(&mut s, 60);
    let v = ask(&mut s, "disassemble", json!({"address": "Main", "count": 4, "before": 2, "m8": true}));
    let v = v.as_array().unwrap();
    assert!(v.iter().any(|l| l["symbol"] == "Main" && l["text"] == "lda   #$09"), "{v:?}");
    // The sound processor's too.
    let v = ask(&mut s, "disassemble", json!({"cpu": "sound", "count": 3}));
    assert_eq!(v.as_array().unwrap().len(), 3);
    for n in ["registers", "hardware", "sprites", "status", "cartridge", "trace", "profile", "picture_log"] {
        ask(&mut s, n, Value::Null);
    }
    let h = ask(&mut s, "hardware", Value::Null);
    assert_eq!((h["picture"]["mode"].as_u64(), h["backgrounds"].as_array().unwrap().len()), (Some(1), 3));
    assert!(h["dma"][1]["hdma"] == true && h["dma"][1]["name"] == "COLDATA");
    // All of its memories.
    for (space, at) in [("vram", 0x100u32), ("cgram", 4), ("oam", 9), ("sound", 0x4000), ("cpu", 0x7F_1234), ("rom", 0x7000)] {
        ask(&mut s, "poke", json!({"space": space, "address": at, "hex": "1234"}));
        assert_eq!(ask(&mut s, "peek", json!({"space": space, "address": at, "length": 2}))["hex"], "1234", "{space}");
    }
    assert!(s.command("poke", &json!({"space": "oam", "address": 543, "hex": "1234"})).is_err());
    assert!(s.command("poke", &json!({"address": 0x50_1234, "hex": "12"})).is_err() || s.console.board.is_rom(0x50_1234));
    let f = ask(&mut s, "search", json!({"hex": "1234"}));
    assert!(f["addresses"].as_array().unwrap().contains(&json!(0x7F_1234)));
    // A patch, and running it.
    ask(&mut s, "assemble", json!({"address": "$7E8000", "source": "lda #$1234\nloop: bra loop", "write": true})).to_string();
    let p = s.console.cpu.p;
    assert_eq!(ask(&mut s, "evaluate", json!({"expression": "b[$7E8000]"}))["value"], 0xA9, "{p:02X}");
    ask(&mut s, "set_register", json!({"name": "x", "value": 0x42}));
    assert_eq!(s.console.cpu.x, 0x42);
    // Profiling and tracing.
    ask(&mut s, "profile", json!({"on": true}));
    ask(&mut s, "trace", json!({"on": true}));
    frames(&mut s, 5);
    assert!(ask(&mut s, "profile", json!({"on": false}))["functions"].as_array().unwrap().iter().any(|f| f["name"].as_str().unwrap().to_lowercase().starts_with("water")));
    assert_eq!(ask(&mut s, "trace", json!({"on": false, "count": 10}))["lines"].as_array().unwrap().len(), 10);
    for (what, w, h) in [("screen", 256, 224), ("tiles", 128, 256), ("map", 256, 256), ("palette", 16, 16), ("sprites", 256, 128), ("sprite", 16, 16)] {
        let p = snes_core::inspect::picture(&s.console, what, &Value::Null).unwrap();
        assert_eq!((p.0, p.1, p.2.len()), (w, h, w * h), "{what}");
    }
    assert!(s.command("nonsense", &Value::Null).is_err());
}

#[test]
fn what_the_cartridge_keeps() {
    let mut s = session("Bricks.asm");
    let mut ram = vec![0xFF; 2048];
    ram[..6].copy_from_slice(&[b'B', b'R', b'I', b'K', 0x50, 0x12]);
    assert!(s.load_ram(&ram));
    frames(&mut s, 60);
    assert_eq!(ask(&mut s, "evaluate", json!({"expression": "w[Best]"}))["value"], 0x1250);
    // Turning it off doesn't lose it. (There has to be a battery: this says there is.)
    ask(&mut s, "power_cycle", Value::Null);
    assert_eq!(s.console.board.ram, ram);
    assert_eq!(s.console.board.now, session("Bricks.asm").console.board.now, "and it's starting again");
}

#[test]
fn cartridges() {
    // The same thing said to be laid out in each way.
    let made = |size: usize, at: usize, mode: u8, chip: u8| {
        let mut r = vec![0u8; size];
        r[at..at + 21].copy_from_slice(b"A TEST               ");
        r[at + 0x15..at + 0x1A].copy_from_slice(&[mode, chip, 10, 3, 2]);
        r[at + 0x1C..at + 0x20].copy_from_slice(&[0xFF, 0xFF, 0, 0]);
        r[at + 0x3C..at + 0x3E].copy_from_slice(&[0, 0x80]);
        r[at & !0x7FFF] = 0x78;
        r
    };
    let lo = Cart::new(&made(0x10_0000, 0x7FC0, 0x20, 2)).unwrap();
    assert_eq!((lo.layout, lo.ram, lo.battery, lo.region_name(), lo.pal()), (Layout::LoRom, 8192, true, "Europe", true));
    assert_eq!((lo.place(0x81, 0x8123), lo.place(0x70, 0x10), lo.place(0, 0x6000)), (Place::Rom(0x8123), Place::Ram(0x10), Place::Nothing));
    let hi = Cart::new(&made(0x10_0000, 0xFFC0, 0x31, 2)).unwrap();
    assert_eq!((hi.layout, hi.fast), (Layout::HiRom, true));
    assert_eq!((hi.place(0xC1, 0x1234), hi.place(0x01, 0x9234), hi.place(0x20, 0x6010)), (Place::Rom(0x1_1234), Place::Rom(0x1_9234), Place::Ram(0x10)));
    let ex = Cart::new(&made(0x60_0000, 0x40_FFC0, 0x35, 2)).unwrap();
    assert_eq!((ex.layout, ex.place(0xC0, 0), ex.place(0x40, 0)), (Layout::ExHiRom, Place::Rom(0), Place::Rom(0x40_0000)));
    // With a copier's header in front, it's the same cartridge.
    let r = made(0x10_0000, 0x7FC0, 0x20, 2);
    assert_eq!(Cart::new(&[vec![0; 512], r].concat()).unwrap().id, lo.id);
    // A chip that isn't done says so.
    let c = Cart::new(&made(0x10_0000, 0xFFC0, 0x31, 0x43)).unwrap();
    assert!(Console::new(Arc::new(c), Region::Auto).err().unwrap().contains("S-DD1"));
    assert!(Cart::new(b"no").is_err() && Cart::new(&vec![0; 0x8000]).is_err());
}

#[test]
fn sums_and_timers() {
    // The hardware's multiplying and dividing.
    let mut c = small(" lda #200\n sta WRMPYA\n lda #123\n sta WRMPYB\n nop\n nop\n nop\n nop\n ldx RDMPYL\n stx $10\n ldx #54321\n stx WRDIVL\n lda #100\n sta WRDIVB\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n nop\n ldx RDDIVL\n stx $12\n ldx RDMPYL\n stx $14");
    go(&mut c, 2);
    let w = |c: &Console, a: u32| c.board.peek16(a);
    assert_eq!((w(&c, 0x10), w(&c, 0x12), w(&c, 0x14)), (24600, 543, 21));

    // An interrupt at a line and a dot: where the beam was, and once each frame.
    let mut c = small(" ldx #100\n stx VTIMEL\n ldx #150\n stx HTIMEL\n lda #$30\n sta NMITIMEN\n cli\n bra Done\nIrq: sep #$20\n lda STAT78\n lda SLHV\n lda OPVCT\n sta $10\n lda OPHCT\n sta $11\n inc $12\n lda TIMEUP\n rti");
    go(&mut c, 6);
    let h = c.board.peek8(0x11);
    assert_eq!(c.board.peek8(0x10), 100);
    assert!((155..200).contains(&h), "it was seen at dot {h}");
    assert!((5..=6).contains(&c.board.peek8(0x12)));
}

#[test]
fn copying() {
    // DMA takes eight clocks a byte; and memory's filled as it should be.
    let mut c = small(" ldx #$1801\n stx DMAP0\n ldx #Start\n stx A1T0L\n stz A1B0\n ldx #$4000\n stx DAS0L\n ldx #$1000\n stx VMADDL\n lda #$80\n sta VMAIN\n sta INIDISP\n lda #1\n sta MDMAEN\n nop\nAfter: nop");
    let begun = loop {
        c.step();
        if c.board.peek8(0x420B) == 1 && c.board.regs[0xB] == 1 {
            break c.board.now;
        }
    };
    c.step();
    let took = c.board.now - begun;
    assert!((131_072..131_072 + 7000).contains(&took), "{took}");
    let first = c.board.peek16(0x8000);
    assert_eq!((c.board.ppu.vram[0x1000], c.board.channels[0].count), (first, 0));
}

#[test]
fn both_sorts_of_controller() {
    let mut c = small(" lda #1\n sta NMITIMEN\nLoop: lda HVBJOY\n bpl Loop\nBusy: lda HVBJOY\n lsr a\n bcs Busy\n ldx JOY1L\n stx $10\n ldx JOY2L\n stx $12\n ldx #0\nMore: lda JOYSER1\n lsr a\n rol $14\n rol $15\n inx\n cpx #16\n bne More\nHere: bra Here");
    c.board.ports[0].buttons = snes_core::console::buttons(&["b", "start", "r"]).unwrap();
    c.board.ports[1] = snes_core::board::Port::new(2);
    (c.board.ports[1].buttons, c.board.ports[1].dx, c.board.ports[1].dy) = (1, 5, -3);
    go(&mut c, 3);
    assert_eq!(c.board.peek16(0x10), 0x9010);
    // The mouse says what it is, and then how far it's gone.
    let (id, by) = (c.board.peek16(0x12), c.board.peek16(0x14));
    assert_eq!((id & 0xF, id & 0xC0), (1, 0x40));
    assert_eq!(by, 0x8305);
}

#[test]
fn a_second_processor() {
    // An SA-1: started by the console, it does a sum, leaves it in the memory they share, and asks for attention.
    let source = "
        stz $2229               ; (the SA-1's side sets who can write what: for now, the console can)
        lda #$FF
        sta $2229
        sta $2228
        lda #$80
        sta SIE                 ; let it interrupt
        ldx #Second
        stx CRVL
        cli
        stz CCNT                ; off it goes
Watch:  bra Watch
Irq:    sep #$20
        lda #$80
        sta SIC
        inc $10
        rti
Second: sei
        clc
        xce
        rep #$38
        ldx #$37FF
        txs
        sep #$20
        lda #$FF
        sta $222A
        stz MCNT                ; multiply, with signs
        ldx #300
        stx $2251
        ldx #-7
        stx $2253
        nop
        nop
        nop
        ldx $2306
        stx $3010
        lda #$80
        sta SCNT                ; that's done
Wait2:  bra Wait2";
    let mut r = rom(source);
    r[0x7FD5] = 0x23;
    r[0x7FD6] = 0x34;
    let cart = Cart::new(&r).unwrap();
    assert_eq!(cart.chip.name(), "SA-1");
    let mut c = Console::new(Arc::new(cart), Region::Ntsc).unwrap();
    go(&mut c, 3);
    assert_eq!(c.board.peek16(0x3010) as i16, -2100, "sa1 at {:?}", snes_core::debug::coprocessor(&c.board));
    assert_eq!(c.board.peek8(0x10), 1);
    // And its state's kept with the rest.
    let s = c.save_state();
    go(&mut c, 2);
    let after = c.save_state();
    c.load_state(&s).unwrap();
    go(&mut c, 2);
    assert!(c.save_state() == after);
}
