# KuroNES

A Nintendo Entertainment System (NES) emulator written from scratch in **Rust** with zero external dependencies, compiled to a **55 KB WebAssembly** module for native 60 FPS browser playback.

## Architecture

| Module | Component | Highlights |
| :--- | :--- | :--- |
| `src/cpu.rs` | **Ricoh 2A03 / MOS 6502 CPU** | Full addressing modes (`Immediate`, `ZeroPage`, `ZeroPageX/Y`, `Absolute`, `AbsoluteX/Y`, `IndirectX/Y`), `NV-BDIZC` status flags, stack operations, `NMI`/`IRQ`/`RTI`, and 6502 indirect `JMP` page-boundary wrap behavior |
| `src/ppu.rs` | **Ricoh 2C02 PPU** | `256×240` RGBA framebuffer, 2bpp planar CHR tile decoding, 64-color NTSC system palette, `0x2000..=0x2007` registers, `0x4014` OAM DMA, `PPUSCROLL` + 4-nametable mirroring, `8×8` & `8×16` sprites with H/V flip, and writable CHR-RAM |
| `src/apu.rs` | **Ricoh 2A03 APU** | Pulse 1, Pulse 2, Triangle, and Noise channels (`0x4000..=0x4015`), length counters, envelopes, and NES non-linear mixer (`44.1 kHz` Web Audio) |
| `src/cartridge.rs` | **iNES Cartridge & Mappers** | `.nes` header parser supporting **Mapper 0 (`NROM`)** (16 KB mirrored / 32 KB) and **Mapper 2 (`UxROM`)** dynamic 16 KB PRG bank switching + CHR-RAM |
| `src/bus.rs` | **Memory Bus** | Decoupled `Bus` trait and `NesBus` routing 2 KB mirrored CPU RAM (`0x0000..=0x1FFF`), PPU registers, OAM DMA, Joypad, and Cartridge space |
| `src/joypad.rs` | **Standard NES Controller** | `0x4016` strobe latch and 8-bit serial shift register |
| `src/console.rs` | **Console Frame Loop** | Synchronizes CPU, PPU scanlines, VBlank NMI, and frame buffer output |
| `src/wasm.rs` | **WebAssembly C-ABI Bridge** | Zero-dependency `wasm32-unknown-unknown` exports streaming the `256×240×4` RGBA buffer directly from WASM linear memory |
| `src/demo_rom.rs` | **Built-in 6502 Homebrew ROM** | Self-contained `.nes` ROM assembled in Rust that boots immediately with interactive D-Pad sprite movement and palette switching |

## Controls (Browser UI)

| Key | NES Button |
| :--- | :--- |
| `Arrow Keys` / `WASD` | D-Pad |
| `Z` | A |
| `X` | B |
| `Enter` | Start |
| `Shift` | Select |

You can also drag-and-drop any local Mapper 0 (`NROM`), Mapper 1 (`MMC1`), or Mapper 2 (`UxROM`) `.nes` ROM file onto the screen—ROMs are parsed and executed 100% client-side.

## Development & Build

### Run Unit Tests
```bash
cargo test
```

### Build WebAssembly Binary
```bash
rustup target add wasm32-unknown-unknown
cargo build --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/kurones.wasm web/kurones.wasm
```

### Run Locally
```bash
python3 -m http.server 8080 --directory web
```
Open `http://localhost:8080` in your browser.
