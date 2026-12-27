use std::time::SystemTime;

/// 行動イベントの属性の値。
#[derive(Debug, Clone, PartialEq)]
pub enum AttributeValue {
    Text(String),
    Number(f64),
    Bool(bool),
    Time(SystemTime),
}
