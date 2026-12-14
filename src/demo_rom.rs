/// Builds a tiny, legal, 100% original 6502 homebrew `.nes` ROM (Mapper 0 / NROM).
///
/// The 6502 program inside this ROM:
/// - Initializes background & sprite palettes and draws a tiled border on screen
/// - Places a 8x8 player sprite at `(x=124, y=116)`
/// - Enables VBlank NMI (`PPUCTRL = 0x80`)
/// - On every frame (NMI), reads `0x4016` (Joypad 1) and moves the sprite with D-Pad,
///   or cycles sprite palette with A/B!
pub fn build_demo_rom() -> Vec<u8> {
    let mut rom = vec![
        b'N', b'E', b'S', 0x1A, // iNES magic
        1,    // 1 x 16 KB PRG-ROM
        1,    // 1 x 8 KB CHR-ROM
        0,    // Mapper 0, Horizontal mirroring
        0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    rom.resize(16 + 16384 + 8192, 0);

    // --- 1. CHR-ROM Tiles (at 16 + 16384) ---
    let chr_base = 16 + 16384;
    // Tile 1: Solid/bordered brick tile for background border
    for row in 0..8 {
        rom[chr_base + 16 + row] = if row == 0 || row == 7 { 0xFF } else { 0x81 };
        rom[chr_base + 16 + 8 + row] = if row == 0 || row == 7 { 0x00 } else { 0x7E };
    }
    // Tile 2: Cute 8x8 pixel character/ship sprite (color 1 + 2 + 3)
    let sprite_p0 = [
        0b0011_1100,
        0b0111_1110,
        0b1101_1011,
        0b1111_1111,
        0b1111_1111,
        0b0110_0110,
        0b0101_1010,
        0b0010_0100,
    ];
    let sprite_p1 = [
        0b0001_1000,
        0b0011_1100,
        0b0110_0110,
        0b0100_0010,
        0b0111_1110,
        0b0011_1100,
        0b0000_0000,
        0b0000_0000,
    ];
    for row in 0..8 {
        rom[chr_base + 32 + row] = sprite_p0[row];
        rom[chr_base + 32 + 8 + row] = sprite_p1[row];
    }

    // --- 2. 6502 PRG-ROM Program (mapped at 0x8000) ---
    let mut prg: Vec<u8> = Vec::new();

    // Helper to emit bytes and track address
    // 0x8000: SEI, CLD
    prg.extend_from_slice(&[0x78, 0xD8]);

    // Set PPUADDR = 0x3F00 (Palette RAM)
    prg.extend_from_slice(&[
        0xA9, 0x3F, 0x8D, 0x06, 0x20, // LDA #$3F, STA $2006
        0xA9, 0x00, 0x8D, 0x06, 0x20, // LDA #$00, STA $2006
    ]);
    // Write 4 BG palette colors: deep navy (0x01), slate blue (0x11), cyan (0x21), white (0x30)
    for &c in &[0x01u8, 0x11, 0x21, 0x30] {
        prg.extend_from_slice(&[0xA9, c, 0x8D, 0x07, 0x20]);
    }

    // Set PPUADDR = 0x3F10 (Sprite Palette 0)
    prg.extend_from_slice(&[
        0xA9, 0x3F, 0x8D, 0x06, 0x20,
        0xA9, 0x10, 0x8D, 0x06, 0x20,
    ]);
    // Sprite palette 0: transparent, gold (0x27), red (0x16), white (0x30)
    for &c in &[0x01u8, 0x27, 0x16, 0x30] {
        prg.extend_from_slice(&[0xA9, c, 0x8D, 0x07, 0x20]);
    }
    // Sprite palette 1: transparent, lime (0x2A), teal (0x1C), white (0x30)
    for &c in &[0x01u8, 0x2A, 0x1C, 0x30] {
        prg.extend_from_slice(&[0xA9, c, 0x8D, 0x07, 0x20]);
    }

    // Draw top row of Nametable 0 (0x2000..0x201F) with Tile 1
    prg.extend_from_slice(&[
        0xA9, 0x20, 0x8D, 0x06, 0x20, // PPUADDR = 0x2000
        0xA9, 0x00, 0x8D, 0x06, 0x20,
        0xA2, 0x20,                   // LDX #32
        0xA9, 0x01,                   // LDA #1
        // loop:
        0x8D, 0x07, 0x20,             // STA $2007
        0xCA,                         // DEX
        0xD0, 0xFA,                   // BNE -6
    ]);

    // Draw bottom row of Nametable 0 (0x23A0..0x23BF) with Tile 1
    prg.extend_from_slice(&[
        0xA9, 0x23, 0x8D, 0x06, 0x20, // PPUADDR = 0x23A0
        0xA9, 0xA0, 0x8D, 0x06, 0x20,
        0xA2, 0x20,                   // LDX #32
        0xA9, 0x01,                   // LDA #1
        0x8D, 0x07, 0x20,             // STA $2007
        0xCA,                         // DEX
        0xD0, 0xFA,                   // BNE -6
    ]);

    // Initialize OAM shadow page at 0x0200..0x0203 (Sprite 0)
    prg.extend_from_slice(&[
        0xA9, 116,  0x8D, 0x00, 0x02, // Y = 116
        0xA9, 0x02, 0x8D, 0x01, 0x02, // Tile = 2
        0xA9, 0x00, 0x8D, 0x02, 0x02, // Attr = 0 (palette 0)
        0xA9, 124,  0x8D, 0x03, 0x02, // X = 124
    ]);

    // Trigger initial OAM DMA (0x4014 = 0x02) and enable NMI (PPUCTRL = 0x80)
    prg.extend_from_slice(&[
        0xA9, 0x02, 0x8D, 0x14, 0x40,
        0xA9, 0x80, 0x8D, 0x00, 0x20,
    ]);

    // Infinite idle loop: JMP to self
    let idle_addr = 0x8000 + prg.len() as u16;
    let [idle_lo, idle_hi] = idle_addr.to_le_bytes();
    prg.extend_from_slice(&[0x4C, idle_lo, idle_hi]);

    // --- 3. NMI Handler (runs 60 times/sec) ---
    let nmi_addr = 0x8000 + prg.len() as u16;
    // Save A, X
    prg.extend_from_slice(&[0x48, 0x8A, 0x48]); // PHA, TXA, PHA

    // Strobe Joypad 1 (0x4016 = 1, then 0)
    prg.extend_from_slice(&[
        0xA9, 0x01, 0x8D, 0x16, 0x40,
        0xA9, 0x00, 0x8D, 0x16, 0x40,
    ]);

    // Read 8 buttons into Zero Page 0x00..=0x07 (0=A,1=B,2=Sel,3=Start,4=Up,5=Down,6=Left,7=Right)
    prg.extend_from_slice(&[
        0xA2, 0x00,                   // LDX #0
        0xAD, 0x16, 0x40,             // LDA $4016
        0x29, 0x01,                   // AND #1
        0x95, 0x00,                   // STA $00,X
        0xE8,                         // INX
        0xE0, 0x08,                   // CPX #8
        0xD0, 0xF4,                   // BNE -12
    ]);

    // If A pressed ($00 != 0), use palette 1; else palette 0
    prg.extend_from_slice(&[
        0xA5, 0x00,                   // LDA $00
        0xF0, 0x07,                   // BEQ +7
        0xA9, 0x01, 0x8D, 0x02, 0x02, // LDA #1, STA $0202
        0xD0, 0x05,                   // BNE +5 (always taken since A=1)
        0xA9, 0x00, 0x8D, 0x02, 0x02, // LDA #0, STA $0202
    ]);

    // Up ($04): dec Y ($0200)
    prg.extend_from_slice(&[
        0xA5, 0x04, 0xF0, 0x06,
        0xCE, 0x00, 0x02, // DEC $0200
        0xCE, 0x00, 0x02, // DEC $0200 (2 px/frame)
    ]);
    // Down ($05): inc Y ($0200)
    prg.extend_from_slice(&[
        0xA5, 0x05, 0xF0, 0x06,
        0xEE, 0x00, 0x02,
        0xEE, 0x00, 0x02,
    ]);
    // Left ($06): dec X ($0203)
    prg.extend_from_slice(&[
        0xA5, 0x06, 0xF0, 0x06,
        0xCE, 0x03, 0x02,
        0xCE, 0x03, 0x02,
    ]);
    // Right ($07): inc X ($0203)
    prg.extend_from_slice(&[
        0xA5, 0x07, 0xF0, 0x06,
        0xEE, 0x03, 0x02,
        0xEE, 0x03, 0x02,
    ]);

    // OAM DMA (0x4014 = 0x02) to copy updated sprite position to PPU
    prg.extend_from_slice(&[0xA9, 0x02, 0x8D, 0x14, 0x40]);

    // Restore X, A and RTI
    prg.extend_from_slice(&[0x68, 0xAA, 0x68, 0x40]);

    // Copy PRG into ROM and set NMI + RESET vectors
    rom[16..16 + prg.len()].copy_from_slice(&prg);
    let [nmi_lo, nmi_hi] = nmi_addr.to_le_bytes();
    rom[16 + 0x3FFA] = nmi_lo;
    rom[16 + 0x3FFB] = nmi_hi;
    rom[16 + 0x3FFC] = 0x00;
    rom[16 + 0x3FFD] = 0x80;

    rom
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cartridge::Cartridge;
    use crate::console::NesConsole;
    use crate::joypad::buttons;

    #[test]
    fn demo_rom_renders_frame_and_moves_sprite_on_right_button() {
        let rom = build_demo_rom();
        let cart = Cartridge::from_ines(&rom).expect("valid demo ROM");
        let mut nes = NesConsole::new(cart);

        // Run 1 frame to initialize palettes, nametable, and sprite at X=124
        let fb = nes.step_frame();
        assert_eq!(fb.len(), 256 * 240 * 4);
        assert_eq!(nes.bus.ppu.oam[3], 124);

        // Press RIGHT and step another frame -> X should advance by 2 to 126
        nes.bus.joypad1.set_button(buttons::RIGHT, true);
        nes.step_frame();
        assert_eq!(nes.bus.ppu.oam[3], 126);
    }
}
