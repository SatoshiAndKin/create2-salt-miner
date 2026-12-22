# ⛏️ Salty – CREATE2 Salt Miner

Nickname: `salty`

An _extremely_ fast miner for finding salts that create gas-efficient and vanity Ethereum addresses via `CREATE2`.

Salty only searches for results better than what is already found. For example, if a salt is found that results in an address with 3 zero bytes anywhere in the address, the next salt will only be displayed if it results in an address with at least 4 zero bytes anywhere. This improves performance by reducing the number of times the kernel needs to communicate with the host.

Salty can run for a really long time and will keep finding better salts. It is recommended to leave it running for a few hours if you're looking to find a salt that results in an efficient address.

Salty is written in [Rust](https://www.rust-lang.org/) and uses [Alloy](https://github.com/alloy-rs/core) for Ethereum primitives. It uses Metal on macOS and [OpenCL](https://www.khronos.org/opencl/) on Linux and Windows.

On macOS, Salty uses the native Metal compute API and selects the system GPU. Apple deprecated OpenCL in macOS 10.14, and current macOS releases can expose no usable OpenCL device. Metal keeps GPU mining available on Apple silicon.

On Linux and Windows, OpenCL lets Salty use CPUs, GPUs, and other supported accelerators. A GPU is usually much faster than a CPU. CPU mining requires an OpenCL driver for the processor.

## Usage

Salty is currently tested on Linux, macOS, and Windows. It works with Metal GPUs on macOS and OpenCL devices on Linux and Windows.

You need Rust. Linux and Windows builds also need an OpenCL SDK. Start by cloning the repository.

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

To send mining jobs to the fastest available server, save the results of your
one-time benchmarks in a private fleet TOML file. Use one entry per Salty
server. The URLs and scores below are examples.

```toml
[[workers]]
server = "http://fast-worker:3000"
attempts_per_sec = 720000000

[[workers]]
server = "http://other-worker:3000"
attempts_per_sec = 690000000
```

```sh
salty run --fleet fleet.toml --caller "$caller" --codehash "$codehash" --zeros 6
```

`run` is an alias for `mine` and accepts the same mining flags. The client
reads the saved scores and tries servers from fastest to slowest. Use Salty
servers that support `POST /mine/idle` on your private network. Each server
admits a new fleet job only if it has no queued or running job. It can still
return a cached result or share an identical job already on that server.
An unreachable, busy, or older server is skipped. If every server rejects
the job, the command exits with an error. If the connection fails after the
request may have been accepted, it reports the failure so it does not start
the same job on another host. Ordinary requests to `/mine` still queue.

The `list` command displays the available accelerator devices and the selected device.

```bash
cargo run --release -- list
```

## Features

- [x] Multiple Config Sources (CLI, Config File)
- [x] Metal Backend (macOS GPU)
- [x] OpenCL Backend (CPU, GPU, Accelerators)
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
| `worksize` | Work size per batch                                                  | `0x4400000`                                  |
| `zeros`    | Minimum zero bytes to look for in the created contract (no stop)     | `1`                                          |
| `remote_server` | Remote Salty HTTP server base URL used by `mine` instead of local OpenCL mining | unset                              |
| `min_runtime_secs` | Mine for at least this many seconds, then return the best qualifying result found | (disabled) |
| `max_runtime_secs` | Return the best candidate at the maximum, including a below-target candidate | (disabled) |

Both runtime limits work with local and remote mining. Without a minimum, a
qualifying result can return immediately. A maximum takes precedence over a
longer minimum. The miner checks limits at batch boundaries; setup, queue, and
network time do not count. A zero minimum is invalid; a zero maximum stops at
the first batch boundary.

At the maximum, the CLI prints the best candidate and exits with code `2` if its
score is below the target. If no candidate exists, it also exits with code `2`.
ABI output keeps the `abi.encode(bytes32,address,uint256)` format. The HTTP
response keeps `found`, `salt`, `address`, `score`, `runtime_ms`, and `cache_hit`.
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

## Performance Benchmarks

Run `salty bench` for warmed, completed hashes per second. The default
`--zeros 21` hashes without matches. Use `--zeros 1` to include frequent
solution writes, or `--zeros 0` to exercise the initial fallback workload.
Compare the same inputs, worksize, warmup count, batch count, and target.
The benchmark includes solution-buffer readback. Measure startup separately.

| Platform          | Platform Type  | Speed |
| ----------------- | -------------- | ----- |
| Nvidia RTX 3070   | GPU (CUDA)     | 1,250 |
| Apple M1 Pro      | Hybrid (Metal) | 40    |
| AMD Ryzen 5 3600  | CPU (PoCL)     | TODO  |
| AMD Ryzen 9 5900X | CPU (PoCL)     | TODO  |

Speed is measured in million attempts per second.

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
