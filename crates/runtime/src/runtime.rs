use crate::{CpuState, GuestMemory};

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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryPermission;

    fn create_runtime() -> Runtime {
        let memory = GuestMemory::new(
            0x1000,
            4096,
            MemoryPermission::ReadWrite,
        ).unwrap();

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

        assert_eq!(
            runtime.start(),
            Err(RuntimeError::InvalidTransition)
        );
    }
}
