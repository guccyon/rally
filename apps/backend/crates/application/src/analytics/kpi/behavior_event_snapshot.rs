use super::BehaviorEventRecord;

/// 1 回の評価で使う、読み戻した行動イベントの写し。順序と重複は保つ。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BehaviorEventSnapshot {
    records: Vec<BehaviorEventRecord>,
}

impl BehaviorEventSnapshot {
    pub fn new(records: Vec<BehaviorEventRecord>) -> Self {
        Self { records }
    }

    pub fn records(&self) -> &[BehaviorEventRecord] {
        &self.records
    }
}
