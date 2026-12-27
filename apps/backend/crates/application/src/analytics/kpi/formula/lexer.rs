use super::token::Token;

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_part(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// 式の文字列を字句に分ける。読めない文字は原因の文にして返す。
pub(crate) fn lex(source: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if is_ident_start(c) {
            let start = i;
            loop {
                while i < chars.len() && is_ident_part(chars[i]) {
                    i += 1;
                }
                // `名前.名前` は 1 つの名前
                if chars.get(i) == Some(&'.')
                    && chars.get(i + 1).is_some_and(|n| is_ident_start(*n))
                {
                    i += 1;
                } else {
                    break;
                }
            }
            tokens.push(Token::Ident(chars[start..i].iter().collect()));
        } else if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if chars.get(i) == Some(&'.') && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let text: String = chars[start..i].iter().collect();
            let n = text
                .parse::<f64>()
                .map_err(|_| format!("数として読めない: {text}"))?;
            tokens.push(Token::Number(n));
        } else {
            let (token, width) = match (c, next) {
                ('(', _) => (Token::LParen, 1),
                (')', _) => (Token::RParen, 1),
                (',', _) => (Token::Comma, 1),
                ('=', _) => (Token::Eq, 1),
                ('<', Some('>')) => (Token::Ne, 2),
                ('<', Some('=')) => (Token::Le, 2),
                ('<', _) => (Token::Lt, 1),
                ('>', Some('=')) => (Token::Ge, 2),
                ('>', _) => (Token::Gt, 1),
                ('+', _) => (Token::Plus, 1),
                ('-', _) => (Token::Minus, 1),
                ('*', _) => (Token::Star, 1),
                ('/', _) => (Token::Slash, 1),
                _ => return Err(format!("読めない文字: {c:?}")),
            };
            tokens.push(token);
            i += width;
        }
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 名前と記号と数を分ける() {
        assert_eq!(
            lex("f.a >= 1.5 + days(30)").unwrap(),
            vec![
                Token::Ident("f.a".into()),
                Token::Ge,
                Token::Number(1.5),
                Token::Plus,
                Token::Ident("days".into()),
                Token::LParen,
                Token::Number(30.0),
                Token::RParen,
            ]
        );
    }

    #[test]
    fn 読めない文字は断る() {
        assert!(lex("a @ b").is_err());
    }
}
