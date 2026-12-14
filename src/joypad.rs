/// Bitmasks for the 8 buttons on a standard NES controller.
pub mod buttons {
    pub const A: u8 = 0b0000_0001;
    pub const B: u8 = 0b0000_0010;
    pub const SELECT: u8 = 0b0000_0100;
    pub const START: u8 = 0b0000_1000;
    pub const UP: u8 = 0b0001_0000;
    pub const DOWN: u8 = 0b0010_0000;
    pub const LEFT: u8 = 0b0100_0000;
    pub const RIGHT: u8 = 0b1000_0000;
}

/// Standard NES Joypad connected to CPU address `0x4016`.
#[derive(Debug, Clone, Default)]
pub struct Joypad {
    strobe: bool,
    button_index: u8,
    button_status: u8,
}

impl Joypad {
    pub fn new() -> Self {
        Self::default()
    }

    /// Press or release a button (using a bitmask from `buttons::*`).
    pub fn set_button(&mut self, button: u8, pressed: bool) {
        if pressed {
            self.button_status |= button;
        } else {
            self.button_status &= !button;
        }
    }

    /// Handle CPU write to `0x4016` (strobe latch).
    pub fn write(&mut self, data: u8) {
        self.strobe = (data & 1) == 1;
        if self.strobe {
            self.button_index = 0;
        }
    }

    /// Handle CPU read from `0x4016` (returns next button bit in bit 0).
    pub fn read(&mut self) -> u8 {
        if self.button_index > 7 {
            return 1;
        }
        let value = (self.button_status >> self.button_index) & 1;
        if !self.strobe {
            self.button_index += 1;
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joypad_strobe_and_serial_read_returns_all_8_buttons() {
        let mut pad = Joypad::new();
        pad.set_button(buttons::A, true);
        pad.set_button(buttons::START, true);
        pad.set_button(buttons::RIGHT, true);

        // Strobe: write 1 then 0 to latch buttons
        pad.write(1);
        pad.write(0);

        // Read 8 times in order: A, B, Select, Start, Up, Down, Left, Right
        let expected = [1, 0, 0, 1, 0, 0, 0, 1];
        for bit in expected {
            assert_eq!(pad.read(), bit);
        }
        // Subsequent reads return 1 on standard NES controllers
        assert_eq!(pad.read(), 1);
    }
}
