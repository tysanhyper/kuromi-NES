/// Mirroring mode for NES background nametables (controlled by the cartridge).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mirroring {
    Horizontal,
    Vertical,
    FourScreen,
}

/// Errors that can occur when parsing an iNES (`.nes`) ROM file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RomError {
    InvalidHeader,
    UnsupportedMapper(u8),
    TruncatedRom,
}

/// A parsed NES game cartridge (iNES format).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cartridge {
    /// Game program code read by the CPU (`0x8000..=0xFFFF`).
    pub prg_rom: Vec<u8>,
    /// Tile graphics data read by the PPU (`0x0000..=0x1FFF`).
    pub chr_rom: Vec<u8>,
    /// Hardware mapper ID (0 = NROM, 2 = UxROM, etc.).
    pub mapper: u8,
    /// Nametable mirroring mode.
    pub mirroring: Mirroring,
    /// True when the cartridge has 0 CHR-ROM banks and uses 8 KB writable CHR-RAM.
    pub has_chr_ram: bool,
    /// Active 16 KB switchable PRG bank (used by Mapper 1 & Mapper 2).
    prg_bank: usize,
    /// MMC1 (Mapper 1) 5-bit serial shift register (0x10 = empty).
    mmc1_shift: u8,
    /// MMC1 control register (defaults to 0x0C: PRG mode 3, fix last bank).
    mmc1_control: u8,
    /// MMC1 4 KB CHR bank 0.
    mmc1_chr0: usize,
    /// MMC1 4 KB CHR bank 1.
    mmc1_chr1: usize,
}

impl Cartridge {
    const NES_TAG: [u8; 4] = [0x4E, 0x45, 0x53, 0x1A]; // "NES\x1A"
    const PRG_BANK_SIZE: usize = 16384; // 16 KB
    const CHR_BANK_SIZE: usize = 8192; // 8 KB

    /// Parse raw `.nes` file bytes into a `Cartridge`.
    pub fn from_ines(bytes: &[u8]) -> Result<Self, RomError> {
        if bytes.len() < 16 || bytes[0..4] != Self::NES_TAG {
            return Err(RomError::InvalidHeader);
        }

        let prg_banks = bytes[4] as usize;
        let chr_banks = bytes[5] as usize;
        let flags6 = bytes[6];
        let flags7 = bytes[7];

        let mapper = (flags7 & 0xF0) | (flags6 >> 4);
        if mapper != 0 && mapper != 1 && mapper != 2 {
            return Err(RomError::UnsupportedMapper(mapper));
        }

        let mirroring = if (flags6 & 0b1000) != 0 {
            Mirroring::FourScreen
        } else if (flags6 & 0b0001) != 0 {
            Mirroring::Vertical
        } else {
            Mirroring::Horizontal
        };

        let has_trainer = (flags6 & 0b0100) != 0;
        let prg_start = 16 + if has_trainer { 512 } else { 0 };
        let prg_len = prg_banks * Self::PRG_BANK_SIZE;
        let chr_start = prg_start + prg_len;
        let chr_len = chr_banks * Self::CHR_BANK_SIZE;

        if bytes.len() < chr_start + chr_len {
            return Err(RomError::TruncatedRom);
        }

        let prg_rom = bytes[prg_start..prg_start + prg_len].to_vec();
        // Games with 0 CHR-ROM banks use 8 KB of writable CHR-RAM instead.
        let has_chr_ram = chr_banks == 0;
        let chr_rom = if has_chr_ram {
            vec![0; Self::CHR_BANK_SIZE]
        } else {
            bytes[chr_start..chr_start + chr_len].to_vec()
        };

        Ok(Self {
            prg_rom,
            chr_rom,
            mapper,
            mirroring,
            has_chr_ram,
            prg_bank: 0,
            mmc1_shift: 0x10,
            mmc1_control: 0x0C,
            mmc1_chr0: 0,
            mmc1_chr1: 0,
        })
    }

    /// Return the active nametable mirroring (dynamic on MMC1, fixed on NROM/UxROM).
    pub fn active_mirroring(&self) -> Mirroring {
        if self.mapper == 1 {
            match self.mmc1_control & 0x03 {
                2 => Mirroring::Vertical,
                3 => Mirroring::Horizontal,
                _ => Mirroring::Horizontal,
            }
        } else {
            self.mirroring
        }
    }

    /// Return the two active 4 KB CHR slices (`0x0000..=0x0FFF` and `0x1000..=0x1FFF`).
    pub fn chr_4kb_banks(&self) -> (&[u8], &[u8]) {
        let num_4kb = (self.chr_rom.len() / 4096).max(1);
        if self.mapper == 1 {
            if (self.mmc1_control & 0x10) == 0 {
                // 8 KB CHR mode
                let bank = (self.mmc1_chr0 & 0x1E) % num_4kb;
                let bank2 = (bank + 1) % num_4kb;
                (
                    &self.chr_rom[bank * 4096..(bank + 1) * 4096],
                    &self.chr_rom[bank2 * 4096..(bank2 + 1) * 4096],
                )
            } else {
                // Two independent 4 KB CHR banks
                let b0 = self.mmc1_chr0 % num_4kb;
                let b1 = self.mmc1_chr1 % num_4kb;
                (
                    &self.chr_rom[b0 * 4096..(b0 + 1) * 4096],
                    &self.chr_rom[b1 * 4096..(b1 + 1) * 4096],
                )
            }
        } else {
            let b1 = 1 % num_4kb;
            (
                &self.chr_rom[0..4096],
                &self.chr_rom[b1 * 4096..(b1 + 1) * 4096],
            )
        }
    }

    /// Read a byte from PRG-ROM mapped at CPU address `0x8000..=0xFFFF`.
    pub fn read_prg(&self, addr: u16) -> u8 {
        match self.mapper {
            1 => {
                let num_banks = (self.prg_rom.len() / Self::PRG_BANK_SIZE).max(1);
                let mode = (self.mmc1_control >> 2) & 0x03;
                let bank = match mode {
                    0 | 1 => {
                        // 32 KB mode (switchable pair)
                        let base = (self.prg_bank & 0x0E) % num_banks;
                        if addr < 0xC000 { base } else { (base + 1) % num_banks }
                    }
                    2 => {
                        // Fix first bank at 0x8000, switch 0xC000
                        if addr < 0xC000 { 0 } else { self.prg_bank % num_banks }
                    }
                    _ => {
                        // Mode 3: switch 0x8000, fix last bank at 0xC000
                        if addr < 0xC000 { self.prg_bank % num_banks } else { num_banks - 1 }
                    }
                };
                let offset = (addr as usize) & (Self::PRG_BANK_SIZE - 1);
                self.prg_rom[bank * Self::PRG_BANK_SIZE + offset]
            }
            2 => {
                let num_banks = (self.prg_rom.len() / Self::PRG_BANK_SIZE).max(1);
                let bank = if addr < 0xC000 {
                    self.prg_bank % num_banks
                } else {
                    // 0xC000..=0xFFFF is fixed to the last 16 KB bank in UxROM
                    num_banks - 1
                };
                let offset = (addr as usize) & (Self::PRG_BANK_SIZE - 1);
                self.prg_rom[bank * Self::PRG_BANK_SIZE + offset]
            }
            _ => {
                let mut mapped = (addr - 0x8000) as usize;
                // 16 KB NROM cartridges mirror 0x8000..=0xBFFF into 0xC000..=0xFFFF.
                if self.prg_rom.len() == Self::PRG_BANK_SIZE {
                    mapped &= Self::PRG_BANK_SIZE - 1;
                }
                self.prg_rom[mapped]
            }
        }
    }

    /// Handle CPU writes to cartridge space (`0x8000..=0xFFFF`).
    pub fn write_prg(&mut self, addr: u16, data: u8) {
        match self.mapper {
            1 => {
                if (data & 0x80) != 0 {
                    self.mmc1_shift = 0x10;
                    self.mmc1_control |= 0x0C;
                } else {
                    let complete = (self.mmc1_shift & 1) != 0;
                    self.mmc1_shift = (self.mmc1_shift >> 1) | ((data & 1) << 4);
                    if complete {
                        let val = self.mmc1_shift;
                        match addr {
                            0x8000..=0x9FFF => self.mmc1_control = val,
                            0xA000..=0xBFFF => self.mmc1_chr0 = val as usize,
                            0xC000..=0xDFFF => self.mmc1_chr1 = val as usize,
                            0xE000..=0xFFFF => self.prg_bank = (val & 0x0F) as usize,
                            _ => {}
                        }
                        self.mmc1_shift = 0x10;
                    }
                }
            }
            2 => {
                let num_banks = (self.prg_rom.len() / Self::PRG_BANK_SIZE).max(1);
                self.prg_bank = (data as usize) % num_banks;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_ines(prg_banks: u8, chr_banks: u8, mapper: u8) -> Vec<u8> {
        let mut rom = vec![
            b'N',
            b'E',
            b'S',
            0x1A,
            prg_banks,
            chr_banks,
            (mapper & 0x0F) << 4,
            mapper & 0xF0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ];
        rom.resize(16 + (prg_banks as usize) * 16384 + (chr_banks as usize) * 8192, 0);
        rom
    }

    #[test]
    fn rejects_invalid_ines_magic_bytes() {
        let bad = vec![0x00, 0x01, 0x02, 0x03];
        assert_eq!(Cartridge::from_ines(&bad), Err(RomError::InvalidHeader));
    }

    #[test]
    fn parses_valid_16kb_nrom_cartridge_and_mirrors_prg() {
        let mut rom = make_test_ines(1, 1, 0);
        // Put a marker byte at offset 0 of PRG-ROM (CPU 0x8000)
        rom[16] = 0xA9;
        // Put the reset vector (0x8000) at the end of the 16 KB PRG bank (0x3FFC..=0x3FFD)
        rom[16 + 0x3FFC] = 0x00;
        rom[16 + 0x3FFD] = 0x80;

        let cart = Cartridge::from_ines(&rom).expect("valid iNES ROM");
        assert_eq!(cart.mapper, 0);
        assert_eq!(cart.prg_rom.len(), 16384);
        assert_eq!(cart.chr_rom.len(), 8192);
        // 16 KB NROM mirrors 0x8000..=0xBFFF into 0xC000..=0xFFFF
        assert_eq!(cart.read_prg(0x8000), 0xA9);
        assert_eq!(cart.read_prg(0xC000), 0xA9);
        assert_eq!(cart.read_prg(0xFFFC), 0x00);
        assert_eq!(cart.read_prg(0xFFFD), 0x80);
    }

    #[test]
    fn parses_mapper2_uxrom_and_switches_lower_16kb_bank() {
        let mut rom = make_test_ines(4, 0, 2); // 4 x 16 KB = 64 KB PRG, CHR-RAM, Mapper 2
        // Mark byte 0 of each 16 KB bank with its bank number
        rom[16] = 0x10;
        rom[16 + 16384] = 0x11;
        rom[16 + 2 * 16384] = 0x12;
        rom[16 + 3 * 16384] = 0x13;

        let mut cart = Cartridge::from_ines(&rom).expect("valid Mapper 2 ROM");
        assert_eq!(cart.mapper, 2);
        // 0x8000 starts at bank 0; 0xC000 is fixed to the last bank (bank 3)
        assert_eq!(cart.read_prg(0x8000), 0x10);
        assert_eq!(cart.read_prg(0xC000), 0x13);

        // Switch 0x8000..=0xBFFF to bank 2
        cart.write_prg(0x8000, 2);
        assert_eq!(cart.read_prg(0x8000), 0x12);
        // 0xC000 remains fixed to bank 3
        assert_eq!(cart.read_prg(0xC000), 0x13);
    }

    #[test]
    fn parses_mapper1_mmc1_and_switches_prg_and_chr_via_serial_writes() {
        let mut rom = make_test_ines(4, 4, 1); // 4 x 16 KB PRG, 4 x 8 KB (8 x 4 KB) CHR, Mapper 1
        rom[16] = 0x10;
        rom[16 + 16384] = 0x11;
        rom[16 + 2 * 16384] = 0x12;
        rom[16 + 3 * 16384] = 0x13;

        // Mark 4 KB CHR bank 2 (offset 2 * 4096)
        let chr_start = 16 + 4 * 16384;
        rom[chr_start + 2 * 4096] = 0xAA;

        let mut cart = Cartridge::from_ines(&rom).expect("valid Mapper 1 ROM");
        assert_eq!(cart.mapper, 1);
        // Default MMC1 mode 3: 0xC000 fixed to last bank (3)
        assert_eq!(cart.read_prg(0xC000), 0x13);

        // Helper: write 5 bits serially (LSB first) to an MMC1 register
        let write_mmc1 = |c: &mut Cartridge, addr: u16, val: u8| {
            for bit in 0..5 {
                c.write_prg(addr, (val >> bit) & 1);
            }
        };

        // Select PRG bank 2 at 0xE000..=0xFFFF
        write_mmc1(&mut cart, 0xE000, 2);
        assert_eq!(cart.read_prg(0x8000), 0x12);
        assert_eq!(cart.read_prg(0xC000), 0x13);

        // Enable 4 KB CHR mode (bit 4 = 0x10) and vertical mirroring (bits 0..1 = 2) -> 0x1E
        write_mmc1(&mut cart, 0x8000, 0x1E);
        assert_eq!(cart.active_mirroring(), Mirroring::Vertical);

        // Select 4 KB CHR bank 2 at 0xA000..=0xBFFF
        write_mmc1(&mut cart, 0xA000, 2);
        let (chr_lo, _chr_hi) = cart.chr_4kb_banks();
        assert_eq!(chr_lo[0], 0xAA);
    }
}
