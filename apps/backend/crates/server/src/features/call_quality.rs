//! 本部が通話品質の悪いレッスンを見つける 2 つの API（`GET /headquarters/call-quality/sessions`・
//! `GET /headquarters/call-quality/coaches`）。セッションは通話セッションの保存先、コーチと生徒の表示名はアカウントの
//! 保存先から読む。スコアの評価器は、infra が埋め込んだ kpi.yaml の写し（`KpiCatalogSource`）から作る（実行時に
//! `specs/` を読まない。docs/adr/0017-kpi-semantic-layer-evaluator.md §3）。

use application::{
    analytics::kpi::KpiCatalog,
    live_lesson::{ListCallQualitySessions, ListCoachCallQuality},
    profile::{ProfileCoachDisplayNameLookup, ProfileStudentDisplayNameLookup},
};
use axum::Router;
use infra::KpiCatalogSource;

use crate::ports::Ports;

pub(super) fn router<P: Ports>(ports: &P) -> Router {
    // 埋め込んだ写しはビルドに入った固定の内容で、読めて構文解析できることは infra のテスト
    // （tests/it/kpi_catalog_source.rs）が確かめる。読めないのはビルドの不備なので起動を止める
    let catalog = KpiCatalog::parse(
        KpiCatalogSource::embedded().expect("埋め込んだ kpi.yaml の写しが読めない"),
    )
    .expect("埋め込んだ kpi.yaml の写しの式が構文解析できない");
    interface::call_quality_router(
        ListCallQualitySessions::new(
            ports.sessions(),
            ProfileCoachDisplayNameLookup::new(ports.accounts()),
            ProfileStudentDisplayNameLookup::new(ports.accounts()),
            catalog.clone(),
            ports.clock(),
        ),
        ListCoachCallQuality::new(
            ports.sessions(),
            ProfileCoachDisplayNameLookup::new(ports.accounts()),
            catalog,
            ports.clock(),
        ),
        ports.tokens(),
    )
}
