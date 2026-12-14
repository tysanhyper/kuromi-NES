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
    /// Active 16 KB switchable PRG bank (used by Mapper 2 / UxROM).
    prg_bank: usize,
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
        if mapper != 0 && mapper != 2 {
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
        })
    }

    /// Read a byte from PRG-ROM mapped at CPU address `0x8000..=0xFFFF`.
    pub fn read_prg(&self, addr: u16) -> u8 {
        match self.mapper {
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

    /// Handle CPU writes to cartridge space (`0x8000..=0xFFFF`), e.g. UxROM bank select.
    pub fn write_prg(&mut self, _addr: u16, data: u8) {
        if self.mapper == 2 {
            let num_banks = (self.prg_rom.len() / Self::PRG_BANK_SIZE).max(1);
            self.prg_bank = (data as usize) % num_banks;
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
}
