use super::{
    Formula, binary_op::BinaryOp, expr::Expr, function::Function, lexer::lex, token::Token,
};

/// 字句の並びから構文木を作る（再帰下降。優先順位は or < and < not < 比較 < 加減 < 乗除 < 単項の -）。
pub(crate) struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    /// 式の文字列全体を `from … as … [where …]` + 本体の式として読む。
    pub(crate) fn parse_formula(source: &str) -> Result<Formula, String> {
        let mut parser = Parser {
            tokens: lex(source)?,
            pos: 0,
        };
        parser.expect_keyword("from")?;
        let event = parser.ident("イベント名")?;
        parser.expect_keyword("as")?;
        let alias = parser.ident("別名")?;
        let filter = parser.optional_where()?;
        let body = parser.expr()?;
        if let Some(t) = parser.peek() {
            return Err(format!("式の後ろに余分な字句がある: {t:?}"));
        }
        Ok(Formula {
            event,
            alias,
            filter,
            body,
        })
    }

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

    fn at_keyword(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Token::Ident(w)) if w == word)
    }

    fn eat_keyword(&mut self, word: &str) -> bool {
        let hit = self.at_keyword(word);
        if hit {
            self.pos += 1;
        }
        hit
    }

    fn expect_keyword(&mut self, word: &str) -> Result<(), String> {
        if self.eat_keyword(word) {
            Ok(())
        } else {
            Err(format!("`{word}` が要る（{:?}）", self.peek()))
        }
    }

    fn eat(&mut self, token: &Token) -> bool {
        let hit = self.peek() == Some(token);
        if hit {
            self.pos += 1;
        }
        hit
    }

    fn expect(&mut self, token: &Token) -> Result<(), String> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(format!("{token:?} が要る（{:?}）", self.peek()))
        }
    }

    fn ident(&mut self, what: &str) -> Result<String, String> {
        match self.next() {
            Some(Token::Ident(name)) => Ok(name),
            other => Err(format!("{what}が要る（{other:?}）")),
        }
    }

    fn optional_where(&mut self) -> Result<Option<Expr>, String> {
        if self.eat_keyword("where") {
            Ok(Some(self.expr()?))
        } else {
            Ok(None)
        }
    }

    fn expr(&mut self) -> Result<Expr, String> {
        self.binary_chain(0)
    }

    /// 二項演算の優先順位の段（低い順）。
    fn level(depth: usize) -> &'static [(Token, &'static str, BinaryOp)] {
        const OR: &[(Token, &str, BinaryOp)] = &[(Token::Comma, "or", BinaryOp::Or)];
        const AND: &[(Token, &str, BinaryOp)] = &[(Token::Comma, "and", BinaryOp::And)];
        const CMP: &[(Token, &str, BinaryOp)] = &[
            (Token::Eq, "", BinaryOp::Eq),
            (Token::Ne, "", BinaryOp::Ne),
            (Token::Le, "", BinaryOp::Le),
            (Token::Lt, "", BinaryOp::Lt),
            (Token::Ge, "", BinaryOp::Ge),
            (Token::Gt, "", BinaryOp::Gt),
        ];
        const ADD: &[(Token, &str, BinaryOp)] = &[
            (Token::Plus, "", BinaryOp::Add),
            (Token::Minus, "", BinaryOp::Sub),
        ];
        const MUL: &[(Token, &str, BinaryOp)] = &[
            (Token::Star, "", BinaryOp::Mul),
            (Token::Slash, "", BinaryOp::Div),
        ];
        [OR, AND, &[], CMP, ADD, MUL][depth]
    }

    fn binary_chain(&mut self, depth: usize) -> Result<Expr, String> {
        // depth 2 は単項の not
        if depth == 2 {
            if self.eat_keyword("not") {
                return Ok(Expr::Not(Box::new(self.binary_chain(2)?)));
            }
            return self.binary_chain(3);
        }
        if depth == 6 {
            return self.unary();
        }
        let mut left = self.binary_chain(depth + 1)?;
        while let Some(op) = self.eat_operator(Self::level(depth)) {
            let right = self.binary_chain(depth + 1)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn eat_operator(&mut self, ops: &[(Token, &str, BinaryOp)]) -> Option<BinaryOp> {
        for (token, word, op) in ops {
            let hit = if word.is_empty() {
                self.eat(token)
            } else {
                self.eat_keyword(word)
            };
            if hit {
                return Some(*op);
            }
        }
        None
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat(&Token::Minus) {
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::LParen) => {
                let e = self.expr()?;
                self.expect(&Token::RParen)?;
                Ok(e)
            }
            Some(Token::Ident(name)) => {
                if self.eat(&Token::LParen) {
                    self.call(&name)
                } else {
                    Ok(match name.as_str() {
                        "true" => Expr::Bool(true),
                        "false" => Expr::Bool(false),
                        "now" => Expr::Now,
                        _ => Expr::Path(name),
                    })
                }
            }
            other => Err(format!("式が要る（{other:?}）")),
        }
    }

    /// `name(` の後ろ（閉じ括弧まで）を読む。
    fn call(&mut self, name: &str) -> Result<Expr, String> {
        let expr = match name {
            "exists" => {
                let event = self.ident("イベント名")?;
                self.expect_keyword("as")?;
                let alias = self.ident("別名")?;
                let filter = self.optional_where()?.map(Box::new);
                Expr::Exists {
                    event,
                    alias,
                    filter,
                }
            }
            "first" => {
                let value = Box::new(self.expr()?);
                self.expect_keyword("for")?;
                let event = self.ident("イベント名")?;
                self.expect_keyword("as")?;
                let alias = self.ident("別名")?;
                let filter = self.optional_where()?.map(Box::new);
                Expr::First {
                    value,
                    event,
                    alias,
                    filter,
                }
            }
            "variance" => {
                let kpi = self.ident("KPI の id")?;
                self.expect_keyword("by")?;
                let key = self.ident("キー")?;
                self.expect_keyword("having")?;
                self.expect_keyword("count")?;
                self.expect(&Token::Ge)?;
                let min_count = match self.next() {
                    Some(Token::Number(n)) if n >= 0.0 && n.fract() == 0.0 => n as u64,
                    other => {
                        return Err(format!(
                            "having count >= の後ろは 0 以上の整数（{other:?}）"
                        ));
                    }
                };
                Expr::Variance {
                    kpi,
                    key,
                    min_count,
                }
            }
            _ => {
                let function =
                    Function::from_name(name).ok_or_else(|| format!("未知の関数: {name}"))?;
                let mut args = vec![self.expr()?];
                while self.eat(&Token::Comma) {
                    args.push(self.expr()?);
                }
                if args.len() != function.arity() {
                    return Err(format!(
                        "{name} の引数は {} 個（{} 個ある）",
                        function.arity(),
                        args.len()
                    ));
                }
                Expr::Call { function, args }
            }
        };
        self.expect(&Token::RParen)?;
        Ok(expr)
    }
}
