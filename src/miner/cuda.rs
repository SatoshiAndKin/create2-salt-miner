use super::mk_kernel_src;
use crate::AppConfig;
use alloy_primitives::FixedBytes;
use cudarc::{
    driver::{CudaContext, CudaFunction, CudaSlice, CudaStream, LaunchConfig, PushKernelArg},
    nvrtc::{CompileOptions, compile_ptx_with_opts},
};
use eyre::{Result, WrapErr, ensure};
use std::sync::Arc;

pub(super) const NAME: &str = "CUDA";
const BLOCK_SIZE: u32 = 256;

fn check_driver() -> Result<()> {
    // Check the dynamic library before cudarc initializes its function table.
    ensure!(
        unsafe { cudarc::driver::sys::is_culib_present() },
        "CUDA driver library libcuda.so.1 is unavailable"
    );
    Ok(())
}

pub(crate) fn list_devices() -> Result<()> {
    check_driver()?;
    let count = CudaContext::device_count()?;
    ensure!(count > 0, "no CUDA devices found");
    println!("CUDA Devices:");
    for index in 0..count {
        let context = CudaContext::new(index as usize)?;
        let (major, minor) = context.compute_capability()?;
        println!(
            "\tDevice ID: {index}\n\tName: {}\n\tCompute capability: {major}.{minor}",
            context.name()?
        );
    }
    println!("Selected Device: 0");
    Ok(())
}

pub(super) struct Gpu {
    stream: Arc<CudaStream>,
    kernel: CudaFunction,
    solution: CudaSlice<u64>,
}

impl Gpu {
    pub(super) fn new(config: &AppConfig) -> Result<Self> {
        check_driver()?;
        // NVRTC loads separately from the driver and is only needed for mining.
        ensure!(
            unsafe { cudarc::nvrtc::sys::is_culib_present() },
            "CUDA compiler library libnvrtc.so is unavailable"
        );
        let context = CudaContext::new(0).wrap_err("failed to initialize CUDA device 0")?;
        let (major, minor) = context.compute_capability()?;
        let options = CompileOptions {
            options: vec![
                format!("--gpu-architecture=compute_{major}{minor}"),
                "-DCUDA_BACKEND=1".to_owned(),
            ],
            ..Default::default()
        };
        let ptx = compile_ptx_with_opts(mk_kernel_src(config), options)
            .wrap_err("failed to compile CUDA kernel")?;
        let kernel = context.load_module(ptx)?.load_function("hashMessage")?;
        let stream = context.new_stream()?;
        let solution = stream.alloc_zeros(1)?;
        Ok(Self {
            stream,
            kernel,
            solution,
        })
    }

    pub(super) fn reset(&mut self, initial: u64) -> Result<()> {
        if initial == 0 {
            self.stream.memset_zeros(&mut self.solution)?;
        } else {
            self.stream.memcpy_htod(&[initial], &mut self.solution)?;
        }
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
        let launch = LaunchConfig {
            grid_dim: (count.div_ceil(BLOCK_SIZE), 1, 1),
            block_dim: (BLOCK_SIZE, 1, 1),
            shared_mem_bytes: 0,
        };
        let tail = u32::from_le_bytes(salt.0);
        let mut args = self.stream.launch_builder(&self.kernel);
        args.arg(&tail)
            .arg(&nonce)
            .arg(&zeros)
            .arg(&mut self.solution)
            .arg(&count)
            .arg(&offset);
        // hashMessage bounds the last block and only writes to the single
        // solution word. The stream orders all launches and readbacks.
        unsafe { args.launch(launch) }.wrap_err("failed to launch CUDA kernel")?;
        Ok(())
    }

    pub(super) fn read(&mut self) -> Result<u64> {
        let mut result = [0];
        self.stream.memcpy_dtoh(&self.solution, &mut result)?;
        self.stream.synchronize()?;
        Ok(result[0])
    }
}
