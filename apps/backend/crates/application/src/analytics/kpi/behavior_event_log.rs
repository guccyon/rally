use std::{future::Future, time::SystemTime};

use super::{BehaviorEventLogError, BehaviorEventRecord};

/// 行動イベントの読み出しのポート。実装は infra（オブジェクトストアの JSONL の読み戻し。t-323）。
pub trait BehaviorEventLog: Send + Sync {
    /// `names` のイベントのうち、`until` までのものを返す。
    fn events(
        &self,
        names: &[String],
        until: SystemTime,
    ) -> impl Future<Output = Result<Vec<BehaviorEventRecord>, BehaviorEventLogError>> + Send;
}
