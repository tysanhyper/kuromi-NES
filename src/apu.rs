pub const SAMPLE_RATE: f32 = 44_100.0;
pub const SAMPLES_PER_FRAME: usize = 735; // 44100 / 60
const CPU_FREQ: f32 = 1_789_773.0;

#[rustfmt::skip]
const LENGTH_TABLE: [u8; 32] = [
    10, 254, 20,  2, 40,  4, 80,  6, 160,  8, 60, 10, 14, 12, 26, 14,
    12,  16, 24, 18, 48, 20, 96, 22, 192, 24, 72, 26, 16, 28, 32, 30,
];

#[rustfmt::skip]
const NOISE_PERIODS: [u16; 16] = [
    4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068,
];

const DUTY_TABLE: [[u8; 8]; 4] = [
    [0, 1, 0, 0, 0, 0, 0, 0], // 12.5%
    [0, 1, 1, 0, 0, 0, 0, 0], // 25%
    [0, 1, 1, 1, 1, 0, 0, 0], // 50%
    [1, 0, 0, 1, 1, 1, 1, 1], // 75% (inverted 25%)
];

#[derive(Debug, Clone, Default)]
struct PulseChannel {
    enabled: bool,
    duty: usize,
    halt_length: bool,
    constant_volume: bool,
    volume: u8,
    timer: u16,
    length_counter: u8,
    phase: f32,
    env_counter: u8,
    env_decay: u8,
}

#[derive(Debug, Clone, Default)]
struct TriangleChannel {
    enabled: bool,
    halt_length: bool,
    linear_reload: u8,
    linear_counter: u8,
    timer: u16,
    length_counter: u8,
    phase: f32,
}

#[derive(Debug, Clone)]
struct NoiseChannel {
    enabled: bool,
    halt_length: bool,
    constant_volume: bool,
    volume: u8,
    mode: bool,
    period: u16,
    length_counter: u8,
    lfsr: u16,
    phase: f32,
}

impl Default for NoiseChannel {
    fn default() -> Self {
        Self {
            enabled: false,
            halt_length: false,
            constant_volume: false,
            volume: 0,
            mode: false,
            period: NOISE_PERIODS[0],
            length_counter: 0,
            lfsr: 1,
            phase: 0.0,
        }
    }
}

/// The Ricoh 2A03 Audio Processing Unit (Pulse 1, Pulse 2, Triangle, Noise).
pub struct Apu {
    pulse1: PulseChannel,
    pulse2: PulseChannel,
    triangle: TriangleChannel,
    noise: NoiseChannel,
    /// Mono audio buffer (`44.1 kHz` `f32` samples) generated each frame.
    pub sample_buffer: Vec<f32>,
}

impl Default for Apu {
    fn default() -> Self {
        Self::new()
    }
}

impl Apu {
    pub fn new() -> Self {
        Self {
            pulse1: PulseChannel::default(),
            pulse2: PulseChannel::default(),
            triangle: TriangleChannel::default(),
            noise: NoiseChannel::default(),
            sample_buffer: vec![0.0; SAMPLES_PER_FRAME],
        }
    }

    /// Write to a CPU-mapped APU register (`0x4000..=0x4013`, `0x4015`).
    pub fn write_register(&mut self, addr: u16, data: u8) {
        match addr {
            0x4000..=0x4003 => Self::write_pulse(&mut self.pulse1, addr & 3, data),
            0x4004..=0x4007 => Self::write_pulse(&mut self.pulse2, addr & 3, data),
            0x4008 => {
                self.triangle.halt_length = (data & 0x80) != 0;
                self.triangle.linear_reload = data & 0x7F;
            }
            0x400A => {
                self.triangle.timer = (self.triangle.timer & 0x0700) | (data as u16);
            }
            0x400B => {
                self.triangle.timer = (self.triangle.timer & 0x00FF) | (((data & 0x07) as u16) << 8);
                if self.triangle.enabled {
                    self.triangle.length_counter = LENGTH_TABLE[(data >> 3) as usize];
                }
                self.triangle.linear_counter = self.triangle.linear_reload;
            }
            0x400C => {
                self.noise.halt_length = (data & 0x20) != 0;
                self.noise.constant_volume = (data & 0x10) != 0;
                self.noise.volume = data & 0x0F;
            }
            0x400E => {
                self.noise.mode = (data & 0x80) != 0;
                self.noise.period = NOISE_PERIODS[(data & 0x0F) as usize];
            }
            0x400F => {
                if self.noise.enabled {
                    self.noise.length_counter = LENGTH_TABLE[(data >> 3) as usize];
                }
            }
            0x4015 => {
                self.pulse1.enabled = (data & 0x01) != 0;
                if !self.pulse1.enabled {
                    self.pulse1.length_counter = 0;
                }
                self.pulse2.enabled = (data & 0x02) != 0;
                if !self.pulse2.enabled {
                    self.pulse2.length_counter = 0;
                }
                self.triangle.enabled = (data & 0x04) != 0;
                if !self.triangle.enabled {
                    self.triangle.length_counter = 0;
                }
                self.noise.enabled = (data & 0x08) != 0;
                if !self.noise.enabled {
                    self.noise.length_counter = 0;
                }
            }
            _ => {}
        }
    }

    fn write_pulse(ch: &mut PulseChannel, reg: u16, data: u8) {
        match reg {
            0 => {
                ch.duty = (data >> 6) as usize;
                ch.halt_length = (data & 0x20) != 0;
                ch.constant_volume = (data & 0x10) != 0;
                ch.volume = data & 0x0F;
                ch.env_decay = 15;
            }
            2 => {
                ch.timer = (ch.timer & 0x0700) | (data as u16);
            }
            3 => {
                ch.timer = (ch.timer & 0x00FF) | (((data & 0x07) as u16) << 8);
                if ch.enabled {
                    ch.length_counter = LENGTH_TABLE[(data >> 3) as usize];
                }
                ch.env_decay = 15;
                ch.phase = 0.0;
            }
            _ => {}
        }
    }

    /// Read APU status register (`0x4015`).
    pub fn read_status(&self) -> u8 {
        let mut status = 0u8;
        if self.pulse1.length_counter > 0 {
            status |= 0x01;
        }
        if self.pulse2.length_counter > 0 {
            status |= 0x02;
        }
        if self.triangle.length_counter > 0 {
            status |= 0x04;
        }
        if self.noise.length_counter > 0 {
            status |= 0x08;
        }
        status
    }

    /// Synthesize one frame (`SAMPLES_PER_FRAME` = 735 samples) into `sample_buffer`.
    pub fn generate_frame_samples(&mut self) -> &[f32] {
        // Clock length counters (2x per frame ~120 Hz) and envelopes (4x per frame ~240 Hz)
        let quarter = SAMPLES_PER_FRAME / 4;
        for i in 0..SAMPLES_PER_FRAME {
            if i > 0 && i % quarter == 0 {
                self.clock_envelopes();
                if i == quarter * 2 || i == quarter * 4 {
                    self.clock_length_counters();
                }
            }

            let p1 = Self::sample_pulse(&mut self.pulse1);
            let p2 = Self::sample_pulse(&mut self.pulse2);
            let tri = Self::sample_triangle(&mut self.triangle);
            let noi = Self::sample_noise(&mut self.noise);

            let pulse_sum = p1 + p2;
            let pulse_out = if pulse_sum > 0.0 {
                95.88 / ((8128.0 / pulse_sum) + 100.0)
            } else {
                0.0
            };

            let tnd_sum = tri / 8227.0 + noi / 12241.0;
            let tnd_out = if tnd_sum > 0.0 {
                159.79 / ((1.0 / tnd_sum) + 100.0)
            } else {
                0.0
            };

            self.sample_buffer[i] = (pulse_out + tnd_out).clamp(-1.0, 1.0);
        }
        &self.sample_buffer
    }

    fn clock_envelopes(&mut self) {
        for ch in [&mut self.pulse1, &mut self.pulse2] {
            if ch.env_counter == 0 {
                ch.env_counter = ch.volume;
                if ch.env_decay > 0 {
                    ch.env_decay -= 1;
                } else if ch.halt_length {
                    ch.env_decay = 15;
                }
            } else {
                ch.env_counter -= 1;
            }
        }
        if self.triangle.linear_counter > 0 && !self.triangle.halt_length {
            self.triangle.linear_counter -= 1;
        }
    }

    fn clock_length_counters(&mut self) {
        if self.pulse1.length_counter > 0 && !self.pulse1.halt_length {
            self.pulse1.length_counter -= 1;
        }
        if self.pulse2.length_counter > 0 && !self.pulse2.halt_length {
            self.pulse2.length_counter -= 1;
        }
        if self.triangle.length_counter > 0 && !self.triangle.halt_length {
            self.triangle.length_counter -= 1;
        }
        if self.noise.length_counter > 0 && !self.noise.halt_length {
            self.noise.length_counter -= 1;
        }
    }

    fn sample_pulse(ch: &mut PulseChannel) -> f32 {
        if !ch.enabled || ch.length_counter == 0 || ch.timer < 8 {
            return 0.0;
        }
        let freq = CPU_FREQ / (16.0 * (ch.timer as f32 + 1.0));
        ch.phase = (ch.phase + freq / SAMPLE_RATE) % 1.0;
        let step = (ch.phase * 8.0) as usize & 7;
        if DUTY_TABLE[ch.duty][step] == 0 {
            return 0.0;
        }
        let vol = if ch.constant_volume { ch.volume } else { ch.env_decay };
        vol as f32
    }

    fn sample_triangle(ch: &mut TriangleChannel) -> f32 {
        if !ch.enabled || ch.length_counter == 0 || ch.linear_counter == 0 || ch.timer < 2 {
            return 0.0;
        }
        let freq = CPU_FREQ / (32.0 * (ch.timer as f32 + 1.0));
        ch.phase = (ch.phase + freq / SAMPLE_RATE) % 1.0;
        let step = (ch.phase * 32.0) as usize & 31;
        let val = if step < 16 { 15 - step } else { step - 16 };
        val as f32
    }

    fn sample_noise(ch: &mut NoiseChannel) -> f32 {
        if !ch.enabled || ch.length_counter == 0 {
            return 0.0;
        }
        let freq = CPU_FREQ / (ch.period as f32);
        ch.phase += freq / SAMPLE_RATE;
        while ch.phase >= 1.0 {
            ch.phase -= 1.0;
            let tap_bit = if ch.mode { 6 } else { 1 };
            let feedback = (ch.lfsr & 1) ^ ((ch.lfsr >> tap_bit) & 1);
            ch.lfsr = (ch.lfsr >> 1) | (feedback << 14);
        }
        if (ch.lfsr & 1) == 0 {
            ch.volume as f32
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulse1_enabled_generates_non_zero_audio_samples() {
        let mut apu = Apu::new();
        // Enable Pulse 1 (bit 0 of 0x4015)
        apu.write_register(0x4015, 0x01);
        // Duty 50% (0x80), constant volume (0x10), volume 12 (0x0C) -> 0x9C
        apu.write_register(0x4000, 0x9C);
        // Timer = 250 (~445 Hz A4)
        apu.write_register(0x4002, 250);
        // Load length counter (index 1 -> 254)
        apu.write_register(0x4003, 0x08);

        let samples = apu.generate_frame_samples();
        assert_eq!(samples.len(), SAMPLES_PER_FRAME);
        let max_amp = samples.iter().fold(0.0f32, |acc, &s| acc.max(s.abs()));
        assert!(max_amp > 0.01, "expected audible pulse wave, got max_amp={max_amp}");
    }

    #[test]
    fn disabling_channel_via_4015_silences_output() {
        let mut apu = Apu::new();
        apu.write_register(0x4015, 0x01);
        apu.write_register(0x4000, 0x9F);
        apu.write_register(0x4002, 200);
        apu.write_register(0x4003, 0x08);

        // Disable all channels
        apu.write_register(0x4015, 0x00);
        assert_eq!(apu.read_status() & 0x01, 0);

        let samples = apu.generate_frame_samples();
        assert!(samples.iter().all(|&s| s == 0.0));
    }
}
