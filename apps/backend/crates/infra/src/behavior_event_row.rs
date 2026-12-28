//! JSON Lines の 1 行の属性（JSON のオブジェクト）から [`BehaviorEventRecord`] への変換。変換はここ 1 か所だけで、
//! オブジェクトストアの読み戻しも、memory の sink の読み戻し（[`crate::analytics_event_payload::attributes`] を通した値）も
//! これを呼ぶ。

use std::collections::BTreeMap;

use application::analytics::kpi::{AttributeValue, BehaviorEventRecord};
use serde_json::{Map, Value};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// `name` のイベントの `attributes` を写す。文字列でキーが `_at` で終わるものは RFC 3339 の時刻（読めなければ失敗）、
/// ほかの文字列は Text、数は Number、bool は Bool。null は入れない。配列とオブジェクトは events.yaml に無いので失敗にする。
pub(crate) fn record(name: &str, attributes: &Value) -> Result<BehaviorEventRecord, String> {
    let object: &Map<String, Value> = attributes
        .as_object()
        .ok_or_else(|| format!("{name}: 属性が JSON のオブジェクトでない: {attributes}"))?;
    let mut converted = BTreeMap::new();
    for (key, value) in object {
        let value = match value {
            Value::Null => continue,
            Value::Bool(b) => AttributeValue::Bool(*b),
            Value::Number(n) => AttributeValue::Number(
                n.as_f64()
                    .ok_or_else(|| format!("{name}.{key}: 数を f64 にできない: {n}"))?,
            ),
            Value::String(s) if key.ends_with("_at") => AttributeValue::Time(
                OffsetDateTime::parse(s, &Rfc3339)
                    .map_err(|e| format!("{name}.{key}: RFC 3339 で読めない（{s:?}）: {e}"))?
                    .into(),
            ),
            Value::String(s) => AttributeValue::Text(s.clone()),
            other => return Err(format!("{name}.{key}: 対応しない値: {other}")),
        };
        converted.insert(key.clone(), value);
    }
    Ok(BehaviorEventRecord {
        name: name.to_string(),
        attributes: converted,
    })
}

/// `record` のうち `occurred_at` が `until` 以前のもの（`occurred_at` が無い行は入れない）。
pub(crate) fn occurred_until(record: &BehaviorEventRecord, until: std::time::SystemTime) -> bool {
    matches!(record.attributes.get("occurred_at"), Some(AttributeValue::Time(at)) if *at <= until)
}
