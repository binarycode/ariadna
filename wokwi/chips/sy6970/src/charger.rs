//! The register file of the charger.

/// The 7-bit I2C address.
pub const ADDRESS: u8 = 0x6A;

const REGISTERS: usize = 0x15;
const REG02: usize = 0x02;
const REG04: usize = 0x04;
const REG07: usize = 0x07;
const REG0B: usize = 0x0B;
const REG0E: usize = 0x0E;
const REG0F: usize = 0x0F;
const REG11: usize = 0x11;
/// REG02 bits 7 and 6: ADC one-shot start and continuous conversion.
const ADC_BITS: u8 = 0xC0;
/// From this voltage the charge is done.
const DONE_MV: u32 = 4180;

#[derive(Debug)]
pub struct Charger {
    registers: [u8; REGISTERS],
    pointer: u8,
    /// The next written byte is the register pointer.
    pointer_next: bool,
    vbat_mv: u32,
    usb: bool,
}

impl Default for Charger {
    fn default() -> Charger {
        Charger::new()
    }
}

impl Charger {
    /// All registers 0, except the BQ25895 reset values of REG02, REG04 and
    /// REG07. The datasheet of the SY6970 was not checked. The values let a
    /// test see that a read-modify-write keeps the other bits.
    pub fn new() -> Charger {
        let mut registers = [0; REGISTERS];
        registers[REG02] = 0x3D;
        registers[REG04] = 0x20;
        registers[REG07] = 0x9D;
        Charger {
            registers,
            pointer: 0,
            pointer_next: true,
            vbat_mv: 3900,
            usb: false,
        }
    }

    pub fn set_controls(&mut self, vbat_mv: u32, usb: bool) {
        self.vbat_mv = vbat_mv;
        self.usb = usb;
    }

    /// A transaction starts. Always acknowledged. A write transaction starts
    /// with the register pointer, a read one goes on from the pointer.
    pub fn connect(&mut self, read: bool) -> bool {
        if !read {
            self.pointer_next = true;
        }
        true
    }

    /// One byte of a write transaction. Always acknowledged.
    pub fn write(&mut self, byte: u8) -> bool {
        if self.pointer_next {
            self.pointer = byte;
            self.pointer_next = false;
            return true;
        }
        let address = usize::from(self.pointer);
        // The status and ADC registers, from REG0B, are read only.
        if address < REG0B {
            self.registers[address] = byte;
        }
        self.pointer = self.pointer.wrapping_add(1);
        true
    }

    /// One byte of a read transaction.
    pub fn read(&mut self) -> u8 {
        let value = self.register(self.pointer);
        self.pointer = self.pointer.wrapping_add(1);
        value
    }

    /// The value a read of the register gives. 0 past REG14.
    pub fn register(&self, address: u8) -> u8 {
        let index = usize::from(address);
        let adc_on = self.registers[REG02] & ADC_BITS != 0;
        match index {
            REG0B if self.usb => {
                let charge = if self.vbat_mv >= DONE_MV { 3 } else { 2 };
                (1 << 5) | (charge << 3) | (1 << 2)
            }
            REG0B => 0,
            REG0E | REG0F if adc_on => {
                let steps = (self.vbat_mv.saturating_sub(2304) + 10) / 20;
                // At most 127, so it fits.
                steps.min(127) as u8
            }
            REG0E | REG0F => 0,
            // VBUS good, 5000 mV.
            REG11 if self.usb && adc_on => 0x80 | 24,
            REG11 => 0,
            _ => self.registers.get(index).copied().unwrap_or(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_regs(charger: &mut Charger, bytes: &[u8]) {
        assert!(charger.connect(false));
        for &byte in bytes {
            assert!(charger.write(byte));
        }
    }

    fn read_regs(charger: &mut Charger, pointer: u8, count: usize) -> Vec<u8> {
        write_regs(charger, &[pointer]);
        assert!(charger.connect(true));
        (0..count).map(|_| charger.read()).collect()
    }

    #[test]
    fn pointer_write_and_auto_increment() {
        let mut charger = Charger::new();
        write_regs(&mut charger, &[0x04, 0x03, 0x11]);
        assert_eq!(charger.register(0x04), 0x03);
        assert_eq!(charger.register(0x05), 0x11);
        assert_eq!(read_regs(&mut charger, 0x04, 2), [0x03, 0x11]);
    }

    #[test]
    fn firmware_set_up_keeps_the_other_bits() {
        let mut charger = Charger::new();
        let reg07 = read_regs(&mut charger, 0x07, 1)[0];
        write_regs(&mut charger, &[0x07, reg07 & !0x30]);
        let reg04 = read_regs(&mut charger, 0x04, 1)[0];
        write_regs(&mut charger, &[0x04, (reg04 & !0x7F) | 3]);
        let reg02 = read_regs(&mut charger, 0x02, 1)[0];
        write_regs(&mut charger, &[0x02, reg02 | 0xC0]);
        assert_eq!(charger.register(0x07), 0x8D);
        assert_eq!(charger.register(0x04), 0x03);
        assert_eq!(charger.register(0x02), 0xFD);
    }

    #[test]
    fn adc_registers_are_zero_until_the_adc_starts() {
        let mut charger = Charger::new();
        assert_eq!(charger.register(0x0E), 0);
        write_regs(&mut charger, &[0x02, 0x3D | 0x40]);
        assert_eq!(charger.register(0x0E), 80);
    }

    #[test]
    fn battery_controls_set_the_status_registers() {
        let mut charger = Charger::new();
        write_regs(&mut charger, &[0x02, 0xFD]);
        charger.set_controls(3900, false);
        assert_eq!(charger.register(0x0B), 0);
        assert_eq!(charger.register(0x0E), 80);
        assert_eq!(charger.register(0x0F), 80);
        assert_eq!(charger.register(0x11), 0);
        charger.set_controls(3900, true);
        assert_eq!(charger.register(0x0B), 0x34 /* VBUS 1, fast charge, power good */);
        assert_eq!(charger.register(0x11), 0x98);
        charger.set_controls(4180, true);
        assert_eq!(charger.register(0x0B), 0x3C /* VBUS 1, charge done, power good */);
    }

    #[test]
    fn status_registers_ignore_writes() {
        let mut charger = Charger::new();
        charger.set_controls(3900, true);
        write_regs(&mut charger, &[0x0B, 0xFF, 0xFF, 0xFF]);
        assert!(charger.connect(false));
        assert_eq!(charger.register(0x0B), 0x34 /* VBUS 1, fast charge, power good */);
        assert_eq!(charger.register(0x0C), 0);
        assert_eq!(charger.register(0x0D), 0);
    }

    #[test]
    fn registers_past_0x14_read_zero() {
        let mut charger = Charger::new();
        write_regs(&mut charger, &[0x20, 0xFF]);
        assert_eq!(read_regs(&mut charger, 0x14, 3), [0, 0, 0]);
        assert_eq!(charger.register(0xFF), 0);
    }
}
