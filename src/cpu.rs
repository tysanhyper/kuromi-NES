use crate::bus::Bus;

/// Bitmasks for the 6502 Processor Status register (`NV-BDIZC`).
pub mod status_flags {
    pub const CARRY: u8 = 0b0000_0001;
    pub const ZERO: u8 = 0b0000_0010;
    pub const INTERRUPT_DISABLE: u8 = 0b0000_0100;
    pub const DECIMAL: u8 = 0b0000_1000;
    pub const BREAK: u8 = 0b0001_0000;
    pub const UNUSED: u8 = 0b0010_0000;
    pub const OVERFLOW: u8 = 0b0100_0000;
    pub const NEGATIVE: u8 = 0b1000_0000;
}

/// How an instruction locates its target data in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressingMode {
    /// Value is the byte immediately after the opcode (e.g. `LDA #$42`).
    Immediate,
    /// 1-byte address in the first 256 bytes of RAM: `0x0000..=0x00FF`.
    ZeroPage,
    /// Zero Page address + `X` (wraps within `0x00..=0xFF`).
    ZeroPageX,
    /// Zero Page address + `Y` (wraps within `0x00..=0xFF`).
    ZeroPageY,
    /// Full 2-byte little-endian address anywhere in `0x0000..=0xFFFF`.
    Absolute,
    /// 2-byte address + `X`.
    AbsoluteX,
    /// 2-byte address + `Y`.
    AbsoluteY,
    /// Read 2-byte pointer from Zero Page `(zp + X)`, then access that target address.
    IndirectX,
    /// Read 2-byte pointer from Zero Page `zp`, then add `Y` to get the target address.
    IndirectY,
}

/// The Ricoh 2A03 / MOS 6502 8-bit CPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cpu {
    /// Accumulator register (main arithmetic & logic register).
    pub a: u8,
    /// X index register.
    pub x: u8,
    /// Y index register.
    pub y: u8,
    /// Stack Pointer (offset into page `0x0100..=0x01FF`).
    pub sp: u8,
    /// Program Counter (16-bit address of the next instruction byte).
    pub pc: u16,
    /// Processor Status flags (`NV-BDIZC`).
    pub status: u8,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    /// Create a new CPU in its power-on state.
    pub fn new() -> Self {
        Self {
            a: 0,
            x: 0,
            y: 0,
            sp: 0xFD,
            pc: 0,
            status: status_flags::INTERRUPT_DISABLE | status_flags::UNUSED,
        }
    }

    /// Reset the CPU and load `pc` from the 16-bit reset vector at `0xFFFC..=0xFFFD`.
    pub fn reset(&mut self, bus: &mut impl Bus) {
        self.a = 0;
        self.x = 0;
        self.y = 0;
        self.sp = 0xFD;
        self.status = status_flags::INTERRUPT_DISABLE | status_flags::UNUSED;
        self.pc = bus.read_u16(0xFFFC);
    }

    /// Trigger a Non-Maskable Interrupt (NMI) — called by the PPU on VBlank.
    pub fn nmi(&mut self, bus: &mut impl Bus) {
        self.interrupt(bus, 0xFFFA);
    }

    /// Trigger a maskable Interrupt Request (IRQ) if `INTERRUPT_DISABLE` is clear.
    pub fn irq(&mut self, bus: &mut impl Bus) {
        if (self.status & status_flags::INTERRUPT_DISABLE) == 0 {
            self.interrupt(bus, 0xFFFE);
        }
    }

    fn interrupt(&mut self, bus: &mut impl Bus, vector_addr: u16) {
        self.push_u16(bus, self.pc);
        let pushed_status = (self.status & !status_flags::BREAK) | status_flags::UNUSED;
        self.push_byte(bus, pushed_status);
        self.set_flag(status_flags::INTERRUPT_DISABLE, true);
        self.pc = bus.read_u16(vector_addr);
    }

    /// Execute a single instruction. Returns `false` if `BRK` (`0x00`) was executed.
    pub fn step(&mut self, bus: &mut impl Bus) -> bool {
        let opcode = self.fetch_byte(bus);
        match opcode {
            // BRK — Force Interrupt (used as halt in our early tests)
            0x00 => return false,
            // NOP — No Operation
            0xEA => {}

            // LDA — Load Accumulator
            0xA9 => self.lda(bus, AddressingMode::Immediate),
            0xA5 => self.lda(bus, AddressingMode::ZeroPage),
            0xB5 => self.lda(bus, AddressingMode::ZeroPageX),
            0xAD => self.lda(bus, AddressingMode::Absolute),
            0xBD => self.lda(bus, AddressingMode::AbsoluteX),
            0xB9 => self.lda(bus, AddressingMode::AbsoluteY),
            0xA1 => self.lda(bus, AddressingMode::IndirectX),
            0xB1 => self.lda(bus, AddressingMode::IndirectY),

            // LDX — Load X
            0xA2 => self.ldx(bus, AddressingMode::Immediate),
            0xA6 => self.ldx(bus, AddressingMode::ZeroPage),
            0xB6 => self.ldx(bus, AddressingMode::ZeroPageY),
            0xAE => self.ldx(bus, AddressingMode::Absolute),
            0xBE => self.ldx(bus, AddressingMode::AbsoluteY),

            // LDY — Load Y
            0xA0 => self.ldy(bus, AddressingMode::Immediate),
            0xA4 => self.ldy(bus, AddressingMode::ZeroPage),
            0xB4 => self.ldy(bus, AddressingMode::ZeroPageX),
            0xAC => self.ldy(bus, AddressingMode::Absolute),
            0xBC => self.ldy(bus, AddressingMode::AbsoluteX),

            // STA — Store Accumulator
            0x85 => self.sta(bus, AddressingMode::ZeroPage),
            0x95 => self.sta(bus, AddressingMode::ZeroPageX),
            0x8D => self.sta(bus, AddressingMode::Absolute),
            0x9D => self.sta(bus, AddressingMode::AbsoluteX),
            0x99 => self.sta(bus, AddressingMode::AbsoluteY),
            0x81 => self.sta(bus, AddressingMode::IndirectX),
            0x91 => self.sta(bus, AddressingMode::IndirectY),

            // STX / STY — Store X / Y
            0x86 => self.stx(bus, AddressingMode::ZeroPage),
            0x96 => self.stx(bus, AddressingMode::ZeroPageY),
            0x8E => self.stx(bus, AddressingMode::Absolute),
            0x84 => self.sty(bus, AddressingMode::ZeroPage),
            0x94 => self.sty(bus, AddressingMode::ZeroPageX),
            0x8C => self.sty(bus, AddressingMode::Absolute),

            // Register Transfers
            0xAA => {
                self.x = self.a;
                self.update_zero_and_negative_flags(self.x);
            }
            0xA8 => {
                self.y = self.a;
                self.update_zero_and_negative_flags(self.y);
            }
            0x8A => {
                self.a = self.x;
                self.update_zero_and_negative_flags(self.a);
            }
            0x98 => {
                self.a = self.y;
                self.update_zero_and_negative_flags(self.a);
            }
            0xBA => {
                self.x = self.sp;
                self.update_zero_and_negative_flags(self.x);
            }
            0x9A => self.sp = self.x,

            // Increments & Decrements
            0xE8 => {
                self.x = self.x.wrapping_add(1);
                self.update_zero_and_negative_flags(self.x);
            }
            0xC8 => {
                self.y = self.y.wrapping_add(1);
                self.update_zero_and_negative_flags(self.y);
            }
            0xCA => {
                self.x = self.x.wrapping_sub(1);
                self.update_zero_and_negative_flags(self.x);
            }
            0x88 => {
                self.y = self.y.wrapping_sub(1);
                self.update_zero_and_negative_flags(self.y);
            }
            0xE6 => self.inc_mem(bus, AddressingMode::ZeroPage, 1),
            0xF6 => self.inc_mem(bus, AddressingMode::ZeroPageX, 1),
            0xEE => self.inc_mem(bus, AddressingMode::Absolute, 1),
            0xFE => self.inc_mem(bus, AddressingMode::AbsoluteX, 1),
            0xC6 => self.inc_mem(bus, AddressingMode::ZeroPage, 0xFF),
            0xD6 => self.inc_mem(bus, AddressingMode::ZeroPageX, 0xFF),
            0xCE => self.inc_mem(bus, AddressingMode::Absolute, 0xFF),
            0xDE => self.inc_mem(bus, AddressingMode::AbsoluteX, 0xFF),

            // Branches (all 8 relative jumps)
            0xD0 => self.branch(bus, (self.status & status_flags::ZERO) == 0), // BNE
            0xF0 => self.branch(bus, (self.status & status_flags::ZERO) != 0), // BEQ
            0x90 => self.branch(bus, (self.status & status_flags::CARRY) == 0), // BCC
            0xB0 => self.branch(bus, (self.status & status_flags::CARRY) != 0), // BCS
            0x10 => self.branch(bus, (self.status & status_flags::NEGATIVE) == 0), // BPL
            0x30 => self.branch(bus, (self.status & status_flags::NEGATIVE) != 0), // BMI
            0x50 => self.branch(bus, (self.status & status_flags::OVERFLOW) == 0), // BVC
            0x70 => self.branch(bus, (self.status & status_flags::OVERFLOW) != 0), // BVS

            // Stack & Subroutines
            0x48 => self.push_byte(bus, self.a),
            0x68 => {
                self.a = self.pop_byte(bus);
                self.update_zero_and_negative_flags(self.a);
            }
            0x08 => self.push_byte(bus, self.status | status_flags::BREAK | status_flags::UNUSED), // PHP
            0x28 => {
                let popped = self.pop_byte(bus);
                self.status = (popped & !status_flags::BREAK) | status_flags::UNUSED;
            } // PLP
            0x20 => {
                let target = self.fetch_u16(bus);
                let return_addr = self.pc.wrapping_sub(1);
                self.push_u16(bus, return_addr);
                self.pc = target;
            }
            0x60 => {
                self.pc = self.pop_u16(bus).wrapping_add(1);
            }
            0x40 => {
                // RTI — Return from Interrupt
                let popped = self.pop_byte(bus);
                self.status = (popped & !status_flags::BREAK) | status_flags::UNUSED;
                self.pc = self.pop_u16(bus);
            }

            // BIT — Bit Test
            0x24 => self.bit_test(bus, AddressingMode::ZeroPage),
            0x2C => self.bit_test(bus, AddressingMode::Absolute),

            // Shifts & Rotates (ASL, LSR, ROL, ROR)
            0x0A => self.a = self.asl_byte(self.a),
            0x06 => self.shift_mem(bus, AddressingMode::ZeroPage, Self::asl_byte),
            0x16 => self.shift_mem(bus, AddressingMode::ZeroPageX, Self::asl_byte),
            0x0E => self.shift_mem(bus, AddressingMode::Absolute, Self::asl_byte),
            0x1E => self.shift_mem(bus, AddressingMode::AbsoluteX, Self::asl_byte),

            0x4A => self.a = self.lsr_byte(self.a),
            0x46 => self.shift_mem(bus, AddressingMode::ZeroPage, Self::lsr_byte),
            0x56 => self.shift_mem(bus, AddressingMode::ZeroPageX, Self::lsr_byte),
            0x4E => self.shift_mem(bus, AddressingMode::Absolute, Self::lsr_byte),
            0x5E => self.shift_mem(bus, AddressingMode::AbsoluteX, Self::lsr_byte),

            0x2A => self.a = self.rol_byte(self.a),
            0x26 => self.shift_mem(bus, AddressingMode::ZeroPage, Self::rol_byte),
            0x36 => self.shift_mem(bus, AddressingMode::ZeroPageX, Self::rol_byte),
            0x2E => self.shift_mem(bus, AddressingMode::Absolute, Self::rol_byte),
            0x3E => self.shift_mem(bus, AddressingMode::AbsoluteX, Self::rol_byte),

            0x6A => self.a = self.ror_byte(self.a),
            0x66 => self.shift_mem(bus, AddressingMode::ZeroPage, Self::ror_byte),
            0x76 => self.shift_mem(bus, AddressingMode::ZeroPageX, Self::ror_byte),
            0x6E => self.shift_mem(bus, AddressingMode::Absolute, Self::ror_byte),
            0x7E => self.shift_mem(bus, AddressingMode::AbsoluteX, Self::ror_byte),

            // Jumps
            0x4C => self.pc = self.fetch_u16(bus),
            0x6C => {
                let ptr = self.fetch_u16(bus);
                // Reproduce the classic 6502 indirect JMP page-boundary wrap bug
                let lo = bus.read(ptr) as u16;
                let hi_addr = if (ptr & 0x00FF) == 0x00FF {
                    ptr & 0xFF00
                } else {
                    ptr + 1
                };
                let hi = bus.read(hi_addr) as u16;
                self.pc = (hi << 8) | lo;
            }

            // Status Flag Instructions
            0x18 => self.set_flag(status_flags::CARRY, false), // CLC
            0x38 => self.set_flag(status_flags::CARRY, true),  // SEC
            0x58 => self.set_flag(status_flags::INTERRUPT_DISABLE, false), // CLI
            0x78 => self.set_flag(status_flags::INTERRUPT_DISABLE, true),  // SEI
            0xB8 => self.set_flag(status_flags::OVERFLOW, false), // CLV
            0xD8 => self.set_flag(status_flags::DECIMAL, false), // CLD
            0xF8 => self.set_flag(status_flags::DECIMAL, true),  // SED

            // ADC — Add with Carry
            0x69 => self.adc(bus, AddressingMode::Immediate),
            0x65 => self.adc(bus, AddressingMode::ZeroPage),
            0x75 => self.adc(bus, AddressingMode::ZeroPageX),
            0x6D => self.adc(bus, AddressingMode::Absolute),
            0x7D => self.adc(bus, AddressingMode::AbsoluteX),
            0x79 => self.adc(bus, AddressingMode::AbsoluteY),
            0x61 => self.adc(bus, AddressingMode::IndirectX),
            0x71 => self.adc(bus, AddressingMode::IndirectY),

            // SBC — Subtract with Carry
            0xE9 => self.sbc(bus, AddressingMode::Immediate),
            0xE5 => self.sbc(bus, AddressingMode::ZeroPage),
            0xF5 => self.sbc(bus, AddressingMode::ZeroPageX),
            0xED => self.sbc(bus, AddressingMode::Absolute),
            0xFD => self.sbc(bus, AddressingMode::AbsoluteX),
            0xF9 => self.sbc(bus, AddressingMode::AbsoluteY),
            0xE1 => self.sbc(bus, AddressingMode::IndirectX),
            0xF1 => self.sbc(bus, AddressingMode::IndirectY),

            // CMP / CPX / CPY — Compare
            0xC9 => self.compare(bus, AddressingMode::Immediate, self.a),
            0xC5 => self.compare(bus, AddressingMode::ZeroPage, self.a),
            0xD5 => self.compare(bus, AddressingMode::ZeroPageX, self.a),
            0xCD => self.compare(bus, AddressingMode::Absolute, self.a),
            0xDD => self.compare(bus, AddressingMode::AbsoluteX, self.a),
            0xD9 => self.compare(bus, AddressingMode::AbsoluteY, self.a),
            0xC1 => self.compare(bus, AddressingMode::IndirectX, self.a),
            0xD1 => self.compare(bus, AddressingMode::IndirectY, self.a),
            0xE0 => self.compare(bus, AddressingMode::Immediate, self.x),
            0xE4 => self.compare(bus, AddressingMode::ZeroPage, self.x),
            0xEC => self.compare(bus, AddressingMode::Absolute, self.x),
            0xC0 => self.compare(bus, AddressingMode::Immediate, self.y),
            0xC4 => self.compare(bus, AddressingMode::ZeroPage, self.y),
            0xCC => self.compare(bus, AddressingMode::Absolute, self.y),

            // Bitwise AND / ORA / EOR
            0x29 => self.and(bus, AddressingMode::Immediate),
            0x25 => self.and(bus, AddressingMode::ZeroPage),
            0x35 => self.and(bus, AddressingMode::ZeroPageX),
            0x2D => self.and(bus, AddressingMode::Absolute),
            0x3D => self.and(bus, AddressingMode::AbsoluteX),
            0x39 => self.and(bus, AddressingMode::AbsoluteY),
            0x21 => self.and(bus, AddressingMode::IndirectX),
            0x31 => self.and(bus, AddressingMode::IndirectY),

            0x09 => self.ora(bus, AddressingMode::Immediate),
            0x05 => self.ora(bus, AddressingMode::ZeroPage),
            0x15 => self.ora(bus, AddressingMode::ZeroPageX),
            0x0D => self.ora(bus, AddressingMode::Absolute),
            0x1D => self.ora(bus, AddressingMode::AbsoluteX),
            0x19 => self.ora(bus, AddressingMode::AbsoluteY),
            0x01 => self.ora(bus, AddressingMode::IndirectX),
            0x11 => self.ora(bus, AddressingMode::IndirectY),

            0x49 => self.eor(bus, AddressingMode::Immediate),
            0x45 => self.eor(bus, AddressingMode::ZeroPage),
            0x55 => self.eor(bus, AddressingMode::ZeroPageX),
            0x4D => self.eor(bus, AddressingMode::Absolute),
            0x5D => self.eor(bus, AddressingMode::AbsoluteX),
            0x59 => self.eor(bus, AddressingMode::AbsoluteY),
            0x41 => self.eor(bus, AddressingMode::IndirectX),
            0x51 => self.eor(bus, AddressingMode::IndirectY),

            _ => panic!("Unimplemented opcode: {opcode:#04X} at PC={:#06X}", self.pc.wrapping_sub(1)),
        }
        true
    }

    /// Resolve the memory address for an instruction's operand.
    fn get_operand_address(&mut self, bus: &mut impl Bus, mode: AddressingMode) -> u16 {
        match mode {
            AddressingMode::Immediate => {
                let addr = self.pc;
                self.pc = self.pc.wrapping_add(1);
                addr
            }
            AddressingMode::ZeroPage => self.fetch_byte(bus) as u16,
            AddressingMode::ZeroPageX => self.fetch_byte(bus).wrapping_add(self.x) as u16,
            AddressingMode::ZeroPageY => self.fetch_byte(bus).wrapping_add(self.y) as u16,
            AddressingMode::Absolute => self.fetch_u16(bus),
            AddressingMode::AbsoluteX => self.fetch_u16(bus).wrapping_add(self.x as u16),
            AddressingMode::AbsoluteY => self.fetch_u16(bus).wrapping_add(self.y as u16),
            AddressingMode::IndirectX => {
                let zp = self.fetch_byte(bus).wrapping_add(self.x);
                self.read_zp_u16(bus, zp)
            }
            AddressingMode::IndirectY => {
                let zp = self.fetch_byte(bus);
                self.read_zp_u16(bus, zp).wrapping_add(self.y as u16)
            }
        }
    }

    /// Read a 16-bit pointer from Zero Page, wrapping within `0x00..=0xFF`.
    fn read_zp_u16(&self, bus: &mut impl Bus, zp: u8) -> u16 {
        let lo = bus.read(zp as u16) as u16;
        let hi = bus.read(zp.wrapping_add(1) as u16) as u16;
        (hi << 8) | lo
    }

    fn lda(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        self.a = bus.read(addr);
        self.update_zero_and_negative_flags(self.a);
    }

    fn ldx(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        self.x = bus.read(addr);
        self.update_zero_and_negative_flags(self.x);
    }

    fn ldy(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        self.y = bus.read(addr);
        self.update_zero_and_negative_flags(self.y);
    }

    fn sta(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        bus.write(addr, self.a);
    }

    fn stx(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        bus.write(addr, self.x);
    }

    fn sty(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        bus.write(addr, self.y);
    }

    fn inc_mem(&mut self, bus: &mut impl Bus, mode: AddressingMode, delta: u8) {
        let addr = self.get_operand_address(bus, mode);
        let val = bus.read(addr).wrapping_add(delta);
        bus.write(addr, val);
        self.update_zero_and_negative_flags(val);
    }

    fn branch(&mut self, bus: &mut impl Bus, condition: bool) {
        // Signed 8-bit offset (-128..=+127) relative to the instruction *after* the offset byte.
        let offset = self.fetch_byte(bus) as i8;
        if condition {
            self.pc = self.pc.wrapping_add_signed(offset as i16);
        }
    }

    fn adc(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        let value = bus.read(addr);
        self.add_to_a(value);
    }

    fn sbc(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        let value = bus.read(addr);
        // In two's complement, A - B - (1 - C) == A + (!B) + C
        self.add_to_a(!value);
    }

    fn add_to_a(&mut self, value: u8) {
        let carry = u16::from((self.status & status_flags::CARRY) != 0);
        let sum = self.a as u16 + value as u16 + carry;
        let result = sum as u8;

        self.set_flag(status_flags::CARRY, sum > 0xFF);
        // Signed overflow occurs if two same-sign numbers produce an opposite-sign result.
        let overflow = ((self.a ^ result) & (value ^ result) & 0x80) != 0;
        self.set_flag(status_flags::OVERFLOW, overflow);

        self.a = result;
        self.update_zero_and_negative_flags(self.a);
    }

    fn compare(&mut self, bus: &mut impl Bus, mode: AddressingMode, reg: u8) {
        let addr = self.get_operand_address(bus, mode);
        let value = bus.read(addr);
        self.set_flag(status_flags::CARRY, reg >= value);
        self.update_zero_and_negative_flags(reg.wrapping_sub(value));
    }

    fn and(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        self.a &= bus.read(addr);
        self.update_zero_and_negative_flags(self.a);
    }

    fn ora(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        self.a |= bus.read(addr);
        self.update_zero_and_negative_flags(self.a);
    }

    fn eor(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        self.a ^= bus.read(addr);
        self.update_zero_and_negative_flags(self.a);
    }

    fn bit_test(&mut self, bus: &mut impl Bus, mode: AddressingMode) {
        let addr = self.get_operand_address(bus, mode);
        let value = bus.read(addr);
        self.set_flag(status_flags::ZERO, (self.a & value) == 0);
        self.set_flag(status_flags::OVERFLOW, (value & 0x40) != 0);
        self.set_flag(status_flags::NEGATIVE, (value & 0x80) != 0);
    }

    fn shift_mem(&mut self, bus: &mut impl Bus, mode: AddressingMode, op: fn(&mut Self, u8) -> u8) {
        let addr = self.get_operand_address(bus, mode);
        let val = bus.read(addr);
        let result = op(self, val);
        bus.write(addr, result);
    }

    fn asl_byte(&mut self, val: u8) -> u8 {
        self.set_flag(status_flags::CARRY, (val & 0x80) != 0);
        let res = val << 1;
        self.update_zero_and_negative_flags(res);
        res
    }

    fn lsr_byte(&mut self, val: u8) -> u8 {
        self.set_flag(status_flags::CARRY, (val & 0x01) != 0);
        let res = val >> 1;
        self.update_zero_and_negative_flags(res);
        res
    }

    fn rol_byte(&mut self, val: u8) -> u8 {
        let old_carry = u8::from((self.status & status_flags::CARRY) != 0);
        self.set_flag(status_flags::CARRY, (val & 0x80) != 0);
        let res = (val << 1) | old_carry;
        self.update_zero_and_negative_flags(res);
        res
    }

    fn ror_byte(&mut self, val: u8) -> u8 {
        let old_carry = u8::from((self.status & status_flags::CARRY) != 0) << 7;
        self.set_flag(status_flags::CARRY, (val & 0x01) != 0);
        let res = (val >> 1) | old_carry;
        self.update_zero_and_negative_flags(res);
        res
    }

    /// Push 1 byte onto the 6502 stack (`0x0100..=0x01FF`, grows downward).
    fn push_byte(&mut self, bus: &mut impl Bus, data: u8) {
        bus.write(0x0100 | self.sp as u16, data);
        self.sp = self.sp.wrapping_sub(1);
    }

    /// Pop 1 byte from the 6502 stack (`0x0100..=0x01FF`).
    fn pop_byte(&mut self, bus: &mut impl Bus) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        bus.read(0x0100 | self.sp as u16)
    }

    /// Push a 16-bit value onto the stack (high byte first, so low byte pops first).
    fn push_u16(&mut self, bus: &mut impl Bus, data: u16) {
        let [lo, hi] = data.to_le_bytes();
        self.push_byte(bus, hi);
        self.push_byte(bus, lo);
    }

    /// Pop a 16-bit value from the stack.
    fn pop_u16(&mut self, bus: &mut impl Bus) -> u16 {
        let lo = self.pop_byte(bus) as u16;
        let hi = self.pop_byte(bus) as u16;
        (hi << 8) | lo
    }

    /// Read the byte at `pc` and advance `pc` by 1.
    fn fetch_byte(&mut self, bus: &mut impl Bus) -> u8 {
        let byte = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        byte
    }

    /// Read a 16-bit little-endian value at `pc` and advance `pc` by 2.
    fn fetch_u16(&mut self, bus: &mut impl Bus) -> u16 {
        let val = bus.read_u16(self.pc);
        self.pc = self.pc.wrapping_add(2);
        val
    }

    /// Update the `ZERO` and `NEGATIVE` status flags based on a register result.
    fn update_zero_and_negative_flags(&mut self, result: u8) {
        self.set_flag(status_flags::ZERO, result == 0);
        self.set_flag(status_flags::NEGATIVE, (result & 0x80) != 0);
    }

    /// Set or clear a single status flag bit.
    fn set_flag(&mut self, flag: u8, condition: bool) {
        if condition {
            self.status |= flag;
        } else {
            self.status &= !flag;
        }
    }

    /// Run instructions continuously until `BRK` (`0x00`) is hit.
    pub fn run(&mut self, bus: &mut impl Bus) {
        while self.step(bus) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A simple 64 KB flat RAM test bus so we can test the CPU in isolation.
    struct TestBus {
        ram: [u8; 65536],
    }

    impl TestBus {
        fn new() -> Self {
            Self { ram: [0; 65536] }
        }

        fn load_program(&mut self, start_addr: u16, program: &[u8]) {
            let start = start_addr as usize;
            self.ram[start..start + program.len()].copy_from_slice(program);
            // Set the 6502 reset vector (0xFFFC..=0xFFFD) in little-endian order.
            let [lo, hi] = start_addr.to_le_bytes();
            self.ram[0xFFFC] = lo;
            self.ram[0xFFFD] = hi;
        }
    }

    impl Bus for TestBus {
        fn read(&mut self, addr: u16) -> u8 {
            self.ram[addr as usize]
        }

        fn write(&mut self, addr: u16, data: u8) {
            self.ram[addr as usize] = data;
        }
    }

    #[test]
    fn reset_loads_pc_from_reset_vector() {
        let mut bus = TestBus::new();
        bus.load_program(0x8000, &[]);

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);

        assert_eq!(cpu.pc, 0x8000);
        assert_eq!(cpu.sp, 0xFD);
        assert_eq!(
            cpu.status,
            status_flags::INTERRUPT_DISABLE | status_flags::UNUSED
        );
    }

    #[test]
    fn lda_immediate_loads_value_and_updates_zero_and_negative_flags() {
        let mut bus = TestBus::new();
        // LDA #$00 (sets Z), LDA #$85 (sets N), BRK
        bus.load_program(0x8000, &[0xA9, 0x00, 0xA9, 0x85, 0x00]);

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);

        assert!(cpu.step(&mut bus)); // LDA #$00
        assert_eq!(cpu.a, 0x00);
        assert_ne!(cpu.status & status_flags::ZERO, 0);
        assert_eq!(cpu.status & status_flags::NEGATIVE, 0);

        assert!(cpu.step(&mut bus)); // LDA #$85
        assert_eq!(cpu.a, 0x85);
        assert_eq!(cpu.status & status_flags::ZERO, 0);
        assert_ne!(cpu.status & status_flags::NEGATIVE, 0);

        assert!(!cpu.step(&mut bus)); // BRK
    }

    #[test]
    fn tax_and_inx_transfer_and_wrap_around() {
        let mut bus = TestBus::new();
        // LDA #$FF, TAX, INX (wraps 0xFF -> 0x00 and sets Z), BRK
        bus.load_program(0x8000, &[0xA9, 0xFF, 0xAA, 0xE8, 0x00]);

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(cpu.a, 0xFF);
        assert_eq!(cpu.x, 0x00);
        assert_ne!(cpu.status & status_flags::ZERO, 0);
        assert_eq!(cpu.status & status_flags::NEGATIVE, 0);
    }

    #[test]
    fn sta_and_lda_zero_page_and_absolute_round_trip() {
        let mut bus = TestBus::new();
        // LDA #$42        (0xA9, 0x42)
        // STA $10         (0x85, 0x10)       -> store 0x42 into mailbox 0x0010
        // LDA #$99        (0xA9, 0x99)       -> overwrite A with 0x99
        // LDA $10         (0xA5, 0x10)       -> load 0x42 back from mailbox 0x0010
        // STA $0200       (0x8D, 0x00, 0x02) -> store 0x42 into mailbox 0x0200 (little-endian!)
        // LDA #$00        (0xA9, 0x00)       -> clear A
        // LDA $0200       (0xAD, 0x00, 0x02) -> load 0x42 back from 0x0200
        // BRK             (0x00)
        bus.load_program(
            0x8000,
            &[
                0xA9, 0x42, 0x85, 0x10, 0xA9, 0x99, 0xA5, 0x10, 0x8D, 0x00, 0x02, 0xA9, 0x00,
                0xAD, 0x00, 0x02, 0x00,
            ],
        );

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(bus.read(0x0010), 0x42);
        assert_eq!(bus.read(0x0200), 0x42);
        assert_eq!(cpu.a, 0x42);
    }

    #[test]
    fn bne_loops_until_x_wraps_to_zero() {
        let mut bus = TestBus::new();
        // Count X from 0xFD -> 0xFE -> 0xFF -> 0x00 (3 iterations):
        // 0x8000: LDA #$FD (0xA9, 0xFD)
        // 0x8002: TAX      (0xAA)
        // loop (0x8003):
        // 0x8003: INX      (0xE8)
        // 0x8004: BNE -3   (0xD0, 0xFD) -> if ZERO == 0, jump back 3 bytes from 0x8006 to 0x8003
        // 0x8006: BRK      (0x00)
        bus.load_program(0x8000, &[0xA9, 0xFD, 0xAA, 0xE8, 0xD0, 0xFD, 0x00]);

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(cpu.x, 0x00);
        assert_ne!(cpu.status & status_flags::ZERO, 0);
    }

    #[test]
    fn pha_and_pla_push_and_pop_accumulator_on_stack() {
        let mut bus = TestBus::new();
        // LDA #$42 (0xA9, 0x42)
        // PHA      (0x48) -> pushes 0x42 to 0x01FD, SP becomes 0xFC
        // LDA #$00 (0xA9, 0x00)
        // PLA      (0x68) -> pops 0x42 back into A, SP becomes 0xFD
        // BRK      (0x00)
        bus.load_program(0x8000, &[0xA9, 0x42, 0x48, 0xA9, 0x00, 0x68, 0x00]);

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(cpu.a, 0x42);
        assert_eq!(cpu.sp, 0xFD);
        assert_eq!(bus.read(0x01FD), 0x42);
    }

    #[test]
    fn jsr_and_rts_call_subroutine_and_return() {
        let mut bus = TestBus::new();
        // Main at 0x8000:
        //   JSR $8010 (0x20, 0x10, 0x80)
        //   INX       (0xE8)
        //   BRK       (0x00)
        bus.load_program(0x8000, &[0x20, 0x10, 0x80, 0xE8, 0x00]);

        // Subroutine at 0x8010:
        //   LDA #$05  (0xA9, 0x05)
        //   TAX       (0xAA)
        //   RTS       (0x60)
        bus.ram[0x8010] = 0xA9;
        bus.ram[0x8011] = 0x05;
        bus.ram[0x8012] = 0xAA;
        bus.ram[0x8013] = 0x60;

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(cpu.x, 0x06);
        assert_eq!(cpu.sp, 0xFD);
    }

    #[test]
    fn clc_and_adc_add_numbers_and_set_carry_on_overflow() {
        let mut bus = TestBus::new();
        // 200 + 100 = 300 -> wraps to 44 (0x2C) with CARRY set
        // CLC       (0x18)
        // LDA #$C8  (0xA9, 200)
        // ADC #$64  (0x69, 100)
        // BRK       (0x00)
        bus.load_program(0x8000, &[0x18, 0xA9, 200, 0x69, 100, 0x00]);

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(cpu.a, 44);
        assert_ne!(cpu.status & status_flags::CARRY, 0);
    }

    #[test]
    fn indexed_and_indirect_addressing_modes_work() {
        let mut bus = TestBus::new();
        // Put a 16-bit pointer 0x0300 at Zero Page 0x20..=0x21 (little-endian)
        bus.write(0x0020, 0x00);
        bus.write(0x0021, 0x03);
        // Put target byte 0x5A at 0x0305 (0x0300 + Y where Y = 5)
        bus.write(0x0305, 0x5A);
        // Put byte 0x7E at Zero Page 0x13 (0x10 + X where X = 3)
        bus.write(0x0013, 0x7E);

        // LDX #$03       (0xA2, 0x03)
        // LDA $10,X      (0xB5, 0x10) -> reads 0x0013 -> A = 0x7E
        // STA $0200,X    (0x9D, 0x00, 0x02) -> writes 0x7E to 0x0203
        // LDY #$05       (0xA0, 0x05)
        // LDA ($20),Y    (0xB1, 0x20) -> reads pointer 0x0300 + 5 = 0x0305 -> A = 0x5A
        // BRK            (0x00)
        bus.load_program(
            0x8000,
            &[
                0xA2, 0x03, 0xB5, 0x10, 0x9D, 0x00, 0x02, 0xA0, 0x05, 0xB1, 0x20, 0x00,
            ],
        );

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(bus.read(0x0203), 0x7E);
        assert_eq!(cpu.a, 0x5A);
    }

    #[test]
    fn sbc_cmp_and_branches_work_together() {
        let mut bus = TestBus::new();
        // SEC            (0x38) -> set Carry before subtraction
        // LDA #$10       (0xA9, 16)
        // SBC #$06       (0xE9, 6)  -> A = 10, Carry remains set
        // CMP #$0A       (0xC9, 10) -> A == 10 -> ZERO = 1, CARRY = 1
        // BEQ +2         (0xF0, 0x02) -> skips the next 2 bytes (LDA #$FF)
        // LDA #$FF       (0xA9, 0xFF)
        // BRK            (0x00)
        bus.load_program(
            0x8000,
            &[0x38, 0xA9, 0x10, 0xE9, 0x06, 0xC9, 0x0A, 0xF0, 0x02, 0xA9, 0xFF, 0x00],
        );

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(cpu.a, 0x0A);
        assert_ne!(cpu.status & status_flags::ZERO, 0);
        assert_ne!(cpu.status & status_flags::CARRY, 0);
    }

    #[test]
    fn jmp_absolute_and_bitwise_ops_work() {
        let mut bus = TestBus::new();
        // LDA #$F0       (0xA9, 0xF0)
        // AND #$3C       (0x29, 0x3C) -> 0x30
        // ORA #$05       (0x09, 0x05) -> 0x35
        // EOR #$FF       (0x49, 0xFF) -> 0xCA
        // JMP $8020      (0x4C, 0x20, 0x80)
        bus.load_program(
            0x8000,
            &[0xA9, 0xF0, 0x29, 0x3C, 0x09, 0x05, 0x49, 0xFF, 0x4C, 0x20, 0x80],
        );
        // At 0x8020: TAX (0xAA), BRK (0x00)
        bus.write(0x8020, 0xAA);
        bus.write(0x8021, 0x00);

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(cpu.a, 0xCA);
        assert_eq!(cpu.x, 0xCA);
        assert_eq!(cpu.pc, 0x8022);
    }

    #[test]
    fn shifts_rotates_and_bit_test_work() {
        let mut bus = TestBus::new();
        bus.write(0x0010, 0b1100_0001); // bit 7 (N) and bit 6 (V) set, bit 0 set

        // LDA #$01       (0xA9, 0x01)
        // ASL A          (0x0A) -> 0x02, CARRY = 0
        // ROR A          (0x6A) -> 0x01, CARRY = 0
        // LSR $10        (0x46, 0x10) -> 0x0010 becomes 0b0110_0000, CARRY = 1
        // BIT $10        (0x24, 0x10) -> A (0x01) & 0x60 == 0 (ZERO=1), V=1, N=0
        // BRK            (0x00)
        bus.load_program(
            0x8000,
            &[0xA9, 0x01, 0x0A, 0x6A, 0x46, 0x10, 0x24, 0x10, 0x00],
        );

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.run(&mut bus);

        assert_eq!(cpu.a, 0x01);
        assert_eq!(bus.read(0x0010), 0b0110_0000);
        assert_ne!(cpu.status & status_flags::ZERO, 0);
        assert_ne!(cpu.status & status_flags::OVERFLOW, 0);
        assert_eq!(cpu.status & status_flags::NEGATIVE, 0);
    }

    #[test]
    fn nmi_pushes_state_jumps_to_vector_and_rti_returns() {
        let mut bus = TestBus::new();
        // Main program at 0x8000: NOP (0xEA), BRK (0x00)
        bus.load_program(0x8000, &[0xEA, 0x00]);
        // NMI vector at 0xFFFA..=0xFFFB -> 0x8100
        bus.write(0xFFFA, 0x00);
        bus.write(0xFFFB, 0x81);
        // NMI handler at 0x8100: LDA #$55 (0xA9, 0x55), RTI (0x40)
        bus.write(0x8100, 0xA9);
        bus.write(0x8101, 0x55);
        bus.write(0x8102, 0x40);

        let mut cpu = Cpu::new();
        cpu.reset(&mut bus);
        cpu.nmi(&mut bus);
        assert_eq!(cpu.pc, 0x8100);

        cpu.run(&mut bus); // Runs NMI handler -> RTI -> NOP -> BRK
        assert_eq!(cpu.a, 0x55);
        assert_eq!(cpu.sp, 0xFD);
    }
}
