/// KPI の id（`specs/analytics/kpi.yaml` の `id`）。検証はしない。存在しない id は [`KpiCatalog`](super::KpiCatalog) が
/// [`UnknownKpi`](super::UnknownKpi) で返す。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KpiId(String);

impl KpiId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
