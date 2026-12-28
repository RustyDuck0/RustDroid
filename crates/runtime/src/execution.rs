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

            if destination < 31 {
                cpu.x[destination] = value;
            }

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

            if destination < 31 {
                let mask = !(0xFFFFu64 << shift);
                let mut value = (cpu.x[destination] & mask)
                    | (immediate << shift);

                if !is_64_bit {
                    value &= 0xFFFF_FFFF;
                }

                cpu.x[destination] = value;
            }

            cpu.pc = next_pc;
            return Ok(StepOutcome::Executed);
        }

        // ADD/SUB immediate
        if instruction & 0x1F00_0000 == 0x1100_0000 {
            let is_64_bit = instruction & 0x8000_0000 != 0;
            let subtract = instruction & 0x4000_0000 != 0;
            let update_flags = instruction & 0x2000_0000 != 0;

            if update_flags {
                return Err(ExecutionError::UnsupportedInstruction(instruction));
            }

            let destination = (instruction & 0x1F) as usize;
            let source = ((instruction >> 5) & 0x1F) as usize;
            let shift = if instruction & (1 << 22) != 0 {
                12
            } else {
                0
            };

            let immediate =
                (((instruction >> 10) & 0xFFF) as u64) << shift;

            let source_value = if source == 31 {
                cpu.sp
            } else {
                cpu.x[source]
            };

            let mut result = if subtract {
                source_value.wrapping_sub(immediate)
            } else {
                source_value.wrapping_add(immediate)
            };

            if !is_64_bit {
                result &= 0xFFFF_FFFF;
            }

            if destination == 31 {
                cpu.sp = result;
            } else {
                cpu.x[destination] = result;
            }

            cpu.pc = next_pc;
            return Ok(StepOutcome::Executed);
        }

        // B / BL
        if instruction & 0x7C00_0000 == 0x1400_0000 {
            let immediate = (instruction & 0x03FF_FFFF) as i32;
            let offset = ((immediate << 6) >> 4) as i64;

            let target = pc as i128 + offset as i128;

            if target < 0 || target > u64::MAX as i128 {
                return Err(ExecutionError::AddressOverflow);
            }

            if instruction & 0x8000_0000 != 0 {
                cpu.x[30] = next_pc;
            }

            cpu.pc = target as u64;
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
        let (mut cpu, mut memory) =
            setup(&[0xD280_0540, 0x9100_2001]);

        let engine = ExecutionEngine::new();

        engine.step(&mut cpu, &mut memory).unwrap();
        engine.step(&mut cpu, &mut memory).unwrap();

        assert_eq!(cpu.x[0], 42);
        assert_eq!(cpu.x[1], 50);
        assert_eq!(cpu.pc, 0x1008);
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
