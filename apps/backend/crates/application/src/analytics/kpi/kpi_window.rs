use std::time::SystemTime;

/// 数える期間。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KpiWindow {
    pub start: SystemTime,
    pub end: SystemTime,
}
