// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::lexer::tokenize;
use crate::parser::{parse, BinaryOp, Expr, Stmt, UnaryOp};
use candel_core::Candle;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

/// Default EMA 9/21 crossover strategy preloaded in the terminal and tests.
pub const DEFAULT_EMA_CROSS_SCRIPT: &str = r##"// Candel EMA 9/21 Momentum Strategy
let fast = ema(close, 9)
let slow = ema(close, 21)
let trend_rsi = rsi(close, 14)

plot(fast, "EMA 9", "#06b6d4")
plot(slow, "EMA 21", "#f59e0b")

let go_long = crossover(fast, slow) and trend_rsi > 45
let go_short = crossunder(fast, slow) and trend_rsi < 55

signal_long(go_long, "EMA 9 crossed above EMA 21")
signal_short(go_short, "EMA 9 crossed below EMA 21")
alert(go_long, "Bullish EMA 9/21 crossover")
"##;

#[derive(Debug, Error)]
pub enum ScriptError {
    #[error("syntax error on line {line}: {message}")]
    Syntax { line: usize, message: String },
    #[error("runtime error: {0}")]
    Runtime(String),
    #[error("sandbox CPU fuel exhausted (limit: {limit})")]
    FuelExhausted { limit: u64 },
    #[error("sandbox limit exceeded: {0}")]
    LimitExceeded(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxLimits {
    pub max_fuel: u64,
    pub max_variables: usize,
    pub max_plots: usize,
}

impl Default for SandboxLimits {
    fn default() -> Self {
        Self {
            max_fuel: 2_000_000,
            max_variables: 64,
            max_plots: 16,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalSide {
    Long,
    Short,
    Exit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeSignal {
    pub bar_index: usize,
    pub timestamp_ns: i64,
    pub side: SignalSide,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptAlert {
    pub bar_index: usize,
    pub timestamp_ns: i64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptPlot {
    pub name: String,
    pub color: String,
    pub values: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptOutput {
    pub plots: Vec<ScriptPlot>,
    pub signals: Vec<TradeSignal>,
    pub alerts: Vec<ScriptAlert>,
    pub fuel_used: u64,
    pub bars_evaluated: usize,
}

#[derive(Debug, Clone)]
enum Value {
    Num(f64),
    Bool(bool),
    Str(String),
    Na,
}

impl Value {
    fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Num(v) if v.is_finite() => Some(*v),
            _ => None,
        }
    }

    fn as_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Num(v) => *v != 0.0 && v.is_finite(),
            Value::Str(s) => !s.is_empty(),
            Value::Na => false,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

/// Deterministic, fuel-metered script evaluator.
pub struct ScriptEngine {
    limits: SandboxLimits,
}

impl ScriptEngine {
    pub fn new(limits: SandboxLimits) -> Self {
        Self { limits }
    }

    pub fn run(&self, source: &str, candles: &[Candle]) -> Result<ScriptOutput, ScriptError> {
        let tokens = tokenize(source)?;
        let program = parse(&tokens)?;

        let n = candles.len();
        let mut ctx = EvalContext {
            candles,
            limits: &self.limits,
            fuel_used: 0,
            bar_idx: 0,
            vars: HashMap::new(),
            ema_state: HashMap::new(),
            rsi_state: HashMap::new(),
            atr_state: HashMap::new(),
            plots: Vec::new(),
            plot_index: HashMap::new(),
            signals: Vec::new(),
            alerts: Vec::new(),
        };

        for idx in 0..n {
            ctx.bar_idx = idx;
            for stmt in &program.statements {
                ctx.exec_stmt(stmt)?;
            }
        }

        Ok(ScriptOutput {
            plots: ctx.plots,
            signals: ctx.signals,
            alerts: ctx.alerts,
            fuel_used: ctx.fuel_used,
            bars_evaluated: n,
        })
    }
}

struct RsiState {
    prev_val: Option<f64>,
    avg_gain: f64,
    avg_loss: f64,
    count: usize,
}

struct AtrState {
    prev_atr: Option<f64>,
    sum_tr: f64,
    count: usize,
}

struct EvalContext<'a> {
    candles: &'a [Candle],
    limits: &'a SandboxLimits,
    fuel_used: u64,
    bar_idx: usize,
    vars: HashMap<String, Vec<Value>>,
    ema_state: HashMap<(String, usize), f64>,
    rsi_state: HashMap<(String, usize), RsiState>,
    atr_state: HashMap<usize, AtrState>,
    plots: Vec<ScriptPlot>,
    plot_index: HashMap<String, usize>,
    signals: Vec<TradeSignal>,
    alerts: Vec<ScriptAlert>,
}

impl<'a> EvalContext<'a> {
    fn consume_fuel(&mut self, amount: u64) -> Result<(), ScriptError> {
        self.fuel_used = self.fuel_used.saturating_add(amount);
        if self.fuel_used > self.limits.max_fuel {
            return Err(ScriptError::FuelExhausted {
                limit: self.limits.max_fuel,
            });
        }
        Ok(())
    }

    fn exec_stmt(&mut self, stmt: &Stmt) -> Result<(), ScriptError> {
        self.consume_fuel(1)?;
        match stmt {
            Stmt::Let { name, expr } => {
                if !self.vars.contains_key(name) && self.vars.len() >= self.limits.max_variables {
                    return Err(ScriptError::LimitExceeded(format!(
                        "maximum variable count ({}) exceeded",
                        self.limits.max_variables
                    )));
                }
                let val = self.eval_expr(expr, self.bar_idx)?;
                let entry = self
                    .vars
                    .entry(name.clone())
                    .or_insert_with(|| vec![Value::Na; self.candles.len()]);
                entry[self.bar_idx] = val;
                Ok(())
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
            } => {
                let c = self.eval_expr(cond, self.bar_idx)?.as_bool();
                let branch = if c { then_body } else { else_body };
                for s in branch {
                    self.exec_stmt(s)?;
                }
                Ok(())
            }
            Stmt::Expr(expr) => {
                let _ = self.eval_expr(expr, self.bar_idx)?;
                Ok(())
            }
        }
    }

    fn eval_series_at(&mut self, expr: &Expr, idx: usize) -> Result<Option<f64>, ScriptError> {
        Ok(self.eval_expr(expr, idx)?.as_f64())
    }

    fn eval_expr(&mut self, expr: &Expr, idx: usize) -> Result<Value, ScriptError> {
        self.consume_fuel(1)?;
        match expr {
            Expr::Number(n) => Ok(Value::Num(*n)),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Str(s) => Ok(Value::Str(s.clone())),
            Expr::Ident(name) => Ok(self.lookup_ident(name, idx)),
            Expr::Index { target, offset } => {
                let off_val = self.eval_expr(offset, idx)?.as_f64().unwrap_or(0.0);
                if off_val < 0.0 {
                    return Err(ScriptError::Runtime(
                        "negative lookback index is forbidden (no lookahead)".into(),
                    ));
                }
                let off = off_val.floor() as usize;
                if off > idx {
                    return Ok(Value::Na);
                }
                self.eval_expr(target, idx - off)
            }
            Expr::Unary { op, expr } => {
                let v = self.eval_expr(expr, idx)?;
                match op {
                    UnaryOp::Neg => Ok(v.as_f64().map(|x| Value::Num(-x)).unwrap_or(Value::Na)),
                    UnaryOp::Not => Ok(Value::Bool(!v.as_bool())),
                }
            }
            Expr::Binary { op, left, right } => {
                let l = self.eval_expr(left, idx)?;
                let r = self.eval_expr(right, idx)?;
                match op {
                    BinaryOp::And => Ok(Value::Bool(l.as_bool() && r.as_bool())),
                    BinaryOp::Or => Ok(Value::Bool(l.as_bool() || r.as_bool())),
                    _ => {
                        let (Some(a), Some(b)) = (l.as_f64(), r.as_f64()) else {
                            return Ok(match op {
                                BinaryOp::Eq
                                | BinaryOp::Ne
                                | BinaryOp::Gt
                                | BinaryOp::Lt
                                | BinaryOp::Ge
                                | BinaryOp::Le => Value::Bool(false),
                                _ => Value::Na,
                            });
                        };
                        Ok(match op {
                            BinaryOp::Add => Value::Num(a + b),
                            BinaryOp::Sub => Value::Num(a - b),
                            BinaryOp::Mul => Value::Num(a * b),
                            BinaryOp::Div => {
                                if b.abs() < 1e-12 {
                                    Value::Na
                                } else {
                                    Value::Num(a / b)
                                }
                            }
                            BinaryOp::Gt => Value::Bool(a > b),
                            BinaryOp::Lt => Value::Bool(a < b),
                            BinaryOp::Ge => Value::Bool(a >= b),
                            BinaryOp::Le => Value::Bool(a <= b),
                            BinaryOp::Eq => Value::Bool((a - b).abs() < 1e-9),
                            BinaryOp::Ne => Value::Bool((a - b).abs() >= 1e-9),
                            BinaryOp::And | BinaryOp::Or => unreachable!(),
                        })
                    }
                }
            }
            Expr::Call { name, args } => self.eval_call(name, args, idx),
        }
    }

    fn lookup_ident(&self, name: &str, idx: usize) -> Value {
        let c = &self.candles[idx];
        match name {
            "open" => Value::Num(c.open.to_f64()),
            "high" => Value::Num(c.high.to_f64()),
            "low" => Value::Num(c.low.to_f64()),
            "close" => Value::Num(c.close.to_f64()),
            "volume" => Value::Num(c.volume.to_f64()),
            "hl2" => Value::Num((c.high.to_f64() + c.low.to_f64()) * 0.5),
            "hlc3" => Value::Num((c.high.to_f64() + c.low.to_f64() + c.close.to_f64()) / 3.0),
            "bar_index" => Value::Num(idx as f64),
            "na" => Value::Na,
            _ => self
                .vars
                .get(name)
                .and_then(|series| series.get(idx))
                .cloned()
                .unwrap_or(Value::Na),
        }
    }

    fn expr_key(expr: &Expr) -> String {
        match expr {
            Expr::Ident(s) => s.clone(),
            _ => format!("{expr:?}"),
        }
    }

    fn eval_call(&mut self, name: &str, args: &[Expr], idx: usize) -> Result<Value, ScriptError> {
        match name {
            "sma" => {
                if args.len() != 2 {
                    return Err(ScriptError::Runtime("sma(src, len) expects 2 args".into()));
                }
                let len = self
                    .eval_expr(&args[1], idx)?
                    .as_f64()
                    .unwrap_or(0.0)
                    .floor() as usize;
                if len == 0 || idx + 1 < len {
                    return Ok(Value::Na);
                }
                let mut sum = 0.0;
                for j in (idx + 1 - len)..=idx {
                    let Some(v) = self.eval_series_at(&args[0], j)? else {
                        return Ok(Value::Na);
                    };
                    sum += v;
                }
                Ok(Value::Num(sum / len as f64))
            }
            "ema" => {
                if args.len() != 2 {
                    return Err(ScriptError::Runtime("ema(src, len) expects 2 args".into()));
                }
                let len = self
                    .eval_expr(&args[1], idx)?
                    .as_f64()
                    .unwrap_or(0.0)
                    .floor() as usize;
                if len == 0 {
                    return Ok(Value::Na);
                }
                let Some(val) = self.eval_series_at(&args[0], idx)? else {
                    return Ok(Value::Na);
                };
                let key = (Self::expr_key(&args[0]), len);
                let k = 2.0 / (len as f64 + 1.0);
                let next = match self.ema_state.get(&key).copied() {
                    Some(prev) => val * k + prev * (1.0 - k),
                    None => val,
                };
                self.ema_state.insert(key, next);
                Ok(Value::Num(next))
            }
            "rsi" => {
                if args.len() != 2 {
                    return Err(ScriptError::Runtime("rsi(src, len) expects 2 args".into()));
                }
                let len = self
                    .eval_expr(&args[1], idx)?
                    .as_f64()
                    .unwrap_or(0.0)
                    .floor() as usize;
                if len == 0 {
                    return Ok(Value::Na);
                }
                let Some(val) = self.eval_series_at(&args[0], idx)? else {
                    return Ok(Value::Na);
                };
                let key = (Self::expr_key(&args[0]), len);
                let st = self.rsi_state.entry(key).or_insert(RsiState {
                    prev_val: None,
                    avg_gain: 0.0,
                    avg_loss: 0.0,
                    count: 0,
                });
                let result = if let Some(prev) = st.prev_val {
                    let diff = val - prev;
                    let gain = diff.max(0.0);
                    let loss = (-diff).max(0.0);
                    st.count += 1;
                    if st.count <= len {
                        st.avg_gain += gain / len as f64;
                        st.avg_loss += loss / len as f64;
                    } else {
                        st.avg_gain = (st.avg_gain * (len as f64 - 1.0) + gain) / len as f64;
                        st.avg_loss = (st.avg_loss * (len as f64 - 1.0) + loss) / len as f64;
                    }
                    if st.count >= len {
                        if st.avg_loss < 1e-12 {
                            Value::Num(100.0)
                        } else {
                            let rs = st.avg_gain / st.avg_loss;
                            Value::Num(100.0 - (100.0 / (1.0 + rs)))
                        }
                    } else {
                        Value::Na
                    }
                } else {
                    Value::Na
                };
                st.prev_val = Some(val);
                Ok(result)
            }
            "atr" => {
                if args.len() != 1 {
                    return Err(ScriptError::Runtime("atr(len) expects 1 arg".into()));
                }
                let len = self
                    .eval_expr(&args[0], idx)?
                    .as_f64()
                    .unwrap_or(0.0)
                    .floor() as usize;
                if len == 0 {
                    return Ok(Value::Na);
                }
                let c = &self.candles[idx];
                let tr = if idx == 0 {
                    c.high.to_f64() - c.low.to_f64()
                } else {
                    let pc = self.candles[idx - 1].close.to_f64();
                    (c.high.to_f64() - c.low.to_f64())
                        .max((c.high.to_f64() - pc).abs())
                        .max((c.low.to_f64() - pc).abs())
                };
                let st = self.atr_state.entry(len).or_insert(AtrState {
                    prev_atr: None,
                    sum_tr: 0.0,
                    count: 0,
                });
                st.count += 1;
                let out = match st.prev_atr {
                    Some(prev) => {
                        let next = (prev * (len as f64 - 1.0) + tr) / len as f64;
                        st.prev_atr = Some(next);
                        Value::Num(next)
                    }
                    None => {
                        st.sum_tr += tr;
                        if st.count >= len {
                            let first = st.sum_tr / len as f64;
                            st.prev_atr = Some(first);
                            Value::Num(first)
                        } else {
                            Value::Na
                        }
                    }
                };
                Ok(out)
            }
            "highest" | "lowest" => {
                if args.len() != 2 {
                    return Err(ScriptError::Runtime(format!(
                        "{name}(src, len) expects 2 args"
                    )));
                }
                let len = self
                    .eval_expr(&args[1], idx)?
                    .as_f64()
                    .unwrap_or(0.0)
                    .floor() as usize;
                if len == 0 || idx + 1 < len {
                    return Ok(Value::Na);
                }
                let mut acc: Option<f64> = None;
                for j in (idx + 1 - len)..=idx {
                    if let Some(v) = self.eval_series_at(&args[0], j)? {
                        acc = Some(match acc {
                            Some(cur) if name == "highest" => cur.max(v),
                            Some(cur) => cur.min(v),
                            None => v,
                        });
                    }
                }
                Ok(acc.map(Value::Num).unwrap_or(Value::Na))
            }
            "crossover" | "crossunder" => {
                if args.len() != 2 {
                    return Err(ScriptError::Runtime(format!("{name}(a, b) expects 2 args")));
                }
                if idx == 0 {
                    return Ok(Value::Bool(false));
                }
                let a_now = self.eval_series_at(&args[0], idx)?;
                let b_now = self.eval_series_at(&args[1], idx)?;
                let a_prev = self.eval_series_at(&args[0], idx - 1)?;
                let b_prev = self.eval_series_at(&args[1], idx - 1)?;
                let crossed = match (a_prev, b_prev, a_now, b_now) {
                    (Some(ap), Some(bp), Some(an), Some(bn)) => {
                        if name == "crossover" {
                            ap <= bp && an > bn
                        } else {
                            ap >= bp && an < bn
                        }
                    }
                    _ => false,
                };
                Ok(Value::Bool(crossed))
            }
            "abs" => {
                if args.len() != 1 {
                    return Err(ScriptError::Runtime("abs(x) expects 1 arg".into()));
                }
                Ok(self
                    .eval_series_at(&args[0], idx)?
                    .map(|x| Value::Num(x.abs()))
                    .unwrap_or(Value::Na))
            }
            "min" | "max" => {
                if args.len() != 2 {
                    return Err(ScriptError::Runtime(format!("{name}(a, b) expects 2 args")));
                }
                let a = self.eval_series_at(&args[0], idx)?;
                let b = self.eval_series_at(&args[1], idx)?;
                Ok(match (a, b) {
                    (Some(x), Some(y)) => {
                        Value::Num(if name == "min" { x.min(y) } else { x.max(y) })
                    }
                    _ => Value::Na,
                })
            }
            "nz" => {
                if args.is_empty() || args.len() > 2 {
                    return Err(ScriptError::Runtime(
                        "nz(x, [replacement]) expects 1-2 args".into(),
                    ));
                }
                let v = self.eval_series_at(&args[0], idx)?;
                let fallback = if args.len() == 2 {
                    self.eval_series_at(&args[1], idx)?.unwrap_or(0.0)
                } else {
                    0.0
                };
                Ok(Value::Num(v.unwrap_or(fallback)))
            }
            "wma" => {
                if args.len() != 2 {
                    return Err(ScriptError::Runtime("wma(src, len) expects 2 args".into()));
                }
                let len = self
                    .eval_expr(&args[1], idx)?
                    .as_f64()
                    .unwrap_or(0.0)
                    .floor() as usize;
                if len == 0 || idx + 1 < len {
                    return Ok(Value::Na);
                }
                let mut weighted_sum = 0.0;
                let mut weight_tot = 0.0;
                for (w_idx, j) in ((idx + 1 - len)..=idx).enumerate() {
                    let Some(v) = self.eval_series_at(&args[0], j)? else {
                        return Ok(Value::Na);
                    };
                    let w = (w_idx + 1) as f64;
                    weighted_sum += v * w;
                    weight_tot += w;
                }
                Ok(Value::Num(weighted_sum / weight_tot.max(1.0)))
            }
            "stdev" => {
                if args.len() != 2 {
                    return Err(ScriptError::Runtime(
                        "stdev(src, len) expects 2 args".into(),
                    ));
                }
                let len = self
                    .eval_expr(&args[1], idx)?
                    .as_f64()
                    .unwrap_or(0.0)
                    .floor() as usize;
                if len == 0 || idx + 1 < len {
                    return Ok(Value::Na);
                }
                let mut vals = Vec::with_capacity(len);
                for j in (idx + 1 - len)..=idx {
                    let Some(v) = self.eval_series_at(&args[0], j)? else {
                        return Ok(Value::Na);
                    };
                    vals.push(v);
                }
                let mean = vals.iter().sum::<f64>() / (len as f64);
                let var = vals.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / (len as f64);
                Ok(Value::Num(var.sqrt()))
            }
            "bb_upper" | "bb_lower" => {
                if args.len() != 3 {
                    return Err(ScriptError::Runtime(format!(
                        "{name}(src, len, mult) expects 3 args"
                    )));
                }
                let len = self
                    .eval_expr(&args[1], idx)?
                    .as_f64()
                    .unwrap_or(20.0)
                    .floor() as usize;
                let mult = self.eval_expr(&args[2], idx)?.as_f64().unwrap_or(2.0);
                if len == 0 || idx + 1 < len {
                    return Ok(Value::Na);
                }
                let mut vals = Vec::with_capacity(len);
                for j in (idx + 1 - len)..=idx {
                    let Some(v) = self.eval_series_at(&args[0], j)? else {
                        return Ok(Value::Na);
                    };
                    vals.push(v);
                }
                let mean = vals.iter().sum::<f64>() / (len as f64);
                let sd = (vals.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / (len as f64))
                    .sqrt();
                let res = if name == "bb_upper" {
                    mean + mult * sd
                } else {
                    mean - mult * sd
                };
                Ok(Value::Num(res))
            }
            "vwap" => {
                let day_ns = 86_400_000_000_000_i64;
                let cur_day = self.candles[idx].timestamp_ns.div_euclid(day_ns);
                let mut pv = 0.0;
                let mut vv = 0.0;
                for j in (0..=idx).rev() {
                    let c = &self.candles[j];
                    if c.timestamp_ns.div_euclid(day_ns) != cur_day {
                        break;
                    }
                    let tp = (c.high.to_f64() + c.low.to_f64() + c.close.to_f64()) / 3.0;
                    let vol = c.volume.to_f64().max(1e-9);
                    pv += tp * vol;
                    vv += vol;
                }
                Ok(if vv > 0.0 {
                    Value::Num(pv / vv)
                } else {
                    Value::Na
                })
            }
            "iff" => {
                if args.len() != 3 {
                    return Err(ScriptError::Runtime(
                        "iff(cond, then_val, else_val) expects 3 args".into(),
                    ));
                }
                let cond = self.eval_expr(&args[0], idx)?.as_bool();
                if cond {
                    self.eval_expr(&args[1], idx)
                } else {
                    self.eval_expr(&args[2], idx)
                }
            }
            "plot" | "hline" => {
                if args.len() < 2 || args.len() > 3 {
                    return Err(ScriptError::Runtime(
                        "plot(expr, label, [color]) expects 2-3 args".into(),
                    ));
                }
                let val = self.eval_series_at(&args[0], idx)?;
                let label = self
                    .eval_expr(&args[1], idx)?
                    .as_str()
                    .unwrap_or("Series")
                    .to_string();
                let color = if args.len() == 3 {
                    self.eval_expr(&args[2], idx)?
                        .as_str()
                        .unwrap_or("#06b6d4")
                        .to_string()
                } else {
                    "#06b6d4".to_string()
                };
                let plot_idx = if let Some(&pi) = self.plot_index.get(&label) {
                    pi
                } else {
                    if self.plots.len() >= self.limits.max_plots {
                        return Err(ScriptError::LimitExceeded(format!(
                            "maximum plot count ({}) exceeded",
                            self.limits.max_plots
                        )));
                    }
                    let pi = self.plots.len();
                    self.plot_index.insert(label.clone(), pi);
                    self.plots.push(ScriptPlot {
                        name: label,
                        color,
                        values: vec![None; self.candles.len()],
                    });
                    pi
                };
                self.plots[plot_idx].values[idx] = val;
                Ok(Value::Na)
            }
            "signal_long" | "signal_short" | "exit_position" | "signal_exit" => {
                if args.is_empty() || args.len() > 2 {
                    return Err(ScriptError::Runtime(format!(
                        "{name}(cond, [reason]) expects 1-2 args"
                    )));
                }
                let active = self.eval_expr(&args[0], idx)?.as_bool();
                if active {
                    let reason = if args.len() == 2 {
                        self.eval_expr(&args[1], idx)?
                            .as_str()
                            .unwrap_or(name)
                            .to_string()
                    } else {
                        name.to_string()
                    };
                    let side = match name {
                        "signal_long" => SignalSide::Long,
                        "signal_short" => SignalSide::Short,
                        _ => SignalSide::Exit,
                    };
                    self.signals.push(TradeSignal {
                        bar_index: idx,
                        timestamp_ns: self.candles[idx].timestamp_ns,
                        side,
                        reason,
                    });
                }
                Ok(Value::Bool(active))
            }
            "alert" => {
                if args.len() != 2 {
                    return Err(ScriptError::Runtime(
                        "alert(cond, message) expects 2 args".into(),
                    ));
                }
                let active = self.eval_expr(&args[0], idx)?.as_bool();
                if active {
                    let message = self
                        .eval_expr(&args[1], idx)?
                        .as_str()
                        .unwrap_or("Alert triggered")
                        .to_string();
                    self.alerts.push(ScriptAlert {
                        bar_index: idx,
                        timestamp_ns: self.candles[idx].timestamp_ns,
                        message,
                    });
                }
                Ok(Value::Bool(active))
            }
            other => Err(ScriptError::Runtime(format!("unknown function '{other}'"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{Price, Quantity};

    fn sample_wave_candles(n: usize) -> Vec<Candle> {
        (0..n)
            .map(|i| {
                let phase = (i as f64) * 0.18;
                let base = 100.0 + (phase.sin() * 15.0) + (i as f64) * 0.12;
                Candle {
                    timestamp_ns: (i as i64) * 60_000_000_000,
                    open: Price::from_f64(base - 0.5),
                    high: Price::from_f64(base + 1.4),
                    low: Price::from_f64(base - 1.4),
                    close: Price::from_f64(base + 0.4),
                    volume: Quantity::from_f64(500.0 + (i as f64) * 2.0),
                }
            })
            .collect()
    }

    #[test]
    fn ema_cross_script_produces_plots_and_signals() {
        let candles = sample_wave_candles(120);
        let engine = ScriptEngine::new(SandboxLimits::default());
        let out = engine.run(DEFAULT_EMA_CROSS_SCRIPT, &candles).unwrap();
        assert_eq!(out.bars_evaluated, 120);
        assert_eq!(out.plots.len(), 2);
        assert!(!out.signals.is_empty());
        assert!(out.fuel_used > 0);
    }

    #[test]
    fn lookback_indexing_and_no_lookahead_enforced() {
        let candles = sample_wave_candles(30);
        let engine = ScriptEngine::new(SandboxLimits::default());
        let ok_out = engine
            .run(
                "let diff = close - close[1]\nplot(diff, \"Delta\", \"#fff\")",
                &candles,
            )
            .unwrap();
        assert_eq!(ok_out.plots[0].values[0], None);
        assert!(ok_out.plots[0].values[1].is_some());

        let err = engine
            .run("let bad = close[-1]", &candles)
            .expect_err("negative lookback must be rejected");
        assert!(matches!(err, ScriptError::Runtime(_)));
    }

    #[test]
    fn sandbox_enforces_fuel_limit() {
        let candles = sample_wave_candles(100);
        let engine = ScriptEngine::new(SandboxLimits {
            max_fuel: 50,
            ..Default::default()
        });
        let err = engine
            .run(DEFAULT_EMA_CROSS_SCRIPT, &candles)
            .expect_err("should hit fuel limit");
        assert!(matches!(err, ScriptError::FuelExhausted { limit: 50 }));
    }
}
