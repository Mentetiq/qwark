//! Small safe arithmetic evaluator for "сколько будет …" style commands.
//! No dynamic code execution: a hand-written tokenizer and recursive-descent parser.

use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalcError {
    Empty,
    InvalidExpression,
    DivisionByZero,
    TooComplex,
    NotFinite,
}

impl CalcError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::InvalidExpression => "invalid",
            Self::DivisionByZero => "division_by_zero",
            Self::TooComplex => "too_complex",
            Self::NotFinite => "not_finite",
        }
    }
}

/// Returns `None` when the text is not an arithmetic request at all (so it can go to
/// the LLM), and `Some(Ok(value))` / `Some(Err(reason))` when it clearly is one.
pub fn detect_and_eval(input: &str) -> Option<Result<f64, CalcError>> {
    let raw = input.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_lowercase().replace('ё', "е");

    // Replace spoken operators and symbols with plain calculator syntax.
    let mut text = lower.clone();
    for (from, to) in [
        ("умножить на", "*"),
        ("умножь на", "*"),
        ("умножить", "*"),
        ("multiplied by", "*"),
        ("times", "*"),
        ("×", "*"),
        ("·", "*"),
        ("разделить на", "/"),
        ("поделить на", "/"),
        ("делить на", "/"),
        ("divided by", "/"),
        ("÷", "/"),
        ("плюс", "+"),
        ("plus", "+"),
        ("минус", "-"),
        ("minus", "-"),
        ("в степени", "^"),
        ("в степень", "^"),
        ("to the power of", "^"),
        ("power of", "^"),
        ("**", "^"),
        ("−", "-"),
        ("–", "-"),
        ("—", "-"),
    ] {
        text = text.replace(from, to);
    }
    // Decimal commas: "1,5" -> "1.5".
    static COMMA: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(\d),(\d)").expect("comma regex"));
    loop {
        let next = COMMA.replace_all(&text, "$1.$2").into_owned();
        if next == text {
            break;
        }
        text = next;
    }

    // Remove a leading natural-language cue, remembering whether it strongly asks for math.
    let mut strong_cue = false;
    let mut soft_cue = false;
    let strong = [
        "посчитай",
        "вычисли",
        "рассчитай",
        "сколько будет",
        "сколько будит",
        "чему равно",
        "чему равен",
        "calculate",
        "compute",
        "solve",
    ];
    let soft = ["what is", "what's", "how much is", "how much would"];
    for cue in strong {
        if let Some(rest) = strip_cue(&text, cue) {
            strong_cue = true;
            text = rest;
            break;
        }
    }
    if !strong_cue {
        for cue in soft {
            if let Some(rest) = strip_cue(&text, cue) {
                soft_cue = true;
                text = rest;
                break;
            }
        }
    }
    // A trailing question mark or equals sign is natural in these phrases.
    let text = text
        .trim()
        .trim_end_matches(['?', '=', ' ', '\t'])
        .trim()
        .to_string();
    if text.is_empty() {
        return None;
    }

    // "10 процентов от 500" / "10% of 500" anywhere in the expression.
    let has_percent_words =
        text.contains("процент") || text.contains('%') || text.contains("percent");
    let text = replace_percent_of(&text);

    // "корень из 16", "sqrt(16)", "sqrt 16", "square root of 16".
    static SQRT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:the\s+)?(?:квадратный\s+)?(?:корень\s+из|sqrt(?:\s+of)?|square\s+root\s+of)\s*(.+)$")
            .expect("sqrt regex")
    });
    if let Some(caps) = SQRT.captures(&text) {
        let inner = caps
            .get(1)
            .map(|m| m.as_str().trim())
            .unwrap_or("")
            .trim_matches(|c| c == '(' || c == ')');
        if inner.is_empty() {
            return Some(Err(CalcError::Empty));
        }
        return Some(match eval_expression(inner) {
            Ok(v) if v < 0.0 => Err(CalcError::InvalidExpression),
            Ok(v) => Ok(v.sqrt()),
            Err(e) => Err(e),
        });
    }

    let has_digit = text.chars().any(|c| c.is_ascii_digit());
    let has_operator = text.chars().any(|c| "+-*/^".contains(c));
    let strict_chars = text.chars().all(|c| {
        c.is_ascii_digit()
            || matches!(
                c,
                '.' | '+' | '-' | '*' | '/' | '^' | '(' | ')' | ' ' | '\t'
            )
    });

    if !strict_chars {
        // Soft cue ("what is the capital…") or plain prose: leave it to the LLM.
        if strong_cue && has_digit && !has_percent_words {
            return Some(Err(CalcError::InvalidExpression));
        }
        return None;
    }
    if !has_digit {
        return if strong_cue || soft_cue {
            Some(Err(CalcError::InvalidExpression))
        } else {
            None
        };
    }
    // Bare "42" or a date-like "19.12" without a cue is a statement, not a sum.
    if !strong_cue && !soft_cue && !has_operator && !has_percent_words {
        return None;
    }
    if soft_cue && !has_operator && !has_percent_words {
        // "what is 42" is a question, but not arithmetic; leave it to the LLM.
        return None;
    }
    Some(eval_expression(&text))
}

fn strip_cue(text: &str, cue: &str) -> Option<String> {
    let trimmed = text.trim_start();
    let rest = trimmed.strip_prefix(cue)?;
    if rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with(':') {
        Some(
            rest.trim_start_matches([':', ' ', '\t'])
                .trim_start()
                .to_string(),
        )
    } else {
        None
    }
}

fn replace_percent_of(text: &str) -> String {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(\d+(?:\.\d+)?)\s*(?:%|процент(?:а|ов)?|percent)\s*(?:от|of)\s*(\d+(?:\.\d+)?)",
        )
        .expect("percent regex")
    });
    let mut current = text.to_string();
    for _ in 0..8 {
        let Some(caps) = RE.captures(&current) else {
            break;
        };
        let Some(whole) = caps.get(0) else { break };
        let Some(pct) = caps.get(1).and_then(|m| m.as_str().parse::<f64>().ok()) else {
            break;
        };
        let Some(base) = caps.get(2).and_then(|m| m.as_str().parse::<f64>().ok()) else {
            break;
        };
        let value = format_number(pct / 100.0 * base);
        current.replace_range(whole.range(), &value);
    }
    current
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Num(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
}

fn tokenize(expr: &str) -> Result<Vec<Token>, CalcError> {
    let chars: Vec<char> = expr.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' | '\n' | '\r' => i += 1,
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            '/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            c if c.is_ascii_digit() || c == '.' => {
                let start = i;
                let mut dots = 0usize;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    if chars[i] == '.' {
                        dots += 1;
                    }
                    i += 1;
                }
                if dots > 1 {
                    return Err(CalcError::InvalidExpression);
                }
                let raw: String = chars[start..i].iter().collect();
                let value = raw
                    .parse::<f64>()
                    .map_err(|_| CalcError::InvalidExpression)?;
                if !value.is_finite() {
                    return Err(CalcError::NotFinite);
                }
                tokens.push(Token::Num(value));
            }
            _ => return Err(CalcError::InvalidExpression),
        }
        if tokens.len() > 96 {
            return Err(CalcError::TooComplex);
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.peek();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn expression(&mut self) -> Result<f64, CalcError> {
        let mut value = self.term()?;
        while let Some(token) = self.peek() {
            match token {
                Token::Plus => {
                    self.pos += 1;
                    value += self.term()?;
                }
                Token::Minus => {
                    self.pos += 1;
                    value -= self.term()?;
                }
                _ => break,
            }
        }
        Ok(value)
    }

    fn term(&mut self) -> Result<f64, CalcError> {
        let mut value = self.unary()?;
        while let Some(token) = self.peek() {
            match token {
                Token::Star => {
                    self.pos += 1;
                    value *= self.unary()?;
                }
                Token::Slash => {
                    self.pos += 1;
                    let rhs = self.unary()?;
                    if rhs == 0.0 {
                        return Err(CalcError::DivisionByZero);
                    }
                    value /= rhs;
                }
                _ => break,
            }
        }
        Ok(value)
    }

    fn unary(&mut self) -> Result<f64, CalcError> {
        match self.next() {
            Some(Token::Minus) => Ok(-self.unary()?),
            Some(Token::Plus) => self.unary(),
            Some(token) => {
                self.pos -= 1;
                let _ = token;
                self.power()
            }
            None => Err(CalcError::InvalidExpression),
        }
    }

    fn power(&mut self) -> Result<f64, CalcError> {
        let base = self.primary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.pos += 1;
            let exponent = self.unary()?; // right-associative, accepts 2^-3
            let value = base.powf(exponent);
            if !value.is_finite() {
                return Err(CalcError::NotFinite);
            }
            Ok(value)
        } else {
            Ok(base)
        }
    }

    fn primary(&mut self) -> Result<f64, CalcError> {
        match self.next() {
            Some(Token::Num(n)) => Ok(n),
            Some(Token::LParen) => {
                let value = self.expression()?;
                match self.next() {
                    Some(Token::RParen) => Ok(value),
                    _ => Err(CalcError::InvalidExpression),
                }
            }
            _ => Err(CalcError::InvalidExpression),
        }
    }
}

/// Evaluate a cleaned arithmetic expression (digits, `. + - * / ^ ( )`).
pub fn eval_expression(expr: &str) -> Result<f64, CalcError> {
    let tokens = tokenize(expr)?;
    if tokens.is_empty() {
        return Err(CalcError::Empty);
    }
    let mut parser = Parser { tokens, pos: 0 };
    let value = parser.expression()?;
    if parser.pos != parser.tokens.len() {
        return Err(CalcError::InvalidExpression);
    }
    if !value.is_finite() {
        return Err(CalcError::NotFinite);
    }
    Ok(value)
}

pub fn format_number(value: f64) -> String {
    if value == 0.0 || value.abs() < 1e-12 {
        return "0".to_string();
    }
    if value.abs() >= 1e15 {
        return format!("{value:.6e}");
    }
    if (value - value.round()).abs() < 1e-9 {
        return format!("{:.0}", value.round());
    }
    let mut text = format!("{value:.6}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(input: &str) -> f64 {
        detect_and_eval(input)
            .unwrap_or_else(|| panic!("expected math intent for {input:?}"))
            .unwrap_or_else(|e| panic!("expected ok for {input:?}: {e:?}"))
    }

    #[test]
    fn basic_precedence_and_parentheses() {
        assert_eq!(value("(12 + 8) * 3"), 60.0);
        assert_eq!(value("2 + 2 * 2"), 6.0);
        assert_eq!(value("10 / 4"), 2.5);
        assert_eq!(value("сколько будет 2 + 2?"), 4.0);
        assert_eq!(value("посчитай (12 + 8) * 3"), 60.0);
    }

    #[test]
    fn powers_are_right_associative_and_allow_unary_exponent() {
        assert_eq!(value("2 в степени 10"), 1024.0);
        assert_eq!(value("2 ^ 3 ^ 2"), 512.0);
        assert!((value("2 ^ -2") - 0.25).abs() < 1e-12);
    }

    #[test]
    fn percentages_and_roots() {
        assert_eq!(value("сколько будет 10 процентов от 500"), 50.0);
        assert_eq!(value("what is 15% of 200?"), 30.0);
        assert_eq!(value("посчитай 200 + 10% of 200"), 220.0);
        assert_eq!(value("посчитай корень из 16"), 4.0);
        assert_eq!(value("what is the square root of 81"), 9.0);
    }

    #[test]
    fn russian_words_and_decimal_comma() {
        assert_eq!(value("посчитай 2,5 умножить на 4"), 10.0);
        assert_eq!(value("сколько будет 5 плюс 7 минус 2"), 10.0);
    }

    #[test]
    fn division_by_zero_and_invalid_expressions() {
        assert_eq!(
            detect_and_eval("посчитай 10 / 0"),
            Some(Err(CalcError::DivisionByZero))
        );
        assert_eq!(
            detect_and_eval("посчитай 2 +"),
            Some(Err(CalcError::InvalidExpression))
        );
        assert_eq!(
            detect_and_eval("посчитай корень из -4"),
            Some(Err(CalcError::InvalidExpression))
        );
        assert_eq!(
            detect_and_eval("посчитай 9 ^ 9 ^ 9 ^ 9"),
            Some(Err(CalcError::NotFinite))
        );
    }

    #[test]
    fn plain_questions_are_not_hijacked() {
        assert!(detect_and_eval("what is the capital of France?").is_none());
        assert!(detect_and_eval("сколько стоит билет").is_none());
        assert!(detect_and_eval("42").is_none());
        assert!(detect_and_eval("2+2").is_some());
        assert!(detect_and_eval("").is_none());
    }

    #[test]
    fn formatting_trims_noise() {
        assert_eq!(format_number(4.0), "4");
        assert_eq!(format_number(2.5), "2.5");
        assert_eq!(format_number(0.1 + 0.2), "0.3");
        assert_eq!(format_number(-0.0), "0");
    }
}
