// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! TradingView Pine Script v5 subset-to-Candel Script AST/source transpiler.
//! Translates `//@version=5`, `indicator()`, `strategy()`, `input.*()`, `ta.*()`,
//! `[macdLine, signalLine, histLine] = ta.macd(...)`, `[mid, up, dn] = ta.bb(...)`,
//! `plot()`, `hline()`, `alertcondition()`, `strategy.entry()`, `strategy.close()`,
//! `:=` mutations, and ternary `cond ? a : b` expressions into deterministic Candel Script.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranspiledPine {
    pub title: String,
    pub is_strategy: bool,
    pub candel_source: String,
    pub warnings: Vec<String>,
}

pub const SAMPLE_PINE_V5_SCRIPT: &str = r##"//@version=5
strategy("Pine v5 Institutional Bollinger + RSI Strategy", overlay=true)
len = input.int(20, "BB Length")
mult = input.float(2.0, "BB StdDev")
rsiLen = input.int(14, "RSI Length")

[basis, upper, lower] = ta.bb(close, len, mult)
r = ta.rsi(close, rsiLen)

plot(basis, title="BB Basis", color=color.amber)
plot(upper, title="BB Upper", color=color.aqua)
plot(lower, title="BB Lower", color=color.purple)

longCond = ta.crossover(close, lower) and r < 42
shortCond = ta.crossunder(close, upper) and r > 58

if longCond
    strategy.entry("Long", strategy.long)
if shortCond
    strategy.entry("Short", strategy.short)

alertcondition(longCond, title="BB Reversal Long", message="Pine v5 BB lower band reclaim")
"##;

/// Transpiles a TradingView Pine Script v5 source file into executable Candel Script.
pub fn transpile_pine_v5(pine_source: &str) -> TranspiledPine {
    let mut title = "Imported Pine v5 Script".to_string();
    let mut is_strategy = false;
    let mut warnings = Vec::new();
    let mut out_lines = Vec::new();
    let mut declared: HashSet<String> = HashSet::new();

    out_lines.push("// Auto-transpiled from TradingView Pine Script v5 by Candel".to_string());

    let raw_lines: Vec<&str> = pine_source.lines().collect();
    let mut indent_stack: Vec<usize> = Vec::new();

    for (line_no, raw_line) in raw_lines.iter().enumerate() {
        let trimmed_end = raw_line.trim_end();
        let trimmed = trimmed_end.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("//") {
            if !trimmed.starts_with("//@version") {
                out_lines.push(trimmed.to_string());
            }
            continue;
        }

        // Close any indented Python/Pine blocks whose indentation decreased
        let leading_spaces = raw_line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .fold(0usize, |acc, c| acc + if c == '\t' { 4 } else { 1 });

        while let Some(&block_indent) = indent_stack.last() {
            if leading_spaces <= block_indent {
                indent_stack.pop();
                out_lines.push("}".to_string());
            } else {
                break;
            }
        }

        // Strip trailing inline comments outside string literals
        let clean = strip_inline_comment(trimmed);
        if clean.is_empty() {
            continue;
        }

        // 1. Metadata headers: indicator("...") / strategy("...") / study("...")
        if clean.starts_with("indicator(")
            || clean.starts_with("strategy(")
            || clean.starts_with("study(")
        {
            is_strategy = clean.starts_with("strategy(");
            if let Some(extracted) = extract_first_quoted_string(&clean) {
                title = extracted;
            }
            out_lines.push(format!(
                "// {}: {}",
                if is_strategy { "Strategy" } else { "Indicator" },
                title
            ));
            continue;
        }

        // 2. Tuple destructuring: `[basis, upper, lower] = ta.bb(src, len, mult)` or `[m, s, h] = ta.macd(src, f, sl, sig)`
        if clean.starts_with('[') {
            if let Some(eq_pos) = clean.find('=') {
                let lhs = clean[..eq_pos].trim().trim_matches(['[', ']']);
                let rhs = clean[(eq_pos + 1)..].trim();
                let vars: Vec<&str> = lhs.split(',').map(|s| s.trim()).collect();

                if rhs.starts_with("ta.bb(") && vars.len() == 3 {
                    let args = extract_call_args(rhs);
                    let src = args
                        .first()
                        .map(|s| rewrite_pine_expr(s))
                        .unwrap_or_else(|| "close".into());
                    let len = args
                        .get(1)
                        .map(|s| rewrite_pine_expr(s))
                        .unwrap_or_else(|| "20".into());
                    let mult = args
                        .get(2)
                        .map(|s| rewrite_pine_expr(s))
                        .unwrap_or_else(|| "2.0".into());
                    out_lines.push(format!("let {} = sma({}, {})", vars[0], src, len));
                    out_lines.push(format!(
                        "let {} = bb_upper({}, {}, {})",
                        vars[1], src, len, mult
                    ));
                    out_lines.push(format!(
                        "let {} = bb_lower({}, {}, {})",
                        vars[2], src, len, mult
                    ));
                    for v in vars {
                        declared.insert(v.to_string());
                    }
                    continue;
                } else if rhs.starts_with("ta.macd(") && vars.len() == 3 {
                    let args = extract_call_args(rhs);
                    let src = args
                        .first()
                        .map(|s| rewrite_pine_expr(s))
                        .unwrap_or_else(|| "close".into());
                    let fast = args
                        .get(1)
                        .map(|s| rewrite_pine_expr(s))
                        .unwrap_or_else(|| "12".into());
                    let slow = args
                        .get(2)
                        .map(|s| rewrite_pine_expr(s))
                        .unwrap_or_else(|| "26".into());
                    let _sig = args
                        .get(3)
                        .map(|s| rewrite_pine_expr(s))
                        .unwrap_or_else(|| "9".into());
                    out_lines.push(format!(
                        "let {} = ema({}, {}) - ema({}, {})",
                        vars[0], src, fast, src, slow
                    ));
                    out_lines.push(format!("let {} = ema({}, {})", vars[1], vars[0], _sig));
                    out_lines.push(format!("let {} = {} - {}", vars[2], vars[0], vars[1]));
                    for v in vars {
                        declared.insert(v.to_string());
                    }
                    continue;
                } else {
                    warnings.push(format!(
                        "Line {}: unsupported tuple assignment `{}` skipped",
                        line_no + 1,
                        clean
                    ));
                    continue;
                }
            }
        }

        // 3. `if <cond>` indented block -> Candel `if <cond> {`
        if let Some(cond_raw) = clean.strip_prefix("if ") {
            let cond = rewrite_pine_expr(cond_raw.trim());
            out_lines.push(format!("if {cond} {{"));
            indent_stack.push(leading_spaces);
            continue;
        }

        // 4. `strategy.entry(...)` / `strategy.close(...)` / `strategy.exit(...)`
        if clean.starts_with("strategy.entry(") {
            let args = extract_call_args(&clean);
            let id_label = args
                .first()
                .and_then(|s| extract_first_quoted_string(s))
                .unwrap_or_else(|| "Pine Entry".into());
            let dir_arg = args.get(1).map(|s| s.as_str()).unwrap_or("strategy.long");
            let is_short = dir_arg.contains("short");
            let when_cond = find_named_arg(&args, "when")
                .map(|w| rewrite_pine_expr(&w))
                .unwrap_or_else(|| "true".into());
            let fn_name = if is_short {
                "signal_short"
            } else {
                "signal_long"
            };
            out_lines.push(format!("{fn_name}({when_cond}, \"{id_label}\")"));
            continue;
        }

        if clean.starts_with("strategy.close(") || clean.starts_with("strategy.close_all(") {
            let args = extract_call_args(&clean);
            let when_cond = find_named_arg(&args, "when")
                .map(|w| rewrite_pine_expr(&w))
                .unwrap_or_else(|| "true".into());
            out_lines.push(format!("signal_exit({when_cond}, \"Pine Strategy Exit\")"));
            continue;
        }

        // 5. `plot(...)` / `hline(...)` / `alertcondition(...)` / `alert(...)`
        if clean.starts_with("plot(") {
            let args = extract_call_args(&clean);
            if !args.is_empty() {
                let series_expr = rewrite_pine_expr(&args[0]);
                let label = find_named_arg(&args, "title")
                    .or_else(|| args.get(1).cloned().filter(|a| a.contains('"')))
                    .and_then(|s| extract_first_quoted_string(&s))
                    .unwrap_or_else(|| args[0].trim().to_string());
                let color_raw = find_named_arg(&args, "color")
                    .or_else(|| args.get(2).cloned())
                    .unwrap_or_else(|| "color.aqua".into());
                let hex = map_pine_color(&color_raw);
                out_lines.push(format!("plot({series_expr}, \"{label}\", \"{hex}\")"));
            }
            continue;
        }

        if clean.starts_with("hline(") {
            let args = extract_call_args(&clean);
            if !args.is_empty() {
                let level_expr = rewrite_pine_expr(&args[0]);
                let label = find_named_arg(&args, "title")
                    .or_else(|| args.get(1).cloned())
                    .and_then(|s| extract_first_quoted_string(&s))
                    .unwrap_or_else(|| format!("Level {}", args[0].trim()));
                let color_raw =
                    find_named_arg(&args, "color").unwrap_or_else(|| "color.gray".into());
                let hex = map_pine_color(&color_raw);
                out_lines.push(format!("hline({level_expr}, \"{label}\", \"{hex}\")"));
            }
            continue;
        }

        if clean.starts_with("alertcondition(") {
            let args = extract_call_args(&clean);
            if !args.is_empty() {
                let cond_expr = rewrite_pine_expr(&args[0]);
                let msg = find_named_arg(&args, "message")
                    .or_else(|| find_named_arg(&args, "title"))
                    .or_else(|| args.get(1).cloned())
                    .and_then(|s| extract_first_quoted_string(&s))
                    .unwrap_or_else(|| "Pine v5 Alert Triggered".into());
                out_lines.push(format!("alert({cond_expr}, \"{msg}\")"));
            }
            continue;
        }

        // 6. Variable declarations & mutations (`var float x = ...`, `x := ...`, `x = ...`)
        if let Some((lhs_raw, rhs_raw, is_reassign)) = split_assignment(&clean) {
            let var_name = strip_pine_type_keywords(lhs_raw);
            let rhs_rewritten = rewrite_pine_expr(rhs_raw);
            if is_reassign || declared.contains(&var_name) {
                out_lines.push(format!("{var_name} = {rhs_rewritten}"));
            } else {
                declared.insert(var_name.clone());
                out_lines.push(format!("let {var_name} = {rhs_rewritten}"));
            }
            continue;
        }

        // Fallback statement expression
        out_lines.push(rewrite_pine_expr(&clean));
    }

    while indent_stack.pop().is_some() {
        out_lines.push("}".to_string());
    }

    TranspiledPine {
        title,
        is_strategy,
        candel_source: out_lines.join("\n"),
        warnings,
    }
}

fn strip_inline_comment(line: &str) -> String {
    let mut in_str = false;
    let chars: Vec<char> = line.chars().collect();
    for i in 0..chars.len() {
        if chars[i] == '"' || chars[i] == '\'' {
            in_str = !in_str;
        } else if !in_str && i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '/' {
            return line[..line
                .char_indices()
                .nth(i)
                .map(|(b, _)| b)
                .unwrap_or(line.len())]
                .trim()
                .to_string();
        }
    }
    line.trim().to_string()
}

fn split_assignment(s: &str) -> Option<(&str, &str, bool)> {
    if let Some(pos) = s.find(":=") {
        return Some((s[..pos].trim(), s[(pos + 2)..].trim(), true));
    }
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    for i in 0..bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            in_str = !in_str;
        } else if !in_str {
            if b == b'(' || b == b'[' {
                depth += 1;
            } else if b == b')' || b == b']' {
                depth -= 1;
            } else if b == b'=' && depth == 0 {
                let prev = if i > 0 { bytes[i - 1] } else { 0 };
                let next = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
                if prev != b'!' && prev != b'<' && prev != b'>' && prev != b'=' && next != b'=' {
                    return Some((s[..i].trim(), s[(i + 1)..].trim(), false));
                }
            }
        }
    }
    None
}

fn strip_pine_type_keywords(lhs: &str) -> String {
    lhs.split_whitespace()
        .rfind(|tok| {
            !matches!(
                *tok,
                "var" | "varip" | "float" | "int" | "bool" | "string" | "series" | "simple"
            )
        })
        .unwrap_or(lhs)
        .to_string()
}

fn extract_first_quoted_string(s: &str) -> Option<String> {
    for quote in ['"', '\''] {
        if let Some(start) = s.find(quote) {
            let rest = &s[(start + 1)..];
            if let Some(end) = rest.find(quote) {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
}

fn extract_call_args(call: &str) -> Vec<String> {
    let Some(open) = call.find('(') else {
        return Vec::new();
    };
    let Some(close) = call.rfind(')') else {
        return Vec::new();
    };
    if close <= open {
        return Vec::new();
    }
    let inner = &call[(open + 1)..close];
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut in_str = false;
    for ch in inner.chars() {
        if ch == '"' || ch == '\'' {
            in_str = !in_str;
            cur.push(ch);
        } else if !in_str && (ch == '(' || ch == '[') {
            depth += 1;
            cur.push(ch);
        } else if !in_str && (ch == ')' || ch == ']') {
            depth -= 1;
            cur.push(ch);
        } else if !in_str && depth == 0 && ch == ',' {
            args.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if !cur.trim().is_empty() {
        args.push(cur.trim().to_string());
    }
    args
}

fn find_named_arg(args: &[String], key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    for a in args {
        let compact = a.replace(" =", "=").replace("= ", "=");
        if let Some(rest) = compact.strip_prefix(&prefix) {
            return Some(rest.trim().to_string());
        }
    }
    None
}

fn map_pine_color(raw: &str) -> String {
    if let Some(hex_pos) = raw.find('#') {
        let hex: String = raw[hex_pos..]
            .chars()
            .take_while(|c| *c == '#' || c.is_ascii_hexdigit())
            .collect();
        if hex.len() >= 7 {
            return hex[..7].to_string();
        }
    }
    let low = raw.to_lowercase();
    if low.contains("aqua") || low.contains("cyan") {
        "#06b6d4".into()
    } else if low.contains("orange") || low.contains("amber") || low.contains("yellow") {
        "#f59e0b".into()
    } else if low.contains("green") || low.contains("lime") || low.contains("teal") {
        "#14b897".into()
    } else if low.contains("red") || low.contains("maroon") || low.contains("fuchsia") {
        "#f43f5e".into()
    } else if low.contains("purple") || low.contains("violet") {
        "#a78bfa".into()
    } else if low.contains("blue") {
        "#38bdf8".into()
    } else if low.contains("gray") || low.contains("silver") {
        "#64748b".into()
    } else {
        "#b4c5ff".into()
    }
}

fn rewrite_pine_expr(expr: &str) -> String {
    let trimmed = expr.trim();

    // Unwrap `input.int(20, ...)` / `input.float(2.0, ...)` / `input.source(close, ...)` / `input(14, ...)`
    for prefix in [
        "input.int(",
        "input.float(",
        "input.bool(",
        "input.source(",
        "input(",
    ] {
        if trimmed.starts_with(prefix) && trimmed.ends_with(')') {
            let args = extract_call_args(trimmed);
            if let Some(defval) = find_named_arg(&args, "defval").or_else(|| args.first().cloned())
            {
                return rewrite_pine_expr(&defval);
            }
        }
    }

    // Rewrite ternary `cond ? a : b` -> `iff(cond, a, b)`
    if let Some((cond, t_branch, f_branch)) = split_top_level_ternary(trimmed) {
        return format!(
            "iff({}, {}, {})",
            rewrite_pine_expr(cond),
            rewrite_pine_expr(t_branch),
            rewrite_pine_expr(f_branch)
        );
    }

    // Namespace mappings (`ta.*`, `math.*`)
    let mut s = trimmed
        .replace("ta.ema(", "ema(")
        .replace("ta.sma(", "sma(")
        .replace("ta.wma(", "wma(")
        .replace("ta.rma(", "ema(")
        .replace("ta.rsi(", "rsi(")
        .replace("ta.atr(", "atr(")
        .replace("ta.stdev(", "stdev(")
        .replace("ta.vwap", "vwap()")
        .replace("ta.highest(", "highest(")
        .replace("ta.lowest(", "lowest(")
        .replace("ta.crossover(", "crossover(")
        .replace("ta.crossunder(", "crossunder(")
        .replace("math.abs(", "abs(")
        .replace("math.min(", "min(")
        .replace("math.max(", "max(");

    if s.contains('\'') {
        s = s.replace('\'', "\"");
    }
    s
}

fn split_top_level_ternary(s: &str) -> Option<(&str, &str, &str)> {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut q_idx = None;
    let mut c_idx = None;
    for (i, ch) in s.char_indices() {
        if ch == '"' || ch == '\'' {
            in_str = !in_str;
        } else if !in_str {
            if ch == '(' || ch == '[' {
                depth += 1;
            } else if ch == ')' || ch == ']' {
                depth -= 1;
            } else if depth == 0 && ch == '?' && q_idx.is_none() {
                q_idx = Some(i);
            } else if depth == 0 && ch == ':' && q_idx.is_some() && c_idx.is_none() {
                c_idx = Some(i);
                break;
            }
        }
    }
    let (q, c) = (q_idx?, c_idx?);
    Some((&s[..q], &s[(q + 1)..c], &s[(c + 1)..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{SandboxLimits, ScriptEngine};
    use candel_core::generate_synthetic_candles;

    #[test]
    fn transpiles_and_executes_pine_v5_strategy_end_to_end() {
        let transpiled = transpile_pine_v5(SAMPLE_PINE_V5_SCRIPT);
        assert!(transpiled.is_strategy);
        assert!(transpiled.candel_source.contains("bb_upper("));
        assert!(transpiled.candel_source.contains("signal_long("));

        let bars = generate_synthetic_candles(120, 150.0, 900);
        let engine = ScriptEngine::new(SandboxLimits::default());
        let output = engine
            .run(&transpiled.candel_source, &bars)
            .expect("transpiled Pine v5 must run cleanly in ScriptEngine");
        assert_eq!(output.plots.len(), 3);
        assert_eq!(output.bars_evaluated, 120);
    }
}
