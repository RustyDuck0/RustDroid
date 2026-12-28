#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuState {
    pub x: [u64; 31],
    pub sp: u64,
    pub pc: u64,
    pub nzcv: u8,
    pub vector: [[u8; 16]; 32],
}

impl Default for CpuState {
    fn default() -> Self {
        Self {
            x: [0; 31],
            sp: 0,
            pc: 0,
            nzcv: 0,
            vector: [[0; 16]; 32],
        }
    }
}

impl CpuState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn read_register(&self, index: usize) -> Option<u64> {
        self.x.get(index).copied()
    }

    pub fn write_register(
        &mut self,
        index: usize,
        value: u64,
    ) -> bool {
        if let Some(register) = self.x.get_mut(index) {
            *register = value;
            true
        } else {
            false
        }
    }

    pub fn set_pc(&mut self, address: u64) {
        self.pc = address;
    }

    pub fn set_sp(&mut self, address: u64) {
        self.sp = address;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_can_be_read_and_written() {
        let mut cpu = CpuState::new();

        assert!(cpu.write_register(0, 42));
        assert_eq!(cpu.read_register(0), Some(42));
    }

    #[test]
    fn invalid_register_is_rejected() {
        let mut cpu = CpuState::new();

        assert!(!cpu.write_register(31, 42));
        assert_eq!(cpu.read_register(31), None);
    }

    #[test]
    fn program_counter_can_be_updated() {
        let mut cpu = CpuState::new();

        cpu.set_pc(0x8000);

        assert_eq!(cpu.pc, 0x8000);
    }
}
