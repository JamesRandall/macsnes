//! The sound system: the SPC700, its 64K, three timers, the DSP, and the
//! four ports it and the main processor talk through.

use crate::dsp::Dsp;
use crate::spc700::{self, Spc};
use crate::state::{State, Sync};
use crate::sync_fields;

/// The SPC700's cycles in a second; and there's a sample every 32.
pub const SPC_HZ: u64 = 1_024_000;
pub const SAMPLE_HZ: u32 = 32_000;

/// What the SPC700 starts with: a loader, which takes blocks from the main
/// processor and then jumps to them. It's MacSNES's own, to the protocol
/// Nintendo documented, not a copy of the one in the console.
#[rustfmt::skip]
pub const BOOT: [u8; 64] = [
    0xE8, 0x00,         // start:   mov a,#0
    0xCD, 0xEF,         //          mov x,#$EF
    0xBD,               //          mov sp,x
    0xC6,               // clear:   mov (x),a
    0x1D,               //          dec x
    0xD0, 0xFC,         //          bne clear
    0x8F, 0xBB, 0xF5,   //          mov $F5,#$BB        ; ready
    0x8F, 0xAA, 0xF4,   //          mov $F4,#$AA
    0xE8, 0xCC,         //          mov a,#$CC
    0x2E, 0xF4, 0xFD,   // wait:    cbne $F4,wait
    0x2F, 0x19,         //          bra command
    0xEB, 0xF4,         // block:   mov y,$F4           ; the first byte's number is 0
    0xD0, 0xFC,         //          bne block
    0x7E, 0xF4,         // byte:    cmp y,$F4           ; the next?
    0xD0, 0x0B,         //          bne other
    0xE4, 0xF5,         //          mov a,$F5
    0xD7, 0x00,         //          mov [$00]+y,a
    0xCB, 0xF4,         //          mov $F4,y           ; got it
    0xFC,               //          inc y
    0xD0, 0xF3,         //          bne byte
    0xAB, 0x01,         //          inc $01
    0x10, 0xEF,         // other:   bpl byte
    0x7E, 0xF4,         //          cmp y,$F4           ; a number further on ends the block
    0x10, 0xEB,         //          bpl byte
    0xBA, 0xF6,         // command: movw ya,$F6         ; where
    0xDA, 0x00,         //          movw $00,ya
    0xE4, 0xF4,         //          mov a,$F4
    0xF8, 0xF5,         //          mov x,$F5           ; what: 0 is go
    0xC4, 0xF4,         //          mov $F4,a
    0xD0, 0xDB,         //          bne block           ; (MOV to memory leaves the flags)
    0x1F, 0x00, 0x00,   //          jmp [!$0000+x]
    0xC0, 0xFF,
];

#[derive(Clone, Default)]
pub struct Timer {
    pub enabled: bool,
    pub target: u8,
    pub stage: u8,
    pub counter: u8,
}
sync_fields!(Timer { enabled, target, stage, counter });
impl Timer {
    fn tick(&mut self) {
        if self.enabled {
            self.stage = self.stage.wrapping_add(1);
            if self.stage == self.target {
                self.stage = 0;
                self.counter = (self.counter + 1) & 15;
            }
        }
    }
}

/// Everything the SPC700 can reach.
pub struct Sound {
    pub ram: Box<[u8; 65536]>,
    pub dsp: Dsp,
    pub timers: [Timer; 3],
    /// What the main processor's put in the ports, and what the SPC700 has.
    pub from_cpu: [u8; 4],
    pub to_cpu: [u8; 4],
    pub boot_visible: bool,
    dsp_at: u8,
    pub cycles: u64,
}

impl Sound {
    #[inline]
    fn tick(&mut self) {
        self.cycles += 1;
        if self.cycles & 15 == 0 {
            self.timers[2].tick();
            if self.cycles & 31 == 0 {
                self.dsp.sample(&mut self.ram[..]);
            }
            if self.cycles & 127 == 0 {
                self.timers[0].tick();
                self.timers[1].tick();
            }
        }
    }
    pub fn peek(&self, a: u16) -> u8 {
        match a {
            0xF2 => self.dsp_at,
            0xF3 => self.dsp.read(self.dsp_at),
            0xF4..=0xF7 => self.from_cpu[a as usize - 0xF4],
            0xF0 | 0xF1 | 0xFA..=0xFC => 0,
            0xFD..=0xFF => self.timers[a as usize - 0xFD].counter,
            0xFFC0.. if self.boot_visible => BOOT[a as usize - 0xFFC0],
            _ => self.ram[a as usize],
        }
    }
}
impl spc700::Bus for Sound {
    #[inline]
    fn read(&mut self, a: u16) -> u8 {
        self.tick();
        let v = self.peek(a);
        if let 0xFD..=0xFF = a {
            self.timers[a as usize - 0xFD].counter = 0;
        }
        v
    }
    #[inline]
    fn write(&mut self, a: u16, v: u8) {
        self.tick();
        // (The memory under the registers gets it too.)
        self.ram[a as usize] = v;
        match a {
            0xF1 => {
                for i in 0..3 {
                    let on = v >> i & 1 != 0;
                    let t = &mut self.timers[i];
                    if on && !t.enabled {
                        (t.stage, t.counter) = (0, 0);
                    }
                    t.enabled = on;
                }
                if v & 0x10 != 0 {
                    self.from_cpu[0..2].fill(0);
                }
                if v & 0x20 != 0 {
                    self.from_cpu[2..4].fill(0);
                }
                self.boot_visible = v & 0x80 != 0;
            }
            0xF2 => self.dsp_at = v,
            0xF3 => self.dsp.write(self.dsp_at, v),
            0xF4..=0xF7 => self.to_cpu[a as usize - 0xF4] = v,
            0xFA..=0xFC => self.timers[a as usize - 0xFA].target = v,
            _ => {}
        }
    }
    #[inline]
    fn idle(&mut self) {
        self.tick();
    }
}

pub struct Apu {
    pub spc: Spc,
    pub sound: Sound,
    /// SPC700 cycles to so many of the master clock's, as a fraction.
    ratio: (u64, u64),
}

impl Apu {
    pub fn new(pal: bool) -> Apu {
        let sound = Sound {
            ram: Box::new([0; 65536]), dsp: Dsp::default(), timers: Default::default(), from_cpu: [0; 4], to_cpu: [0; 4], boot_visible: true, dsp_at: 0, cycles: 0,
        };
        Apu { spc: Spc { pc: 0xFFC0, sp: 0xEF, psw: 0x02, ..Spc::default() }, sound, ratio: if pal { (102_400, 2_128_137) } else { (128_000, 2_684_659) } }
    }
    pub fn reset(&mut self) {
        let (cycles, output, muted) = (self.sound.cycles, std::mem::take(&mut self.sound.dsp.output), self.sound.dsp.muted);
        self.spc = Spc { pc: 0xFFC0, sp: 0xEF, psw: 0x02, ..Spc::default() };
        self.sound.dsp = Dsp::default();
        (self.sound.dsp.output, self.sound.dsp.muted) = (output, muted);
        self.sound.timers = Default::default();
        self.sound.from_cpu = [0; 4];
        self.sound.to_cpu = [0; 4];
        self.sound.boot_visible = true;
        self.sound.cycles = cycles;
    }
    /// Catches up with the main processor. Where it stops for breath makes
    /// no difference: only when something's written to the ports does.
    pub fn run_to(&mut self, now: u64) {
        let target = now * self.ratio.0 / self.ratio.1;
        while self.sound.cycles < target {
            self.spc.step(&mut self.sound);
        }
    }
}
impl Sync for Apu {
    fn sync(&mut self, s: &mut State) {
        self.spc.sync(s);
        let d = &mut self.sound;
        s.bytes(&mut d.ram[..]);
        d.dsp.sync(s);
        d.timers.sync(s);
        d.from_cpu.sync(s);
        d.to_cpu.sync(s);
        d.boot_visible.sync(s);
        d.dsp_at.sync(s);
        d.cycles.sync(s);
    }
}
