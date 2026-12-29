# ⛏️ Salty – CREATE2 Salt Miner

Nickname: `salty`

An _extremely_ fast miner for finding salts that create gas-efficient and vanity Ethereum addresses via `CREATE2`.

Salty only searches for results better than what is already found. For example, if a salt is found that results in an address with 3 zero bytes anywhere in the address, the next salt will only be displayed if it results in an address with at least 4 zero bytes anywhere. This improves performance by reducing the number of times the kernel needs to communicate with the host.

Salty can run for a really long time and will keep finding better salts. It is recommended to leave it running for a few hours if you're looking to find a salt that results in an efficient address.

Salty is written in [Rust](https://www.rust-lang.org/) and uses [Alloy](https://github.com/alloy-rs/core) for Ethereum primitives. It uses Metal on macOS and [OpenCL](https://www.khronos.org/opencl/) by default on Linux and Windows. Linux also supports an optional CUDA build.

On macOS, Salty uses the native Metal compute API and selects the system GPU. Apple deprecated OpenCL in macOS 10.14, and current macOS releases can expose no usable OpenCL device. Metal keeps GPU mining available on Apple silicon.

On Linux and Windows, OpenCL lets Salty use CPUs, GPUs, and other supported accelerators. A GPU is usually much faster than a CPU. CPU mining requires an OpenCL driver for the processor.

## Usage

Salty is currently tested on Linux, macOS, and Windows. It works with Metal GPUs on macOS, OpenCL devices on Linux and Windows, and CUDA GPUs on Linux.

You need Rust. OpenCL builds also need an OpenCL SDK. Start by cloning the repository.

```bash
git clone git@github.com:akshatmittal/create2-salt-miner.git
```

You can then run it with `cargo` by providing each option as an argument.

```bash
cargo run --release -- mine --factory 0x0000000000FFe8B47B3e2130213B802212439497                            \
                            --caller 0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045                             \
                            --codehash 0x64e604787cbf194841e7b68d7cd28786f6c9a0a3ab9f8b0a0e87cb4387ab0107
```

Alternatively, you can create a file named `salty.toml` in root with the same parameter names and simply run the miner. A sample file is included in this repo. CLI arguments take precedence so any arguments you provide via the CLI will override the arguments provided via the config file.

```bash
cargo run --release -- mine
```

To run the miner against a remote Salty HTTP server, start the server on the
remote machine and set `remote_server` in `salty.toml` or pass it on the CLI.

```toml
remote_server = "http://127.0.0.1:3000"
```

```bash
cargo run --release -- serve --host 0.0.0.0 --port 3000
cargo run --release -- mine --remote-server http://127.0.0.1:3000
```

The `list` command displays the available accelerator devices and the selected device.

```bash
cargo run --release -- list
```

### CUDA on Linux and WSL2

For an NVIDIA GPU, install the CUDA driver and the CUDA 12.4 NVRTC runtime.
On WSL2, use the Windows NVIDIA driver. Make the driver library
`libcuda.so.1`, `libnvrtc.so.12` and its matching NVRTC builtins available
to the Linux process. In a container, expose the GPU through the NVIDIA runtime.

```bash
cargo build --release --locked --no-default-features --features cuda
target/release/salty list
target/release/salty bench
```

This build uses CUDA for `list`, `bench`, local `mine` and `serve`. It selects
the first visible CUDA device. Set `CUDA_VISIBLE_DEVICES` to select a GPU.
The kernel compiles when a mining job starts. The benchmark excludes compilation
and warmup. Use the same CLI arguments and `salty.toml` settings as for OpenCL.

## Features

- [x] Multiple Config Sources (CLI, Config File)
- [x] Metal Backend (macOS GPU)
- [x] OpenCL Backend (CPU, GPU, Accelerators)
- [x] CUDA Backend (Linux NVIDIA GPU)
- [x] Ranking Mode (Zero Bytes)
- [ ] Ranking Mode (Any Bytes)
- [ ] Pattern Matching Mode
- [x] CREATE2 Support
- [ ] Hardhat Plugin
- [ ] Foundry Plugin
- [ ] CREATE3 Support
- [ ] WASM Build (is that even possible?)

## Parameters

The following parameters are available when using the `mine` command.

| Option     | Description                                                          | Default                                      |
| ---------- | -------------------------------------------------------------------- | -------------------------------------------- |
| `factory`  | Factory address that will be used to deploy the contract via CREATE2 | `0x0000000000FFe8B47B3e2130213B802212439497` |
| `caller`   | Caller for the deployment                                            | (required parameter)                         |
| `codehash` | Keccak-256 hash of the contract initialization code                  | (required parameter)                         |
| `worksize` | Attempts per batch on the mining host | Automatic for mining, `0x4400000` for benchmarks |
| `zeros`    | Minimum zero bytes to look for in the created contract (no stop)     | `1`                                          |
| `remote_server` | Remote Salty HTTP server base URL used by `mine` instead of local mining | unset                              |
| `min_runtime_secs` | Mine for at least this many seconds, then return the best qualifying result found | (disabled) |
| `max_runtime_secs` | Return the best candidate at the maximum, including a below-target candidate | (disabled) |

For remote mining, the server chooses the batch size. Set `worksize` in the
server's `salty.toml` or use `salty serve --worksize N` for a fixed size.
The server ignores the old request field. Local mining uses `mine --worksize`
or the local configuration.

For automatic sizing, omit `worksize` on the mining host. Each job starts at
1,048,576 attempts per batch. The miner measures the second group of eight
batches and chooses a power of two between 1,048,576 and 16,777,216 for the
rest of the job. It targets 100 ms between result checks. These batches
search for salts and count toward the runtime limit.

Both runtime limits work with local and remote mining. Without a minimum, a
qualifying result can return immediately. A maximum takes precedence over a
longer minimum. The miner checks limits at batch boundaries; setup, queue, and
network time do not count. A zero minimum is invalid; a zero maximum stops at
the first batch boundary.

At the maximum, the CLI prints the best candidate and exits with code `2` if its
score is below the target. If no candidate exists, it also exits with code `2`.
ABI output keeps the `abi.encode(bytes32,address,uint256)` format. The HTTP
response includes `found`, `salt`, `address`, `score`, `runtime_ms`, `cache_hit`,
and `worksize`. The response reports the size of the last completed batch.
For a cached result this is the original job's size. Older results may omit it.
`found` means a candidate exists; compare `score` with `zeros` to check the target.
`runtime_ms` reports measured mining time, also when no candidate exists. Cache
keys include both limits. See `/api-docs/openapi.json` for the API schema.

The server uses redb, an embedded database written in Rust, for saved results and
persistent jobs. Its default file is `salty-cache.redb`. Set `cache_path` in
`salty.toml` or pass `serve --cache-path PATH` to choose another file. The server
commits queue changes to disk and saves each result with its completed job in one
transaction. It resumes interrupted jobs at startup and keeps jobs after clients
disconnect.

SQLite databases from earlier versions are not supported or imported. Start with
a new redb file. Existing SQLite files remain untouched when using the new
default path.

## Performance benchmarks

Run `salty bench` for warmed, completed hashes per second. The default
`--zeros 21` hashes without matches. Use `--zeros 1` to include frequent
solution writes, or `--zeros 0` to exercise the initial fallback workload.
Compare the same inputs, worksize, warmup count, batch count, and target.
The benchmark includes solution-buffer readback. Measure startup separately.
Use `salty bench --quiet` (or `-q`) for a single integer in attempts per second.
The regular output keeps the `METRIC attempts_per_sec=<number>` line.
It also prints the expected seconds to find an address with at least 1 to 10
zero bytes anywhere. The estimates divide the average attempts per match by
the measured attempts per second. Actual search times vary.

### Measured results

These results use Salty 1.0.0 at commit
[`675258e`](https://github.com/SatoshiAndKin/create2-salt-miner/commit/675258e74955dd343e53daee0e1a388a785bbeae)
on 2026-12-22. Each row reports the median and range of three sequential runs.
MH/s means million completed hash attempts per second.

| Device | Backend | Median MH/s | Range MH/s |
| ------ | ------- | ----------: | ---------: |
| NVIDIA Tesla T4 | GPU, OpenCL | 721.10 | 719.09–721.70 |
| Apple M4 Max | GPU, Metal | 689.94 | 689.83–690.12 |
| Intel HD Graphics P530 | GPU, OpenCL | 7.95 | 7.85–7.95 |
| AMD EPYC 7643, 48 cores / 96 threads | CPU, PoCL | 12.17 | 12.05–12.31 |
| Intel Xeon E3-1275 v5, 4 cores / 8 threads | CPU, PoCL | 5.12 | 5.09–5.13 |

Each run uses 3 warmup batches, 20 timed batches, and `--zeros 21`.
The batch size is 71,303,168 attempts, except for the P530, which uses
1,048,576. The default batch size stalled on the P530 with an Intel GPU fence
timeout. The smaller batches completed successfully. Each measured device also
passed a separate kernel correctness test against CPU reference results.

Startup, kernel compilation, and warmup are outside the measurement. Use these
explicit inputs to avoid changes from `salty.toml`:

```bash
salty bench \
  --factory 0x0000000000FFe8B47B3e2130213B802212439497 \
  --caller 0x0000000000000000000000000000000000000000 \
  --codehash 0x64e604787cbf194841e7b68d7cd28786f6c9a0a3ab9f8b0a0e87cb4387ab0107 \
  --worksize 71303168 --zeros 21 --warmup-batches 3 --batches 20
```

For the P530 result, replace `--worksize 71303168` with `--worksize 1048576`.
The different batch size can change dispatch and readback overhead, so keep
that difference when comparing results.

On Linux, run `salty list` and select the platform with
`OCL_DEFAULT_PLATFORM_IDX=<index> salty bench ...`. The miner uses the first
device on that platform. Check the list with the same user and permissions
that will run the benchmark; GPU access can change platform enumeration.

The builds use Rust 1.98.0 and the release profile without PGO. Linux uses
`RUSTFLAGS="-C target-cpu=x86-64"`; macOS 27.2.1 uses the repository's native CPU
flags. The Mac used AC power.

The T4 uses NVIDIA driver 595.112.07.
The P530 uses `intel-opencl-icd-legacy` 24.35.30872.45 with render-device access.
The CPU runtime is PoCL 6.0 with LLVM 18.1.8 on Ubuntu 26.04.1.

The servers continued their normal work during measurement. The CPU rates
include contention from running services. The EPYC host had substantial CPU
load and ran with CPU boost disabled.

### Earlier reported results

The following figures predate this measurement. Their benchmark settings were
not recorded here, and they have not been remeasured with the command above.

| Platform          | Platform Type  | Speed |
| ----------------- | -------------- | ----- |
| Nvidia RTX 3070   | GPU (CUDA)     | 1,250 |
| Apple M1 Pro      | Hybrid (Metal) | 40    |
| AMD Ryzen 5 3600  | CPU (PoCL)     | TODO  |
| AMD Ryzen 9 5900X | CPU (PoCL)     | TODO  |

Speed is measured in million attempts per second.

### Estimated search times

These are average times to find an address with at least the listed number
of zero bytes anywhere in its 20 bytes. The first column of times uses a
single M4 Max benchmark run. The second uses an example rate of 1.9 billion
attempts per second.

| At least this many zero bytes | M4 Max at 695.05 MH/s | Example at 1,900 MH/s |
| ---------------------------: | -------------------: | -------------------: |
| 1 | 19.1 ns | 6.99 ns |
| 2 | 520 ns | 190 ns |
| 3 | 22.3 µs | 8.14 µs |
| 4 | 1.34 ms | 0.491 ms |
| 5 | 107 ms | 39.2 ms |
| 6 | 11.0 s | 4.01 s |
| 7 | 23.3 min | 8.52 min |
| 8 | 2.54 days | 22.3 hr |
| 9 | 1.33 years | 178 days |
| 10 | 309 years | 113 years |

The estimates assume independent, uniformly distributed addresses and a
steady search rate. Divide one by the probability of a match per attempt,
then divide by the attempts per second. Startup and the wait for a batch
to return a result add time. A full day of searching gives about a 33%
chance of a score of 8 or higher at 695.05 MH/s and 66% at 1,900 MH/s.

## Acknowledgements

This project is heavily inspired by 0age's `create2crunch`. The code for the OpenCL Kernel is taken from there and modified to work in this context.

- [0age](https://github.com/0age)
- [Khronos OpenCL SDK](https://github.com/KhronosGroup/OpenCL-SDK)

## Profile-guided releases

Use Rust `1.98.0` and its `llvm-tools-preview` component. Linux release
artifacts use PGO. Python 3.9+, `just`, and `cargo-pgo` are build tools.

`just pgo-release` runs instrumentation, training, profile merging and validation,
and optimization in order. It removes old raw profiles before training. Linux
release CI runs this helper with PoCL. Optional BOLT uses those same Linux raw
profiles. `TRAIN_WORKSIZE` defaults to `71303168` (TOML `0x4400000`) for PGO and
BOLT. Other training inputs use the `TRAIN_*` variables in `Justfile`. Keep
`RUSTFLAGS` the same for every step; Linux release CI uses `-C target-cpu=x86-64`.

Windows release artifacts use `x86_64-pc-windows-gnu` without PGO. Run
`just windows-check` to check the target and `just windows` to build
`target/x86_64-pc-windows-gnu/release/salty.exe`. Both commands use `cross` and
`Dockerfile.cross`. Set `CARGO_TARGET_DIR` to select a different output directory.
Windows builds do not require training data or a PGO profile. The pinned Rust
GNU distribution does not include the profiling runtime.

A cross-build does not validate an OpenCL driver or Windows performance. Run
`salty.exe list` and a mining command on the Windows machine that will mine.
