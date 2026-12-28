#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryPermission {
    ReadOnly,
    ReadWrite,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MemoryError {
    EmptyRegion,
    AddressOverflow,
    OutOfBounds,
    WriteProtected,
}

pub struct GuestMemory {
    base: u64,
    data: Vec<u8>,
    permission: MemoryPermission,
}

impl GuestMemory {
    pub fn new(
        base: u64,
        size: usize,
        permission: MemoryPermission,
    ) -> Result<Self, MemoryError> {
        if size == 0 {
            return Err(MemoryError::EmptyRegion);
        }

        let end = base
            .checked_add(size as u64)
            .ok_or(MemoryError::AddressOverflow)?;

        if end <= base {
            return Err(MemoryError::AddressOverflow);
        }

        Ok(Self {
            base,
            data: vec![0; size],
            permission,
        })
    }

    fn range(&self, address: u64, length: usize)
        -> Result<std::ops::Range<usize>, MemoryError>
    {
        let offset = address
            .checked_sub(self.base)
            .ok_or(MemoryError::OutOfBounds)?;

        let start = usize::try_from(offset)
            .map_err(|_| MemoryError::OutOfBounds)?;

        let end = start
            .checked_add(length)
            .ok_or(MemoryError::OutOfBounds)?;

        if end > self.data.len() {
            return Err(MemoryError::OutOfBounds);
        }

        Ok(start..end)
    }

    pub fn read(
        &self,
        address: u64,
        output: &mut [u8],
    ) -> Result<(), MemoryError> {
        let range = self.range(address, output.len())?;
        output.copy_from_slice(&self.data[range]);
        Ok(())
    }

    pub fn write(
        &mut self,
        address: u64,
        input: &[u8],
    ) -> Result<(), MemoryError> {
        if self.permission == MemoryPermission::ReadOnly {
            return Err(MemoryError::WriteProtected);
        }

        let range = self.range(address, input.len())?;
        self.data[range].copy_from_slice(input);
        Ok(())
    }

    pub fn base(&self) -> u64 {
        self.base
    }

    pub fn size(&self) -> usize {
        self.data.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_can_write_and_read() {
        let mut memory = GuestMemory::new(
            0x1000,
            1024,
            MemoryPermission::ReadWrite,
        ).unwrap();

        memory.write(0x1000, &[1, 2, 3]).unwrap();

        let mut output = [0; 3];
        memory.read(0x1000, &mut output).unwrap();

        assert_eq!(output, [1, 2, 3]);
    }

    #[test]
    fn memory_rejects_out_of_bounds_access() {
        let mut memory = GuestMemory::new(
            0x1000,
            16,
            MemoryPermission::ReadWrite,
        ).unwrap();

        assert_eq!(
            memory.write(0x2000, &[1]),
            Err(MemoryError::OutOfBounds)
        );
    }

    #[test]
    fn readonly_memory_rejects_writes() {
        let mut memory = GuestMemory::new(
            0x1000,
            16,
            MemoryPermission::ReadOnly,
        ).unwrap();

        assert_eq!(
            memory.write(0x1000, &[1]),
            Err(MemoryError::WriteProtected)
        );
    }
}
