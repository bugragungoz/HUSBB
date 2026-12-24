//! Arithmetic formulas over named variables: the arbitrary waveform's formula (`x`), the math
//! channel's (`ch1`, `ch2`, `t`) and the curves of a figure ([`Formula`], with values of its own).
//!
//! Numbers (`1.5`, `2e-3`, `1.6k`, `100 nF`; `2pi` is `2*pi`), `+ - * / ^` (right-associative
//! power), parentheses, the constants `pi` and `e`, and the functions sin cos tan asin acos atan
//! atan2 sinh cosh tanh exp ln (log) log10 sqrt abs sign floor ceil round frac min max pow hypot
//! clamp step (0 before 0, 1 from it on) db (a ratio in decibels), plus the period-1 shapes sq
//! (square), tri (triangle), saw and sinp (sine), and the limits of harmonic n in the standards:
//! en50160 (percent of the fundamental) and iec61000a (amperes).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Func {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Sinh,
    Cosh,
    Tanh,
    Exp,
    Ln,
    Log10,
    Sqrt,
    Abs,
    Sign,
    Floor,
    Ceil,
    Round,
    Frac,
    Min,
    Max,
    Pow,
    Hypot,
    Clamp,
    Step,
    Db,
    Sq,
    Tri,
    Saw,
    Sinp,
    En50160,
    Iec61000a,
}

impl Func {
    fn by_name(name: &str) -> Option<(Func, usize)> {
        use Func::*;
        Some(match name {
            "sin" => (Sin, 1),
            "cos" => (Cos, 1),
            "tan" => (Tan, 1),
            "asin" => (Asin, 1),
            "acos" => (Acos, 1),
            "atan" => (Atan, 1),
            "atan2" => (Atan2, 2),
            "sinh" => (Sinh, 1),
            "cosh" => (Cosh, 1),
            "tanh" => (Tanh, 1),
            "exp" => (Exp, 1),
            "ln" | "log" => (Ln, 1),
            "log10" => (Log10, 1),
            "sqrt" => (Sqrt, 1),
            "abs" => (Abs, 1),
            "sign" => (Sign, 1),
            "floor" => (Floor, 1),
            "ceil" => (Ceil, 1),
            "round" => (Round, 1),
            "frac" => (Frac, 1),
            "min" => (Min, 2),
            "max" => (Max, 2),
            "pow" => (Pow, 2),
            "hypot" => (Hypot, 2),
            "clamp" => (Clamp, 3),
            "step" => (Step, 1),
            "db" => (Db, 1),
            "sq" => (Sq, 1),
            "tri" => (Tri, 1),
            "saw" => (Saw, 1),
            "sinp" => (Sinp, 1),
            "en50160" => (En50160, 1),
            "iec61000a" => (Iec61000a, 1),
            _ => return None,
        })
    }

    fn apply(self, a: &[f64]) -> f64 {
        use Func::*;
        let (x, y, z) = (a[0], a.get(1).copied().unwrap_or(0.0), a.get(2).copied().unwrap_or(0.0));
        match self {
            Sin => x.sin(),
            Cos => x.cos(),
            Tan => x.tan(),
            Asin => x.asin(),
            Acos => x.acos(),
            Atan => x.atan(),
            Atan2 => x.atan2(y),
            Sinh => x.sinh(),
            Cosh => x.cosh(),
            Tanh => x.tanh(),
            Exp => x.exp(),
            Ln => x.ln(),
            Log10 => x.log10(),
            Sqrt => x.sqrt(),
            Abs => x.abs(),
            Sign => {
                if x == 0.0 {
                    0.0
                } else {
                    x.signum()
                }
            }
            Floor => x.floor(),
            Ceil => x.ceil(),
            Round => x.round(),
            Frac => x.fract(),
            Min => x.min(y),
            Max => x.max(y),
            Pow => x.powf(y),
            Hypot => x.hypot(y),
            Clamp => x.max(y).min(z),
            Step => {
                if x >= 0.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Db => 20.0 * x.abs().log10(),
            En50160 => crate::standards::en50160(x),
            Iec61000a => crate::standards::iec61000a(x),
            Sq => {
                if x.rem_euclid(1.0) < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Tri => 1.0 - 4.0 * (x.rem_euclid(1.0) - 0.5).abs(),
            Saw => 2.0 * x.rem_euclid(1.0) - 1.0,
            Sinp => (std::f64::consts::TAU * x).sin(),
        }
    }
}

#[derive(Debug, Clone)]
enum Ast {
    Num(f64),
    Var(usize),
    Neg(Box<Ast>),
    Bin(u8, Box<Ast>, Box<Ast>),
    Call(Func, Vec<Ast>),
}

impl Ast {
    fn eval(&self, vars: &[f64]) -> f64 {
        match self {
            Ast::Num(n) => *n,
            Ast::Var(i) => vars.get(*i).copied().unwrap_or(f64::NAN),
            Ast::Neg(a) => -a.eval(vars),
            Ast::Bin(op, a, b) => {
                let (a, b) = (a.eval(vars), b.eval(vars));
                match op {
                    b'+' => a + b,
                    b'-' => a - b,
                    b'*' => a * b,
                    b'/' => a / b,
                    _ => a.powf(b),
                }
            }
            Ast::Call(f, args) => {
                let mut a = [0.0; 3];
                for (slot, e) in a.iter_mut().zip(args) {
                    *slot = e.eval(vars);
                }
                f.apply(&a[..args.len()])
            }
        }
    }

    fn uses(&self, var: usize) -> bool {
        match self {
            Ast::Num(_) => false,
            Ast::Var(i) => *i == var,
            Ast::Neg(a) => a.uses(var),
            Ast::Bin(_, a, b) => a.uses(var) || b.uses(var),
            Ast::Call(_, args) => args.iter().any(|a| a.uses(var)),
        }
    }
}

/// A parsed formula.
#[derive(Debug, Clone)]
pub struct Expr {
    ast: Ast,
}

impl Expr {
    /// Parses `text`, which may use the names in `vars` (any case) as variables.
    pub fn parse(text: &str, vars: &[&str]) -> Result<Self, String> {
        Self::parse_with(text, vars, &[])
    }

    /// [`Expr::parse`] with names of the user's own, which are told apart by case and follow the
    /// variables in [`Expr::eval`].
    fn parse_with(text: &str, vars: &[&str], own: &[String]) -> Result<Self, String> {
        let mut p = Parser { s: text.as_bytes(), i: 0, vars, own, under: false };
        let ast = p.expr()?;
        if let Some(c) = p.peek() {
            return Err(format!("unexpected '{}' at {}", c as char, p.i + 1));
        }
        Ok(Self { ast })
    }

    /// The value for the variables' values, in the order of `vars` at parsing.
    pub fn eval(&self, vars: &[f64]) -> f64 {
        self.ast.eval(vars)
    }

    /// Whether the formula uses variable number `var`.
    pub fn uses(&self, var: usize) -> bool {
        self.ast.uses(var)
    }
}

/// A formula with named values in front of it: `tau = 1.6k*100n; 3.3*(1 - exp(-t/tau))`. A value
/// may use the variables and the values before it.
#[derive(Debug, Clone)]
pub struct Formula {
    /// The values in their order, then the formula itself.
    steps: Vec<Expr>,
    names: Vec<String>,
    vars: usize,
}

impl Formula {
    pub fn parse(text: &str, vars: &[&str]) -> Result<Self, String> {
        let text = in_ascii(text)?;
        let mut parts: Vec<&str> = text.split([';', '\n']).map(str::trim).filter(|p| !p.is_empty()).collect();
        let last = parts.pop().ok_or("the formula is empty")?;
        let mut out = Formula { steps: Vec::new(), names: Vec::new(), vars: vars.len() };
        let hint = |e: String, part: &str| {
            let comma = part.as_bytes().windows(3).any(|w| w[1] == b',' && w[0].is_ascii_digit() && w[2].is_ascii_digit());
            if comma && e.starts_with("unexpected ','") { "numbers take a point: 3.3, not 3,3".to_string() } else { e }
        };
        for part in parts {
            let (name, value) = part.split_once('=').ok_or_else(|| format!("'{part}' needs a name: tau = 100u"))?;
            let name = name.trim();
            if !name.starts_with(|c: char| c.is_ascii_alphabetic()) || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                return Err(format!("'{name}' cannot be a name"));
            }
            // capitals make another name: T beside t
            if vars.contains(&name) {
                return Err(format!("'{name}' is taken: it runs along the axis or is a trace"));
            }
            if name == "e" || name == "pi" || Func::by_name(name).is_some() {
                return Err(format!("'{name}' is taken: it is {}", if name == "e" || name == "pi" { "a constant" } else { "a function" }));
            }
            out.steps.push(Expr::parse_with(value, vars, &out.names).map_err(|e| format!("{name}: {}", hint(e, value)))?);
            out.names.push(name.to_string());
        }
        if last.contains('=') {
            return Err("after the values comes the formula itself: tau = 100u; exp(-t/tau)".into());
        }
        out.steps.push(Expr::parse_with(last, vars, &out.names).map_err(|e| hint(e, last))?);
        Ok(out)
    }

    /// The value for the variables' values; `room` is working space, the same for many calls.
    pub fn eval(&self, vars: &[f64], room: &mut Vec<f64>) -> f64 {
        room.clear();
        room.extend_from_slice(&vars[..self.vars.min(vars.len())]);
        room.resize(self.vars, f64::NAN);
        for step in &self.steps {
            let v = step.eval(room);
            room.push(v);
        }
        room.last().copied().unwrap_or(f64::NAN)
    }

    /// Whether variable number `var` is in it.
    pub fn uses(&self, var: usize) -> bool {
        self.steps.iter().any(|s| s.uses(var))
    }

    /// The named values that are the same everywhere.
    pub fn constants(&self) -> Vec<(&str, f64)> {
        let mut room = Vec::new();
        self.eval(&vec![f64::NAN; self.vars], &mut room);
        let fixed = |k: usize| !(0..self.vars).any(|v| self.steps[k].uses(v)) && room[self.vars + k].is_finite();
        (0..self.names.len()).filter(|&k| fixed(k)).map(|k| (self.names[k].as_str(), room[self.vars + k])).collect()
    }
}

/// A formula's text in plain letters: Greek ones by their names, `·` and `×` as `*`, a true minus
/// sign as `-`, `x²` as `x^2`.
fn in_ascii(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let number = out.ends_with(|b: char| b.is_ascii_digit() || b == '.');
        out.push_str(match c {
            '\u{b5}' | '\u{3bc}' if number => "u",
            '\u{b5}' | '\u{3bc}' => "mu",
            '\u{3a9}' | '\u{2126}' => "ohm",
            '\u{3b1}' => "alpha",
            '\u{3b2}' => "beta",
            '\u{3b3}' => "gamma",
            '\u{3b4}' | '\u{394}' => "delta",
            '\u{3b5}' => "eps",
            '\u{3b6}' => "zeta",
            '\u{3b7}' => "eta",
            '\u{3b8}' => "theta",
            '\u{3bb}' => "lambda",
            '\u{3c0}' => "pi",
            '\u{3c1}' => "rho",
            '\u{3c3}' => "sigma",
            '\u{3c4}' => "tau",
            '\u{3c6}' | '\u{3d5}' => "phi",
            '\u{3c9}' => "omega",
            '\u{b7}' | '\u{d7}' | '\u{22c5}' => "*",
            '\u{f7}' => "/",
            '\u{2212}' | '\u{2013}' => "-",
            '\u{b2}' => "^2",
            '\u{b3}' => "^3",
            '\u{221a}' => "sqrt",
            '\u{a0}' | '\u{202f}' => " ",
            c if c.is_ascii() => {
                out.push(c);
                continue;
            }
            c => return Err(format!("'{c}' has no meaning in a formula")),
        });
    }
    Ok(out)
}

/// What letters right after a number make of it: a prefix (`1.6k`), a unit (`3.3V`) or both
/// (`100nF`).
fn suffix(letters: &str) -> Option<f64> {
    const UNITS: [&str; 10] = ["V", "A", "s", "Hz", "F", "H", "W", "ohm", "Ohm", "S"];
    let prefix = |p: &str| {
        Some(match p {
            "p" => 1e-12,
            "n" => 1e-9,
            "u" => 1e-6,
            "m" => 1e-3,
            "k" | "K" => 1e3,
            "M" => 1e6,
            "G" => 1e9,
            _ => return None,
        })
    };
    let unit = UNITS.iter().find_map(|u| letters.strip_suffix(u));
    prefix(letters).or(unit.and_then(|rest| if rest.is_empty() { Some(1.0) } else { prefix(rest) }))
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    vars: &'a [&'a str],
    own: &'a [String],
    /// The next number stands right after a stroke or a `^`, where `2pi` could be meant two ways.
    under: bool,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
        self.s.get(self.i).copied()
    }

    fn expr(&mut self) -> Result<Ast, String> {
        let mut a = self.term()?;
        while let Some(c @ (b'+' | b'-')) = self.peek() {
            self.i += 1;
            a = Ast::Bin(c, Box::new(a), Box::new(self.term()?));
        }
        Ok(a)
    }

    fn term(&mut self) -> Result<Ast, String> {
        let mut a = self.power()?;
        while let Some(c @ (b'*' | b'/')) = self.peek() {
            self.i += 1;
            self.under = c == b'/';
            a = Ast::Bin(c, Box::new(a), Box::new(self.power()?));
        }
        Ok(a)
    }

    fn power(&mut self) -> Result<Ast, String> {
        let a = self.unary()?;
        if self.peek() == Some(b'^') {
            self.i += 1;
            self.under = true;
            // right-associative, and -x^2 is -(x^2) as in mathematics
            return Ok(Ast::Bin(b'^', Box::new(a), Box::new(self.unary_power()?)));
        }
        Ok(a)
    }

    /// The exponent: may carry its own sign (2^-3).
    fn unary_power(&mut self) -> Result<Ast, String> {
        match self.peek() {
            Some(b'-') => {
                self.i += 1;
                Ok(Ast::Neg(Box::new(self.unary_power()?)))
            }
            Some(b'+') => {
                self.i += 1;
                self.unary_power()
            }
            _ => self.power(),
        }
    }

    fn unary(&mut self) -> Result<Ast, String> {
        match self.peek() {
            Some(b'-') => {
                self.i += 1;
                Ok(Ast::Neg(Box::new(self.power()?)))
            }
            Some(b'+') => {
                self.i += 1;
                self.power()
            }
            _ => self.atom(),
        }
    }

    fn atom(&mut self) -> Result<Ast, String> {
        let under = std::mem::take(&mut self.under);
        match self.peek() {
            Some(b'(') => {
                self.i += 1;
                let e = self.expr()?;
                if self.peek() != Some(b')') {
                    return Err("missing ')'".into());
                }
                self.i += 1;
                Ok(e)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let n = self.number()?;
                // 2pi, 3(1 - x): a product
                if !self.s.get(self.i).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'(') {
                    return Ok(n);
                }
                if under {
                    return Err("brackets make it clear: 1/(2*pi)".into());
                }
                Ok(Ast::Bin(b'*', Box::new(n), Box::new(self.power()?)))
            }
            Some(c) if c.is_ascii_alphabetic() => self.name(),
            Some(c) => Err(format!("unexpected '{}' at {}", c as char, self.i + 1)),
            None => Err("the formula ends too early".into()),
        }
    }

    fn number(&mut self) -> Result<Ast, String> {
        let start = self.i;
        let digits = |p: &mut Self| {
            while p.i < p.s.len() && (p.s[p.i].is_ascii_digit() || p.s[p.i] == b'.') {
                p.i += 1;
            }
        };
        digits(self);
        if self.i < self.s.len() && (self.s[self.i] == b'e' || self.s[self.i] == b'E') {
            let save = self.i;
            self.i += 1;
            if self.i < self.s.len() && (self.s[self.i] == b'-' || self.s[self.i] == b'+') {
                self.i += 1;
            }
            if self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
                digits(self);
            } else {
                self.i = save;
            }
        }
        let t = std::str::from_utf8(&self.s[start..self.i]).map_err(|e| e.to_string())?;
        // a prefix, a unit or both, a space before them or not
        let from = self.i + self.s[self.i..].iter().take_while(|c| **c == b' ').count();
        let end = from + self.s[from..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
        let bad = || format!("bad number '{t}'");
        match std::str::from_utf8(&self.s[from..end]).ok().and_then(suffix) {
            // read as one number, so 100n is exactly 1e-7
            Some(k) if k != 1.0 && !t.contains(['e', 'E']) => {
                self.i = end;
                format!("{t}e{}", k.log10().round()).parse().map(Ast::Num).map_err(|_| bad())
            }
            Some(k) => {
                self.i = end;
                t.parse().map(|v: f64| Ast::Num(v * k)).map_err(|_| bad())
            }
            None => t.parse().map(Ast::Num).map_err(|_| bad()),
        }
    }

    /// The names there are, for a message.
    fn known(&self) -> String {
        let all: Vec<&str> = self.vars.iter().copied().chain(self.own.iter().map(String::as_str)).collect();
        all.join(", ")
    }

    fn name(&mut self) -> Result<Ast, String> {
        let start = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
            self.i += 1;
        }
        let word = std::str::from_utf8(&self.s[start..self.i]).map_err(|e| e.to_string())?;
        if let Some(k) = self.own.iter().rposition(|n| n == word) {
            return Ok(Ast::Var(self.vars.len() + k));
        }
        let name = word.to_ascii_lowercase();
        if let Some(k) = self.vars.iter().position(|v| v.eq_ignore_ascii_case(&name)) {
            return Ok(Ast::Var(k));
        }
        match name.as_str() {
            "pi" => return Ok(Ast::Num(std::f64::consts::PI)),
            "e" => return Ok(Ast::Num(std::f64::consts::E)),
            _ => {}
        }
        let Some((f, arity)) = Func::by_name(&name) else {
            // a name of the user's own is told as it was written
            let own = if self.own.is_empty() { name.as_str() } else { word };
            return Err(if self.peek() == Some(b'(') { format!("unknown function '{name}'") } else { format!("unknown name '{own}' (use {})", self.known()) });
        };
        if self.peek() != Some(b'(') {
            return Err(format!("'{name}' needs its arguments in brackets"));
        }
        self.i += 1;
        let mut args = Vec::new();
        if self.peek() != Some(b')') {
            loop {
                args.push(self.expr()?);
                match self.peek() {
                    Some(b',') => self.i += 1,
                    Some(b')') => break,
                    _ => return Err("missing ')' after the arguments".into()),
                }
            }
        }
        self.i += 1;
        if args.len() != arity {
            return Err(format!("{name} takes {arity} argument{}", if arity == 1 { "" } else { "s" }));
        }
        Ok(Ast::Call(f, args))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(text: &str, vars: &[&str], values: &[f64]) -> f64 {
        Expr::parse(text, vars).unwrap().eval(values)
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(ev("1 + 2 * 3", &[], &[]), 7.0);
        assert_eq!(ev("(1 + 2) * 3", &[], &[]), 9.0);
        assert_eq!(ev("2^3^2", &[], &[]), 512.0);
        assert_eq!(ev("-2^2", &[], &[]), -4.0);
        assert_eq!(ev("2^-1", &[], &[]), 0.5);
        assert_eq!(ev("8 / 4 / 2", &[], &[]), 1.0);
        assert_eq!(ev("1.5e3 + .5", &[], &[]), 1500.5);
        assert!((ev("sin(pi/2) + ln(e)", &[], &[]) - 2.0).abs() < 1e-12);
        assert_eq!(ev("clamp(5, 0, 3) + max(1, 2) + hypot(3, 4)", &[], &[]), 10.0);
        assert!((ev("atan2(1, 1)", &[], &[]) - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
        assert_eq!(ev("sign(0) + sign(-3)", &[], &[]), -1.0);
    }

    #[test]
    fn variables() {
        let vars = ["ch1", "ch2", "t"];
        assert_eq!(ev("CH1 * Ch2 / 50", &vars, &[10.0, 5.0, 0.0]), 1.0);
        assert_eq!(ev("sqrt(ch1^2 + ch2^2)", &vars, &[3.0, 4.0, 0.0]), 5.0);
        let e = Expr::parse("ch2 * 2 + t", &vars).unwrap();
        assert!(!e.uses(0) && e.uses(1) && e.uses(2));
    }

    #[test]
    fn numbers_take_prefixes_and_units() {
        assert_eq!(ev("1.6k*100n", &[], &[]), 1600.0 * 1e-7);
        assert_eq!(ev("100nF", &[], &[]), 1e-7);
        assert_eq!(ev("3.3V + 5s + 2kHz + 10uA + 1ohm + 4.7kohm", &[], &[]), 3.3 + 5.0 + 2000.0 + 1e-5 + 1.0 + 4700.0);
        assert_eq!(ev("2M/1G", &[], &[]), 2e-3);
        assert_eq!(ev("2e3*1m", &[], &[]), 2.0);
        assert_eq!(ev("1.6 kohm * 100 nF", &[], &[]), 1600.0 * 1e-7);
        assert_eq!((ev("db(10)", &[], &[]), ev("step(-1u) + step(0)", &[], &[])), (20.0, 1.0));
    }

    #[test]
    fn a_number_before_a_name_multiplies_it() {
        assert_eq!(ev("2pi", &[], &[]), std::f64::consts::TAU);
        assert_eq!(ev("1 + 3x^2", &["x"], &[2.0]), 13.0);
        assert_eq!(ev("-2x + 3(x - 1)", &["x"], &[5.0]), 2.0);
        assert_eq!(ev("1/(2pi)", &[], &[]), 1.0 / std::f64::consts::TAU);
        // what could be meant two ways has to be written out
        for text in ["1/2pi", "2^2x", "1/2(x + 1)"] {
            assert_eq!(Expr::parse(text, &["x"]).unwrap_err(), "brackets make it clear: 1/(2*pi)", "{text}");
        }
    }

    #[test]
    fn a_formula_has_values_of_its_own() {
        let at = |text: &str, t: f64| Formula::parse(text, &["t", "x"]).unwrap().eval(&[t, t], &mut Vec::new());
        assert_eq!(at("2*t", 3.0), 6.0);
        assert!((at("tau = 1.6k*100n; 3.3*(1 - exp(-t/tau))", 160e-6) - 3.3 * (1.0 - (-1.0f64).exp())).abs() < 1e-12);
        // as in a book: Greek letters, a dot, a true minus sign, a unit
        assert!((at("R = 1.6 kΩ; C = 100nF; τ = R·C; 3.3·(1 − exp(−t/τ))", 160e-6) - 3.3 * (1.0 - (-1.0f64).exp())).abs() < 1e-12);
        // a period T beside the time t, a frequency f where the axis is not one
        assert!((at("T = 1m; sin(2*pi*t/T)", 0.25e-3) - 1.0).abs() < 1e-12);
        assert!((at("f = 1k; sin(2π·f·t)", 0.25e-3) - 1.0).abs() < 1e-12);
        // on lines of their own, and one that varies
        let f = Formula::parse("a = 2\nramp = a*t\nramp^2 + 1", &["t"]).unwrap();
        assert_eq!(f.eval(&[3.0], &mut Vec::new()), 37.0);
        assert_eq!(f.constants(), [("a", 2.0)]);
        assert!(f.uses(0) && !Formula::parse("a = 2; a", &["t"]).unwrap().uses(0));
    }

    #[test]
    fn a_formula_says_what_is_wrong() {
        let err = |t: &str| Formula::parse(t, &["t", "ch1"]).unwrap_err();
        assert_eq!(err("  "), "the formula is empty");
        assert_eq!(err("3,3*t"), "numbers take a point: 3.3, not 3,3");
        assert_eq!(err("tau = 2*; t"), "tau: the formula ends too early");
        assert_eq!(err("t = 5; t"), "'t' is taken: it runs along the axis or is a trace");
        assert_eq!(err("exp = 5; t"), "'exp' is taken: it is a function");
        assert_eq!(err("pi = 3; t"), "'pi' is taken: it is a constant");
        assert_eq!(err("5; t"), "'5' needs a name: tau = 100u");
        assert_eq!(err("2x = 5; t"), "'2x' cannot be a name");
        assert_eq!(err("tau = 5"), "after the values comes the formula itself: tau = 100u; exp(-t/tau)");
        assert_eq!(err("V0 = 5; V1*t"), "unknown name 'V1' (use t, ch1, V0)");
        assert_eq!(err("t ♥"), "'♥' has no meaning in a formula");
    }

    #[test]
    fn errors_name_the_problem() {
        let vars = ["ch1", "ch2", "t"];
        let err = |t: &str| Expr::parse(t, &vars).unwrap_err();
        assert_eq!(err("ch3 + 1"), "unknown name 'ch3' (use ch1, ch2, t)");
        assert_eq!(err("foo(ch1)"), "unknown function 'foo'");
        assert_eq!(err("sin(ch1"), "missing ')' after the arguments");
        assert_eq!(err("min(ch1)"), "min takes 2 arguments");
        assert_eq!(err("ch1 +"), "the formula ends too early");
        assert_eq!(err("ch1 ch2"), "unexpected 'c' at 5");
        assert_eq!(err("sqrt ch1"), "'sqrt' needs its arguments in brackets");
    }
}
