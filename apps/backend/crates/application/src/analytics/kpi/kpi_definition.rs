use super::KpiId;

/// `specs/analytics/kpi.yaml` の 1 項目。フィールドは yaml の項目と 1 対 1（読み込みは infra が行う。t-323）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KpiDefinition {
    pub id: KpiId,
    pub ja: String,
    pub north_star: bool,
    pub formula: String,
    pub inputs: Vec<String>,
    pub window: String,
    pub window_on: String,
    pub direction: String,
    pub note: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_eq_impl<T: Eq>() {}

    #[test]
    fn kpi_definition_is_eq() {
        assert_eq_impl::<KpiDefinition>();
    }
}
