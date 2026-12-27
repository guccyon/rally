use std::time::SystemTime;

use super::{
    BehaviorEventSnapshot, KpiDefinition, KpiDefinitionError, KpiRequest, KpiResult, KpiWindow,
    UnknownKpi,
};

/// 構文を確かめた KPI の定義の集まり。`window`・`evaluate` が評価の 1 か所になる（式を Rust・SQL に写さない）。
#[derive(Debug, Clone)]
pub struct KpiCatalog {
    #[expect(dead_code, reason = "t-321／t-322 で読む")]
    definitions: Vec<KpiDefinition>,
}

impl KpiCatalog {
    /// 定義の式を構文解析して確かめる。本体は t-321（c2）で入れる。
    pub fn parse(_definitions: Vec<KpiDefinition>) -> Result<Self, KpiDefinitionError> {
        todo!("t-321（c2）で入れる")
    }

    /// 要求の期間（純粋。`computed_at` からの暦の計算だけ）。本体は t-321（c2）で入れる。
    pub fn window(
        &self,
        _request: &KpiRequest,
        _computed_at: SystemTime,
    ) -> Result<KpiWindow, UnknownKpi> {
        todo!("t-321（c2）で入れる")
    }

    /// 写しから値か値が出ない理由を求める（純粋）。本体は t-322（c3）で入れる。
    pub fn evaluate(
        &self,
        _snapshot: &BehaviorEventSnapshot,
        _request: &KpiRequest,
        _computed_at: SystemTime,
    ) -> KpiResult {
        todo!("t-322（c3）で入れる")
    }
}
