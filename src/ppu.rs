use crate::cartridge::Mirroring;

pub const SCREEN_WIDTH: usize = 256;
pub const SCREEN_HEIGHT: usize = 240;

/// Standard 64-color NTSC NES RGB palette.
#[rustfmt::skip]
pub const SYSTEM_PALETTE: [(u8, u8, u8); 64] = [
    (0x54, 0x54, 0x54), (0x00, 0x1E, 0x74), (0x08, 0x10, 0x90), (0x30, 0x00, 0x88),
    (0x44, 0x00, 0x64), (0x5C, 0x00, 0x30), (0x54, 0x04, 0x00), (0x3C, 0x18, 0x00),
    (0x20, 0x2A, 0x00), (0x08, 0x3A, 0x00), (0x00, 0x40, 0x00), (0x00, 0x3C, 0x00),
    (0x00, 0x32, 0x3C), (0x00, 0x00, 0x00), (0x00, 0x00, 0x00), (0x00, 0x00, 0x00),
    (0x98, 0x96, 0x98), (0x08, 0x4C, 0xC4), (0x30, 0x32, 0xEC), (0x5C, 0x1E, 0xE4),
    (0x88, 0x14, 0xB0), (0xA0, 0x14, 0x64), (0x98, 0x22, 0x20), (0x78, 0x3C, 0x00),
    (0x54, 0x5A, 0x00), (0x28, 0x72, 0x00), (0x08, 0x7C, 0x00), (0x00, 0x76, 0x28),
    (0x00, 0x66, 0x78), (0x00, 0x00, 0x00), (0x00, 0x00, 0x00), (0x00, 0x00, 0x00),
    (0xEC, 0xEE, 0xEC), (0x4C, 0x9A, 0xEC), (0x78, 0x7C, 0xEC), (0xB0, 0x62, 0xEC),
    (0xE4, 0x54, 0xEC), (0xEC, 0x58, 0xB4), (0xEC, 0x6A, 0x64), (0xD4, 0x88, 0x20),
    (0xA0, 0xAA, 0x00), (0x74, 0xC4, 0x00), (0x4C, 0xD0, 0x20), (0x38, 0xCC, 0x6C),
    (0x38, 0xB4, 0xCC), (0x3C, 0x3C, 0x3C), (0x00, 0x00, 0x00), (0x00, 0x00, 0x00),
    (0xEC, 0xEE, 0xEC), (0xA8, 0xCC, 0xEC), (0xBC, 0xBC, 0xEC), (0xD4, 0xB2, 0xEC),
    (0xEC, 0xAE, 0xEC), (0xEC, 0xAE, 0xD4), (0xEC, 0xB4, 0xB0), (0xE4, 0xC4, 0x90),
    (0xCC, 0xD2, 0x78), (0xB4, 0xDE, 0x78), (0xA8, 0xE2, 0x90), (0x98, 0xE2, 0xB4),
    (0xA0, 0xD6, 0xE4), (0xA0, 0xA2, 0xA0), (0x00, 0x00, 0x00), (0x00, 0x00, 0x00),
];

/// The Ricoh 2C02 Picture Processing Unit (NES Graphics Chip).
pub struct Ppu {
    /// 2 KB of PPU internal nametable VRAM.
    pub vram: [u8; 2048],
    /// 32 bytes of background and sprite palette RAM.
    pub palette_ram: [u8; 32],
    /// 256 bytes of Object Attribute Memory (64 sprites x 4 bytes).
    pub oam: [u8; 256],
    /// RGBA framebuffer (`256 * 240 * 4` bytes) ready for HTML5 `<canvas>`.
    pub frame_buffer: Vec<u8>,

    ctrl: u8,
    mask: u8,
    status: u8,
    oam_addr: u8,
    vram_addr: u16,
    scroll_x: u8,
    scroll_y: u8,
    write_latch: bool,
    read_buffer: u8,

    scanline: u16,
    dot: u16,
    pub nmi_interrupt: bool,
}

impl Default for Ppu {
    fn default() -> Self {
        Self::new()
    }
}

impl Ppu {
    pub fn new() -> Self {
        Self {
            vram: [0; 2048],
            palette_ram: [0; 32],
            oam: [0; 256],
            frame_buffer: vec![0; SCREEN_WIDTH * SCREEN_HEIGHT * 4],
            ctrl: 0,
            mask: 0,
            status: 0,
            oam_addr: 0,
            vram_addr: 0,
            scroll_x: 0,
            scroll_y: 0,
            write_latch: false,
            read_buffer: 0,
            scanline: 0,
            dot: 0,
            nmi_interrupt: false,
        }
    }

    /// Write to a CPU-mapped PPU register (`0x2000..=0x2007`).
    pub fn write_register(
        &mut self,
        addr: u16,
        data: u8,
        chr_rom: &mut [u8],
        has_chr_ram: bool,
        mirroring: Mirroring,
    ) {
        match addr & 0x2007 {
            0x2000 => self.ctrl = data,
            0x2001 => self.mask = data,
            0x2003 => self.oam_addr = data,
            0x2004 => {
                self.oam[self.oam_addr as usize] = data;
                self.oam_addr = self.oam_addr.wrapping_add(1);
            }
            0x2005 => {
                // Scroll registers use the shared write_latch (2 writes: X then Y)
                if !self.write_latch {
                    self.scroll_x = data;
                } else {
                    self.scroll_y = data;
                }
                self.write_latch = !self.write_latch;
            }
            0x2006 => {
                if !self.write_latch {
                    self.vram_addr = (self.vram_addr & 0x00FF) | ((data as u16) << 8);
                } else {
                    self.vram_addr = (self.vram_addr & 0xFF00) | (data as u16);
                }
                self.write_latch = !self.write_latch;
            }
            0x2007 => {
                self.write_ppu_mem(self.vram_addr, data, chr_rom, has_chr_ram, mirroring);
                let step = if (self.ctrl & 0x04) != 0 { 32 } else { 1 };
                self.vram_addr = self.vram_addr.wrapping_add(step);
            }
            _ => {}
        }
    }

    /// Read from a CPU-mapped PPU register (`0x2000..=0x2007`).
    pub fn read_register(&mut self, addr: u16, chr_rom: &[u8], mirroring: Mirroring) -> u8 {
        match addr & 0x2007 {
            0x2002 => {
                let res = self.status;
                // Reading PPUSTATUS clears VBlank (bit 7) and resets the address latch
                self.status &= !0x80;
                self.write_latch = false;
                res
            }
            0x2004 => self.oam[self.oam_addr as usize],
            0x2007 => {
                let addr = self.vram_addr & 0x3FFF;
                let step = if (self.ctrl & 0x04) != 0 { 32 } else { 1 };
                self.vram_addr = self.vram_addr.wrapping_add(step);

                let val = self.read_ppu_mem(addr, chr_rom, mirroring);
                if addr >= 0x3F00 {
                    // Palette reads are immediate (no 1-byte delay buffer)
                    val
                } else {
                    let buffered = self.read_buffer;
                    self.read_buffer = val;
                    buffered
                }
            }
            _ => 0,
        }
    }

    /// Advance the PPU by `cycles` PPU dots (3 PPU dots = 1 CPU cycle).
    /// Returns `true` if a new full frame just entered VBlank.
    pub fn tick(&mut self, cycles: u32, chr_rom: &[u8], mirroring: Mirroring) -> bool {
        self.tick_banks(cycles, &chr_rom[0..4096], &chr_rom[4096..8192], mirroring)
    }

    /// Advance the PPU by `cycles` PPU dots using explicit 4 KB CHR slices.
    pub fn tick_banks(
        &mut self,
        cycles: u32,
        chr_lo: &[u8],
        chr_hi: &[u8],
        mirroring: Mirroring,
    ) -> bool {
        let mut entered_vblank = false;
        for _ in 0..cycles {
            self.dot += 1;
            if self.dot >= 341 {
                self.dot = 0;
                self.scanline += 1;
                if self.scanline >= 262 {
                    self.scanline = 0;
                }
            }

            if self.scanline == 241 && self.dot == 1 {
                self.status |= 0x80; // Set VBlank flag
                if (self.ctrl & 0x80) != 0 {
                    self.nmi_interrupt = true;
                }
                self.render_background_banks(chr_lo, chr_hi, mirroring);
                self.render_sprites_banks(chr_lo, chr_hi);
                entered_vblank = true;
            } else if self.scanline == 261 && self.dot == 1 {
                self.status &= !0x80; // Clear VBlank flag
                self.nmi_interrupt = false;
            }
        }
        entered_vblank
    }

    #[inline]
    fn read_chr(chr_rom: &[u8], addr: usize) -> u8 {
        chr_rom.get(addr).copied().unwrap_or(0)
    }

    /// Render the `256x240` scrolled background from the 4-nametable space into `frame_buffer`.
    /// `chr_rom` must be at least 8 KB (representing the active `0x0000..=0x1FFF` pattern tables).
    pub fn render_background(&mut self, chr_rom: &[u8], mirroring: Mirroring) {
        self.render_background_banks(&chr_rom[0..4096], &chr_rom[4096..8192], mirroring);
    }

    /// Render the `256x240` scrolled background using explicit 4 KB pattern table slices.
    pub fn render_background_banks(&mut self, chr_lo: &[u8], chr_hi: &[u8], mirroring: Mirroring) {
        let bank_offset: usize = if (self.ctrl & 0x10) != 0 { 0x1000 } else { 0x0000 };
        let bg_color = SYSTEM_PALETTE[(self.palette_ram[0] & 0x3F) as usize];

        let base_nt_x = ((self.ctrl & 0x01) as usize) * SCREEN_WIDTH;
        let base_nt_y = (((self.ctrl >> 1) & 0x01) as usize) * SCREEN_HEIGHT;
        let scroll_x = self.scroll_x as usize;
        let scroll_y = (self.scroll_y as usize).min(SCREEN_HEIGHT - 1);

        for py in 0..SCREEN_HEIGHT {
            let world_y = (base_nt_y + scroll_y + py) % (SCREEN_HEIGHT * 2);
            let nt_y = world_y / SCREEN_HEIGHT;
            let local_y = world_y % SCREEN_HEIGHT;
            let tile_y = local_y / 8;
            let row = local_y % 8;

            for px in 0..SCREEN_WIDTH {
                let world_x = (base_nt_x + scroll_x + px) % (SCREEN_WIDTH * 2);
                let nt_x = world_x / SCREEN_WIDTH;
                let local_x = world_x % SCREEN_WIDTH;
                let tile_x = local_x / 8;
                let col = local_x % 8;

                let nt_index = (nt_y * 2 + nt_x) as u16;
                let nt_base = 0x2000 + nt_index * 0x0400;
                let tile_vram_addr =
                    self.mirror_vram_addr(nt_base + (tile_y * 32 + tile_x) as u16, mirroring);
                let tile_idx = self.vram[tile_vram_addr] as usize;
                let tile_addr = bank_offset + tile_idx * 16;

                let attr_vram_addr = self.mirror_vram_addr(
                    nt_base + 0x03C0 + ((tile_y / 4) * 8 + (tile_x / 4)) as u16,
                    mirroring,
                );
                let attr_byte = self.vram[attr_vram_addr];
                let shift = ((tile_y % 4) / 2) * 4 + ((tile_x % 4) / 2) * 2;
                let palette_idx = ((attr_byte >> shift) & 0x03) as usize;

                let chr_bank = if tile_addr < 4096 { chr_lo } else { chr_hi };
                let bank_addr = tile_addr & 0x0FFF;
                let plane0 = Self::read_chr(chr_bank, bank_addr + row);
                let plane1 = Self::read_chr(chr_bank, bank_addr + row + 8);
                let bit = 7 - col;
                let color_idx = (((plane1 >> bit) & 1) << 1) | ((plane0 >> bit) & 1);

                let rgb = if color_idx == 0 {
                    bg_color
                } else {
                    let pal_entry = self.palette_ram[palette_idx * 4 + color_idx as usize];
                    SYSTEM_PALETTE[(pal_entry & 0x3F) as usize]
                };

                let fb_idx = (py * SCREEN_WIDTH + px) * 4;
                self.frame_buffer[fb_idx] = rgb.0;
                self.frame_buffer[fb_idx + 1] = rgb.1;
                self.frame_buffer[fb_idx + 2] = rgb.2;
                self.frame_buffer[fb_idx + 3] = 255;
            }
        }
    }

    /// Render the 64 OAM sprites (`4` bytes each, 8x8 or 8x16) on top of `frame_buffer`.
    pub fn render_sprites(&mut self, chr_rom: &[u8]) {
        self.render_sprites_banks(&chr_rom[0..4096], &chr_rom[4096..8192]);
    }

    /// Render the 64 OAM sprites using explicit 4 KB pattern table slices.
    pub fn render_sprites_banks(&mut self, chr_lo: &[u8], chr_hi: &[u8]) {
        let sprite_16 = (self.ctrl & 0x20) != 0;
        let sprite_height = if sprite_16 { 16 } else { 8 };
        let bank_8x8: usize = if (self.ctrl & 0x08) != 0 { 0x1000 } else { 0x0000 };

        // Draw in reverse order so lower-index sprites (like Sprite 0) appear on top
        for i in (0..64).rev() {
            let base = i * 4;
            let sprite_y = self.oam[base] as usize + 1;
            let tile_idx = self.oam[base + 1] as usize;
            let attr = self.oam[base + 2];
            let sprite_x = self.oam[base + 3] as usize;

            if sprite_y >= SCREEN_HEIGHT || sprite_x >= SCREEN_WIDTH {
                continue;
            }

            let palette_idx = (attr & 0x03) as usize;
            let flip_h = (attr & 0x40) != 0;
            let flip_v = (attr & 0x80) != 0;

            for row in 0..sprite_height {
                let py = sprite_y + row;
                if py >= SCREEN_HEIGHT {
                    continue;
                }
                let src_row = if flip_v { sprite_height - 1 - row } else { row };

                let (bank_offset, actual_tile, tile_row) = if sprite_16 {
                    let bank = (tile_idx & 1) * 0x1000;
                    let base_tile = tile_idx & 0xFE;
                    let sub_tile = if src_row < 8 { base_tile } else { base_tile + 1 };
                    (bank, sub_tile, src_row % 8)
                } else {
                    (bank_8x8, tile_idx, src_row)
                };

                let tile_addr = bank_offset + actual_tile * 16;
                let chr_bank = if tile_addr < 4096 { chr_lo } else { chr_hi };
                let bank_addr = tile_addr & 0x0FFF;
                let plane0 = Self::read_chr(chr_bank, bank_addr + tile_row);
                let plane1 = Self::read_chr(chr_bank, bank_addr + tile_row + 8);

                for col in 0..8usize {
                    let px = sprite_x + col;
                    if px >= SCREEN_WIDTH {
                        continue;
                    }
                    let bit = if flip_h { col } else { 7 - col };
                    let color_idx = (((plane1 >> bit) & 1) << 1) | ((plane0 >> bit) & 1);
                    if color_idx == 0 {
                        continue; // Color 0 is transparent for sprites
                    }

                    let pal_entry = self.palette_ram[0x10 + palette_idx * 4 + color_idx as usize];
                    let rgb = SYSTEM_PALETTE[(pal_entry & 0x3F) as usize];
                    let fb_idx = (py * SCREEN_WIDTH + px) * 4;
                    self.frame_buffer[fb_idx] = rgb.0;
                    self.frame_buffer[fb_idx + 1] = rgb.1;
                    self.frame_buffer[fb_idx + 2] = rgb.2;
                    self.frame_buffer[fb_idx + 3] = 255;
                }
            }
        }
    }

    fn mirror_vram_addr(&self, addr: u16, mirroring: Mirroring) -> usize {
        let vram_idx = (addr & 0x0FFF) as usize;
        let nametable = vram_idx / 0x0400;
        let offset = vram_idx % 0x0400;
        let physical_table = match (mirroring, nametable) {
            (Mirroring::Horizontal, 0 | 1) => 0,
            (Mirroring::Horizontal, 2 | 3) => 1,
            (Mirroring::Vertical, 0 | 2) => 0,
            (Mirroring::Vertical, 1 | 3) => 1,
            _ => nametable % 2,
        };
        physical_table * 0x0400 + offset
    }

    fn read_ppu_mem(&self, addr: u16, chr_rom: &[u8], mirroring: Mirroring) -> u8 {
        match addr & 0x3FFF {
            0x0000..=0x1FFF => chr_rom.get(addr as usize).copied().unwrap_or(0),
            0x2000..=0x3EFF => self.vram[self.mirror_vram_addr(addr, mirroring)],
            0x3F00..=0x3FFF => self.palette_ram[Self::mirror_palette_addr(addr)],
            _ => 0,
        }
    }

    fn write_ppu_mem(
        &mut self,
        addr: u16,
        data: u8,
        chr_rom: &mut [u8],
        has_chr_ram: bool,
        mirroring: Mirroring,
    ) {
        match addr & 0x3FFF {
            0x0000..=0x1FFF => {
                if has_chr_ram {
                    if let Some(slot) = chr_rom.get_mut((addr & 0x1FFF) as usize) {
                        *slot = data;
                    }
                }
            }
            0x2000..=0x3EFF => {
                let idx = self.mirror_vram_addr(addr, mirroring);
                self.vram[idx] = data;
            }
            0x3F00..=0x3FFF => {
                let idx = Self::mirror_palette_addr(addr);
                self.palette_ram[idx] = data;
            }
            _ => {}
        }
    }

    fn mirror_palette_addr(addr: u16) -> usize {
        let idx = (addr as usize) & 0x1F;
        match idx {
            0x10 | 0x14 | 0x18 | 0x1C => idx - 0x10,
            _ => idx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ppu_addr_and_data_writes_into_palette_and_vram() {
        let mut ppu = Ppu::new();
        let mut chr = vec![0u8; 8192];

        // Write 0x3F00 to PPUADDR (0x2006): high byte 0x3F, low byte 0x00
        ppu.write_register(0x2006, 0x3F, &mut chr, false, Mirroring::Horizontal);
        ppu.write_register(0x2006, 0x00, &mut chr, false, Mirroring::Horizontal);
        // Write color 0x16 (red) into palette[0] via PPUDATA (0x2007)
        ppu.write_register(0x2007, 0x16, &mut chr, false, Mirroring::Horizontal);
        assert_eq!(ppu.palette_ram[0], 0x16);

        // Write 0x2000 (nametable 0, tile 0) -> value 0x01
        ppu.write_register(0x2006, 0x20, &mut chr, false, Mirroring::Horizontal);
        ppu.write_register(0x2006, 0x00, &mut chr, false, Mirroring::Horizontal);
        ppu.write_register(0x2007, 0x01, &mut chr, false, Mirroring::Horizontal);
        assert_eq!(ppu.vram[0], 0x01);
    }

    #[test]
    fn ppu_decodes_2bpp_chr_tile_into_rgba_framebuffer() {
        let mut ppu = Ppu::new();
        let mut chr = vec![0u8; 8192];
        // Tile #1 starts at offset 16 (16 bytes per 8x8 tile).
        // Make top-left pixel (row 0, bit 7) color index 3 (both plane 0 & plane 1 bits = 1).
        chr[16] = 0b1000_0000; // Plane 0, row 0
        chr[16 + 8] = 0b1000_0000; // Plane 1, row 0

        // Set background color (palette[0]) = 0x0F (black) and palette[3] = 0x30 (white)
        ppu.palette_ram[0] = 0x0F;
        ppu.palette_ram[3] = 0x30;
        // Put tile #1 at top-left of Nametable 0 (vram[0])
        ppu.vram[0] = 1;

        ppu.render_background(&chr, Mirroring::Horizontal);

        let white = SYSTEM_PALETTE[0x30];
        let black = SYSTEM_PALETTE[0x0F];
        // Pixel (0, 0) should be white
        assert_eq!(&ppu.frame_buffer[0..4], &[white.0, white.1, white.2, 255]);
        // Pixel (1, 0) should be black (color index 0)
        assert_eq!(&ppu.frame_buffer[4..8], &[black.0, black.1, black.2, 255]);
    }

    #[test]
    fn ppu_triggers_vblank_and_nmi_at_scanline_241() {
        let mut ppu = Ppu::new();
        let mut chr = vec![0u8; 8192];
        // Enable NMI in PPUCTRL (bit 7 = 0x80)
        ppu.write_register(0x2000, 0x80, &mut chr, false, Mirroring::Horizontal);

        // Advance 241 * 341 + 2 PPU dots
        let entered_vblank = ppu.tick(241 * 341 + 2, &chr, Mirroring::Horizontal);
        assert!(entered_vblank);
        assert!(ppu.nmi_interrupt);

        // Reading PPUSTATUS (0x2002) returns bit 7 set, then clears it
        let status1 = ppu.read_register(0x2002, &chr, Mirroring::Horizontal);
        let status2 = ppu.read_register(0x2002, &chr, Mirroring::Horizontal);
        assert_ne!(status1 & 0x80, 0);
        assert_eq!(status2 & 0x80, 0);
    }

    #[test]
    fn ppu_renders_oam_sprite_with_transparency_and_horizontal_flip() {
        let mut ppu = Ppu::new();
        let mut chr = vec![0u8; 8192];
        // Tile #1: set top-left pixel (col 0) to color index 3; leave col 1 transparent (0)
        chr[16] = 0b1000_0000;
        chr[16 + 8] = 0b1000_0000;

        // Sprite palette 0: index 3 -> 0x16 (red)
        ppu.palette_ram[0x13] = 0x16;

        // Sprite #0 in OAM: y=10 (renders at y=11), tile=1, attr=0x40 (flip H), x=20
        ppu.oam[0] = 10;
        ppu.oam[1] = 1;
        ppu.oam[2] = 0x40; // Horizontal flip moves col 0 to col 7 (x = 20 + 7 = 27)
        ppu.oam[3] = 20;

        ppu.render_sprites(&chr);

        let red = SYSTEM_PALETTE[0x16];
        let flipped_idx = (11 * SCREEN_WIDTH + 27) * 4;
        assert_eq!(&ppu.frame_buffer[flipped_idx..flipped_idx + 4], &[red.0, red.1, red.2, 255]);
        // Unflipped position (x=20) should remain untouched (transparent)
        let orig_idx = (11 * SCREEN_WIDTH + 20) * 4;
        assert_eq!(&ppu.frame_buffer[orig_idx..orig_idx + 4], &[0, 0, 0, 0]);
    }

    #[test]
    fn ppu_writes_chr_ram_at_0x0000_to_0x1fff_when_enabled() {
        let mut ppu = Ppu::new();
        let mut chr_ram = vec![0u8; 8192];

        ppu.write_register(0x2006, 0x00, &mut chr_ram, true, Mirroring::Horizontal);
        ppu.write_register(0x2006, 0x10, &mut chr_ram, true, Mirroring::Horizontal);
        ppu.write_register(0x2007, 0xAB, &mut chr_ram, true, Mirroring::Horizontal);

        assert_eq!(chr_ram[0x0010], 0xAB);
    }

    #[test]
    fn ppu_scroll_and_base_nametable_shift_background_pixels() {
        let mut ppu = Ppu::new();
        let mut chr = vec![0u8; 8192];
        // Tile #1: all pixels color 3
        for row in 0..8 {
            chr[16 + row] = 0xFF;
            chr[16 + 8 + row] = 0xFF;
        }
        ppu.palette_ram[0] = 0x0F; // black
        ppu.palette_ram[3] = 0x30; // white

        // Put Tile #1 at (tile_x=1, tile_y=0) in Nametable 0 (vram[1])
        ppu.vram[1] = 1;
        // Set scroll_x = 8, scroll_y = 0 via PPUSCROLL (0x2005)
        ppu.write_register(0x2005, 8, &mut chr, false, Mirroring::Horizontal);
        ppu.write_register(0x2005, 0, &mut chr, false, Mirroring::Horizontal);

        ppu.render_background(&chr, Mirroring::Horizontal);

        let white = SYSTEM_PALETTE[0x30];
        // Because scroll_x=8, tile_x=1 should now appear at screen x=0!
        assert_eq!(&ppu.frame_buffer[0..4], &[white.0, white.1, white.2, 255]);
    }

    #[test]
    fn ppu_8x16_sprite_mode_renders_two_stacked_tiles() {
        let mut ppu = Ppu::new();
        let mut chr = vec![0u8; 8192];
        // Tile #2 (top half): row 0, col 0 = color 3
        chr[2 * 16] = 0b1000_0000;
        chr[2 * 16 + 8] = 0b1000_0000;
        // Tile #3 (bottom half): row 0, col 0 = color 3
        chr[3 * 16] = 0b1000_0000;
        chr[3 * 16 + 8] = 0b1000_0000;

        ppu.palette_ram[0x13] = 0x16; // red
        // Enable 8x16 sprite mode (PPUCTRL bit 5 = 0x20)
        ppu.write_register(0x2000, 0x20, &mut chr, false, Mirroring::Horizontal);

        // Sprite 0: y=9 (renders y=10..25), tile=2 (even -> 2 top, 3 bottom), attr=0, x=20
        ppu.oam[0] = 9;
        ppu.oam[1] = 2;
        ppu.oam[2] = 0;
        ppu.oam[3] = 20;

        ppu.render_sprites(&chr);

        let red = SYSTEM_PALETTE[0x16];
        let top_px = (10 * SCREEN_WIDTH + 20) * 4;
        let bot_px = (18 * SCREEN_WIDTH + 20) * 4;
        assert_eq!(&ppu.frame_buffer[top_px..top_px + 4], &[red.0, red.1, red.2, 255]);
        assert_eq!(&ppu.frame_buffer[bot_px..bot_px + 4], &[red.0, red.1, red.2, 255]);
    }
}
