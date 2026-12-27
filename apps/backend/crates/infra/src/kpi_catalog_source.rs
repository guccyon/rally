use application::analytics::kpi::{KpiDefinition, KpiId};
use serde::Deserialize;

/// 埋め込んだ kpi.yaml の写し。`specs/analytics/kpi.yaml` と 1 バイトも違わない（`tests/it/kpi_catalog_source.rs` が確かめる）。
const EMBEDDED: &str = include_str!("../kpi/kpi.yaml");

/// KPI の定義の読み込み元。YAML の読み取りは infra で行う（application は YAML を知らない）。
pub struct KpiCatalogSource;

#[derive(Deserialize)]
struct File {
    kpis: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    ja: String,
    north_star: bool,
    formula: String,
    inputs: Vec<String>,
    window: String,
    window_on: String,
    direction: String,
    note: Option<String>,
}

impl KpiCatalogSource {
    /// 埋め込んだ kpi.yaml の定義（kpis の順）。
    ///
    /// 読めないのはビルドに埋め込んだ写しの不備（テストが読めることを確かめる）。
    pub fn embedded() -> Result<Vec<KpiDefinition>, serde_yaml::Error> {
        let file: File = serde_yaml::from_str(EMBEDDED)?;
        Ok(file
            .kpis
            .into_iter()
            .map(|e| KpiDefinition {
                id: KpiId::new(e.id),
                ja: e.ja,
                north_star: e.north_star,
                formula: e.formula,
                inputs: e.inputs,
                window: e.window,
                window_on: e.window_on,
                direction: e.direction,
                note: e.note,
            })
            .collect())
    }
}
