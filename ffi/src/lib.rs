//! The C API: see include/snes.h.
//!
//! A session isn't thread-safe: whoever has it uses it from one thread at a time.

use serde_json::{json, Value};
use snes_core::console::Stop;
use snes_core::inspect;
use snes_core::rewind::THUMB;
use snes_core::session::{lone_command, Session};
use std::ffi::{c_char, CStr, CString};
use std::slice;

fn string(s: String) -> *mut c_char {
    CString::new(s.replace('\0', "")).unwrap().into_raw()
}
unsafe fn word(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}
unsafe fn bytes<'a>(p: *const u8, n: usize) -> &'a [u8] {
    if p.is_null() || n == 0 { &[] } else { unsafe { slice::from_raw_parts(p, n) } }
}
fn give(v: Vec<u8>, length: &mut usize) -> *mut u8 {
    *length = v.len();
    Box::into_raw(v.into_boxed_slice()) as *mut u8
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_new(description: *const c_char, error: *mut *mut c_char) -> *mut Session {
    let a = serde_json::from_str(&unsafe { word(description) }).unwrap_or(Value::Null);
    match Session::new(&a) {
        Ok(s) => Box::into_raw(Box::new(s)),
        Err(e) => {
            if !error.is_null() {
                unsafe { *error = string(e) };
            }
            std::ptr::null_mut()
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_free(s: *mut Session) {
    if !s.is_null() {
        drop(unsafe { Box::from_raw(s) });
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_bytes_free(p: *mut u8, length: usize) {
    if !p.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, length)) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn snes_run(s: &mut Session, clocks: u64) -> i32 {
    match s.run(clocks) {
        Stop::Done => 0,
        Stop::Frame => 1,
        Stop::Debugger => 2,
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn snes_now(s: &Session) -> u64 {
    s.console.board.now
}
#[unsafe(no_mangle)]
pub extern "C" fn snes_hz(s: &Session) -> f64 {
    s.console.board.hz() as f64
}
#[unsafe(no_mangle)]
pub extern "C" fn snes_refresh_rate(s: &Session) -> f64 {
    s.console.board.refresh_rate()
}
#[unsafe(no_mangle)]
pub extern "C" fn snes_crashed(s: &Session) -> bool {
    s.console.crashed
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_frame(s: &Session, width: *mut u32, height: *mut u32, number: *mut u64) -> *const u32 {
    let f = &s.console.board.frame;
    unsafe {
        *width = f.width as u32;
        *height = f.height as u32;
        *number = s.console.board.frame_number;
    }
    f.pixels.as_ptr()
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_picture(s: &Session, what: *const c_char, arguments: *const c_char, width: &mut u32, height: &mut u32, length: &mut usize) -> *mut u8 {
    let a = serde_json::from_str(&unsafe { word(arguments) }).unwrap_or(Value::Null);
    match inspect::picture(&s.console, &unsafe { word(what) }, &a) {
        Ok((w, h, p)) => {
            (*width, *height) = (w as u32, h as u32);
            give(p.iter().flat_map(|p| p.to_le_bytes()).collect(), length)
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_audio(s: &mut Session, out: *mut i16, max: usize) -> usize {
    let o = &mut s.console.board.apu.sound.dsp.output;
    let n = o.len().min(max) & !1;
    unsafe { std::ptr::copy_nonoverlapping(o.as_ptr(), out, n) };
    o.clear();
    n
}
#[unsafe(no_mangle)]
pub extern "C" fn snes_input(s: &mut Session, port: u32, kind: u8, buttons: u16, dx: i16, dy: i16) {
    s.input(port as usize, kind, buttons, dx, dy);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_command(s: *mut Session, name: *const c_char, arguments: *const c_char) -> *mut c_char {
    let (name, a) = unsafe { (word(name), serde_json::from_str(&word(arguments)).unwrap_or(Value::Null)) };
    let r = match unsafe { s.as_mut() } {
        Some(s) => s.command(&name, &a),
        None => lone_command(&name, &a),
    };
    string(match r {
        Ok(v) => json!({"ok": v}).to_string(),
        Err(e) => json!({"error": e}).to_string(),
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_peek(s: &Session, address: u32, out: *mut u8, length: usize) {
    if length > 0 {
        s.peek(address, unsafe { slice::from_raw_parts_mut(out, length) });
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_poke(s: &mut Session, address: u32, data: *const u8, length: usize) -> bool {
    s.write(address, unsafe { bytes(data, length) })
}

#[unsafe(no_mangle)]
pub extern "C" fn snes_save_state(s: &mut Session, length: &mut usize) -> *mut u8 {
    give(s.console.save_state(), length)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_load_state(s: &mut Session, data: *const u8, length: usize) -> *mut c_char {
    match s.load_state(unsafe { bytes(data, length) }) {
        Ok(()) => std::ptr::null_mut(),
        Err(e) => string(e),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn snes_ram(s: &Session, length: &mut usize) -> *mut u8 {
    give(s.console.board.ram.clone(), length)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_load_ram(s: &mut Session, data: *const u8, length: usize) -> bool {
    s.load_ram(unsafe { bytes(data, length) })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn snes_thumbnail(s: &Session, index: usize, out: *mut u32) -> u64 {
    match s.rewind.snapshots.get(index) {
        Some(p) => {
            unsafe { std::ptr::copy_nonoverlapping(p.thumbnail.as_ptr(), out, THUMB.0 * THUMB.1) };
            p.at
        }
        None => 0,
    }
}
