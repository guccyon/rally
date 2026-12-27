use std::collections::BTreeMap;

use super::AttributeValue;

/// 読み戻した行動イベント 1 行。
#[derive(Debug, Clone, PartialEq)]
pub struct BehaviorEventRecord {
    pub name: String,
    pub attributes: BTreeMap<String, AttributeValue>,
}
