//! The whole machine.

use crate::board::{Board, Coprocessor, BUTTONS};
use crate::cart::{Cart, Chip};
use crate::cpu::{Cpu, Event};
use crate::state::{State, Sync};
use std::sync::Arc;

/// Why the machine stopped running.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stop {
    /// It ran as long as it was asked to.
    Done,
    /// A frame finished.
    Frame,
    /// The debugger stopped it.
    Debugger,
}

/// Which televisions it's for.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Region {
    /// Whatever the cartridge says.
    #[default]
    Auto,
    Ntsc,
    Pal,
}

pub struct Console {
    pub cpu: Cpu,
    pub board: Board,
    pub region: Region,
    /// The program's used an instruction that stops the processor for good.
    pub crashed: bool,
}

const MAGIC: &[u8; 8] = b"MACSNES\x01";

impl Console {
    pub fn new(cart: Arc<Cart>, region: Region) -> Result<Console, String> {
        if let Chip::Other(n) = cart.chip {
            return Err(format!("“{}” needs the {n} chip that was in its cartridge, and MacSNES can’t do that one yet.", cart.title));
        }
        let mut c = Console { cpu: Cpu::default(), board: Board::new(cart.clone(), Self::is_pal(&cart, region)), region, crashed: false };
        c.cpu.reset(&mut c.board);
        Ok(c)
    }
    fn is_pal(cart: &Cart, region: Region) -> bool {
        match region { Region::Auto => cart.pal(), Region::Ntsc => false, Region::Pal => true }
    }

    /// Off and on again. What's saved on the cartridge stays, and so do the controllers.
    pub fn power_cycle(&mut self) {
        let cart = self.board.cart.clone();
        let mut b = Board::new(cart.clone(), Self::is_pal(&cart, self.region));
        if cart.battery {
            b.ram = std::mem::take(&mut self.board.ram);
        }
        for (new, old) in b.ports.iter_mut().zip(&self.board.ports) {
            (new.kind, new.buttons) = (old.kind, old.buttons);
        }
        self.keep(&mut b);
        self.board = b;
        self.cpu = Cpu::default();
        self.crashed = false;
        self.cpu.reset(&mut self.board);
    }
    /// What the user's set, rather than the machine.
    fn keep(&self, b: &mut Board) {
        b.apu.sound.dsp.muted = self.board.apu.sound.dsp.muted;
        b.ppu.hidden = self.board.ppu.hidden;
        b.log_changes = self.board.log_changes;
    }

    /// The Reset button: memory keeps what it had.
    pub fn reset(&mut self) {
        let wram = self.board.wram.clone();
        let ram = self.board.ram.clone();
        let vram = self.board.ppu.vram.clone();
        self.power_cycle();
        self.board.wram = wram;
        self.board.ram = ram;
        self.board.ppu.vram = vram;
    }

    pub fn seconds(&self) -> f64 {
        self.board.now as f64 / self.board.hz() as f64
    }

    // MARK: Running

    /// One instruction, or an interrupt.
    #[inline]
    pub fn step(&mut self) {
        self.cpu.step(&mut self.board);
        if self.cpu.event == Event::Stp {
            self.crashed = true;
        }
        if !matches!(self.board.chip, Coprocessor::None | Coprocessor::Dsp1(_)) {
            self.board.catch_up();
        }
    }

    /// Runs until `target`, in clocks since it was switched on, or until a frame finishes.
    pub fn run(&mut self, target: u64) -> Stop {
        while self.board.now < target {
            self.step();
            if self.board.frame_ready {
                self.board.frame_ready = false;
                return Stop::Frame;
            }
        }
        Stop::Done
    }

    /// Brings the sound up to now, so it's all there to be taken.
    pub fn settle(&mut self) {
        self.board.apu.run_to(self.board.now);
    }
    pub fn take_audio(&mut self, into: &mut Vec<i16>) {
        into.append(&mut self.board.apu.sound.dsp.output);
    }

    // MARK: Save states

    fn sync(&mut self, s: &mut State) {
        self.cpu.sync(s);
        self.board.sync(s);
        self.crashed.sync(s);
    }

    /// Everything but the cartridge's ROM.
    pub fn save_state(&mut self) -> Vec<u8> {
        let mut s = State::saver();
        s.bytes(&mut MAGIC.clone());
        let mut id = self.board.cart.id;
        id.sync(&mut s);
        self.sync(&mut s);
        s.finish()
    }

    /// Goes back to a saved state. If it can't, the machine's as it was.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let mut magic = [0u8; 8];
        let mut id = 0u32;
        let mut s = State::loader(data);
        s.bytes(&mut magic);
        id.sync(&mut s);
        if &magic != MAGIC {
            return Err(if magic[..7] == MAGIC[..7] { "This state is from a different version of MacSNES.".into() } else { "This isn’t a MacSNES state.".into() });
        }
        if id != self.board.cart.id {
            return Err("This state was saved with a different cartridge.".into());
        }
        let before = self.save_state();
        self.sync(&mut s);
        if !s.complete() {
            let mut b = State::loader(&before[12..]);
            self.sync(&mut b);
            return Err("This state is damaged.".into());
        }
        Ok(())
    }
}

/// Buttons' names as bits, for port `kind`s that have them.
pub fn buttons(names: &[&str]) -> Result<u16, String> {
    names.iter().try_fold(0, |v, n| BUTTONS.iter().position(|b| b.eq_ignore_ascii_case(n)).map(|i| v | 1 << i).ok_or(format!("“{n}” isn’t a button. They’re: {}.", BUTTONS.join(", "))))
}
