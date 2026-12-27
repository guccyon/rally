use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use application::analytics::kpi::{BehaviorEventLog, BehaviorEventLogError, BehaviorEventRecord};
use futures_util::TryStreamExt;
use object_store::{
    ClientOptions, ObjectStore, ObjectStoreExt, RetryConfig, aws::AmazonS3Builder, path::Path,
};
use serde_json::Value;

use crate::{
    ObjectStoreAnalyticsSink,
    behavior_event_row::{occurred_until, record},
};

type Cache = HashMap<Path, Arc<Vec<BehaviorEventRecord>>>;

/// [`BehaviorEventLog`] の実装。[`ObjectStoreAnalyticsSink`] が書いた JSON Lines をオブジェクトストアから読み戻す。
///
/// 照会のたびに `names` ごとに `events/<name>/` を一覧し、キャッシュに無いキーだけを GET する。キャッシュはキーごとに
/// 貯め、全部読めてから、照会したプレフィックスの下だけを今回の一覧に合わせる（一覧から消えたキーを落とし、新しく読んだ
/// キーを足す）。ほかの `names` で読んだキーは残るので、`names` の違う照会を交互にしても読み直さない。途中で一覧・GET・
/// 変換のどれかが失敗したときはキャッシュを前のままにして [`BehaviorEventLogError`] を返す。
/// 複製はキャッシュを共有する。キャッシュを使い回すには、読み出し側を作り直さず持ち続ける。
#[derive(Debug, Clone)]
pub struct ObjectStoreBehaviorEventLog {
    store: Arc<dyn ObjectStore>,
    cache: Arc<Mutex<Cache>>,
}

impl ObjectStoreBehaviorEventLog {
    pub fn new(store: Arc<dyn ObjectStore>) -> Self {
        Self {
            store,
            cache: Arc::default(),
        }
    }

    /// [`ObjectStoreAnalyticsSink::s3`] と同じ読み方（同じエンドポイント・バケット・認証なし）で読む。読みは
    /// 書き込みより時間がかかりうるので、タイムアウトは長め（接続 1 秒・全体 10 秒、再試行 1 回まで）にする。
    pub fn s3(endpoint: &str, bucket: &str) -> Result<Self, object_store::Error> {
        let store = AmazonS3Builder::new()
            .with_endpoint(endpoint)
            .with_bucket_name(bucket)
            .with_region("us-east-1")
            .with_skip_signature(true)
            .with_client_options(
                ClientOptions::new()
                    .with_allow_http(true)
                    .with_connect_timeout(Duration::from_secs(1))
                    .with_timeout(Duration::from_secs(10)),
            )
            .with_retry(RetryConfig {
                max_retries: 1,
                retry_timeout: Duration::from_secs(15),
                ..RetryConfig::default()
            })
            .build()?;
        Ok(Self::new(Arc::new(store)))
    }

    async fn read_key(&self, name: &str, key: &Path) -> Result<Vec<BehaviorEventRecord>, String> {
        let bytes = self
            .store
            .get(key)
            .await
            .map_err(|e| format!("{key}: {e}"))?
            .bytes()
            .await
            .map_err(|e| format!("{key}: {e}"))?;
        let text = std::str::from_utf8(&bytes).map_err(|e| format!("{key}: {e}"))?;
        text.lines()
            .filter(|line| !line.trim().is_empty())
            .enumerate()
            .map(|(n, line)| {
                let value: Value = serde_json::from_str(line)
                    .map_err(|e| format!("{key} の {} 行目: {e}", n + 1))?;
                record(name, &value["attributes"])
                    .map_err(|e| format!("{key} の {} 行目: {e}", n + 1))
            })
            .collect()
    }

    /// 今回の `names` のプレフィックスと、その下に今あるキーの行（キャッシュに無いキーだけ GET したもの）を返す。
    /// キャッシュには触れない。
    async fn load(&self, names: &[String]) -> Result<(Vec<Path>, Cache), String> {
        let known = self.cache.lock().unwrap().clone();
        let mut prefixes = Vec::with_capacity(names.len());
        let mut listed = Cache::new();
        for name in names {
            let prefix = Path::from(format!("{}/{name}", ObjectStoreAnalyticsSink::KEY_PREFIX));
            let metas: Vec<_> = self
                .store
                .list(Some(&prefix))
                .try_collect()
                .await
                .map_err(|e| format!("{prefix} を一覧できない: {e}"))?;
            for meta in metas {
                let rows = match known.get(&meta.location) {
                    Some(rows) => rows.clone(),
                    None => Arc::new(self.read_key(name, &meta.location).await?),
                };
                listed.insert(meta.location, rows);
            }
            prefixes.push(prefix);
        }
        Ok((prefixes, listed))
    }

    /// 照会したプレフィックスの下だけを今回の一覧に合わせる。ほかのプレフィックスのキーは残す。
    fn merge(&self, prefixes: &[Path], listed: &Cache) {
        let mut cache = self.cache.lock().unwrap();
        cache.retain(|key, _| {
            listed.contains_key(key) || !prefixes.iter().any(|prefix| key.prefix_matches(prefix))
        });
        for (key, rows) in listed {
            cache.entry(key.clone()).or_insert_with(|| rows.clone());
        }
    }
}

impl BehaviorEventLog for ObjectStoreBehaviorEventLog {
    async fn events(
        &self,
        names: &[String],
        until: SystemTime,
    ) -> Result<Vec<BehaviorEventRecord>, BehaviorEventLogError> {
        let (prefixes, listed) = self.load(names).await.map_err(BehaviorEventLogError::new)?;
        self.merge(&prefixes, &listed);
        Ok(listed
            .values()
            .flat_map(|rows| rows.iter())
            .filter(|row| occurred_until(row, until))
            .cloned()
            .collect())
    }
}
