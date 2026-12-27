use super::AttributeValue;

/// 母集団を絞る範囲。
#[derive(Debug, Clone, PartialEq)]
pub enum KpiScope {
    All,
    /// 母集団の属性 `attribute` が `value` に等しい行だけ。
    Equals {
        attribute: String,
        value: AttributeValue,
    },
}
