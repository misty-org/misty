use crate::sheets::formula::ast::{BinaryOp, Expr, UnaryOp};
use crate::sheets::formula::error::FormulaError;
use crate::sheets::formula::lex::{Token, tokenize};
use crate::sheets::formula::reference::{CellReference, parse_a1, parse_a1_axis};
use crate::sheets::formula::stored::StoredRef;

pub const MAX_DEPTH: u32 = 65;

pub const MAX_CHAIN: u32 = 512;

pub const MAX_ARRAY_CONSTANT: usize = 16_384;

pub fn parse(input: &str) -> Result<Expr, FormulaError> {
    let tokens = tokenize(input)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        depth: 0,
    };
    let expr = parser.parse_expr(0)?;
    if parser.pos != parser.tokens.len() {
        return Err(FormulaError::TrailingInput);
    }
    Ok(expr)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: u32,
}

const PREFIX_BP: u8 = 50;

pub const ANCHORARRAY: &str = "ANCHORARRAY";

pub const SINGLE: &str = "SINGLE";

fn binary_op(token: &Token) -> Option<(BinaryOp, u8, u8)> {
    Some(match token {
        Token::Eq => (BinaryOp::Equal, 5, 6),
        Token::Ne => (BinaryOp::NotEqual, 5, 6),
        Token::Lt => (BinaryOp::Less, 5, 6),
        Token::Le => (BinaryOp::LessEqual, 5, 6),
        Token::Gt => (BinaryOp::Greater, 5, 6),
        Token::Ge => (BinaryOp::GreaterEqual, 5, 6),
        Token::Amp => (BinaryOp::Concat, 10, 11),
        Token::Plus => (BinaryOp::Add, 20, 21),
        Token::Minus => (BinaryOp::Subtract, 20, 21),
        Token::Star => (BinaryOp::Multiply, 30, 31),
        Token::Slash => (BinaryOp::Divide, 30, 31),
        Token::Caret => (BinaryOp::Power, 40, 41),
        _ => return None,
    })
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn advance(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn expect(&mut self, want: &Token) -> Result<(), FormulaError> {
        match self.advance() {
            Some(ref got) if got == want => Ok(()),
            Some(got) => Err(FormulaError::UnexpectedToken(format!("{got:?}"))),
            None => Err(FormulaError::UnexpectedToken("end of input".to_owned())),
        }
    }

    fn parse_expr(&mut self, min_bp: u8) -> Result<Expr, FormulaError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Err(FormulaError::TooDeep { limit: MAX_DEPTH });
        }
        let parsed = self.parse_expr_inner(min_bp);
        self.depth -= 1;
        parsed
    }

    fn parse_expr_inner(&mut self, min_bp: u8) -> Result<Expr, FormulaError> {
        let mut left = self.parse_prefix()?;
        let mut chain: u32 = 0;
        while let Some((op, lbp, rbp)) = self.peek().and_then(binary_op) {
            if lbp < min_bp {
                break;
            }
            chain += 1;
            if chain > MAX_CHAIN {
                return Err(FormulaError::TooDeep { limit: MAX_CHAIN });
            }
            self.advance();
            let right = self.parse_expr(rbp)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_prefix(&mut self) -> Result<Expr, FormulaError> {
        match self.peek() {
            Some(Token::Minus) => {
                self.advance();
                let operand = self.parse_expr(PREFIX_BP)?;
                Ok(Expr::Unary {
                    op: UnaryOp::Negate,
                    operand: Box::new(operand),
                })
            }
            Some(Token::Plus) => {
                self.advance();
                let operand = self.parse_expr(PREFIX_BP)?;
                Ok(Expr::Unary {
                    op: UnaryOp::Plus,
                    operand: Box::new(operand),
                })
            }
            Some(Token::At) => self.parse_intersection(),
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, FormulaError> {
        let mut expr = self.parse_primary()?;
        if self.peek() == Some(&Token::Hash) {
            expr = self.spill_of(expr)?;
        }
        while self.peek() == Some(&Token::Percent) {
            self.advance();
            expr = Expr::Unary {
                op: UnaryOp::Percent,
                operand: Box::new(expr),
            };
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, FormulaError> {
        match self.advance() {
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::Text(s)) => Ok(Expr::Text(s)),
            Some(Token::Error(s)) => Ok(Expr::Error(s)),
            Some(Token::LBrace) => self.parse_array(),
            Some(Token::LParen) => {
                let expr = self.parse_expr(0)?;
                self.expect(&Token::RParen)?;
                Ok(expr)
            }
            Some(Token::QuotedSheet(name)) => self.parse_quoted_sheet(name),
            Some(Token::Brackets(spec)) => Ok(Expr::StructuredRef { table: None, spec }),
            Some(Token::Word(word)) => self.parse_word(word),
            Some(other) => Err(FormulaError::UnexpectedToken(format!("{other:?}"))),
            None => Err(FormulaError::UnexpectedToken("end of input".to_owned())),
        }
    }

    fn parse_word(&mut self, word: String) -> Result<Expr, FormulaError> {
        if self.peek() == Some(&Token::Colon)
            && matches!(self.tokens.get(self.pos + 1), Some(Token::Word(_)))
            && self.tokens.get(self.pos + 2) == Some(&Token::Bang)
            && !crate::sheets::formula::reference::sheet_name_needs_quoting(&word)
        {
            return self.parse_3d_after(word);
        }
        match self.peek() {
            Some(Token::LParen) => {
                self.advance();
                let args = self.parse_args()?;
                self.expect(&Token::RParen)?;
                let call = Expr::Function {
                    name: word.to_ascii_uppercase(),
                    args,
                };
                self.maybe_invoke(call)
            }
            Some(Token::Bang) => {
                self.advance();
                let target = self.expect_word()?;
                let reference = self.reference_or_axis(&target, Some(word))?;
                self.maybe_range(reference)
            }
            Some(Token::Brackets(_)) => {
                let Some(Token::Brackets(spec)) = self.advance() else {
                    unreachable!("peeked a Brackets token")
                };
                Ok(Expr::StructuredRef {
                    table: Some(word),
                    spec,
                })
            }
            _ if word.eq_ignore_ascii_case("TRUE") => Ok(Expr::Bool(true)),
            _ if word.eq_ignore_ascii_case("FALSE") => Ok(Expr::Bool(false)),
            _ => match parse_a1(&word) {
                Some(reference) => self.maybe_range(reference),
                None if self.peek() == Some(&Token::Colon) => match parse_a1_axis(&word, false) {
                    Some(reference) => self.maybe_range(reference),
                    None => Ok(Expr::Name(word)),
                },
                None => Ok(Expr::Name(word)),
            },
        }
    }

    #[inline(never)]
    fn parse_intersection(&mut self) -> Result<Expr, FormulaError> {
        self.advance();
        let operand = self.parse_postfix()?;
        Ok(Expr::Function {
            name: SINGLE.to_owned(),
            args: vec![operand],
        })
    }

    #[inline(never)]
    fn spill_of(&mut self, expr: Expr) -> Result<Expr, FormulaError> {
        let anchors = match &expr {
            Expr::Reference(r) => !r.row_implicit && !r.col_implicit,
            Expr::Name(_) => true,
            _ => false,
        };
        if !anchors {
            return Err(FormulaError::UnexpectedToken(
                "# after something that is not a cell or a name".to_owned(),
            ));
        }
        self.advance();
        Ok(Expr::Function {
            name: ANCHORARRAY.to_owned(),
            args: vec![expr],
        })
    }

    #[inline(never)]
    fn parse_quoted_sheet(&mut self, name: String) -> Result<Expr, FormulaError> {
        self.expect(&Token::Bang)?;
        if let Some((first, last)) = name.split_once(':') {
            if first.is_empty() || last.is_empty() {
                return Err(FormulaError::InvalidReference(name));
            }
            return self.parse_3d(first.to_owned(), last.to_owned());
        }
        let word = self.expect_word()?;
        let reference = self.reference_or_axis(&word, Some(name))?;
        self.maybe_range(reference)
    }

    #[inline(never)]
    fn parse_3d_after(&mut self, first: String) -> Result<Expr, FormulaError> {
        self.advance();
        let Some(Token::Word(last)) = self.advance() else {
            unreachable!("peeked a word")
        };
        self.advance();
        self.parse_3d(first, last)
    }

    #[inline(never)]
    fn parse_3d(&mut self, first: String, last: String) -> Result<Expr, FormulaError> {
        let word = self.expect_word()?;
        let corner = self.reference_or_axis(&word, None)?;
        let (start, end) = match self.maybe_range(corner)? {
            Expr::Reference(start) => (start, None),
            Expr::Range(start, end) if end.sheet.is_none() => (start, Some(end)),
            other => {
                return Err(FormulaError::InvalidReference(format!(
                    "{first}:{last}!{other}"
                )));
            }
        };
        Ok(crate::sheets::formula::ast::Reference3d {
            first,
            last,
            start,
            end,
        }
        .into_expr())
    }

    fn maybe_invoke(&mut self, mut callee: Expr) -> Result<Expr, FormulaError> {
        while self.peek() == Some(&Token::LParen) {
            self.advance();
            let args = self.parse_args()?;
            self.expect(&Token::RParen)?;
            callee = Expr::Call {
                callee: Box::new(callee),
                args,
            };
        }
        Ok(callee)
    }

    fn maybe_range(&mut self, first: CellReference) -> Result<Expr, FormulaError> {
        if self.peek() == Some(&Token::Colon) {
            self.advance();
            let second = self.parse_ref_operand()?;
            if let Some(far) = &second.sheet
                && !first
                    .sheet
                    .as_deref()
                    .is_some_and(|near| near.eq_ignore_ascii_case(far))
            {
                return Err(FormulaError::InvalidReference(format!("{first}:{second}")));
            }
            if (first.row_implicit, first.col_implicit)
                != (second.row_implicit, second.col_implicit)
            {
                return Err(FormulaError::InvalidReference(format!("{first}:{second}")));
            }
            let (first, second) = (StoredRef::absolute(&first), StoredRef::absolute(&second));
            Ok(Expr::Range(first, second))
        } else {
            Ok(Expr::Reference(StoredRef::absolute(&first)))
        }
    }

    fn reference_or_axis(
        &mut self,
        word: &str,
        sheet: Option<String>,
    ) -> Result<CellReference, FormulaError> {
        if self.peek() == Some(&Token::Colon)
            && let Some(mut reference) = parse_a1_axis(word, false)
        {
            reference.sheet = sheet;
            return Ok(reference);
        }
        reference_from(word, sheet)
    }

    fn parse_ref_operand(&mut self) -> Result<CellReference, FormulaError> {
        match self.advance() {
            Some(Token::Word(word)) => end_reference_from(&word, None),
            Some(Token::QuotedSheet(name)) => {
                self.expect(&Token::Bang)?;
                let word = self.expect_word()?;
                end_reference_from(&word, Some(name))
            }
            Some(other) => Err(FormulaError::UnexpectedToken(format!("{other:?}"))),
            None => Err(FormulaError::UnexpectedToken("end of input".to_owned())),
        }
    }

    #[inline(never)]
    fn parse_array(&mut self) -> Result<Expr, FormulaError> {
        let mut rows: Vec<Vec<Expr>> = Vec::new();
        let mut row: Vec<Expr> = Vec::new();
        let mut count = 0usize;
        loop {
            row.push(self.array_element()?);
            count += 1;
            if count > MAX_ARRAY_CONSTANT {
                return Err(FormulaError::TooLarge {
                    limit: MAX_ARRAY_CONSTANT,
                });
            }
            let end = match self.advance() {
                Some(Token::Comma) => continue,
                Some(Token::Semicolon) => false,
                Some(Token::RBrace) => true,
                Some(other) => {
                    return Err(FormulaError::UnexpectedToken(format!(
                        "{other:?} in an array constant"
                    )));
                }
                None => {
                    return Err(FormulaError::UnexpectedToken(
                        "end of input in an array constant".to_owned(),
                    ));
                }
            };
            if rows.first().is_some_and(|first| first.len() != row.len()) {
                return Err(FormulaError::UnexpectedToken(
                    "array constant rows of different lengths".to_owned(),
                ));
            }
            rows.push(std::mem::take(&mut row));
            if end {
                return Ok(Expr::Array(rows));
            }
        }
    }

    fn array_element(&mut self) -> Result<Expr, FormulaError> {
        match self.advance() {
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::Minus) => match self.advance() {
                Some(Token::Number(n)) => Ok(Expr::Number(-n)),
                other => Err(FormulaError::UnexpectedToken(format!(
                    "-{other:?} in an array constant"
                ))),
            },
            Some(Token::Text(s)) => Ok(Expr::Text(s)),
            Some(Token::Error(s)) => Ok(Expr::Error(s)),
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("TRUE") => Ok(Expr::Bool(true)),
            Some(Token::Word(w)) if w.eq_ignore_ascii_case("FALSE") => Ok(Expr::Bool(false)),
            other => Err(FormulaError::UnexpectedToken(format!(
                "{other:?} in an array constant"
            ))),
        }
    }

    fn parse_args(&mut self) -> Result<Vec<Expr>, FormulaError> {
        let mut args = Vec::new();
        if self.peek() == Some(&Token::RParen) {
            return Ok(args);
        }
        loop {
            let omitted = matches!(self.peek(), Some(Token::Comma) | Some(Token::RParen));
            args.push(if omitted {
                Expr::Empty
            } else {
                self.parse_expr(0)?
            });
            match self.peek() {
                Some(Token::Comma) => {
                    self.advance();
                }
                _ => break,
            }
        }
        Ok(args)
    }

    fn expect_word(&mut self) -> Result<String, FormulaError> {
        match self.advance() {
            Some(Token::Word(word)) => Ok(word),
            Some(other) => Err(FormulaError::UnexpectedToken(format!("{other:?}"))),
            None => Err(FormulaError::UnexpectedToken("end of input".to_owned())),
        }
    }
}

fn reference_from(word: &str, sheet: Option<String>) -> Result<CellReference, FormulaError> {
    let mut reference =
        parse_a1(word).ok_or_else(|| FormulaError::InvalidReference(word.to_owned()))?;
    reference.sheet = sheet;
    Ok(reference)
}

fn end_reference_from(word: &str, sheet: Option<String>) -> Result<CellReference, FormulaError> {
    let mut reference = parse_a1(word)
        .or_else(|| parse_a1_axis(word, true))
        .ok_or_else(|| FormulaError::InvalidReference(word.to_owned()))?;
    reference.sheet = sheet;
    Ok(reference)
}
