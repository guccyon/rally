use std::time::{Duration, SystemTime};

use super::{super::AttributeValue, binary_op::BinaryOp};

/// 式を 1 行に当てた値。`Span` は `days(n)` の長さ（秒）。属性が無い・型の合わない演算・有限でない数は `Null`。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Scalar<'a> {
    Null,
    Number(f64),
    Bool(bool),
    Text(&'a str),
    Time(SystemTime),
    Span(f64),
}

impl<'a> From<&'a AttributeValue> for Scalar<'a> {
    fn from(value: &'a AttributeValue) -> Self {
        match value {
            AttributeValue::Text(s) => Self::Text(s),
            AttributeValue::Number(n) => Self::number(*n),
            AttributeValue::Bool(b) => Self::Bool(*b),
            AttributeValue::Time(t) => Self::Time(*t),
        }
    }
}

impl Scalar<'_> {
    /// 有限の数なら `Number`、そうでなければ `Null`（0 で割ったときなど）。
    pub(crate) fn number(n: f64) -> Self {
        if n.is_finite() {
            Self::Number(n)
        } else {
            Self::Null
        }
    }

    pub(crate) fn is_true(self) -> bool {
        self == Self::Bool(true)
    }

    pub(crate) fn as_number(self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(n),
            _ => None,
        }
    }

    /// `b - a` の秒数（`a` が後なら負）。
    pub(crate) fn seconds_between(a: SystemTime, b: SystemTime) -> f64 {
        match b.duration_since(a) {
            Ok(d) => d.as_secs_f64(),
            Err(e) => -e.duration().as_secs_f64(),
        }
    }

    /// `t` を `secs` 秒ずらした時刻（表せなければ `Null`）。
    pub(crate) fn shifted(t: SystemTime, secs: f64) -> Self {
        let Ok(d) = Duration::try_from_secs_f64(secs.abs()) else {
            return Self::Null;
        };
        let moved = if secs >= 0.0 {
            t.checked_add(d)
        } else {
            t.checked_sub(d)
        };
        moved.map_or(Self::Null, Self::Time)
    }

    /// 比較（`=`・`<>`・`<`・`<=`・`>`・`>=`）。型が違う・`Null` を含むなら `Null`。
    pub(crate) fn compare(op: BinaryOp, left: Self, right: Self) -> Self {
        let ordering = match (left, right) {
            (Self::Number(a), Self::Number(b)) | (Self::Span(a), Self::Span(b)) => {
                a.partial_cmp(&b)
            }
            (Self::Time(a), Self::Time(b)) => Some(a.cmp(&b)),
            (Self::Text(a), Self::Text(b)) => Some(a.cmp(b)),
            (Self::Bool(a), Self::Bool(b)) => Some(a.cmp(&b)),
            _ => None,
        };
        let Some(o) = ordering else {
            return Self::Null;
        };
        match op {
            BinaryOp::Eq => Self::Bool(o.is_eq()),
            BinaryOp::Ne => Self::Bool(o.is_ne()),
            BinaryOp::Lt => Self::Bool(o.is_lt()),
            BinaryOp::Le => Self::Bool(o.is_le()),
            BinaryOp::Gt => Self::Bool(o.is_gt()),
            BinaryOp::Ge => Self::Bool(o.is_ge()),
            _ => Self::Null,
        }
    }

    /// 算術（`+`・`-`・`*`・`/`）。数どうし、時刻 ± 長さ、長さどうし・長さ × 数。ほかは `Null`。
    pub(crate) fn arithmetic(op: BinaryOp, left: Self, right: Self) -> Self {
        match (op, left, right) {
            (BinaryOp::Add, Self::Number(a), Self::Number(b)) => Self::number(a + b),
            (BinaryOp::Sub, Self::Number(a), Self::Number(b)) => Self::number(a - b),
            (BinaryOp::Mul, Self::Number(a), Self::Number(b)) => Self::number(a * b),
            (BinaryOp::Div, Self::Number(a), Self::Number(b)) => Self::number(a / b),
            (BinaryOp::Add, Self::Time(t), Self::Span(s))
            | (BinaryOp::Add, Self::Span(s), Self::Time(t)) => Self::shifted(t, s),
            (BinaryOp::Sub, Self::Time(t), Self::Span(s)) => Self::shifted(t, -s),
            (BinaryOp::Add, Self::Span(a), Self::Span(b)) => Self::Span(a + b),
            (BinaryOp::Sub, Self::Span(a), Self::Span(b)) => Self::Span(a - b),
            (BinaryOp::Mul, Self::Span(s), Self::Number(n))
            | (BinaryOp::Mul, Self::Number(n), Self::Span(s)) => Self::Span(s * n),
            _ => Self::Null,
        }
    }
}
