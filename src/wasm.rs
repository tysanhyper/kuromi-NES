use std::cell::RefCell;

use crate::cartridge::{Cartridge, RomError};
use crate::console::NesConsole;
use crate::demo_rom::build_demo_rom;

thread_local! {
    static CONSOLE: RefCell<Option<NesConsole>> = const { RefCell::new(None) };
}

/// Allocate a byte buffer in WASM linear memory so JavaScript can write `.nes` bytes into it.
#[unsafe(no_mangle)]
pub extern "C" fn nes_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Free a previously allocated byte buffer.
///
/// # Safety
/// `ptr` must have been allocated by `nes_alloc(len)` and not already freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nes_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        unsafe {
            let _ = Vec::from_raw_parts(ptr, 0, len);
        }
    }
}

/// Load a `.nes` ROM from WASM memory.
/// Returns `0` on success, `-1` invalid header, `-2` unsupported mapper, `-3` truncated ROM.
///
/// # Safety
/// `ptr` must point to `len` valid readable bytes in WASM linear memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nes_load_rom(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() || len == 0 {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    match Cartridge::from_ines(bytes) {
        Ok(cart) => {
            CONSOLE.with(|c| {
                *c.borrow_mut() = Some(NesConsole::new(cart));
            });
            0
        }
        Err(RomError::InvalidHeader) => -1,
        Err(RomError::UnsupportedMapper(_)) => -2,
        Err(RomError::TruncatedRom) => -3,
    }
}

/// Load the built-in playable 6502 homebrew demo ROM.
#[unsafe(no_mangle)]
pub extern "C" fn nes_load_demo() -> i32 {
    let rom = build_demo_rom();
    let cart = Cartridge::from_ines(&rom).expect("built-in demo ROM is valid");
    CONSOLE.with(|c| {
        *c.borrow_mut() = Some(NesConsole::new(cart));
    });
    0
}

/// Step one full NES frame and return a pointer to the `256 * 240 * 4` RGBA framebuffer.
#[unsafe(no_mangle)]
pub extern "C" fn nes_step_frame() -> *const u8 {
    CONSOLE.with(|c| {
        let mut guard = c.borrow_mut();
        match guard.as_mut() {
            Some(nes) => nes.step_frame().as_ptr(),
            None => std::ptr::null(),
        }
    })
}

/// Update a controller button (`buttons::*` bitmask) on Joypad 1.
#[unsafe(no_mangle)]
pub extern "C" fn nes_set_button(button: u8, pressed: u8) {
    CONSOLE.with(|c| {
        if let Some(nes) = c.borrow_mut().as_mut() {
            nes.bus.joypad1.set_button(button, pressed != 0);
        }
    });
}

/// Return the loaded cartridge's mapper ID, or `-1` if no ROM is loaded.
#[unsafe(no_mangle)]
pub extern "C" fn nes_get_mapper() -> i32 {
    CONSOLE.with(|c| match c.borrow().as_ref() {
        Some(nes) => nes.bus.cartridge.mapper as i32,
        None => -1,
    })
}

/// Return a pointer to the current frame's `44.1 kHz` mono `f32` audio buffer.
#[unsafe(no_mangle)]
pub extern "C" fn nes_get_audio_ptr() -> *const f32 {
    CONSOLE.with(|c| match c.borrow().as_ref() {
        Some(nes) => nes.bus.apu.sample_buffer.as_ptr(),
        None => std::ptr::null(),
    })
}

/// Return the number of `f32` samples in the current frame's audio buffer.
#[unsafe(no_mangle)]
pub extern "C" fn nes_get_audio_len() -> usize {
    CONSOLE.with(|c| match c.borrow().as_ref() {
        Some(nes) => nes.bus.apu.sample_buffer.len(),
        None => 0,
    })
}
