use crate::graph::{ModuleInstance, PortState};
use serde_json::Value;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum ExprValue {
    Bool(bool),
    Number(f64),
    String(String),
}

impl ExprValue {
    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Number(n) => *n != 0.0,
            Self::String(s) => !s.is_empty(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprError(pub String);

impl fmt::Display for ExprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ExprError: {}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Number(f64),
    Str(String),
    Bool(bool),
    AndAnd,
    OrOr,
    Bang,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Question,
    Colon,
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Result<Vec<Token>, ExprError> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '?' => {
                tokens.push(Token::Question);
                i += 1;
            }
            ':' => {
                tokens.push(Token::Colon);
                i += 1;
            }
            '&' if i + 1 < chars.len() && chars[i + 1] == '&' => {
                tokens.push(Token::AndAnd);
                i += 2;
            }
            '|' if i + 1 < chars.len() && chars[i + 1] == '|' => {
                tokens.push(Token::OrOr);
                i += 2;
            }
            '=' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                tokens.push(Token::EqEq);
                i += 2;
            }
            '!' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                tokens.push(Token::NotEq);
                i += 2;
            }
            '!' => {
                tokens.push(Token::Bang);
                i += 1;
            }
            '<' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                tokens.push(Token::LtEq);
                i += 2;
            }
            '<' => {
                tokens.push(Token::Lt);
                i += 1;
            }
            '>' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                tokens.push(Token::GtEq);
                i += 2;
            }
            '>' => {
                tokens.push(Token::Gt);
                i += 1;
            }
            '"' | '\'' => {
                let quote = c;
                i += 1;
                let mut s = String::new();
                while i < chars.len() && chars[i] != quote {
                    s.push(chars[i]);
                    i += 1;
                }
                if i >= chars.len() {
                    return Err(ExprError("String literal tidak ditutup".into()));
                }
                i += 1;
                tokens.push(Token::Str(s));
            }
            d if d.is_ascii_digit() => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let num_str: String = chars[start..i].iter().collect();
                let val: f64 = num_str
                    .parse()
                    .map_err(|_| ExprError(format!("Angka tidak valid: {}", num_str)))?;
                tokens.push(Token::Number(val));
            }
            a if a.is_ascii_alphabetic() || a == '_' => {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.')
                {
                    i += 1;
                }
                let ident: String = chars[start..i].iter().collect();
                match ident.as_str() {
                    "true" => tokens.push(Token::Bool(true)),
                    "false" => tokens.push(Token::Bool(false)),
                    _ => tokens.push(Token::Ident(ident)),
                }
            }
            other => {
                return Err(ExprError(format!("Karakter tidak dikenal '{}'", other)));
            }
        }
    }

    Ok(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    inst: &'a ModuleInstance,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_ternary(&mut self) -> Result<ExprValue, ExprError> {
        let cond = self.parse_or()?;
        if matches!(self.peek(), Some(Token::Question)) {
            self.next();
            let then_val = self.parse_ternary()?;
            if !matches!(self.next(), Some(Token::Colon)) {
                return Err(ExprError("Diharapkan ':' pada operator ternary".into()));
            }
            let else_val = self.parse_ternary()?;
            Ok(if cond.is_truthy() {
                then_val
            } else {
                else_val
            })
        } else {
            Ok(cond)
        }
    }

    fn parse_or(&mut self) -> Result<ExprValue, ExprError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::OrOr)) {
            self.next();
            let right = self.parse_and()?;
            left = ExprValue::Bool(left.is_truthy() || right.is_truthy());
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<ExprValue, ExprError> {
        let mut left = self.parse_eq()?;
        while matches!(self.peek(), Some(Token::AndAnd)) {
            self.next();
            let right = self.parse_eq()?;
            left = ExprValue::Bool(left.is_truthy() && right.is_truthy());
        }
        Ok(left)
    }

    fn parse_eq(&mut self) -> Result<ExprValue, ExprError> {
        let mut left = self.parse_cmp()?;
        while let Some(op) = self.peek().cloned() {
            match op {
                Token::EqEq | Token::NotEq => {
                    self.next();
                    let right = self.parse_cmp()?;
                    let eq = values_equal(&left, &right);
                    left = ExprValue::Bool(if matches!(op, Token::EqEq) { eq } else { !eq });
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<ExprValue, ExprError> {
        let mut left = self.parse_unary()?;
        while let Some(op) = self.peek().cloned() {
            match op {
                Token::Lt | Token::LtEq | Token::Gt | Token::GtEq => {
                    self.next();
                    let right = self.parse_unary()?;
                    let (ExprValue::Number(a), ExprValue::Number(b)) = (&left, &right) else {
                        return Err(ExprError("Operator perbandingan hanya mendukung angka".into()));
                    };
                    let res = match op {
                        Token::Lt => a < b,
                        Token::LtEq => a <= b,
                        Token::Gt => a > b,
                        Token::GtEq => a >= b,
                        _ => unreachable!(),
                    };
                    left = ExprValue::Bool(res);
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<ExprValue, ExprError> {
        if matches!(self.peek(), Some(Token::Bang)) {
            self.next();
            let v = self.parse_unary()?;
            return Ok(ExprValue::Bool(!v.is_truthy()));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<ExprValue, ExprError> {
        match self.next() {
            Some(Token::Bool(b)) => Ok(ExprValue::Bool(b)),
            Some(Token::Number(n)) => Ok(ExprValue::Number(n)),
            Some(Token::Str(s)) => Ok(ExprValue::String(s)),
            Some(Token::LParen) => {
                let inner = self.parse_ternary()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err(ExprError("Diharapkan ')' penutup".into()));
                }
                Ok(inner)
            }
            Some(Token::Ident(path)) => self.resolve_ident(&path),
            other => Err(ExprError(format!("Token tidak terduga: {:?}", other))),
        }
    }

    fn resolve_ident(&self, path: &str) -> Result<ExprValue, ExprError> {
        if path == "state" {
            return Ok(ExprValue::String(self.inst.current_state.clone()));
        }
        if let Some(var_name) = path.strip_prefix("var.") {
            let val = self
                .inst
                .vars
                .get(var_name)
                .ok_or_else(|| ExprError(format!("Variabel '{}' tidak ada", var_name)))?;
            return match val {
                Value::Bool(b) => Ok(ExprValue::Bool(*b)),
                Value::Number(n) => Ok(ExprValue::Number(n.as_f64().unwrap_or(0.0))),
                Value::String(s) => Ok(ExprValue::String(s.clone())),
                _ => Err(ExprError(format!("Tipe variabel '{}' tidak didukung", var_name))),
            };
        }
        if let Some(rest) = path.strip_prefix("port.") {
            let mut parts = rest.splitn(2, '.');
            let port_id = parts.next().unwrap_or("");
            let field = parts.next().unwrap_or("");
            let port = self
                .inst
                .ports
                .get(port_id)
                .ok_or_else(|| ExprError(format!("Port '{}' tidak ada", port_id)))?;
            return match field {
                "connected" => Ok(ExprValue::Bool(port.state != PortState::Disconnected)),
                "link_up" => Ok(ExprValue::Bool(port.state == PortState::LinkUp)),
                _ => Err(ExprError(format!("Field port '{}' tidak dikenal", field))),
            };
        }

        Err(ExprError(format!("Identifier '{}' tidak dikenal", path)))
    }
}

fn values_equal(a: &ExprValue, b: &ExprValue) -> bool {
    match (a, b) {
        (ExprValue::Bool(x), ExprValue::Bool(y)) => x == y,
        (ExprValue::Number(x), ExprValue::Number(y)) => (x - y).abs() < f64::EPSILON,
        (ExprValue::String(x), ExprValue::String(y)) => x == y,
        _ => false,
    }
}

pub fn eval_expr(expr: &str, inst: &ModuleInstance) -> Result<ExprValue, ExprError> {
    let tokens = tokenize(expr)?;
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        inst,
    };
    let val = parser.parse_ternary()?;
    if parser.pos < parser.tokens.len() {
        return Err(ExprError("Sisa token tidak terpakai di akhir ekspresi".into()));
    }
    Ok(val)
}

pub fn eval_when(expr: &str, inst: &ModuleInstance) -> Result<bool, ExprError> {
    Ok(eval_expr(expr, inst)?.is_truthy())
}
