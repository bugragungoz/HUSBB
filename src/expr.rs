//! Arithmetic formulas over named variables: the arbitrary waveform's formula (`x`) and the math
//! channel's (`ch1`, `ch2`, `t`).
//!
//! Numbers (`1.5`, `2e-3`), `+ - * / ^` (right-associative power), parentheses, the constants `pi`
//! and `e`, and the functions sin cos tan asin acos atan atan2 sinh cosh tanh exp ln (log) log10
//! sqrt abs sign floor ceil round frac min max pow hypot clamp, plus the period-1 shapes sq (square),
//! tri (triangle), saw and sinp (sine).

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
    Sq,
    Tri,
    Saw,
    Sinp,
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
            "sq" => (Sq, 1),
            "tri" => (Tri, 1),
            "saw" => (Saw, 1),
            "sinp" => (Sinp, 1),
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
        let mut p = Parser { s: text.as_bytes(), i: 0, vars };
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

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    vars: &'a [&'a str],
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
            a = Ast::Bin(c, Box::new(a), Box::new(self.power()?));
        }
        Ok(a)
    }

    fn power(&mut self) -> Result<Ast, String> {
        let a = self.unary()?;
        if self.peek() == Some(b'^') {
            self.i += 1;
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
            Some(c) if c.is_ascii_digit() || c == b'.' => self.number(),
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
        t.parse().map(Ast::Num).map_err(|_| format!("bad number '{t}'"))
    }

    fn name(&mut self) -> Result<Ast, String> {
        let start = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
            self.i += 1;
        }
        let name = std::str::from_utf8(&self.s[start..self.i]).map_err(|e| e.to_string())?.to_ascii_lowercase();
        if let Some(k) = self.vars.iter().position(|v| v.eq_ignore_ascii_case(&name)) {
            return Ok(Ast::Var(k));
        }
        match name.as_str() {
            "pi" => return Ok(Ast::Num(std::f64::consts::PI)),
            "e" => return Ok(Ast::Num(std::f64::consts::E)),
            _ => {}
        }
        let Some((f, arity)) = Func::by_name(&name) else {
            return Err(if self.peek() == Some(b'(') { format!("unknown function '{name}'") } else { format!("unknown name '{name}' (use {})", self.vars.join(", ")) });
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
