/// 字句 1 つ。キーワード（`from`・`and` など）は区別せず [`Token::Ident`] で持つ（意味づけは構文解析）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Token {
    /// `lesson.completed`・`f.is_first_lesson` のように `.` でつながる名前も 1 つ。
    Ident(String),
    Number(f64),
    LParen,
    RParen,
    Comma,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
}
