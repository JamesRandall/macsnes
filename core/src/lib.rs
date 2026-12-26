//! A Super Nintendo: no windows, clocks or threads. The same things done to
//! it at the same times always have the same results.

#![allow(clippy::precedence)]

pub mod apu;
pub mod asm;
pub mod board;
pub mod cart;
pub mod console;
pub mod cpu;
pub mod debug;
pub mod disasm;
pub mod dsp;
pub mod dsp1;
pub mod expr;
pub mod gsu;
pub mod inspect;
pub mod names;
pub mod png;
pub mod ppu;
pub mod rewind;
pub mod sa1;
pub mod session;
pub mod spc700;
pub mod state;
pub mod symbols;

pub use console::{Console, Stop};
