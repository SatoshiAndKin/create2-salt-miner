use alloy_primitives::hex;
use clap::{Parser, Subcommand};
use eyre::{OptionExt, Result, WrapErr, eyre};
use figment::{
    Figment,
    providers::{Format, Serialized, Toml},
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod display;
mod gpgpu;
mod miner;
mod server;

pub use display::Display;
pub use miner::start_miner;

pub const DEFAULT_FACTORY: &str = "0x0000000000FFe8B47B3e2130213B802212439497";
const DEFAULT_BENCH_CALLER: &str = "0x0000000000000000000000000000000000000000";
const DEFAULT_BENCH_CODEHASH: &str =
    "0x64e604787cbf194841e7b68d7cd28786f6c9a0a3ab9f8b0a0e87cb4387ab0107";

#[derive(Parser, Debug, Serialize, Deserialize)]
struct MineArgs {
    /// Factory Address
    #[arg(short, long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    factory: Option<String>,

    /// Caller Address
    #[arg(short, long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    caller: Option<String>,

    /// Initcode Hash
    #[arg(short = 'i', long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    codehash: Option<String>,

    /// Local batch size (remote servers choose their own)
    #[arg(short, long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    worksize: Option<u32>,

    /// Minimum zeros to look for
    #[arg(short, long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    zeros: Option<usize>,

    /// Only output the best matching salt (runs until min-runtime-secs has passed and target is met)
    #[arg(long)]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    one: bool,

    /// Wait at least this many mining seconds for a qualifying result (maximum takes precedence)
    #[arg(long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    min_runtime_secs: Option<u64>,

    /// Stop at a batch boundary after this many mining seconds; return the best candidate, with exit code 2 if below target
    #[arg(long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    max_runtime_secs: Option<u64>,

    /// Print the first matching salt as abi.encode(bytes32,address,uint256)
    #[arg(long)]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    abi: bool,

    /// Remote HTTP mining server base URL
    #[arg(long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    remote_server: Option<String>,
}

#[derive(Parser, Debug, Serialize, Deserialize)]
struct BenchArgs {
    /// Factory Address
    #[arg(short, long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    factory: Option<String>,

    /// Caller Address
    #[arg(short, long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    caller: Option<String>,

    /// Initcode Hash
    #[arg(short = 'i', long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    codehash: Option<String>,

    /// Work Size
    #[arg(short, long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    worksize: Option<u32>,

    /// Required zero bytes per address; 21 measures hashing without matches
    #[arg(long, default_value_t = 21)]
    zeros: u32,

    /// Timed kernel batches
    #[arg(long, default_value_t = 20)]
    batches: u64,

    /// Untimed warmup kernel batches
    #[arg(long, default_value_t = 3)]
    warmup_batches: u64,

    /// Print only the integer number of attempts per second
    #[arg(short, long)]
    quiet: bool,
}

#[derive(Parser, Debug, Serialize, Deserialize)]
struct ServeArgs {
    /// Batch size for this host (automatic when omitted)
    #[arg(long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    worksize: Option<u32>,

    /// Host to bind the HTTP server to
    #[arg(long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    host: Option<String>,

    /// Port to bind the HTTP server to
    #[arg(long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    port: Option<u16>,

    /// redb database file for saved results and persistent jobs
    #[arg(long)]
    #[serde(skip_serializing_if = "::std::option::Option::is_none")]
    cache_path: Option<PathBuf>,
}

#[derive(Subcommand, Debug, Serialize, Deserialize)]
enum Commands {
    /// Start Create2 Salt Miner
    Mine(MineArgs),
    /// Benchmark accelerator mining throughput
    Bench(BenchArgs),
    /// Start remote HTTP mining server
    Serve(ServeArgs),
    /// List available accelerator devices and the selected device
    List {},
}

#[derive(Parser, Debug, Serialize, Deserialize)]
#[command(name = "Salty", author, version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    mode: Commands,
}

#[derive(Debug)]
pub struct AppConfig {
    pub factory: [u8; 20],
    pub caller: [u8; 20],
    pub codehash: [u8; 32],
    pub worksize: Option<u32>,
    pub zeros: usize,
    pub one: bool,
    pub abi: bool,
    pub min_runtime_secs: Option<u64>,
    pub max_runtime_secs: Option<u64>,
}

#[tokio::main]
async fn main() -> Result<std::process::ExitCode> {
    let cli = Cli::parse();

    match &cli.mode {
        Commands::Mine(args) => {
            let unwrapped: MineArgs = Figment::new()
                .merge(Toml::file("salty.toml"))
                .merge(Serialized::defaults(args))
                .extract()
                .wrap_err("failed to load configuration")?;

            if matches!(unwrapped.min_runtime_secs, Some(0)) {
                return Err(eyre!("min_runtime_secs must be greater than zero"));
            }

            if !unwrapped.abi {
                println!("{:#?}", unwrapped);
            }

            let factory = unwrapped
                .factory
                .unwrap_or_else(|| DEFAULT_FACTORY.to_owned());
            let caller = unwrapped
                .caller
                .ok_or_eyre("missing required caller address")?;
            let codehash = unwrapped
                .codehash
                .ok_or_eyre("missing required initcode hash")?;
            let zeros = unwrapped.zeros.unwrap_or(6_usize);

            if let Some(remote_server) = unwrapped.remote_server {
                let response = server::mine_remote(
                    &remote_server,
                    server::MineRequest {
                        factory: Some(factory),
                        caller,
                        codehash,
                        zeros: Some(zeros),
                        min_runtime_secs: unwrapped.min_runtime_secs,
                        max_runtime_secs: unwrapped.max_runtime_secs,
                    },
                )
                .await?;
                return print_remote_mine_response(response, unwrapped.abi, zeros);
            }

            let app_config = AppConfig {
                factory: decode_fixed(&factory, "factory")?,
                caller: decode_fixed(&caller, "caller")?,
                codehash: decode_fixed(&codehash, "codehash")?,
                worksize: unwrapped.worksize,
                zeros,
                one: unwrapped.one,
                abi: unwrapped.abi,
                min_runtime_secs: unwrapped.min_runtime_secs,
                max_runtime_secs: unwrapped.max_runtime_secs,
            };

            let display = if app_config.abi {
                None
            } else {
                Some(Display::new()?)
            };

            return start_miner(app_config, display);
        }
        Commands::List {} => {
            gpgpu::list_devices()?;
        }
        Commands::Bench(args) => {
            let unwrapped: BenchArgs = Figment::new()
                .merge(Toml::file("salty.toml"))
                .merge(Serialized::defaults(args))
                .extract()
                .wrap_err("failed to load configuration")?;

            let app_config = build_bench_app_config(&unwrapped)?;

            let attempts_per_sec =
                miner::benchmark_miner(app_config, unwrapped.warmup_batches, unwrapped.batches)?;
            if unwrapped.quiet {
                println!("{attempts_per_sec}");
                return Ok(std::process::ExitCode::SUCCESS);
            }
            println!("METRIC attempts_per_sec={attempts_per_sec}");
            if attempts_per_sec == 0 {
                println!("Cannot estimate match times at zero attempts per second.");
            } else {
                println!("Expected time to find at least this many zero bytes anywhere:");
                println!("{:>10}  {:>16}", "Zero bytes", "Expected seconds");
                for score in 1..=10 {
                    let attempts = display::expected_attempts_for_score(score)
                        .expect("benchmark targets fit in a 20-byte address");
                    let seconds = attempts / attempts_per_sec as f64;
                    println!("{score:>10}  {seconds:>16.3e}");
                }
            }
        }
        Commands::Serve(args) => {
            let unwrapped: ServeArgs = Figment::new()
                .merge(Toml::file("salty.toml"))
                .merge(Serialized::defaults(args))
                .extract()
                .wrap_err("failed to load configuration")?;
            server::start_server(server::ServerConfig {
                worksize: unwrapped.worksize,
                host: unwrapped.host.unwrap_or_else(|| "0.0.0.0".to_owned()),
                port: unwrapped.port.unwrap_or(3000),
                cache_path: unwrapped
                    .cache_path
                    .unwrap_or_else(|| PathBuf::from("salty-cache.redb")),
            })
            .await?;
        }
    }

    Ok(std::process::ExitCode::SUCCESS)
}

fn build_bench_app_config(args: &BenchArgs) -> Result<AppConfig> {
    Ok(AppConfig {
        factory: decode_fixed(
            args.factory.as_deref().unwrap_or(DEFAULT_FACTORY),
            "factory",
        )?,
        caller: decode_fixed(
            args.caller.as_deref().unwrap_or(DEFAULT_BENCH_CALLER),
            "caller",
        )?,
        codehash: decode_fixed(
            args.codehash.as_deref().unwrap_or(DEFAULT_BENCH_CODEHASH),
            "codehash",
        )?,
        worksize: Some(args.worksize.unwrap_or(0x4400000_u32)),
        zeros: args.zeros as usize,
        one: false,
        abi: true,
        min_runtime_secs: None,
        max_runtime_secs: None,
    })
}

pub fn decode_fixed<const N: usize>(value: &str, field: &str) -> Result<[u8; N]> {
    let bytes = hex::decode(value).wrap_err_with(|| format!("invalid {field} hex"))?;
    bytes
        .try_into()
        .map_err(|bytes: Vec<u8>| eyre!("{field} must be {N} bytes, got {}", bytes.len()))
}

fn print_remote_mine_response(
    response: server::MineResponse,
    abi: bool,
    target: usize,
) -> Result<std::process::ExitCode> {
    let exit_code = miner::mining_exit_code(response.score.filter(|_| response.found), target);
    if abi && response.found {
        let salt = decode_fixed::<32>(
            response
                .salt
                .as_deref()
                .ok_or_eyre("remote server did not return a salt")?,
            "salt",
        )?;
        let address = decode_fixed::<20>(
            response
                .address
                .as_deref()
                .ok_or_eyre("remote server did not return an address")?,
            "address",
        )?;
        let score = response
            .score
            .ok_or_eyre("remote server did not return a score")?;
        miner::print_abi_encoded_result(&salt, &address, score);
    } else if !abi {
        println!(
            "{}",
            serde_json::to_string_pretty(&response)
                .wrap_err("failed to serialize remote mining response")?
        );
    }

    Ok(exit_code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_fallback_and_empty_results_exit_with_two() -> Result<()> {
        for abi in [false, true] {
            let response = server::MineResponse {
                worksize: None,
                cache_hit: false,
                found: true,
                salt: Some(format!("0x{}", "44".repeat(32))),
                address: Some(format!("0x{}", "55".repeat(20))),
                score: Some(1),
                runtime_ms: 1_234,
            };
            assert_eq!(
                print_remote_mine_response(response.clone(), abi, 2)?,
                std::process::ExitCode::from(2)
            );
            assert_eq!(
                print_remote_mine_response(response, abi, 1)?,
                std::process::ExitCode::SUCCESS
            );
            let empty = server::MineResponse {
                worksize: None,
                cache_hit: false,
                found: false,
                salt: None,
                address: None,
                score: None,
                runtime_ms: 1_234,
            };
            assert_eq!(
                print_remote_mine_response(empty, abi, 2)?,
                std::process::ExitCode::from(2)
            );
        }
        Ok(())
    }

    #[test]
    fn cli_limits_override_config_and_preserve_unspecified_limit() -> Result<()> {
        let cli = Cli::try_parse_from(["salty", "mine", "--max-runtime-secs", "20"])?;
        let Commands::Mine(args) = cli.mode else {
            panic!("expected mine")
        };
        let args: MineArgs = Figment::new()
            .merge(Toml::string("min_runtime_secs = 30\nmax_runtime_secs = 40"))
            .merge(Serialized::defaults(args))
            .extract()?;
        assert_eq!(args.min_runtime_secs, Some(30));
        assert_eq!(args.max_runtime_secs, Some(20));
        Ok(())
    }

    #[test]
    fn bench_config_has_built_in_defaults() -> Result<()> {
        let args = BenchArgs {
            factory: None,
            caller: None,
            codehash: None,
            worksize: None,
            zeros: 21,
            batches: 20,
            warmup_batches: 3,
            quiet: false,
        };

        let config = build_bench_app_config(&args)?;

        assert_eq!(config.factory, decode_fixed(DEFAULT_FACTORY, "factory")?);
        assert_eq!(config.caller, [0_u8; 20]);
        assert_eq!(
            config.codehash,
            decode_fixed(DEFAULT_BENCH_CODEHASH, "codehash")?
        );
        assert_eq!(config.worksize, Some(0x4400000_u32));
        assert_eq!(config.zeros, 21);
        assert!(!config.one);
        assert!(config.abi);

        Ok(())
    }

    #[test]
    fn bench_config_honors_explicit_args() -> Result<()> {
        let args = BenchArgs {
            factory: Some("0x1111111111111111111111111111111111111111".to_owned()),
            caller: Some("0x2222222222222222222222222222222222222222".to_owned()),
            codehash: Some(
                "0x3333333333333333333333333333333333333333333333333333333333333333".to_owned(),
            ),
            worksize: Some(128),
            zeros: 0,
            batches: 20,
            warmup_batches: 3,
            quiet: false,
        };

        let config = build_bench_app_config(&args)?;

        assert_eq!(config.factory, [0x11_u8; 20]);
        assert_eq!(config.caller, [0x22_u8; 20]);
        assert_eq!(config.codehash, [0x33_u8; 32]);
        assert_eq!(config.worksize, Some(128));
        assert_eq!(config.zeros, 0);

        Ok(())
    }
}
