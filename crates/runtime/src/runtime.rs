use crate::{
    CpuState,
    ExecutionEngine,
    ExecutionError,
    ExecutionReport,
    GuestMemory,
    StepOutcome,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeState {
    Created,
    Ready,
    Running,
    Paused,
    Stopped,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RuntimeError {
    InvalidTransition,
    Execution(ExecutionError),
}

pub struct Runtime {
    pub cpu: CpuState,
    pub memory: GuestMemory,
    state: RuntimeState,
}

impl Runtime {
    pub fn new(memory: GuestMemory) -> Self {
        Self {
            cpu: CpuState::new(),
            memory,
            state: RuntimeState::Created,
        }
    }

    pub fn state(&self) -> RuntimeState {
        self.state
    }

    pub fn initialize(&mut self) -> Result<(), RuntimeError> {
        if self.state != RuntimeState::Created {
            return Err(RuntimeError::InvalidTransition);
        }

        self.state = RuntimeState::Ready;
        Ok(())
    }

    pub fn start(&mut self) -> Result<(), RuntimeError> {
        if self.state != RuntimeState::Ready {
            return Err(RuntimeError::InvalidTransition);
        }

        self.state = RuntimeState::Running;
        Ok(())
    }

    pub fn pause(&mut self) -> Result<(), RuntimeError> {
        if self.state != RuntimeState::Running {
            return Err(RuntimeError::InvalidTransition);
        }

        self.state = RuntimeState::Paused;
        Ok(())
    }

    pub fn resume(&mut self) -> Result<(), RuntimeError> {
        if self.state != RuntimeState::Paused {
            return Err(RuntimeError::InvalidTransition);
        }

        self.state = RuntimeState::Running;
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), RuntimeError> {
        if self.state == RuntimeState::Stopped {
            return Err(RuntimeError::InvalidTransition);
        }

        self.state = RuntimeState::Stopped;
        Ok(())
    }

    pub fn step(&mut self) -> Result<StepOutcome, RuntimeError> {
        if self.state != RuntimeState::Running {
            return Err(RuntimeError::InvalidTransition);
        }

        ExecutionEngine::new()
            .step(&mut self.cpu, &mut self.memory)
            .map_err(RuntimeError::Execution)
    }

    pub fn run(
        &mut self,
        max_instructions: usize,
    ) -> Result<ExecutionReport, RuntimeError> {
        if self.state != RuntimeState::Running {
            return Err(RuntimeError::InvalidTransition);
        }

        ExecutionEngine::new()
            .run(&mut self.cpu, &mut self.memory, max_instructions)
            .map_err(RuntimeError::Execution)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryPermission;

    fn create_runtime() -> Runtime {
        let memory =
            GuestMemory::new(0x1000, 4096, MemoryPermission::ReadWrite).unwrap();

        Runtime::new(memory)
    }

    #[test]
    fn runtime_lifecycle_works() {
        let mut runtime = create_runtime();

        assert_eq!(runtime.state(), RuntimeState::Created);

        runtime.initialize().unwrap();
        assert_eq!(runtime.state(), RuntimeState::Ready);

        runtime.start().unwrap();
        assert_eq!(runtime.state(), RuntimeState::Running);

        runtime.pause().unwrap();
        assert_eq!(runtime.state(), RuntimeState::Paused);

        runtime.resume().unwrap();
        assert_eq!(runtime.state(), RuntimeState::Running);

        runtime.stop().unwrap();
        assert_eq!(runtime.state(), RuntimeState::Stopped);
    }

    #[test]
    fn invalid_transition_is_rejected() {
        let mut runtime = create_runtime();

        assert_eq!(runtime.start(), Err(RuntimeError::InvalidTransition));
    }

    #[test]
    fn runtime_can_execute_guest_instructions() {
        let mut runtime = create_runtime();

        let instructions = [
            0xD280_0540u32,
            0x9100_2001u32,
        ];

        let bytes: Vec<u8> = instructions
            .iter()
            .flat_map(|instruction| instruction.to_le_bytes())
            .collect();

        runtime.memory.write(0x1000, &bytes).unwrap();
        runtime.cpu.set_pc(0x1000);

        runtime.initialize().unwrap();
        runtime.start().unwrap();

        let report = runtime.run(2).unwrap();

        assert_eq!(report.instructions, 2);
        assert_eq!(runtime.cpu.x[0], 42);
        assert_eq!(runtime.cpu.x[1], 50);
    }
}
