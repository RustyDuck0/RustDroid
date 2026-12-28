use crate::{CpuState, GuestMemory, MemoryError};

#[derive(Debug, PartialEq, Eq)]
pub enum ExecutionError {
    Memory(MemoryError),
    AddressOverflow,
    UnsupportedInstruction(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepOutcome {
    Executed,
    Returned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionReport {
    pub instructions: usize,
    pub returned: bool,
    pub limit_reached: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ExecutionEngine;

impl ExecutionEngine {
    pub fn new() -> Self {
        Self
    }

    fn sign_extend(value: u32, bits: u32) -> i64 {
        let shift = 64 - bits;
        (((value as u64) << shift) as i64) >> shift
    }

    fn branch_target(pc: u64, offset: i64) -> Result<u64, ExecutionError> {
        let target = pc as i128 + offset as i128;

        if target < 0 || target > u64::MAX as i128 {
            return Err(ExecutionError::AddressOverflow);
        }

        Ok(target as u64)
    }

    fn read_x(cpu: &CpuState, register: usize) -> u64 {
        if register == 31 {
            0
        } else {
            cpu.x[register]
        }
    }

    fn read_sp_or_x(cpu: &CpuState, register: usize) -> u64 {
        if register == 31 {
            cpu.sp
        } else {
            cpu.x[register]
        }
    }

    fn write_x(cpu: &mut CpuState, register: usize, value: u64) {
        if register != 31 {
            cpu.x[register] = value;
        }
    }

    fn write_sp_or_x(cpu: &mut CpuState, register: usize, value: u64) {
        if register == 31 {
            cpu.sp = value;
        } else {
            cpu.x[register] = value;
        }
    }

    fn condition_passed(nzcv: u8, condition: u32) -> bool {
        let n = nzcv & 0b1000 != 0;
        let z = nzcv & 0b0100 != 0;
        let c = nzcv & 0b0010 != 0;
        let v = nzcv & 0b0001 != 0;

        match condition {
            0 => z,
            1 => !z,
            2 => c,
            3 => !c,
            4 => n,
            5 => !n,
            6 => v,
            7 => !v,
            8 => c && !z,
            9 => !c || z,
            10 => n == v,
            11 => n != v,
            12 => !z && n == v,
            13 => z || n != v,
            14 => true,
            _ => false,
        }
    }

    fn update_arithmetic_flags(
        cpu: &mut CpuState,
        left: u64,
        right: u64,
        result: u64,
        is_64_bit: bool,
        subtract: bool,
    ) {
        let (left, right, result, sign_bit, mask) = if is_64_bit {
            (left, right, result, 1u64 << 63, u64::MAX)
        } else {
            (
                left & 0xFFFF_FFFF,
                right & 0xFFFF_FFFF,
                result & 0xFFFF_FFFF,
                1u64 << 31,
                0xFFFF_FFFF,
            )
        };

        let negative = result & sign_bit != 0;
        let zero = result == 0;

        let carry = if subtract {
            left >= right
        } else if is_64_bit {
            (left as u128 + right as u128) > mask as u128
        } else {
            left + right > mask
        };

        let overflow = if subtract {
            ((left ^ right) & (left ^ result) & sign_bit) != 0
        } else {
            (!(left ^ right) & (left ^ result) & sign_bit) != 0
        };

        cpu.nzcv = ((negative as u8) << 3)
            | ((zero as u8) << 2)
            | ((carry as u8) << 1)
            | (overflow as u8);
    }

    pub fn step(
        &self,
        cpu: &mut CpuState,
        memory: &mut GuestMemory,
    ) -> Result<StepOutcome, ExecutionError> {
        let pc = cpu.pc;
        let mut bytes = [0u8; 4];

        memory
            .read(pc, &mut bytes)
            .map_err(ExecutionError::Memory)?;

        let instruction = u32::from_le_bytes(bytes);
        let next_pc = pc.checked_add(4).ok_or(ExecutionError::AddressOverflow)?;

        // NOP
        if instruction == 0xD503_201F {
            cpu.pc = next_pc;
            return Ok(StepOutcome::Executed);
        }

        // MOVZ
        if instruction & 0x7F80_0000 == 0x5280_0000 {
            let is_64_bit = instruction & 0x8000_0000 != 0;
            let destination = (instruction & 0x1F) as usize;
            let shift = ((instruction >> 21) & 0x3) * 16;
            let immediate = ((instruction >> 5) & 0xFFFF) as u64;

            if !is_64_bit && shift > 16 {
                return Err(ExecutionError::UnsupportedInstruction(instruction));
            }

            let mut value = immediate << shift;

            if !is_64_bit {
                value &= 0xFFFF_FFFF;
            }

            Self::write_x(cpu, destination, value);
            cpu.pc = next_pc;
            return Ok(StepOutcome::Executed);
        }

        // MOVK
        if instruction & 0x7F80_0000 == 0x7280_0000 {
            let is_64_bit = instruction & 0x8000_0000 != 0;
            let destination = (instruction & 0x1F) as usize;
            let shift = ((instruction >> 21) & 0x3) * 16;
            let immediate = ((instruction >> 5) & 0xFFFF) as u64;

            if !is_64_bit && shift > 16 {
                return Err(ExecutionError::UnsupportedInstruction(instruction));
            }

            if destination != 31 {
                let mask = !(0xFFFFu64 << shift);
                let mut value = (cpu.x[destination] & mask) | (immediate << shift);

                if !is_64_bit {
                    value &= 0xFFFF_FFFF;
                }

                cpu.x[destination] = value;
            }

            cpu.pc = next_pc;
            return Ok(StepOutcome::Executed);
        }

        // ADD/SUB immediate, including ADDS/SUBS
        if instruction & 0x1F00_0000 == 0x1100_0000 {
            let is_64_bit = instruction & 0x8000_0000 != 0;
            let subtract = instruction & 0x4000_0000 != 0;
            let update_flags = instruction & 0x2000_0000 != 0;

            let destination = (instruction & 0x1F) as usize;
            let source = ((instruction >> 5) & 0x1F) as usize;

            let shift = if instruction & (1 << 22) != 0 {
                12
            } else {
                0
            };

            let immediate = (((instruction >> 10) & 0xFFF) as u64) << shift;
            let source_value = Self::read_sp_or_x(cpu, source);

            let left = if is_64_bit {
                source_value
            } else {
                source_value & 0xFFFF_FFFF
            };

            let right = if is_64_bit {
                immediate
            } else {
                immediate & 0xFFFF_FFFF
            };

            let mut result = if subtract {
                left.wrapping_sub(right)
            } else {
                left.wrapping_add(right)
            };

            if !is_64_bit {
                result &= 0xFFFF_FFFF;
            }

            if update_flags {
                Self::update_arithmetic_flags(cpu, left, right, result, is_64_bit, subtract);
                Self::write_x(cpu, destination, result);
            } else {
                Self::write_sp_or_x(cpu, destination, result);
            }

            cpu.pc = next_pc;
            return Ok(StepOutcome::Executed);
        }

        // LDR/STR unsigned immediate: 32-bit and 64-bit
        if instruction & 0x3B00_0000 == 0x3900_0000 {
            let size = (instruction >> 30) & 0x3;
            let operation = (instruction >> 22) & 0x3;

            if size < 2 || operation > 1 {
                return Err(ExecutionError::UnsupportedInstruction(instruction));
            }

            let width = 1usize << size;
            let destination = (instruction & 0x1F) as usize;
            let base_register = ((instruction >> 5) & 0x1F) as usize;
            let offset = (((instruction >> 10) & 0xFFF) as u64) * width as u64;

            let address = Self::read_sp_or_x(cpu, base_register)
                .checked_add(offset)
                .ok_or(ExecutionError::AddressOverflow)?;

            if operation == 0 {
                let value = Self::read_x(cpu, destination);
                let bytes = value.to_le_bytes();

                memory
                    .write(address, &bytes[..width])
                    .map_err(ExecutionError::Memory)?;
            } else {
                let mut data = [0u8; 8];

                memory
                    .read(address, &mut data[..width])
                    .map_err(ExecutionError::Memory)?;

                let value = u64::from_le_bytes(data);
                Self::write_x(cpu, destination, value);
            }

            cpu.pc = next_pc;
            return Ok(StepOutcome::Executed);
        }

        // B.cond
        if instruction & 0xFF00_0010 == 0x5400_0000 {
            let condition = instruction & 0xF;

            if condition == 0xF {
                return Err(ExecutionError::UnsupportedInstruction(instruction));
            }

            if Self::condition_passed(cpu.nzcv, condition) {
                let immediate = (instruction >> 5) & 0x7_FFFF;
                let offset = Self::sign_extend(immediate, 19) << 2;
                cpu.pc = Self::branch_target(pc, offset)?;
            } else {
                cpu.pc = next_pc;
            }

            return Ok(StepOutcome::Executed);
        }

        // CBZ / CBNZ
        if instruction & 0x7E00_0000 == 0x3400_0000 {
            let is_64_bit = instruction & 0x8000_0000 != 0;
            let nonzero = instruction & (1 << 24) != 0;
            let register = (instruction & 0x1F) as usize;

            let mut value = Self::read_x(cpu, register);

            if !is_64_bit {
                value &= 0xFFFF_FFFF;
            }

            let should_branch = if nonzero { value != 0 } else { value == 0 };

            if should_branch {
                let immediate = (instruction >> 5) & 0x7_FFFF;
                let offset = Self::sign_extend(immediate, 19) << 2;
                cpu.pc = Self::branch_target(pc, offset)?;
            } else {
                cpu.pc = next_pc;
            }

            return Ok(StepOutcome::Executed);
        }

        // B / BL
        if instruction & 0x7C00_0000 == 0x1400_0000 {
            let immediate = instruction & 0x03FF_FFFF;
            let offset = Self::sign_extend(immediate, 26) << 2;

            if instruction & 0x8000_0000 != 0 {
                cpu.x[30] = next_pc;
            }

            cpu.pc = Self::branch_target(pc, offset)?;
            return Ok(StepOutcome::Executed);
        }

        // RET Xn
        if instruction & 0xFFFF_FC1F == 0xD65F_0000 {
            let source = ((instruction >> 5) & 0x1F) as usize;

            if source == 31 {
                return Err(ExecutionError::UnsupportedInstruction(instruction));
            }

            cpu.pc = cpu.x[source];
            return Ok(StepOutcome::Returned);
        }

        Err(ExecutionError::UnsupportedInstruction(instruction))
    }

    pub fn run(
        &self,
        cpu: &mut CpuState,
        memory: &mut GuestMemory,
        max_instructions: usize,
    ) -> Result<ExecutionReport, ExecutionError> {
        let mut executed = 0;

        while executed < max_instructions {
            let outcome = self.step(cpu, memory)?;
            executed += 1;

            if outcome == StepOutcome::Returned {
                return Ok(ExecutionReport {
                    instructions: executed,
                    returned: true,
                    limit_reached: false,
                });
            }
        }

        Ok(ExecutionReport {
            instructions: executed,
            returned: false,
            limit_reached: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryPermission;

    fn setup(code: &[u32]) -> (CpuState, GuestMemory) {
        let mut cpu = CpuState::new();
        let mut memory =
            GuestMemory::new(0x1000, 4096, MemoryPermission::ReadWrite).unwrap();

        let bytes: Vec<u8> = code
            .iter()
            .flat_map(|instruction| instruction.to_le_bytes())
            .collect();

        memory.write(0x1000, &bytes).unwrap();
        cpu.set_pc(0x1000);

        (cpu, memory)
    }

    #[test]
    fn executes_nop() {
        let (mut cpu, mut memory) = setup(&[0xD503_201F]);

        let result = ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(result, StepOutcome::Executed);
        assert_eq!(cpu.pc, 0x1004);
    }

    #[test]
    fn executes_movz_and_add() {
        let (mut cpu, mut memory) = setup(&[0xD280_0540, 0x9100_2001]);
        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[0], 42);
        assert_eq!(cpu.x[1], 50);
        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_store_and_load_64_bit() {
        let (mut cpu, mut memory) = setup(&[
            0xF900_0420,
            0xF940_0422,
        ]);

        cpu.x[0] = 0x1234_5678_9ABC_DEF0;
        cpu.x[1] = 0x1100;

        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[2], 0x1234_5678_9ABC_DEF0);
    }

    #[test]
    fn executes_store_and_load_32_bit() {
        let (mut cpu, mut memory) = setup(&[
            0xB900_0420,
            0xB940_0422,
        ]);

        cpu.x[0] = 0x1234_5678;
        cpu.x[1] = 0x1100;

        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[2], 0x1234_5678);
    }

    #[test]
    fn executes_cbz() {
        let (mut cpu, mut memory) =
            setup(&[0xB400_0040, 0xD503_201F, 0xD503_201F]);

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_cbnz() {
        let (mut cpu, mut memory) =
            setup(&[0xB500_0040, 0xD503_201F, 0xD503_201F]);

        cpu.x[0] = 1;

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_conditional_branch() {
        let (mut cpu, mut memory) =
            setup(&[0x5400_0040, 0xD503_201F, 0xD503_201F]);

        cpu.nzcv = 0b0100;

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_adds_and_updates_zero_flag() {
        let (mut cpu, mut memory) = setup(&[0xB100_0400]);

        cpu.x[0] = u64::MAX;

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.x[0], 0);
        assert_ne!(cpu.nzcv & 0b0100, 0);
    }

    #[test]
    fn executes_branch() {
        let (mut cpu, mut memory) =
            setup(&[0x1400_0002, 0xD503_201F, 0xD503_201F]);

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_branch_with_link() {
        let (mut cpu, mut memory) =
            setup(&[0x9400_0002, 0xD503_201F, 0xD503_201F]);

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
        assert_eq!(cpu.x[30], 0x1004);
    }

    #[test]
    fn executes_return() {
        let (mut cpu, mut memory) = setup(&[0xD65F_03C0]);

        cpu.x[30] = 0x2000;

        let result = ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(result, StepOutcome::Returned);
        assert_eq!(cpu.pc, 0x2000);
    }

    #[test]
    fn stops_at_instruction_limit() {
        let (mut cpu, mut memory) =
            setup(&[0xD503_201F, 0xD503_201F]);

        let report = ExecutionEngine::new()
            .run(&mut cpu, &mut memory, 2)
            .unwrap();

        assert_eq!(report.instructions, 2);
        assert!(report.limit_reached);
        assert!(!report.returned);
    }

    #[test]
    fn rejects_unsupported_instruction() {
        let (mut cpu, mut memory) = setup(&[0x0000_0000]);

        assert!(matches!(
            ExecutionEngine::new().step(&mut cpu, &mut memory),
            Err(ExecutionError::UnsupportedInstruction(_))
        ));
    }
}
 cpu.pc = next_pc;
            }

            return Ok(StepOutcome::Executed);
        }

        // B / BL
        if instruction & 0x7C00_0000 == 0x1400_0000 {
            let immediate = instruction & 0x03FF_FFFF;
            let offset = Self::sign_extend(immediate, 26) << 2;

            if instruction & 0x8000_0000 != 0 {
                cpu.x[30] = next_pc;
            }

            cpu.pc = Self::branch_target(pc, offset)?;
            return Ok(StepOutcome::Executed);
        }

        // RET Xn
        if instruction & 0xFFFF_FC1F == 0xD65F_0000 {
            let source = ((instruction >> 5) & 0x1F) as usize;

            if source == 31 {
                return Err(ExecutionError::UnsupportedInstruction(instruction));
            }

            cpu.pc = cpu.x[source];
            return Ok(StepOutcome::Returned);
        }

        Err(ExecutionError::UnsupportedInstruction(instruction))
    }

    pub fn run(
        &self,
        cpu: &mut CpuState,
        memory: &mut GuestMemory,
        max_instructions: usize,
    ) -> Result<ExecutionReport, ExecutionError> {
        let mut executed = 0;

        while executed < max_instructions {
            let outcome = self.step(cpu, memory)?;
            executed += 1;

            if outcome == StepOutcome::Returned {
                return Ok(ExecutionReport {
                    instructions: executed,
                    returned: true,
                    limit_reached: false,
                });
            }
        }

        Ok(ExecutionReport {
            instructions: executed,
            returned: false,
            limit_reached: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryPermission;

    fn setup(code: &[u32]) -> (CpuState, GuestMemory) {
        let mut cpu = CpuState::new();
        let mut memory = GuestMemory::new(0x1000, 4096, MemoryPermission::ReadWrite).unwrap();

        let bytes: Vec<u8> = code
            .iter()
            .flat_map(|instruction| instruction.to_le_bytes())
            .collect();

        memory.write(0x1000, &bytes).unwrap();
        cpu.set_pc(0x1000);

        (cpu, memory)
    }

    #[test]
    fn executes_nop() {
        let (mut cpu, mut memory) = setup(&[0xD503_201F]);

        let result = ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(result, StepOutcome::Executed);
        assert_eq!(cpu.pc, 0x1004);
    }

    #[test]
    fn executes_movz_and_add() {
        let (mut cpu, mut memory) = setup(&[0xD280_0540, 0x9100_2001]);

        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[0], 42);
        assert_eq!(cpu.x[1], 50);
        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_store_and_load_64_bit() {
        let (mut cpu, mut memory) = setup(&[
            0xF900_0420, // STR X0, [X1, #8]
            0xF940_0422, // LDR X2, [X1, #8]
        ]);

        cpu.x[0] = 0x1234_5678_9ABC_DEF0;
        cpu.x[1] = 0x1100;

        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[2], 0x1234_5678_9ABC_DEF0);
    }

    #[test]
    fn executes_store_and_load_32_bit() {
        let (mut cpu, mut memory) = setup(&[
            0xB900_0420, // STR W0, [X1, #4]
            0xB940_0422, // LDR W2, [X1, #4]
        ]);

        cpu.x[0] = 0x1234_5678;
        cpu.x[1] = 0x1100;

        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[2], 0x1234_5678);
    }

    #[test]
    fn executes_cbz() {
        let (mut cpu, mut memory) = setup(&[0xB400_0040, 0xD503_201F, 0xD503_201F]);

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_cbnz() {
        let (mut cpu, mut memory) = setup(&[0xB500_0040, 0xD503_201F, 0xD503_201F]);

        cpu.x[0] = 1;

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_conditional_branch() {
        let (mut cpu, mut memory) = setup(&[0x5400_0040, 0xD503_201F, 0xD503_201F]);

        cpu.nzcv = 0b0100;

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_adds_and_updates_zero_flag() {
        let (mut cpu, mut memory) = setup(&[0xB100_0400]);

        cpu.x[0] = u64::MAX;

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.x[0], 0);
        assert_ne!(cpu.nzcv & 0b0100, 0);
    }

    #[test]
    fn executes_branch() {
        let (mut cpu, mut memory) = setup(&[0x1400_0002, 0xD503_201F, 0xD503_201F]);

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_branch_with_link() {
        let (mut cpu, mut memory) = setup(&[0x9400_0002, 0xD503_201F, 0xD503_201F]);

        ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(cpu.pc, 0x1008);
        assert_eq!(cpu.x[30], 0x1004);
    }

    #[test]
    fn executes_return() {
        let (mut cpu, mut memory) = setup(&[0xD65F_03C0]);

        cpu.x[30] = 0x2000;

        let result = ExecutionEngine::new()
            .step(&mut cpu, &mut memory)
            .unwrap();

        assert_eq!(result, StepOutcome::Returned);
        assert_eq!(cpu.pc, 0x2000);
    }

    #[test]
    fn stops_at_instruction_limit() {
        let (mut cpu, mut memory) = setup(&[0xD503_201F, 0xD503_201F]);

        let report = ExecutionEngine::new()
            .run(&mut cpu, &mut memory, 2)
            .unwrap();

        assert_eq!(report.instructions, 2);
        assert!(report.limit_reached);
        assert!(!report.returned);
    }

    #[test]
    fn rejects_unsupported_instruction() {
        let (mut cpu, mut memory) = setup(&[0x0000_0000]);

        assert!(matches!(
            ExecutionEngine::new().step(&mut cpu, &mut memory),
            Err(ExecutionError::UnsupportedInstruction(_))
        ));
    }
}

            if should_branch {
                let immediate = (instruction >> 5) & 0x7_FFFF;
                let offset = Self::sign_extend(immediate, 19) << 2;
                cpu.pc = Self::branch_target(pc, offset)?;
            } else {
                cpu.pc = next_pc;
            }

            return Ok(StepOutcome::Executed);
        }

        // B / BL
        if instruction & 0x7C00_0000 == 0x1400_0000 {
            let immediate = instruction & 0x03FF_FFFF;
            let offset = Self::sign_extend(immediate, 26) << 2;

            if instruction & 0x8000_0000 != 0 {
                cpu.x[30] = next_pc;
            }

            cpu.pc = Self::branch_target(pc, offset)?;
            return Ok(StepOutcome::Executed);
        }

        // RET Xn
        if instruction & 0xFFFF_FC1F == 0xD65F_0000 {
            let source = ((instruction >> 5) & 0x1F) as usize;

            if source == 31 {
                return Err(ExecutionError::UnsupportedInstruction(instruction));
            }

            cpu.pc = cpu.x[source];
            return Ok(StepOutcome::Returned);
        }

        Err(ExecutionError::UnsupportedInstruction(instruction))
    }

    pub fn run(
        &self,
        cpu: &mut CpuState,
        memory: &mut GuestMemory,
        max_instructions: usize,
    ) -> Result<ExecutionReport, ExecutionError> {
        let mut executed = 0;

        while executed < max_instructions {
            let outcome = self.step(cpu, memory)?;
            executed += 1;

            if outcome == StepOutcome::Returned {
                return Ok(ExecutionReport {
                    instructions: executed,
                    returned: true,
                    limit_reached: false,
                });
            }
        }

        Ok(ExecutionReport {
            instructions: executed,
            returned: false,
            limit_reached: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryPermission;

    fn setup(code: &[u32]) -> (CpuState, GuestMemory) {
        let mut cpu = CpuState::new();
        let mut memory = GuestMemory::new(0x1000, 4096, MemoryPermission::ReadWrite).unwrap();

        let bytes: Vec<u8> = code
            .iter()
            .flat_map(|instruction| instruction.to_le_bytes())
            .collect();

        memory.write(0x1000, &bytes).unwrap();
        cpu.set_pc(0x1000);

        (cpu, memory)
    }

    #[test]
    fn executes_nop() {
        let (mut cpu, mut memory) = setup(&[0xD503_201F]);

        let result = ExecutionEngine::new().step(&mut cpu, &mut memory).unwrap();

        assert_eq!(result, StepOutcome::Executed);
        assert_eq!(cpu.pc, 0x1004);
    }

    #[test]
    fn executes_movz_and_add() {
        let (mut cpu, mut memory) = setup(&[0xD280_0540, 0x9100_2001]);

        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[0], 42);
        assert_eq!(cpu.x[1], 50);
        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_store_and_load_64_bit() {
        let (mut cpu, mut memory) = setup(&[
            0xF900_0420, // STR X0, [X1, #8]
            0xF940_0422, // LDR X2, [X1, #8]
        ]);

        cpu.x[0] = 0x1234_5678_9ABC_DEF0;
        cpu.x[1] = 0x1100;

        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[2], 0x1234_5678_9ABC_DEF0);
    }

    #[test]
    fn executes_store_and_load_32_bit() {
        let (mut cpu, mut memory) = setup(&[
            0xB900_0420, // STR W0, [X1, #4]
            0xB940_0422, // LDR W2, [X1, #4]
        ]);

        cpu.x[0] = 0x1234_5678;
        cpu.x[1] = 0x1100;

        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[2], 0x1234_5678);
    }

    #[test]
    fn executes_cbz() {
        let (mut cpu, mut memory) = setup(&[0xB400_0040, 0xD503_201F, 0xD503_201F]);

        ExecutionEngine::new().step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_cbnz() {
        let (mut cpu, mut memory) = setup(&[0xB500_0040, 0xD503_201F, 0xD503_201F]);

        cpu.x[0] = 1;

        ExecutionEngine::new().step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_conditional_branch() {
        let (mut cpu, mut memory) = setup(&[0x5400_0040, 0xD503_201F, 0xD503_201F]);

        cpu.nzcv = 0b0100;

        ExecutionEngine::new().step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_adds_and_updates_zero_flag() {
        let (mut cpu, mut memory) = setup(&[0xB100_0400]);

        cpu.x[0] = u64::MAX;

        ExecutionEngine::new().step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[0], 0);
        assert_ne!(cpu.nzcv & 0b0100, 0);
    }

    #[test]
    fn executes_branch() {
        let (mut cpu, mut memory) = setup(&[0x1400_0002, 0xD503_201F, 0xD503_201F]);

        ExecutionEngine::new().step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.pc, 0x1008);
    }

    #[test]
    fn executes_branch_with_link() {
        let (mut cpu, mut memory) = setup(&[0x9400_0002, 0xD503_201F, 0xD503_201F]);

        ExecutionEngine::new().step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.pc, 0x1008);
        assert_eq!(cpu.x[30], 0x1004);
    }

    #[test]
    fn executes_return() {
        let (mut cpu, mut memory) = setup(&[0xD65F_03C0]);

        cpu.x[30] = 0x2000;

        let result = ExecutionEngine::new().step(&mut cpu, &mut memory).unwrap();

        assert_eq!(result, StepOutcome::Returned);
        assert_eq!(cpu.pc, 0x2000);
    }

    #[test]
    fn stops_at_instruction_limit() {
        let (mut cpu, mut memory) = setup(&[0xD503_201F, 0xD503_201F]);

        let report = ExecutionEngine::new()
            .run(&mut cpu, &mut memory, 2)
            .unwrap();

        assert_eq!(report.instructions, 2);
        assert!(report.limit_reached);
        assert!(!report.returned);
    }

    #[test]
    fn rejects_unsupported_instruction() {
        let (mut cpu, mut memory) = setup(&[0x0000_0000]);

        assert!(matches!(
            ExecutionEngine::new().step(&mut cpu, &mut memory),
            Err(ExecutionError::UnsupportedInstruction(_))
        ));
    }
}
