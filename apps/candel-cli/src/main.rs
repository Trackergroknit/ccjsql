// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! `candel` — Developer `.wasm` Plugin SDK, Headless Quant Runner & Native `stdio` MCP CLI (`v6.1.0` GA).

pub mod mcp_stdio;
pub mod quant_cmd;
pub mod wasm_sdk;

use candel_exec::{ExecAlgoKind, ExecSide};
use quant_cmd::{
    format_alpha_text, format_backtest_text, format_exec_text, format_fix_text, format_lake_text,
    format_macro_text, format_options_text, parse_exec_algo, parse_exec_side, run_headless_alpha,
    run_headless_backtest, run_headless_exec, run_headless_fix, run_headless_lake_benchmark,
    run_headless_macro, run_headless_options, BacktestCliOptions,
};
use std::{fs, path::PathBuf, process};
use wasm_sdk::{
    format_wasm_init_text, format_wasm_verify_text, scaffold_wasm_plugin, verify_wasm_target,
    DEFAULT_FUEL_LIMIT_PER_BAR, DEFAULT_VERIFY_BARS,
};

pub const CANDEL_VERSION_BANNER: &str = "candel 6.1.0 (AGPL-3.0-or-later · MahanYTT)";

#[derive(Debug, Clone, PartialEq)]
pub enum CliCommand {
    Help,
    Version,
    WasmInit {
        name: String,
        dir: Option<PathBuf>,
        json: bool,
    },
    WasmVerify {
        path: Option<PathBuf>,
        builtin: bool,
        bars: usize,
        fuel: u64,
        json: bool,
    },
    Backtest {
        symbol: String,
        script_path: Option<PathBuf>,
        pine_path: Option<PathBuf>,
        csv_path: Option<PathBuf>,
        bars: usize,
        json: bool,
    },
    Alpha {
        symbol: String,
        generations: usize,
        bars: usize,
        json: bool,
    },
    Exec {
        symbol: String,
        algo: ExecAlgoKind,
        side: ExecSide,
        notional: f64,
        slices: usize,
        urgency: f64,
        bars: usize,
        json: bool,
    },
    Options {
        symbol: String,
        preset: String,
        bars: usize,
        json: bool,
    },
    Macro {
        symbol: String,
        shock_bps: f64,
        query: String,
        bar_index: Option<usize>,
        bars: usize,
        json: bool,
    },
    Fix {
        symbol: String,
        qty: f64,
        side: String,
        enclave: String,
        crossing: bool,
        bars: usize,
        json: bool,
    },
    Lake {
        symbol: String,
        bars: usize,
        events_per_bar: usize,
        json: bool,
    },
    Mcp,
}

pub fn help_text() -> String {
    format!(
        "{CANDEL_VERSION_BANNER}
Command-line quant runner, .wasm plugin SDK scaffolder & native stdio MCP server.

USAGE:
  candel <SUBCOMMAND> [OPTIONS]

SUBCOMMANDS:
  wasm init <name> [--dir <target_dir>] [--json]
      Scaffold a ready-to-build `#![no_std]` Rust `.wasm` indicator plugin crate.

  wasm verify [<path.wasm> | --builtin] [--bars <N>] [--fuel <limit>] [--json]
      Validate `\\0asm` magic, zero ambient imports, bounded memory & CPU fuel across N bars.

  backtest [--symbol <SYM>] [--script <path> | --pine <path>] [--csv <path>] [--bars <N>] [--json]
      Run zero-lookahead Candel Script (or Pine Script v5) + 500-run Monte Carlo tear sheet.

  alpha [--symbol <SYM>] [--generations <G>] [--bars <N>] [--json]
      Run 5-Agent Alpha Discovery, Barra 6-Factor neutralization & 3-State HMM/BOCPD regime ML.

  exec [--symbol <SYM>] [--algo <twap|vwap|pov|iceberg|almgren_chriss>] [--side <buy|sell>] [--notional <USD>] [--json]
      Simulate institutional parent-to-child execution, multi-venue SOR & Perold Post-Trade TCA.

  options [--symbol <SYM>] [--preset <iron_condor|long_straddle|...>] [--bars <N>] [--json]
      Calibrate 119-node arbitrage-free SVI+SABR 3D vol surface & multi-leg 1st-3rd order Greeks.

  macro [--symbol <SYM>] [--shock <bps>] [--query <text>] [--bar <idx>] [--json]
      Run Svensson NSS sovereign yield curves, Fed Net Liquidity & Zero-Lookahead Temporal RAG.

  fix [--symbol <SYM>] [--qty <Q>] [--side <buy|sell>] [--enclave <mode>] [--no-cross] [--json]
      Run FIX 4.4 Prime/ECN wire session, FIDO2/TPM2/Secure Enclave attestation & Prop CRO mesh.

  lake [--symbol <SYM>] [--bars <N>] [--events-per-bar <K>] [--json]
      Benchmark `.clake` L3 MBO columnar compression & WGSL `@compute` 3D parameter cube sweep.

  mcp
      Launch line-delimited JSON-RPC 2.0 `stdio` Model Context Protocol (MCP) server (7 tools).

GLOBAL FLAGS:
  -h, --help       Print this help overview
  -V, --version    Print version banner"
    )
}

/// Normalizes `--flag=value` tokens into `["--flag", "value"]` for clean zero-dependency parsing.
fn normalize_args(raw: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(raw.len() + 4);
    for token in raw {
        if let Some(rest) = token.strip_prefix("--") {
            if let Some((k, v)) = rest.split_once('=') {
                out.push(format!("--{k}"));
                out.push(v.to_string());
                continue;
            }
        }
        out.push(token.clone());
    }
    out
}

fn next_val<'a>(args: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str, String> {
    *idx += 1;
    args.get(*idx)
        .map(String::as_str)
        .ok_or_else(|| format!("missing value for `{flag}`"))
}

fn parse_usize(val: &str, flag: &str) -> Result<usize, String> {
    val.parse::<usize>()
        .map_err(|e| format!("invalid integer '{val}' for `{flag}`: {e}"))
}

fn parse_u64(val: &str, flag: &str) -> Result<u64, String> {
    val.parse::<u64>()
        .map_err(|e| format!("invalid integer '{val}' for `{flag}`: {e}"))
}

fn parse_f64(val: &str, flag: &str) -> Result<f64, String> {
    let parsed = val
        .parse::<f64>()
        .map_err(|e| format!("invalid number '{val}' for `{flag}`: {e}"))?;
    if !parsed.is_finite() {
        return Err(format!("value for `{flag}` must be finite"));
    }
    Ok(parsed)
}

/// Pure-Rust zero-dependency CLI parser (`args` excludes `argv[0]`).
pub fn parse_cli_args(raw_args: &[String]) -> Result<CliCommand, String> {
    let args = normalize_args(raw_args);
    if args.is_empty() {
        return Ok(CliCommand::Help);
    }

    match args[0].as_str() {
        "-h" | "--help" | "help" => Ok(CliCommand::Help),
        "-V" | "--version" | "version" => Ok(CliCommand::Version),
        "mcp" => {
            if args.len() > 1 {
                if args[1] == "-h" || args[1] == "--help" {
                    return Ok(CliCommand::Help);
                }
                return Err(format!(
                    "unexpected argument '{}' for `candel mcp`",
                    args[1]
                ));
            }
            Ok(CliCommand::Mcp)
        }
        "wasm" => parse_wasm_subcommand(&args[1..]),
        "backtest" => parse_backtest_subcommand(&args[1..]),
        "alpha" => parse_alpha_subcommand(&args[1..]),
        "exec" => parse_exec_subcommand(&args[1..]),
        "options" => parse_options_subcommand(&args[1..]),
        "macro" => parse_macro_subcommand(&args[1..]),
        "fix" => parse_fix_subcommand(&args[1..]),
        "lake" => parse_lake_subcommand(&args[1..]),
        other => Err(format!(
            "unknown subcommand '{other}'. Run `candel --help` for usage."
        )),
    }
}

fn parse_wasm_subcommand(args: &[String]) -> Result<CliCommand, String> {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        return Ok(CliCommand::Help);
    }

    match args[0].as_str() {
        "init" => {
            let mut name: Option<String> = None;
            let mut dir: Option<PathBuf> = None;
            let mut json = false;
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--dir" => {
                        dir = Some(PathBuf::from(next_val(args, &mut i, "--dir")?));
                    }
                    "--json" => json = true,
                    tok if tok.starts_with('-') => {
                        return Err(format!("unknown flag '{tok}' for `candel wasm init`"));
                    }
                    positional => {
                        if name.is_some() {
                            return Err(format!(
                                "unexpected extra argument '{positional}' for `candel wasm init`"
                            ));
                        }
                        name = Some(positional.to_string());
                    }
                }
                i += 1;
            }
            let plugin_name = name.ok_or_else(|| {
                "usage: `candel wasm init <name> [--dir <target_dir>]`".to_string()
            })?;
            Ok(CliCommand::WasmInit {
                name: plugin_name,
                dir,
                json,
            })
        }
        "verify" => {
            let mut path: Option<PathBuf> = None;
            let mut builtin = false;
            let mut bars = DEFAULT_VERIFY_BARS;
            let mut fuel = DEFAULT_FUEL_LIMIT_PER_BAR;
            let mut json = false;
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--builtin" => builtin = true,
                    "--bars" => {
                        bars = parse_usize(next_val(args, &mut i, "--bars")?, "--bars")?;
                    }
                    "--fuel" => {
                        fuel = parse_u64(next_val(args, &mut i, "--fuel")?, "--fuel")?;
                    }
                    "--json" => json = true,
                    tok if tok.starts_with('-') => {
                        return Err(format!("unknown flag '{tok}' for `candel wasm verify`"));
                    }
                    positional => {
                        if path.is_some() {
                            return Err(format!(
                                "unexpected extra argument '{positional}' for `candel wasm verify`"
                            ));
                        }
                        path = Some(PathBuf::from(positional));
                    }
                }
                i += 1;
            }
            if !builtin && path.is_none() {
                return Err(
                    "usage: `candel wasm verify <path.wasm> [--bars <N>]` or `candel wasm verify --builtin`"
                        .to_string(),
                );
            }
            Ok(CliCommand::WasmVerify {
                path,
                builtin,
                bars,
                fuel,
                json,
            })
        }
        other => Err(format!(
            "unknown `candel wasm` action '{other}' (expected `init` or `verify`)"
        )),
    }
}

fn parse_backtest_subcommand(args: &[String]) -> Result<CliCommand, String> {
    let mut symbol = "NASDAQ:NVDA".to_string();
    let mut script_path: Option<PathBuf> = None;
    let mut pine_path: Option<PathBuf> = None;
    let mut csv_path: Option<PathBuf> = None;
    let mut bars = 500usize;
    let mut json = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return Ok(CliCommand::Help),
            "--symbol" => symbol = next_val(args, &mut i, "--symbol")?.to_string(),
            "--script" => script_path = Some(PathBuf::from(next_val(args, &mut i, "--script")?)),
            "--pine" => pine_path = Some(PathBuf::from(next_val(args, &mut i, "--pine")?)),
            "--csv" => csv_path = Some(PathBuf::from(next_val(args, &mut i, "--csv")?)),
            "--bars" => bars = parse_usize(next_val(args, &mut i, "--bars")?, "--bars")?,
            "--json" => json = true,
            other => return Err(format!("unknown flag '{other}' for `candel backtest`")),
        }
        i += 1;
    }

    if script_path.is_some() && pine_path.is_some() {
        return Err("cannot pass both `--script` and `--pine` simultaneously".to_string());
    }

    Ok(CliCommand::Backtest {
        symbol,
        script_path,
        pine_path,
        csv_path,
        bars,
        json,
    })
}

fn parse_alpha_subcommand(args: &[String]) -> Result<CliCommand, String> {
    let mut symbol = "NASDAQ:NVDA".to_string();
    let mut generations = 4usize;
    let mut bars = 360usize;
    let mut json = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return Ok(CliCommand::Help),
            "--symbol" => symbol = next_val(args, &mut i, "--symbol")?.to_string(),
            "--generations" => {
                generations =
                    parse_usize(next_val(args, &mut i, "--generations")?, "--generations")?;
            }
            "--bars" => bars = parse_usize(next_val(args, &mut i, "--bars")?, "--bars")?,
            "--json" => json = true,
            other => return Err(format!("unknown flag '{other}' for `candel alpha`")),
        }
        i += 1;
    }

    Ok(CliCommand::Alpha {
        symbol,
        generations,
        bars,
        json,
    })
}

fn parse_exec_subcommand(args: &[String]) -> Result<CliCommand, String> {
    let mut symbol = "NASDAQ:NVDA".to_string();
    let mut algo = ExecAlgoKind::AlmgrenChriss;
    let mut side = ExecSide::Buy;
    let mut notional = 250_000.0_f64;
    let mut slices = 16usize;
    let mut urgency = 1.0_f64;
    let mut bars = 180usize;
    let mut json = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return Ok(CliCommand::Help),
            "--symbol" => symbol = next_val(args, &mut i, "--symbol")?.to_string(),
            "--algo" => algo = parse_exec_algo(next_val(args, &mut i, "--algo")?)?,
            "--side" => side = parse_exec_side(next_val(args, &mut i, "--side")?)?,
            "--notional" => {
                notional = parse_f64(next_val(args, &mut i, "--notional")?, "--notional")?;
            }
            "--slices" => slices = parse_usize(next_val(args, &mut i, "--slices")?, "--slices")?,
            "--urgency" => urgency = parse_f64(next_val(args, &mut i, "--urgency")?, "--urgency")?,
            "--bars" => bars = parse_usize(next_val(args, &mut i, "--bars")?, "--bars")?,
            "--json" => json = true,
            other => return Err(format!("unknown flag '{other}' for `candel exec`")),
        }
        i += 1;
    }

    Ok(CliCommand::Exec {
        symbol,
        algo,
        side,
        notional,
        slices,
        urgency,
        bars,
        json,
    })
}

fn parse_options_subcommand(args: &[String]) -> Result<CliCommand, String> {
    let mut symbol = "NASDAQ:NVDA".to_string();
    let mut preset = "iron_condor".to_string();
    let mut bars = 180usize;
    let mut json = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return Ok(CliCommand::Help),
            "--symbol" => symbol = next_val(args, &mut i, "--symbol")?.to_string(),
            "--preset" => preset = next_val(args, &mut i, "--preset")?.to_string(),
            "--bars" => bars = parse_usize(next_val(args, &mut i, "--bars")?, "--bars")?,
            "--json" => json = true,
            other => return Err(format!("unknown flag '{other}' for `candel options`")),
        }
        i += 1;
    }

    Ok(CliCommand::Options {
        symbol,
        preset,
        bars,
        json,
    })
}

fn parse_macro_subcommand(args: &[String]) -> Result<CliCommand, String> {
    let mut symbol = "NASDAQ:NVDA".to_string();
    let mut shock_bps = 0.0_f64;
    let mut query = String::new();
    let mut bar_index: Option<usize> = None;
    let mut bars = 180usize;
    let mut json = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return Ok(CliCommand::Help),
            "--symbol" => symbol = next_val(args, &mut i, "--symbol")?.to_string(),
            "--shock" => shock_bps = parse_f64(next_val(args, &mut i, "--shock")?, "--shock")?,
            "--query" => query = next_val(args, &mut i, "--query")?.to_string(),
            "--bar" => bar_index = Some(parse_usize(next_val(args, &mut i, "--bar")?, "--bar")?),
            "--bars" => bars = parse_usize(next_val(args, &mut i, "--bars")?, "--bars")?,
            "--json" => json = true,
            other => return Err(format!("unknown flag '{other}' for `candel macro`")),
        }
        i += 1;
    }

    Ok(CliCommand::Macro {
        symbol,
        shock_bps,
        query,
        bar_index,
        bars,
        json,
    })
}

fn parse_fix_subcommand(args: &[String]) -> Result<CliCommand, String> {
    let mut symbol = "NASDAQ:NVDA".to_string();
    let mut qty = 500.0_f64;
    let mut side = "buy".to_string();
    let mut enclave = "fido2_yubikey".to_string();
    let mut crossing = true;
    let mut bars = 180usize;
    let mut json = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return Ok(CliCommand::Help),
            "--symbol" => symbol = next_val(args, &mut i, "--symbol")?.to_string(),
            "--qty" => qty = parse_f64(next_val(args, &mut i, "--qty")?, "--qty")?,
            "--side" => side = next_val(args, &mut i, "--side")?.to_string(),
            "--enclave" => enclave = next_val(args, &mut i, "--enclave")?.to_string(),
            "--no-cross" => crossing = false,
            "--bars" => bars = parse_usize(next_val(args, &mut i, "--bars")?, "--bars")?,
            "--json" => json = true,
            other => return Err(format!("unknown flag '{other}' for `candel fix`")),
        }
        i += 1;
    }

    Ok(CliCommand::Fix {
        symbol,
        qty,
        side,
        enclave,
        crossing,
        bars,
        json,
    })
}

fn parse_lake_subcommand(args: &[String]) -> Result<CliCommand, String> {
    let mut symbol = "BINANCE:BTCUSDT".to_string();
    let mut bars = 240usize;
    let mut events_per_bar = 32usize;
    let mut json = false;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return Ok(CliCommand::Help),
            "--symbol" => symbol = next_val(args, &mut i, "--symbol")?.to_string(),
            "--bars" => bars = parse_usize(next_val(args, &mut i, "--bars")?, "--bars")?,
            "--events-per-bar" => {
                events_per_bar = parse_usize(
                    next_val(args, &mut i, "--events-per-bar")?,
                    "--events-per-bar",
                )?;
            }
            "--json" => json = true,
            other => return Err(format!("unknown flag '{other}' for `candel lake`")),
        }
        i += 1;
    }

    Ok(CliCommand::Lake {
        symbol,
        bars,
        events_per_bar,
        json,
    })
}

/// Executes any non-streaming `CliCommand` and returns formatted stdout output.
pub fn execute_cli_command(cmd: CliCommand) -> Result<String, String> {
    match cmd {
        CliCommand::Help => Ok(help_text()),
        CliCommand::Version => Ok(CANDEL_VERSION_BANNER.to_string()),
        CliCommand::WasmInit { name, dir, json } => {
            let rep = scaffold_wasm_plugin(&name, dir.as_deref())?;
            if json {
                serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
            } else {
                Ok(format_wasm_init_text(&rep))
            }
        }
        CliCommand::WasmVerify {
            path,
            builtin,
            bars,
            fuel,
            json,
        } => {
            let rep = verify_wasm_target(path.as_deref(), builtin, bars, fuel)?;
            if json {
                serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
            } else {
                Ok(format_wasm_verify_text(&rep))
            }
        }
        CliCommand::Backtest {
            symbol,
            script_path,
            pine_path,
            csv_path,
            bars,
            json,
        } => {
            let script_source = match script_path {
                Some(p) => Some(
                    fs::read_to_string(&p)
                        .map_err(|e| format!("failed to read script '{}': {e}", p.display()))?,
                ),
                None => None,
            };
            let pine_source = match pine_path {
                Some(p) => Some(fs::read_to_string(&p).map_err(|e| {
                    format!("failed to read Pine v5 script '{}': {e}", p.display())
                })?),
                None => None,
            };
            let rep = run_headless_backtest(&BacktestCliOptions {
                symbol,
                script_source,
                pine_source,
                bars,
                initial_capital: 10_000.0,
                monte_carlo_runs: 500,
                csv_path,
            })?;
            if json {
                serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
            } else {
                Ok(format_backtest_text(&rep))
            }
        }
        CliCommand::Alpha {
            symbol,
            generations,
            bars,
            json,
        } => {
            let rep = run_headless_alpha(&symbol, generations, 25.0, 3.0, bars)?;
            if json {
                serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
            } else {
                Ok(format_alpha_text(&rep))
            }
        }
        CliCommand::Exec {
            symbol,
            algo,
            side,
            notional,
            slices,
            urgency,
            bars,
            json,
        } => {
            let rep =
                run_headless_exec(&symbol, algo, side, notional, slices, urgency, 12.0, bars)?;
            if json {
                serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
            } else {
                Ok(format_exec_text(&rep))
            }
        }
        CliCommand::Options {
            symbol,
            preset,
            bars,
            json,
        } => {
            let rep = run_headless_options(&symbol, &preset, 0.045, bars)?;
            if json {
                serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
            } else {
                Ok(format_options_text(&rep))
            }
        }
        CliCommand::Macro {
            symbol,
            shock_bps,
            query,
            bar_index,
            bars,
            json,
        } => {
            let rep = run_headless_macro(&symbol, shock_bps, bar_index, &query, bars)?;
            if json {
                serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
            } else {
                Ok(format_macro_text(&rep))
            }
        }
        CliCommand::Fix {
            symbol,
            qty,
            side,
            enclave,
            crossing,
            bars,
            json,
        } => {
            let rep = run_headless_fix(
                &symbol,
                &side,
                qty,
                None,
                &enclave,
                crossing,
                "CANDEL_PROP_01",
                "PRIME_ECN_NY4",
                bars,
            )?;
            if json {
                serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
            } else {
                Ok(format_fix_text(&rep))
            }
        }
        CliCommand::Lake {
            symbol,
            bars,
            events_per_bar,
            json,
        } => {
            let rep = run_headless_lake_benchmark(&symbol, bars, events_per_bar, 64)?;
            if json {
                serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())
            } else {
                Ok(format_lake_text(&rep))
            }
        }
        CliCommand::Mcp => {
            mcp_stdio::run_mcp_stdio_loop()?;
            Ok(String::new())
        }
    }
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse_cli_args(&raw_args) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("error: {err}");
            process::exit(2);
        }
    };

    if cmd == CliCommand::Mcp {
        if let Err(err) = mcp_stdio::run_mcp_stdio_loop() {
            eprintln!("candel mcp error: {err}");
            process::exit(1);
        }
        return;
    }

    match execute_cli_command(cmd) {
        Ok(output) => {
            if !output.is_empty() {
                println!("{output}");
            }
        }
        Err(err) => {
            eprintln!("error: {err}");
            process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_script::SAMPLE_PINE_V5_SCRIPT;
    use candel_wasm::build_kalman_filter_wasm;
    use mcp_stdio::handle_mcp_line;
    use serde_json::{json, Value};

    fn args(slice: &[&str]) -> Vec<String> {
        slice.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn cli_version_and_help_banners_match_v6_ga_contract() {
        let ver_cmd = parse_cli_args(&args(&["--version"])).expect("parse --version");
        assert_eq!(ver_cmd, CliCommand::Version);
        let ver_out = execute_cli_command(ver_cmd).expect("exec --version");
        assert_eq!(ver_out, "candel 6.1.0 (AGPL-3.0-or-later · MahanYTT)");

        let help_cmd = parse_cli_args(&args(&["--help"])).expect("parse --help");
        assert_eq!(help_cmd, CliCommand::Help);
        let help_out = execute_cli_command(help_cmd).expect("exec --help");
        assert!(help_out.contains("wasm init"));
        assert!(help_out.contains("wasm verify"));
        assert!(help_out.contains("backtest"));
        assert!(help_out.contains("mcp"));
    }

    #[test]
    fn wasm_init_scaffolds_cdylib_cargo_toml_and_nostd_abi_in_temp_dir() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "candel_cli_wasm_init_{}_{}",
            std::process::id(),
            "my_vwap_band"
        ));
        let _ = fs::remove_dir_all(&tmp_dir);

        let cmd = parse_cli_args(&args(&[
            "wasm",
            "init",
            "My-VWAP-Band",
            "--dir",
            tmp_dir.to_str().unwrap(),
            "--json",
        ]))
        .expect("parse wasm init");

        let json_out = execute_cli_command(cmd).expect("run wasm init");
        let parsed: Value = serde_json::from_str(&json_out).expect("valid wasm init json");
        assert_eq!(parsed["crate_name"], "my_vwap_band");

        let cargo_toml = fs::read_to_string(tmp_dir.join("Cargo.toml")).expect("Cargo.toml exists");
        assert!(cargo_toml.contains(r#"name = "my_vwap_band""#));
        assert!(cargo_toml.contains(r#"crate-type = ["cdylib"]"#));
        assert!(cargo_toml.contains(r#"opt-level = "s""#));
        assert!(cargo_toml.contains("lto = true"));
        assert!(cargo_toml.contains(r#"panic = "abort""#));

        let lib_rs = fs::read_to_string(tmp_dir.join("src/lib.rs")).expect("src/lib.rs exists");
        assert!(lib_rs.contains("#![no_std]"));
        assert!(lib_rs.contains("#[panic_handler]"));
        assert!(lib_rs.contains(
            "pub extern \"C\" fn on_bar(open: f64, high: f64, low: f64, close: f64, _volume: f64) -> f64"
        ));
        assert!(lib_rs.contains("pub extern \"C\" fn reset()"));
        assert!(lib_rs.contains("pub extern \"C\" fn init(period: f64)"));

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn wasm_verify_builtin_and_explicit_file_validate_sandbox_and_fuel() {
        let builtin_cmd = parse_cli_args(&args(&[
            "wasm",
            "verify",
            "--builtin",
            "--bars",
            "120",
            "--json",
        ]))
        .expect("parse wasm verify --builtin");
        let builtin_json = execute_cli_command(builtin_cmd).expect("exec wasm verify --builtin");
        let rep: Value = serde_json::from_str(&builtin_json).expect("parse verify report");
        assert_eq!(rep["all_verified"], true);
        let modules = rep["modules"].as_array().expect("modules array");
        assert_eq!(modules.len(), 3);
        for m in modules {
            assert_eq!(m["magic_header_valid"], true);
            assert_eq!(m["zero_ambient_imports"], true);
            assert_eq!(m["bounded_linear_memory"], true);
            assert_eq!(m["bars_evaluated"], 120);
            assert_eq!(m["finite_output_count"], 120);
            assert!(m["total_fuel_used"].as_u64().unwrap() > 120);
        }

        // Also test explicit `<path.wasm>` file verification
        let tmp_wasm =
            std::env::temp_dir().join(format!("candel_cli_kalman_{}.wasm", std::process::id()));
        fs::write(&tmp_wasm, build_kalman_filter_wasm()).expect("write temp wasm");
        let file_cmd = parse_cli_args(&args(&[
            "wasm",
            "verify",
            tmp_wasm.to_str().unwrap(),
            "--bars=64",
            "--json",
        ]))
        .expect("parse file verify");
        let file_json = execute_cli_command(file_cmd).expect("exec file verify");
        let file_rep: Value = serde_json::from_str(&file_json).expect("valid json");
        assert_eq!(file_rep["mode"], "file");
        assert_eq!(file_rep["all_verified"], true);
        assert_eq!(file_rep["modules"][0]["bars_evaluated"], 64);
        let _ = fs::remove_file(&tmp_wasm);
    }

    #[test]
    fn headless_backtest_cli_runs_default_and_pine_v5_with_monte_carlo_json() {
        let bt_cmd = parse_cli_args(&args(&[
            "backtest",
            "--symbol",
            "BINANCE:BTCUSDT",
            "--bars",
            "260",
            "--json",
        ]))
        .expect("parse backtest");
        let bt_out = execute_cli_command(bt_cmd).expect("run default backtest");
        let bt_val: Value = serde_json::from_str(&bt_out).expect("parse backtest json");
        assert_eq!(bt_val["symbol"], "BINANCE:BTCUSDT");
        assert_eq!(bt_val["bars"], 260);
        assert_eq!(bt_val["script_origin"], "default_ema_cross");
        assert_eq!(bt_val["monte_carlo"]["runs"], 500);
        assert!(bt_val["metrics"]["final_equity"].as_f64().unwrap() > 0.0);

        // Test `--pine <path>` auto-transpilation + backtest
        let pine_file =
            std::env::temp_dir().join(format!("candel_cli_sample_{}.pine", std::process::id()));
        fs::write(&pine_file, SAMPLE_PINE_V5_SCRIPT).expect("write sample pine");
        let pine_cmd = parse_cli_args(&args(&[
            "backtest",
            "--symbol",
            "NASDAQ:NVDA",
            "--pine",
            pine_file.to_str().unwrap(),
            "--bars",
            "240",
            "--json",
        ]))
        .expect("parse pine backtest");
        let pine_out = execute_cli_command(pine_cmd).expect("run pine backtest");
        let pine_val: Value = serde_json::from_str(&pine_out).expect("parse pine json");
        assert_eq!(pine_val["script_origin"], "pine_v5_transpiled");
        assert!(pine_val["transpiled_pine_title"]
            .as_str()
            .unwrap()
            .contains("Pine v5"));
        let _ = fs::remove_file(&pine_file);
    }

    #[test]
    fn headless_alpha_exec_macro_and_fix_cli_commands_emit_verified_json() {
        // 1. Alpha
        let alpha_cmd = parse_cli_args(&args(&[
            "alpha",
            "--symbol",
            "NASDAQ:NVDA",
            "--generations",
            "3",
            "--bars",
            "180",
            "--json",
        ]))
        .expect("parse alpha");
        let alpha_val: Value =
            serde_json::from_str(&execute_cli_command(alpha_cmd).expect("run alpha"))
                .expect("alpha json");
        assert_eq!(alpha_val["symbol"], "NASDAQ:NVDA");
        assert_eq!(alpha_val["pipeline_stages"].as_array().unwrap().len(), 5);
        assert_eq!(alpha_val["factor_exposures"].as_array().unwrap().len(), 6);

        // 2. Exec
        let exec_cmd = parse_cli_args(&args(&[
            "exec",
            "--symbol",
            "BINANCE:BTCUSDT",
            "--algo",
            "vwap",
            "--notional",
            "400000",
            "--json",
        ]))
        .expect("parse exec");
        let exec_val: Value =
            serde_json::from_str(&execute_cli_command(exec_cmd).expect("run exec"))
                .expect("exec json");
        assert_eq!(exec_val["symbol"], "BINANCE:BTCUSDT");
        assert_eq!(exec_val["sor_venues"].as_array().unwrap().len(), 5);

        // 3. Macro
        let macro_cmd = parse_cli_args(&args(&[
            "macro",
            "--symbol",
            "NASDAQ:NVDA",
            "--shock",
            "125",
            "--json",
        ]))
        .expect("parse macro");
        let macro_val: Value =
            serde_json::from_str(&execute_cli_command(macro_cmd).expect("run macro"))
                .expect("macro json");
        assert_eq!(macro_val["yield_curve"].as_array().unwrap().len(), 9);
        assert_eq!(
            macro_val["liquidity"]["macro_regime_bias"],
            "Inversion & Tightening"
        );

        // 4. FIX 4.4
        let fix_cmd = parse_cli_args(&args(&[
            "fix",
            "--symbol",
            "NASDAQ:NVDA",
            "--qty",
            "500",
            "--enclave",
            "tpm2_win_hello",
            "--json",
        ]))
        .expect("parse fix");
        let fix_val: Value = serde_json::from_str(&execute_cli_command(fix_cmd).expect("run fix"))
            .expect("fix json");
        assert_eq!(fix_val["fix_version"], "FIX.4.4");
        assert_eq!(fix_val["enclave"]["verified"], true);
        assert!(fix_val["wire_blotter"].as_array().unwrap().len() >= 6);
    }

    #[test]
    fn mcp_initialize_ping_and_notification_silence_conform_to_jsonrpc2() {
        // Blank line & notifications without `id` MUST return None
        assert!(handle_mcp_line("   ").is_none());
        let notif = json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        })
        .to_string();
        assert!(
            handle_mcp_line(&notif).is_none(),
            "notifications without `id` must emit no stdout frame"
        );

        // `initialize` handshake
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "claude-code", "version": "1.0.0" }
            }
        })
        .to_string();
        let init_raw = handle_mcp_line(&init_req).expect("initialize response");
        assert!(!init_raw.contains('\n'), "response must be single-line");
        let init_val: Value = serde_json::from_str(&init_raw).expect("valid jsonrpc");
        assert_eq!(init_val["jsonrpc"], "2.0");
        assert_eq!(init_val["id"], 1);
        assert_eq!(init_val["result"]["protocolVersion"], "2024-11-05");
        assert!(init_val["result"]["capabilities"]["tools"].is_object());
        assert_eq!(init_val["result"]["serverInfo"]["name"], "candel-mcp");
        assert_eq!(init_val["result"]["serverInfo"]["version"], "6.1.0");

        // `ping`
        let ping_req = json!({"jsonrpc": "2.0", "id": "ping-1", "method": "ping"}).to_string();
        let ping_val: Value =
            serde_json::from_str(&handle_mcp_line(&ping_req).unwrap()).expect("ping json");
        assert_eq!(ping_val["id"], "ping-1");
        assert_eq!(ping_val["result"], json!({}));
    }

    #[test]
    fn mcp_tools_list_exposes_all_seven_typed_institutional_tools() {
        let list_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        })
        .to_string();
        let resp_str = handle_mcp_line(&list_req).expect("tools/list response");
        assert!(!resp_str.contains('\n'));
        let resp: Value = serde_json::from_str(&resp_str).expect("parse tools/list");
        let tools = resp["result"]["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 7);

        let names: Vec<&str> = tools
            .iter()
            .map(|t| t["name"].as_str().expect("tool name"))
            .collect();
        assert_eq!(
            names,
            vec![
                "candel_backtest_strategy",
                "candel_discover_alpha_hmm",
                "candel_simulate_algo_sor",
                "candel_calibrate_options_3d",
                "candel_macro_temporal_rag",
                "candel_fix44_prop_cro",
                "candel_lake_benchmark",
            ]
        );

        for tool in tools {
            assert_eq!(tool["inputSchema"]["type"], "object");
            assert!(tool["inputSchema"]["properties"].is_object());
            assert!(!tool["description"].as_str().unwrap().is_empty());
        }
    }

    #[test]
    fn mcp_tools_call_executes_all_seven_tools_end_to_end() {
        let cases = [
            (
                "candel_backtest_strategy",
                json!({"symbol": "NASDAQ:NVDA", "bars": 200, "monte_carlo_runs": 500}),
                "monte_carlo",
            ),
            (
                "candel_discover_alpha_hmm",
                json!({"symbol": "NASDAQ:NVDA", "generations": 2, "bars": 140}),
                "winning_alpha",
            ),
            (
                "candel_simulate_algo_sor",
                json!({"symbol": "NASDAQ:NVDA", "algo": "almgren_chriss", "target_notional_usd": 200000.0}),
                "tca",
            ),
            (
                "candel_calibrate_options_3d",
                json!({"symbol": "NASDAQ:NVDA", "preset": "iron_condor", "bars": 120}),
                "multileg",
            ),
            (
                "candel_macro_temporal_rag",
                json!({"symbol": "NASDAQ:NVDA", "curve_shock_bps": -50.0, "bars": 120}),
                "temporal_rag",
            ),
            (
                "candel_fix44_prop_cro",
                json!({"symbol": "NASDAQ:NVDA", "order_qty": 500.0, "hardware_enclave_mode": "fido2_yubikey"}),
                "wire_blotter",
            ),
            (
                "candel_lake_benchmark",
                json!({"symbol": "BINANCE:BTCUSDT", "bars": 96, "events_per_bar": 24}),
                "cube_sweep",
            ),
        ];

        for (idx, (tool_name, arguments, expected_key)) in cases.iter().enumerate() {
            let req = json!({
                "jsonrpc": "2.0",
                "id": 100 + idx,
                "method": "tools/call",
                "params": {
                    "name": tool_name,
                    "arguments": arguments
                }
            })
            .to_string();

            let raw_resp = handle_mcp_line(&req).expect("tools/call response");
            assert!(
                !raw_resp.contains('\n'),
                "wire frame for {tool_name} must be single-line JSON"
            );
            let rpc: Value = serde_json::from_str(&raw_resp).expect("valid rpc json");
            assert_eq!(rpc["id"], 100 + idx);
            assert_eq!(rpc["result"]["isError"], false, "tool {tool_name} failed");

            let content = rpc["result"]["content"].as_array().expect("content array");
            assert_eq!(content.len(), 1);
            assert_eq!(content[0]["type"], "text");
            let text_payload = content[0]["text"].as_str().expect("pretty json string");
            let inner: Value =
                serde_json::from_str(text_payload).expect("tool text is pretty JSON");
            assert!(
                inner.get(*expected_key).is_some(),
                "tool {tool_name} missing expected key '{expected_key}'"
            );
            if *tool_name == "candel_calibrate_options_3d" {
                assert_eq!(inner["node_count"], 119);
            }
        }
    }

    #[test]
    fn cli_and_mcp_reject_malformed_inputs_gracefully() {
        assert!(parse_cli_args(&args(&["unknown-cmd"])).is_err());
        assert!(parse_cli_args(&args(&[
            "backtest", "--script", "a.cndl", "--pine", "b.pine"
        ]))
        .is_err());
        assert!(parse_cli_args(&args(&["wasm", "verify"])).is_err());

        let bad_json = handle_mcp_line("{broken_json").expect("parse error response");
        let bad_val: Value = serde_json::from_str(&bad_json).unwrap();
        assert_eq!(bad_val["error"]["code"], -32700);

        let unknown_tool = json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "tools/call",
            "params": { "name": "nonexistent_tool", "arguments": {} }
        })
        .to_string();
        let unk_val: Value =
            serde_json::from_str(&handle_mcp_line(&unknown_tool).unwrap()).unwrap();
        assert_eq!(unk_val["error"]["code"], -32602);
    }
}
