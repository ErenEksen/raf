#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    N,
    Number(u64),
    Not(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Choose(Box<Expr>, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub count: usize,
    pub expr: Expr,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            count: 2,
            expr: Expr::Binary(Op::NotEqual, Box::new(Expr::N), Box::new(Expr::Number(1))),
        }
    }
}

impl Rule {
    pub fn parse(header: &str) -> Result<Self, String> {
        let mut count = None;
        let mut expr = None;
        for part in header.split(';') {
            let Some((name, value)) = part.split_once('=') else {
                continue;
            };
            match name.trim() {
                "nplurals" => {
                    count = Some(
                        value
                            .trim()
                            .parse::<usize>()
                            .map_err(|_| format!("nplurals = {} is not a number", value.trim()))?,
                    );
                }
                "plural" => expr = Some(parse(value)?),
                _ => {}
            }
        }
        match (count, expr) {
            (Some(count), Some(expr)) if count > 0 => Ok(Self { count, expr }),
            _ => Err("Plural-Forms needs nplurals and plural".to_string()),
        }
    }

    pub fn index(&self, n: u64) -> usize {
        usize::try_from(self.expr.eval(n))
            .unwrap_or(0)
            .min(self.count - 1)
    }
}

impl Expr {
    pub fn eval(&self, n: u64) -> u64 {
        match self {
            Self::N => n,
            Self::Number(value) => *value,
            Self::Not(inner) => u64::from(inner.eval(n) == 0),
            Self::Choose(test, yes, no) => {
                if test.eval(n) != 0 {
                    yes.eval(n)
                } else {
                    no.eval(n)
                }
            }
            Self::Binary(op, left, right) => {
                let (a, b) = (left.eval(n), right.eval(n));
                match op {
                    Op::Or => u64::from(a != 0 || b != 0),
                    Op::And => u64::from(a != 0 && b != 0),
                    Op::Equal => u64::from(a == b),
                    Op::NotEqual => u64::from(a != b),
                    Op::Less => u64::from(a < b),
                    Op::LessOrEqual => u64::from(a <= b),
                    Op::Greater => u64::from(a > b),
                    Op::GreaterOrEqual => u64::from(a >= b),
                    Op::Add => a.wrapping_add(b),
                    Op::Subtract => a.wrapping_sub(b),
                    Op::Multiply => a.wrapping_mul(b),
                    Op::Divide => a.checked_div(b).unwrap_or(0),
                    Op::Remainder => a.checked_rem(b).unwrap_or(0),
                }
            }
        }
    }
}

const MAX_DEPTH: usize = 64;

struct Parser<'t> {
    text: &'t [u8],
    at: usize,
    depth: usize,
}

const LEVELS: &[&[(&str, Op)]] = &[
    &[("||", Op::Or)],
    &[("&&", Op::And)],
    &[("==", Op::Equal), ("!=", Op::NotEqual)],
    &[
        ("<=", Op::LessOrEqual),
        (">=", Op::GreaterOrEqual),
        ("<", Op::Less),
        (">", Op::Greater),
    ],
    &[("+", Op::Add), ("-", Op::Subtract)],
    &[("*", Op::Multiply), ("/", Op::Divide), ("%", Op::Remainder)],
];

impl Parser<'_> {
    fn skip_space(&mut self) {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn eat(&mut self, symbol: &str) -> bool {
        self.skip_space();
        if self.text[self.at..].starts_with(symbol.as_bytes()) {
            self.at += symbol.len();
            true
        } else {
            false
        }
    }

    fn deeper(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("the plural expression is nested too deeply".to_string());
        }
        Ok(())
    }

    fn choose(&mut self) -> Result<Expr, String> {
        self.deeper()?;
        let chosen = self.choose_inner();
        self.depth -= 1;
        chosen
    }

    fn choose_inner(&mut self) -> Result<Expr, String> {
        let test = self.level(0)?;
        if !self.eat("?") {
            return Ok(test);
        }
        let yes = self.choose()?;
        if !self.eat(":") {
            return Err("expected : in the plural expression".to_string());
        }
        let no = self.choose()?;
        Ok(Expr::Choose(Box::new(test), Box::new(yes), Box::new(no)))
    }

    fn level(&mut self, depth: usize) -> Result<Expr, String> {
        let Some(operators) = LEVELS.get(depth) else {
            return self.unary();
        };
        let mut left = self.level(depth + 1)?;
        'more: loop {
            for (symbol, op) in *operators {
                if self.eat(symbol) {
                    let right = self.level(depth + 1)?;
                    left = Expr::Binary(*op, Box::new(left), Box::new(right));
                    continue 'more;
                }
            }
            return Ok(left);
        }
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat("!") {
            self.deeper()?;
            let inner = self.unary();
            self.depth -= 1;
            return Ok(Expr::Not(Box::new(inner?)));
        }
        if self.eat("(") {
            let inner = self.choose()?;
            if !self.eat(")") {
                return Err("expected ) in the plural expression".to_string());
            }
            return Ok(inner);
        }
        if self.eat("n") {
            return Ok(Expr::N);
        }
        self.skip_space();
        let start = self.at;
        while self.text.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        std::str::from_utf8(&self.text[start..self.at])
            .ok()
            .and_then(|digits| digits.parse().ok())
            .map(Expr::Number)
            .ok_or_else(|| "unexpected text in the plural expression".to_string())
    }
}

pub fn parse(text: &str) -> Result<Expr, String> {
    let mut parser = Parser {
        text: text.as_bytes(),
        at: 0,
        depth: 0,
    };
    let expr = parser.choose()?;
    parser.skip_space();
    if parser.at != parser.text.len() {
        return Err("unexpected text in the plural expression".to_string());
    }
    Ok(expr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indexes(header: &str, numbers: &[u64]) -> Vec<usize> {
        let rule = Rule::parse(header).unwrap();
        numbers.iter().map(|n| rule.index(*n)).collect()
    }

    #[test]
    fn common_rules_pick_the_right_form() {
        assert_eq!(
            indexes("nplurals=2; plural=(n != 1);", &[0, 1, 2, 5]),
            [1, 0, 1, 1]
        );
        assert_eq!(indexes("nplurals=1; plural=0;", &[0, 1, 7]), [0, 0, 0]);
        assert_eq!(
            indexes("nplurals=2; plural=(n > 1);", &[0, 1, 2]),
            [0, 0, 1]
        );
        let polish = "nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);";
        assert_eq!(
            indexes(polish, &[1, 2, 4, 5, 12, 22, 25]),
            [0, 1, 1, 2, 2, 1, 2]
        );
        let russian = "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);";
        assert_eq!(indexes(russian, &[1, 11, 21, 3, 13, 5]), [0, 2, 0, 1, 2, 2]);
        let arabic = "nplurals=6; plural=n==0 ? 0 : n==1 ? 1 : n==2 ? 2 : n%100>=3 && n%100<=10 ? 3 : n%100>=11 ? 4 : 5;";
        assert_eq!(indexes(arabic, &[0, 1, 2, 5, 50, 100]), [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn out_of_range_results_are_clamped() {
        assert_eq!(indexes("nplurals=2; plural=n;", &[0, 1, 9]), [0, 1, 1]);
        assert_eq!(indexes("nplurals=2; plural=!n;", &[0, 3]), [1, 0]);
    }

    #[test]
    fn broken_rules_are_refused() {
        for header in [
            "plural=(n != 1);",
            "nplurals=2;",
            "nplurals=two; plural=n;",
            "nplurals=2; plural=(n != 1;",
            "nplurals=2; plural=n ? 1;",
            "nplurals=2; plural=m;",
            "nplurals=0; plural=0;",
        ] {
            assert!(Rule::parse(header).is_err(), "{header}");
        }
    }
}
