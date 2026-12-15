//! Safe pure-Rust mathematical formula parser and evaluator for the Wavetable Editor.
//!
//! Variables available during evaluation:
//! - `x`: sample phase in `-1.0..=1.0` (`2.0 * (i / N) - 1.0`)
//! - `y`: current frame's existing sample value at sample index `i`
//! - `z`: normalized frame position in `0.0..=1.0` (`0.0` for a single-frame table)
//! - `w`: zero-based frame index (`0.0`, `1.0`, ...)
//! - `q`: normalized sample phase in `0.0..=1.0` (`i / N`)
//!
//! Constants (case-insensitive): `pi`, `e`, `tau`.
//! Operators: `+`, `-` (binary & unary), `*`, `/`, `%`, `^` (right-associative power), `(...)`.
//! Functions (case-insensitive): `sin`, `cos`, `tan`, `tanh`, `abs`, `log` (base-10, safe on <= 0),
//! `ln` (natural log, safe on <= 0), `exp`, `pow(a, b)`, `sqrt`, `min(a, b)`, `max(a, b)`,
//! `clamp(v, lo, hi)`, `sign`, `floor`, `ceil`, `rand()` / `rand(seed)`.

use core::f64::consts::{E, PI, TAU};

const MAX_EXPR_LEN: usize = 4096;
const MAX_DEPTH: usize = 64;
const MAX_NODES: usize = 2048;

/// Built-in wavetable formula preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormulaPreset {
    pub name: &'static str,
    pub expr: &'static str,
}

/// Curated musical wavetable formula presets.
pub const FORMULA_PRESETS: &[FormulaPreset] = &[
    FormulaPreset {
        name: "Spectral Sweep",
        expr: "sin(pi * x * (1 + z * 15))",
    },
    FormulaPreset {
        name: "FM Bell Morph",
        expr: "sin(pi * x + z * 4 * sin(pi * x * 3))",
    },
    FormulaPreset {
        name: "Harmonic Fold",
        expr: "sin(pi * x * (1 + z * 6)) * (1 - 0.5 * abs(x))",
    },
    FormulaPreset {
        name: "Log Chirp",
        expr: "sin(pi * x * (1 + z * 32) * log(abs(x) + 1))",
    },
    FormulaPreset {
        name: "PWM Morph",
        expr: "sign(sin(pi * x) - (z * 1.8 - 0.9))",
    },
    FormulaPreset {
        name: "Formant Vowel",
        expr: "sin(pi * x * (2 + z * 8)) * (0.5 + 0.5 * cos(pi * x))",
    },
    FormulaPreset {
        name: "Soft Sat Saw",
        expr: "tanh(x * (1 + z * 10))",
    },
    FormulaPreset {
        name: "Chebyshev Harmonic",
        expr: "cos((1 + floor(z * 7)) * pi * q)",
    },
    FormulaPreset {
        name: "Ring Mod Morph",
        expr: "sin(pi * x) * cos(pi * x * (1 + z * 12))",
    },
    FormulaPreset {
        name: "Blend Existing",
        expr: "y * (1 - z) + sin(pi * x * 3) * z",
    },
];

/// Evaluation context for a single wavetable sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct FormulaVars {
    /// Sample phase in `-1.0..=1.0`.
    pub x: f64,
    /// Existing sample value at this index in the current frame.
    pub y: f64,
    /// Normalized frame position in `0.0..=1.0` (`0.0` for single-frame tables).
    pub z: f64,
    /// Zero-based frame index (`0.0`, `1.0`, ...).
    pub w: f64,
    /// Normalized sample phase in `0.0..=1.0` (`i / N`).
    pub q: f64,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Comma,
}

fn tokenize(src: &str) -> Result<Vec<Token>, String> {
    if src.len() > MAX_EXPR_LEN {
        return Err("formula exceeds maximum length".into());
    }
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'+' => {
                out.push(Token::Plus);
                i += 1;
            }
            b'-' => {
                out.push(Token::Minus);
                i += 1;
            }
            b'*' => {
                out.push(Token::Star);
                i += 1;
            }
            b'/' => {
                out.push(Token::Slash);
                i += 1;
            }
            b'%' => {
                out.push(Token::Percent);
                i += 1;
            }
            b'^' => {
                out.push(Token::Caret);
                i += 1;
            }
            b'(' => {
                out.push(Token::LParen);
                i += 1;
            }
            b')' => {
                out.push(Token::RParen);
                i += 1;
            }
            b',' => {
                out.push(Token::Comma);
                i += 1;
            }
            b'0'..=b'9' | b'.' => {
                let start = i;
                let mut has_dot = b == b'.';
                let mut has_digit = b.is_ascii_digit();
                i += 1;
                while i < bytes.len() {
                    let c = bytes[i];
                    if c.is_ascii_digit() {
                        has_digit = true;
                        i += 1;
                    } else if c == b'.' && !has_dot {
                        has_dot = true;
                        i += 1;
                    } else {
                        break;
                    }
                }
                if !has_digit {
                    return Err(format!("invalid number at byte {start}"));
                }
                // Optional scientific notation exponent
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    let exp_start = i;
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                    let digits_start = i;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    if i == digits_start {
                        // Backtrack: 'e' is not an exponent (e.g. "2e" rejected cleanly later)
                        i = exp_start;
                    }
                }
                let s = &src[start..i];
                let val: f64 = s.parse().map_err(|_| format!("invalid number '{s}'"))?;
                if !val.is_finite() {
                    return Err(format!("non-finite number '{s}'"));
                }
                out.push(Token::Num(val));
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = i;
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                out.push(Token::Ident(src[start..i].to_ascii_lowercase()));
            }
            _ => {
                return Err(format!("unexpected character '{}' at byte {i}", b as char));
            }
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Var {
    X,
    Y,
    Z,
    W,
    Q,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnaryFn {
    Sin,
    Cos,
    Tan,
    Tanh,
    Abs,
    Log10,
    Ln,
    Exp,
    Sqrt,
    Sign,
    Floor,
    Ceil,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BinaryFn {
    Pow,
    Min,
    Max,
}

#[derive(Clone, Debug)]
enum Expr {
    Const(f64),
    Var(Var),
    Neg(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Unary(UnaryFn, Box<Expr>),
    Binary(BinaryFn, Box<Expr>, Box<Expr>),
    Clamp(Box<Expr>, Box<Expr>, Box<Expr>),
    Rand0,
    Rand1(Box<Expr>),
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    nodes: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            nodes: 0,
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<&Token> {
        let t = self.tokens.get(self.pos);
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn count_node(&mut self) -> Result<(), String> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            Err("formula is too complex".into())
        } else {
            Ok(())
        }
    }

    fn parse_expr(&mut self, depth: usize) -> Result<Expr, String> {
        if depth > MAX_DEPTH {
            return Err("formula nesting depth limit exceeded".into());
        }
        self.parse_add_sub(depth)
    }

    fn parse_add_sub(&mut self, depth: usize) -> Result<Expr, String> {
        let mut lhs = self.parse_mul_div(depth)?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_mul_div(depth)?;
            self.count_node()?;
            lhs = Expr::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_mul_div(&mut self, depth: usize) -> Result<Expr, String> {
        let mut lhs = self.parse_unary(depth)?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Mul,
                Some(Token::Slash) => BinOp::Div,
                Some(Token::Percent) => BinOp::Rem,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_unary(depth)?;
            self.count_node()?;
            lhs = Expr::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self, depth: usize) -> Result<Expr, String> {
        if depth > MAX_DEPTH {
            return Err("formula nesting depth limit exceeded".into());
        }
        match self.peek() {
            Some(Token::Plus) => {
                self.bump();
                self.parse_unary(depth + 1)
            }
            Some(Token::Minus) => {
                self.bump();
                let inner = self.parse_unary(depth + 1)?;
                self.count_node()?;
                Ok(Expr::Neg(Box::new(inner)))
            }
            _ => self.parse_power(depth),
        }
    }

    fn parse_power(&mut self, depth: usize) -> Result<Expr, String> {
        let lhs = self.parse_primary(depth)?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.bump();
            // Right-associative: 2^3^2 == 2^(3^2), 2^-3 == 2^(-3)
            let rhs = self.parse_unary(depth + 1)?;
            self.count_node()?;
            Ok(Expr::Bin(BinOp::Pow, Box::new(lhs), Box::new(rhs)))
        } else {
            Ok(lhs)
        }
    }

    fn parse_args(&mut self, depth: usize) -> Result<Vec<Expr>, String> {
        let mut args = Vec::new();
        if matches!(self.peek(), Some(Token::RParen)) {
            self.bump();
            return Ok(args);
        }
        loop {
            args.push(self.parse_expr(depth + 1)?);
            match self.peek() {
                Some(Token::Comma) => {
                    self.bump();
                }
                Some(Token::RParen) => {
                    self.bump();
                    break;
                }
                _ => return Err("expected ',' or ')' in function call".into()),
            }
        }
        Ok(args)
    }

    fn parse_primary(&mut self, depth: usize) -> Result<Expr, String> {
        if depth > MAX_DEPTH {
            return Err("formula nesting depth limit exceeded".into());
        }
        match self.bump().cloned() {
            Some(Token::Num(v)) => {
                self.count_node()?;
                Ok(Expr::Const(v))
            }
            Some(Token::LParen) => {
                let e = self.parse_expr(depth + 1)?;
                match self.bump() {
                    Some(Token::RParen) => Ok(e),
                    _ => Err("unclosed '(' in formula".into()),
                }
            }
            Some(Token::Ident(name)) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.bump();
                    let args = self.parse_args(depth)?;
                    self.build_call(&name, args)
                } else {
                    self.count_node()?;
                    match name.as_str() {
                        "x" => Ok(Expr::Var(Var::X)),
                        "y" => Ok(Expr::Var(Var::Y)),
                        "z" => Ok(Expr::Var(Var::Z)),
                        "w" => Ok(Expr::Var(Var::W)),
                        "q" => Ok(Expr::Var(Var::Q)),
                        "pi" => Ok(Expr::Const(PI)),
                        "e" => Ok(Expr::Const(E)),
                        "tau" => Ok(Expr::Const(TAU)),
                        _ => Err(format!("unknown identifier '{name}'")),
                    }
                }
            }
            Some(tok) => Err(format!("unexpected token {tok:?}")),
            None => Err("unexpected end of formula".into()),
        }
    }

    fn build_call(&mut self, name: &str, mut args: Vec<Expr>) -> Result<Expr, String> {
        self.count_node()?;
        match name {
            "sin" | "cos" | "tan" | "tanh" | "abs" | "log" | "ln" | "exp" | "sqrt" | "sign" | "floor" | "ceil" => {
                if args.len() != 1 {
                    return Err(format!("function '{name}' expects 1 argument, got {}", args.len()));
                }
                let f = match name {
                    "sin" => UnaryFn::Sin,
                    "cos" => UnaryFn::Cos,
                    "tan" => UnaryFn::Tan,
                    "tanh" => UnaryFn::Tanh,
                    "abs" => UnaryFn::Abs,
                    "log" => UnaryFn::Log10,
                    "ln" => UnaryFn::Ln,
                    "exp" => UnaryFn::Exp,
                    "sqrt" => UnaryFn::Sqrt,
                    "sign" => UnaryFn::Sign,
                    "floor" => UnaryFn::Floor,
                    "ceil" => UnaryFn::Ceil,
                    _ => unreachable!(),
                };
                Ok(Expr::Unary(f, Box::new(args.remove(0))))
            }
            "pow" | "min" | "max" => {
                if args.len() != 2 {
                    return Err(format!("function '{name}' expects 2 arguments, got {}", args.len()));
                }
                let b = args.pop().unwrap();
                let a = args.pop().unwrap();
                let f = match name {
                    "pow" => BinaryFn::Pow,
                    "min" => BinaryFn::Min,
                    "max" => BinaryFn::Max,
                    _ => unreachable!(),
                };
                Ok(Expr::Binary(f, Box::new(a), Box::new(b)))
            }
            "clamp" => {
                if args.len() != 3 {
                    return Err(format!("function 'clamp' expects 3 arguments, got {}", args.len()));
                }
                let hi = args.pop().unwrap();
                let lo = args.pop().unwrap();
                let v = args.pop().unwrap();
                Ok(Expr::Clamp(Box::new(v), Box::new(lo), Box::new(hi)))
            }
            "rand" => match args.len() {
                0 => Ok(Expr::Rand0),
                1 => Ok(Expr::Rand1(Box::new(args.remove(0)))),
                n => Err(format!("function 'rand' expects 0 or 1 argument, got {n}")),
            },
            _ => Err(format!("unknown function '{name}'")),
        }
    }
}

/// Deterministic splitmix64 step returning a value in `-1.0..=1.0`.
#[inline]
fn next_rand_bipolar(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // Map upper 53 bits to [-1.0, 1.0]
    let u = ((z >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
    u * 2.0 - 1.0
}

#[inline]
fn sanitize_f64(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// Compiled wavetable formula AST ready for fast repeated evaluation.
#[derive(Clone, Debug)]
pub struct CompiledFormula {
    root: Expr,
}

impl CompiledFormula {
    /// Parses and compiles a formula string.
    pub fn compile(src: &str) -> Result<Self, String> {
        let trimmed = src.trim();
        if trimmed.is_empty() {
            return Err("empty formula".into());
        }
        let tokens = tokenize(trimmed)?;
        let mut parser = Parser::new(&tokens);
        let root = parser.parse_expr(0)?;
        if parser.pos != tokens.len() {
            return Err(format!("unexpected trailing token {:?}", tokens[parser.pos]));
        }
        Ok(Self { root })
    }

    /// Evaluates the formula for the given sample variables and PRNG state.
    /// Always returns a finite `f64` (NaN/Inf are replaced with `0.0`).
    pub fn eval(&self, vars: &FormulaVars, rng_state: &mut u64) -> f64 {
        sanitize_f64(eval_expr(&self.root, vars, rng_state))
    }

    /// Evaluates the formula and returns a finite `f32` sample.
    pub fn eval_f32(&self, vars: &FormulaVars, rng_state: &mut u64) -> f32 {
        let v = self.eval(vars, rng_state) as f32;
        if v.is_finite() {
            v
        } else {
            0.0
        }
    }
}

fn eval_expr(expr: &Expr, vars: &FormulaVars, rng_state: &mut u64) -> f64 {
    match expr {
        Expr::Const(v) => *v,
        Expr::Var(Var::X) => vars.x,
        Expr::Var(Var::Y) => vars.y,
        Expr::Var(Var::Z) => vars.z,
        Expr::Var(Var::W) => vars.w,
        Expr::Var(Var::Q) => vars.q,
        Expr::Neg(a) => -eval_expr(a, vars, rng_state),
        Expr::Bin(op, a, b) => {
            let l = eval_expr(a, vars, rng_state);
            let r = eval_expr(b, vars, rng_state);
            match op {
                BinOp::Add => l + r,
                BinOp::Sub => l - r,
                BinOp::Mul => l * r,
                BinOp::Div => {
                    if r.abs() < 1e-15 {
                        0.0
                    } else {
                        l / r
                    }
                }
                BinOp::Rem => {
                    if r.abs() < 1e-15 {
                        0.0
                    } else {
                        l % r
                    }
                }
                BinOp::Pow => safe_pow(l, r),
            }
        }
        Expr::Unary(f, a) => {
            let v = eval_expr(a, vars, rng_state);
            match f {
                UnaryFn::Sin => v.sin(),
                UnaryFn::Cos => v.cos(),
                UnaryFn::Tan => v.tan().clamp(-1e6, 1e6),
                UnaryFn::Tanh => v.tanh(),
                UnaryFn::Abs => v.abs(),
                UnaryFn::Log10 => v.abs().max(1e-12).log10(),
                UnaryFn::Ln => v.abs().max(1e-12).ln(),
                UnaryFn::Exp => v.clamp(-80.0, 80.0).exp(),
                UnaryFn::Sqrt => v.max(0.0).sqrt(),
                UnaryFn::Sign => {
                    if v > 0.0 {
                        1.0
                    } else if v < 0.0 {
                        -1.0
                    } else {
                        0.0
                    }
                }
                UnaryFn::Floor => v.floor(),
                UnaryFn::Ceil => v.ceil(),
            }
        }
        Expr::Binary(f, a, b) => {
            let l = eval_expr(a, vars, rng_state);
            let r = eval_expr(b, vars, rng_state);
            match f {
                BinaryFn::Pow => safe_pow(l, r),
                BinaryFn::Min => l.min(r),
                BinaryFn::Max => l.max(r),
            }
        }
        Expr::Clamp(v, lo, hi) => {
            let val = eval_expr(v, vars, rng_state);
            let a = eval_expr(lo, vars, rng_state);
            let b = eval_expr(hi, vars, rng_state);
            let (min_v, max_v) = if a <= b { (a, b) } else { (b, a) };
            val.clamp(min_v, max_v)
        }
        Expr::Rand0 => next_rand_bipolar(rng_state),
        Expr::Rand1(seed_expr) => {
            let s = eval_expr(seed_expr, vars, rng_state);
            let mut local = s.to_bits() ^ 0xA076_1D64_78BD_642F;
            next_rand_bipolar(&mut local)
        }
    }
}

#[inline]
fn safe_pow(base: f64, exp: f64) -> f64 {
    if base == 0.0 && exp <= 0.0 {
        return 0.0;
    }
    let r = if base < 0.0 && exp.fract() != 0.0 {
        -(base.abs().powf(exp))
    } else {
        base.powf(exp)
    };
    sanitize_f64(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_precedence_and_right_associative_power() {
        let f = CompiledFormula::compile("2 + 3 * 4").unwrap();
        let mut rng = 1;
        assert!((f.eval(&FormulaVars::default(), &mut rng) - 14.0).abs() < 1e-12);

        // Right-associative power: 2^3^2 == 2^9 == 512
        let f = CompiledFormula::compile("2 ^ 3 ^ 2").unwrap();
        assert!((f.eval(&FormulaVars::default(), &mut rng) - 512.0).abs() < 1e-9);

        // Unary minus binds looser than power: -2^2 == -4, (-2)^2 == 4
        let f1 = CompiledFormula::compile("-2^2").unwrap();
        let f2 = CompiledFormula::compile("(-2)^2").unwrap();
        assert!((f1.eval(&FormulaVars::default(), &mut rng) - -4.0).abs() < 1e-12);
        assert!((f2.eval(&FormulaVars::default(), &mut rng) - 4.0).abs() < 1e-12);

        // Power with negative exponent: 2^-3 == 0.125
        let f3 = CompiledFormula::compile("2^-3").unwrap();
        assert!((f3.eval(&FormulaVars::default(), &mut rng) - 0.125).abs() < 1e-12);
    }

    #[test]
    fn evaluates_all_variables_constants_and_functions() {
        let vars = FormulaVars {
            x: 0.5,
            y: -0.25,
            z: 0.75,
            w: 3.0,
            q: 0.625,
        };
        let mut rng = 42;
        let f = CompiledFormula::compile("sin(PI * x) + y + z + w * 0.1 + q + cos(0) + abs(-2)").unwrap();
        let expected = (PI * 0.5).sin() + (-0.25) + 0.75 + 0.3 + 0.625 + 1.0 + 2.0;
        assert!((f.eval(&vars, &mut rng) - expected).abs() < 1e-12);

        let f_fn = CompiledFormula::compile(
            "min(1, 2) + max(-1, 0.5) + clamp(5, -1, 2) + sign(-3) + floor(1.9) + ceil(1.1) + pow(2, 3) + sqrt(9) + ln(e) + log(100) + tanh(0) + exp(0)",
        )
        .unwrap();
        // 1 + 0.5 + 2 + (-1) + 1 + 2 + 8 + 3 + 1 + 2 + 0 + 1 = 20.5
        assert!((f_fn.eval(&vars, &mut rng) - 20.5).abs() < 1e-10);
    }

    #[test]
    fn handles_log_chirp_formula_and_div_by_zero_without_nan() {
        let f = CompiledFormula::compile("sin(pi*x*z*32*log(x+1))").unwrap();
        let mut rng = 1;
        for i in 0..=16 {
            let x = 2.0 * (i as f64 / 16.0) - 1.0;
            let v = f.eval(
                &FormulaVars {
                    x,
                    z: 0.5,
                    ..Default::default()
                },
                &mut rng,
            );
            assert!(v.is_finite(), "non-finite at x={x}: {v}");
        }

        let div0 = CompiledFormula::compile("1 / 0 + 5 % 0 + sqrt(-4) + log(0) + ln(-1)").unwrap();
        let v = div0.eval(&FormulaVars::default(), &mut rng);
        assert!(v.is_finite());
    }

    #[test]
    fn rand_is_deterministic_and_bounded() {
        let f0 = CompiledFormula::compile("rand()").unwrap();
        let f1 = CompiledFormula::compile("rand(x * 100 + w)").unwrap();
        let vars = FormulaVars {
            x: 0.3,
            w: 2.0,
            ..Default::default()
        };
        let mut r1 = 12345;
        let mut r2 = 12345;
        let a = f0.eval(&vars, &mut r1);
        let b = f0.eval(&vars, &mut r2);
        assert_eq!(a, b);
        assert!((-1.0..=1.0).contains(&a));

        let c = f1.eval(&vars, &mut r1);
        let d = f1.eval(&vars, &mut r2);
        assert_eq!(c, d);
        assert!((-1.0..=1.0).contains(&c));
    }

    #[test]
    fn rejects_invalid_syntax_and_deep_nesting() {
        assert!(CompiledFormula::compile("").is_err());
        assert!(CompiledFormula::compile("sin(x").is_err());
        assert!(CompiledFormula::compile("unknown_fn(x)").is_err());
        assert!(CompiledFormula::compile("sin(x, y)").is_err());
        assert!(CompiledFormula::compile("1 + * 2").is_err());
        assert!(CompiledFormula::compile("x y").is_err());

        // Deeply nested parens must return Err cleanly, not stack overflow
        let deep = format!("{}x{}", "(".repeat(200), ")".repeat(200));
        assert!(CompiledFormula::compile(&deep).is_err());
    }

    #[test]
    fn all_builtin_presets_compile_and_evaluate_finitely() {
        assert!(FORMULA_PRESETS.len() >= 8);
        for preset in FORMULA_PRESETS {
            let compiled = CompiledFormula::compile(preset.expr)
                .unwrap_or_else(|e| panic!("preset '{}' failed to compile: {e}", preset.name));
            let mut rng = 7;
            for f in 0..4 {
                let z = f as f64 / 3.0;
                for i in 0..32 {
                    let q = i as f64 / 32.0;
                    let x = 2.0 * q - 1.0;
                    let v = compiled.eval_f32(
                        &FormulaVars {
                            x,
                            y: (PI * x).sin(),
                            z,
                            w: f as f64,
                            q,
                        },
                        &mut rng,
                    );
                    assert!(v.is_finite(), "preset '{}' non-finite", preset.name);
                }
            }
        }
    }
}
