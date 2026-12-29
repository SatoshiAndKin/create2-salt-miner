use super::mk_kernel_src;
use crate::AppConfig;
use alloy_primitives::FixedBytes;
use eyre::{Result, WrapErr};
use ocl::{Buffer, Context, Device, Kernel, Platform, Program, Queue};

pub(super) const NAME: &str = "OpenCL";

pub(super) struct Gpu {
    kernel: Kernel,
    solution: Buffer<u64>,
}

impl Gpu {
    pub(super) fn new(config: &AppConfig) -> Result<Self> {
        let platform = Platform::new(
            ocl::core::default_platform().wrap_err("failed to get default OpenCL platform")?,
        );
        let device =
            Device::by_idx_wrap(platform, 0).wrap_err("failed to get default OpenCL device")?;
        let context = Context::builder()
            .platform(platform)
            .devices(device)
            .build()?;
        let program = Program::builder()
            .devices(device)
            .src(mk_kernel_src(config))
            .build(&context)
            .wrap_err("failed to build OpenCL program")?;
        let queue = Queue::new(&context, device, None)?;
        let solution = Buffer::builder()
            .queue(queue.clone())
            .len(1)
            .copy_host_slice(&[0_u64])
            .build()?;
        let kernel = Kernel::builder()
            .program(&program)
            .queue(queue)
            .name("hashMessage")
            .arg(0_u32)
            .arg(0_u32)
            .arg(0_u32)
            .arg(&solution)
            .build()?;
        Ok(Self { kernel, solution })
    }

    pub(super) fn reset(&mut self, initial: u64) -> Result<()> {
        self.solution.write(&[initial][..]).enq()?;
        Ok(())
    }

    pub(super) fn enqueue(
        &mut self,
        count: u32,
        salt: FixedBytes<4>,
        nonce: u32,
        zeros: u32,
    ) -> Result<()> {
        self.enqueue_at(count, salt, nonce, zeros, 0)
    }

    pub(super) fn enqueue_at(
        &mut self,
        count: u32,
        salt: FixedBytes<4>,
        nonce: u32,
        zeros: u32,
        offset: u32,
    ) -> Result<()> {
        self.kernel.set_arg(0, u32::from_le_bytes(salt.0))?;
        self.kernel.set_arg(1, nonce)?;
        self.kernel.set_arg(2, zeros)?;
        let mut cmd = self.kernel.cmd().global_work_size(count);
        if offset != 0 {
            cmd = cmd.global_work_offset(offset);
        }
        // The arguments match hashMessage and the GPU owns the solution buffer.
        unsafe { cmd.enq() }.wrap_err("failed to enqueue OpenCL kernel")
    }

    pub(super) fn read(&mut self) -> Result<u64> {
        let mut result = [0];
        self.solution.read(&mut result[..]).enq()?;
        Ok(result[0])
    }
}
