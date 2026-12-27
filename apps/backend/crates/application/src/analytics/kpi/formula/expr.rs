use super::{binary_op::BinaryOp, function::Function};

/// 式の構文木。
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Expr {
    Number(f64),
    Bool(bool),
    /// `now`（集計した時刻）。
    Now,
    /// `f.occurred_at`・`lesson.completed.x` など `.` でつながる名前、または別名。
    Path(String),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Exists {
        event: String,
        alias: String,
        filter: Option<Box<Expr>>,
    },
    First {
        value: Box<Expr>,
        event: String,
        alias: String,
        filter: Option<Box<Expr>>,
    },
    Variance {
        kpi: String,
        key: String,
        min_count: u64,
    },
    Call {
        function: Function,
        args: Vec<Expr>,
    },
}

impl Expr {
    /// 自身と、中にあるすべての式を深さ優先で `visit` に渡す。
    pub(crate) fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Expr)) {
        visit(self);
        match self {
            Self::Number(_) | Self::Bool(_) | Self::Now | Self::Path(_) | Self::Variance { .. } => {
            }
            Self::Not(e) | Self::Neg(e) => e.walk(visit),
            Self::Binary { left, right, .. } => {
                left.walk(visit);
                right.walk(visit);
            }
            Self::Exists { filter, .. } => {
                if let Some(f) = filter {
                    f.walk(visit);
                }
            }
            Self::First { value, filter, .. } => {
                value.walk(visit);
                if let Some(f) = filter {
                    f.walk(visit);
                }
            }
            Self::Call { args, .. } => args.iter().for_each(|a| a.walk(visit)),
        }
    }
}
