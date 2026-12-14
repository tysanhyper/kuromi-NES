use crate::bus::NesBus;
use crate::cartridge::Cartridge;
use crate::cpu::Cpu;

/// Complete NES console combining the 6502 CPU, 2C02 PPU, Joypad, and Cartridge.
pub struct NesConsole {
    pub cpu: Cpu,
    pub bus: NesBus,
}

impl NesConsole {
    /// Power on the console with a loaded `Cartridge` and reset the CPU.
    pub fn new(cartridge: Cartridge) -> Self {
        let mut bus = NesBus::new(cartridge);
        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        Self { cpu, bus }
    }

    /// Run one full NTSC frame (~262 scanlines) and return the RGBA `256x240` framebuffer.
    pub fn step_frame(&mut self) -> &[u8] {
        // Approximate 3 CPU cycles (= 9 PPU dots) per instruction until VBlank,
        // then finish the remaining scanlines of the frame so the NMI handler runs.
        let mut vblank_seen = false;
        let mut post_vblank_dots = 0u32;

        loop {
            self.cpu.step(&mut self.bus);
            let (entered_vblank, nmi) = self.bus.tick_ppu(9);
            if nmi {
                self.cpu.nmi(&mut self.bus);
            }
            if entered_vblank {
                vblank_seen = true;
            }
            if vblank_seen {
                post_vblank_dots += 9;
                // Run ~21 VBlank scanlines (21 * 341 = 7161 PPU dots) so the NMI handler finishes
                if post_vblank_dots >= 21 * 341 {
                    break;
                }
            }
        }

        self.bus.apu.generate_frame_samples();
        &self.bus.ppu.frame_buffer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_steps_one_frame_and_triggers_vblank_nmi() {
        // Minimal NROM ROM with an infinite loop (JMP $8000) and an NMI handler
        // that writes 0x42 into zero-page 0x0010 and returns (RTI).
        let mut rom = vec![b'N', b'E', b'S', 0x1A, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        rom.resize(16 + 16384 + 8192, 0);

        // Main loop at 0x8000: JMP $8000 (0x4C, 0x00, 0x80)
        rom[16] = 0x4C;
        rom[17] = 0x00;
        rom[18] = 0x80;

        // NMI handler at 0x8010: LDA #$42 (0xA9, 0x42), STA $10 (0x85, 0x10), RTI (0x40)
        rom[16 + 0x10] = 0xA9;
        rom[16 + 0x11] = 0x42;
        rom[16 + 0x12] = 0x85;
        rom[16 + 0x13] = 0x10;
        rom[16 + 0x14] = 0x40;

        // Vectors at end of 16 KB PRG bank: NMI=0x8010, RESET=0x8000
        rom[16 + 0x3FFA] = 0x10;
        rom[16 + 0x3FFB] = 0x80;
        rom[16 + 0x3FFC] = 0x00;
        rom[16 + 0x3FFD] = 0x80;

        let cart = Cartridge::from_ines(&rom).unwrap();
        let mut nes = NesConsole::new(cart);
        // Enable NMI in PPUCTRL (0x2000 = 0x80)
        nes.bus.ppu.write_register(
            0x2000,
            0x80,
            &mut nes.bus.cartridge.chr_rom,
            nes.bus.cartridge.has_chr_ram,
            nes.bus.cartridge.mirroring,
        );

        let fb = nes.step_frame();
        assert_eq!(fb.len(), 256 * 240 * 4);
        assert_eq!(crate::bus::Bus::read(&mut nes.bus, 0x0010), 0x42);
    }
}
