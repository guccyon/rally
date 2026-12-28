//! `KpiCatalogSource::embedded()`: 埋め込んだ kpi.yaml の写しを `KpiDefinition` に読む。
//! 写しは `specs/analytics/kpi.yaml` と 1 バイトも違わない（違えば落ちる）。

use application::analytics::kpi::KpiCatalog;
use infra::KpiCatalogSource;
use serde_yaml::Value as Yaml;

const ORIGINAL: &str = "../../../../specs/analytics/kpi.yaml";
const COPY: &str = "kpi/kpi.yaml";

fn read(relative: &str) -> Vec<u8> {
    let path = format!("{}/{relative}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn the_embedded_copy_is_byte_for_byte_the_spec() {
    let original = read(ORIGINAL);
    let copy = read(COPY);
    assert!(
        original == copy,
        "infra/kpi/kpi.yaml が specs/analytics/kpi.yaml と違う（元 {} バイト・写し {} バイト）。\
         specs/analytics/kpi.yaml を直したら、同じ内容を infra/kpi/kpi.yaml に写す",
        original.len(),
        copy.len()
    );
}

fn spec_ids() -> Vec<String> {
    let yaml: Yaml = serde_yaml::from_slice(&read(ORIGINAL)).unwrap();
    yaml["kpis"]
        .as_sequence()
        .expect("kpis は配列")
        .iter()
        .map(|kpi| kpi["id"].as_str().expect("id は文字列").to_string())
        .collect()
}

#[test]
fn embedded_returns_the_six_definitions_in_the_order_of_kpi_yaml() {
    let definitions = KpiCatalogSource::embedded().expect("埋め込みの kpi.yaml を読める");

    let ids: Vec<&str> = definitions.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(definitions.len(), 6, "{ids:?}");
    assert_eq!(ids, spec_ids());
}

#[test]
fn embedded_definitions_carry_the_fields_of_kpi_yaml() {
    let definitions = KpiCatalogSource::embedded().unwrap();

    let retention = &definitions[0];
    assert_eq!(retention.id.as_str(), "first_lesson_retention_1m");
    assert!(!retention.formula.trim().is_empty());
    assert!(!retention.inputs.is_empty());
    assert!(!retention.window.is_empty());
    assert!(!retention.window_on.is_empty());
    assert!(["up_is_good", "down_is_good"].contains(&retention.direction.as_str()));
    assert_eq!(
        definitions.iter().filter(|d| d.north_star).count(),
        1,
        "north_star は 1 つだけ"
    );
}

#[test]
fn embedded_definitions_are_accepted_by_the_catalog() {
    let definitions = KpiCatalogSource::embedded().unwrap();

    KpiCatalog::parse(definitions).expect("式を読める");
}
