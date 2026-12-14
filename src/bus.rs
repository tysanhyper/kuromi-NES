use crate::apu::Apu;
use crate::cartridge::Cartridge;
use crate::joypad::Joypad;
use crate::ppu::Ppu;

/// The 16-bit address bus connecting the 6502 CPU to RAM, PPU, and Cartridge.
///
/// The 6502 CPU can address 65,536 memory locations (`0x0000` to `0xFFFF`),
/// where each address holds 1 byte (`u8`).
pub trait Bus {
    /// Read a single byte (`u8`) from a 16-bit memory address (`u16`).
    fn read(&mut self, addr: u16) -> u8;

    /// Write a single byte (`u8`) to a 16-bit memory address (`u16`).
    fn write(&mut self, addr: u16, data: u8);

    /// Read a 16-bit value (`u16`) in **little-endian** order:
    /// low byte at `addr`, high byte at `addr + 1`.
    fn read_u16(&mut self, addr: u16) -> u16 {
        let lo = self.read(addr) as u16;
        let hi = self.read(addr.wrapping_add(1)) as u16;
        (hi << 8) | lo
    }
}

/// The real NES CPU memory bus: 2 KB internal RAM + PPU + plugged-in Cartridge.
pub struct NesBus {
    /// 2 KB of internal CPU work RAM (`0x0000..=0x07FF`, mirrored up to `0x1FFF`).
    ram: [u8; 2048],
    /// 8 KB of cartridge PRG-RAM (`0x6000..=0x7FFF`, used by MMC1 games).
    prg_ram: [u8; 8192],
    /// 2C02 Picture Processing Unit (`0x2000..=0x3FFF`).
    pub ppu: Ppu,
    /// 2A03 Audio Processing Unit (`0x4000..=0x4013`, `0x4015`).
    pub apu: Apu,
    /// Player 1 NES controller (`0x4016`).
    pub joypad1: Joypad,
    /// Plugged-in game cartridge (`0x8000..=0xFFFF`).
    pub cartridge: Cartridge,
}

impl NesBus {
    pub fn new(cartridge: Cartridge) -> Self {
        Self {
            ram: [0; 2048],
            prg_ram: [0; 8192],
            ppu: Ppu::new(),
            apu: Apu::new(),
            joypad1: Joypad::new(),
            cartridge,
        }
    }

    /// Advance the PPU by `ppu_cycles` dots.
    /// Returns `(entered_vblank, nmi_triggered)`.
    pub fn tick_ppu(&mut self, ppu_cycles: u32) -> (bool, bool) {
        let mirroring = self.cartridge.active_mirroring();
        let (chr_lo, chr_hi) = self.cartridge.chr_4kb_banks();
        let entered_vblank = self.ppu.tick_banks(ppu_cycles, chr_lo, chr_hi, mirroring);
        let nmi = if self.ppu.nmi_interrupt {
            self.ppu.nmi_interrupt = false;
            true
        } else {
            false
        };
        (entered_vblank, nmi)
    }
}

impl Bus for NesBus {
    fn read(&mut self, addr: u16) -> u8 {
        match addr {
            // 2 KB internal RAM mirrored 4 times across 0x0000..=0x1FFF
            0x0000..=0x1FFF => self.ram[(addr & 0x07FF) as usize],
            // 2C02 PPU registers mirrored every 8 bytes across 0x2000..=0x3FFF
            0x2000..=0x3FFF => self.ppu.read_register(
                addr,
                &self.cartridge.chr_rom,
                self.cartridge.active_mirroring(),
            ),
            // APU status register
            0x4015 => self.apu.read_status(),
            // Player 1 controller
            0x4016 => self.joypad1.read(),
            // Cartridge PRG-RAM (0x6000..=0x7FFF)
            0x6000..=0x7FFF => self.prg_ram[(addr - 0x6000) as usize],
            // Cartridge PRG-ROM space
            0x8000..=0xFFFF => self.cartridge.read_prg(addr),
            _ => 0,
        }
    }

    fn write(&mut self, addr: u16, data: u8) {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr & 0x07FF) as usize] = data,
            0x2000..=0x3FFF => {
                let mirroring = self.cartridge.active_mirroring();
                self.ppu.write_register(
                    addr,
                    data,
                    &mut self.cartridge.chr_rom,
                    self.cartridge.has_chr_ram,
                    mirroring,
                );
            }
            // APU registers
            0x4000..=0x4013 | 0x4015 => self.apu.write_register(addr, data),
            // OAM DMA: copy 256 bytes from CPU page `data * 0x0100` into PPU OAM
            0x4014 => {
                let page_base = (data as u16) << 8;
                for i in 0..=255u16 {
                    let byte = self.read(page_base | i);
                    self.ppu.oam[i as usize] = byte;
                }
            }
            // Player 1 controller strobe
            0x4016 => self.joypad1.write(data),
            // Cartridge PRG-RAM
            0x6000..=0x7FFF => self.prg_ram[(addr - 0x6000) as usize] = data,
            0x8000..=0xFFFF => self.cartridge.write_prg(addr, data),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::Cpu;

    #[test]
    fn nes_bus_mirrors_2kb_ram_and_boots_cartridge_program() {
        // Build a minimal 16 KB NROM cartridge with a tiny program at 0x8000:
        // LDA #$77 (0xA9, 0x77), STA $0010 (0x85, 0x10), BRK (0x00)
        let mut rom = vec![b'N', b'E', b'S', 0x1A, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        rom.resize(16 + 16384 + 8192, 0);
        rom[16] = 0xA9;
        rom[17] = 0x77;
        rom[18] = 0x85;
        rom[19] = 0x10;
        rom[20] = 0x00;
        // Reset vector at 0xFFFC..=0xFFFD -> 0x8000
        rom[16 + 0x3FFC] = 0x00;
        rom[16 + 0x3FFD] = 0x80;

        let cart = Cartridge::from_ines(&rom).unwrap();
        let mut bus = NesBus::new(cart);
        let mut cpu = Cpu::new();

        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(cpu.a, 0x77);
        assert_eq!(bus.read(0x0010), 0x77);
        // 0x0810 and 0x1810 are mirrors of 0x0010 in the 2 KB RAM!
        assert_eq!(bus.read(0x0810), 0x77);
        assert_eq!(bus.read(0x1810), 0x77);
    }
}
