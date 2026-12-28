//! `ObjectStoreBehaviorEventLog`: events/<name>/ を一覧し、まだ読んでいないキーだけを GET してキャッシュに貯める。
//! 一覧から消えたキーは落とし、読み出しに失敗したらキャッシュを前のままにして `BehaviorEventLogError` を返す。

use std::{collections::BTreeMap, sync::Arc};

use application::{
    analytics::{
        AnalyticsSink,
        kpi::{AttributeValue, BehaviorEventLog, BehaviorEventRecord},
    },
    in_memory::RecordingAnalyticsSink,
};
use infra::{ObjectStoreAnalyticsSink, ObjectStoreBehaviorEventLog};

use crate::support::{
    behavior_events::{at, booking_created, call_ended, published, put_event, registered},
    probe_store::ProbeStore,
};

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

fn student_ids(records: &[BehaviorEventRecord]) -> Vec<String> {
    let mut ids: Vec<String> = records
        .iter()
        .map(|r| match &r.attributes["student_id"] {
            AttributeValue::Text(id) => id.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    ids.sort();
    ids
}

fn student(n: u128) -> String {
    uuid::Uuid::from_u128(n).hyphenated().to_string()
}

const REGISTERED: &str = "account.registered";

#[tokio::test]
async fn the_first_query_reads_every_key_once() {
    let store = ProbeStore::new();
    let key1 = put_event(&store, &registered(1, at(10)), "a").await;
    let key2 = put_event(&store, &registered(2, at(20)), "b").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));

    let records = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();

    assert_eq!(student_ids(&records), [student(1), student(2)]);
    let mut gets = store.gets();
    gets.sort();
    assert_eq!(gets, [key1, key2]);
}

/// (a) 1 回目の後に足したキーだけを GET する。
#[tokio::test]
async fn the_second_query_gets_only_the_keys_added_since() {
    let store = ProbeStore::new();
    put_event(&store, &registered(1, at(10)), "a").await;
    put_event(&store, &registered(2, at(20)), "b").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));
    log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();
    store.reset_gets();

    let added1 = put_event(&store, &registered(3, at(30)), "c").await;
    let added2 = put_event(&store, &registered(4, at(40)), "d").await;
    let records = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();

    let mut gets = store.gets();
    gets.sort();
    assert_eq!(gets, [added1, added2], "足したキーの数だけ GET する");
    assert_eq!(
        student_ids(&records),
        [student(1), student(2), student(3), student(4)]
    );
}

#[tokio::test]
async fn a_query_with_no_new_keys_gets_nothing() {
    let store = ProbeStore::new();
    put_event(&store, &registered(1, at(10)), "a").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));
    log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();
    store.reset_gets();

    let records = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();

    assert_eq!(store.gets(), Vec::<String>::new());
    assert_eq!(student_ids(&records), [student(1)]);
}

/// `names` を変えて照会しても、ほかのイベントのキャッシュを捨てない（a → b → a の 3 回目は GET しない）。
#[tokio::test]
async fn alternating_names_keep_other_prefixes_cached() {
    let published_name = published(at(30)).name().to_string();
    let store = ProbeStore::new();
    put_event(&store, &registered(1, at(10)), "a").await;
    put_event(&store, &registered(2, at(20)), "b").await;
    put_event(&store, &published(at(30)), "c").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));

    let first = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();
    let second = log
        .events(&names(&[&published_name]), at(3600))
        .await
        .unwrap();
    assert_eq!(
        store.gets().len(),
        3,
        "1・2 回目で全部のキーを 1 度ずつ読む"
    );
    assert_eq!(second.len(), 1);
    store.reset_gets();
    let third = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();

    assert_eq!(
        store.gets(),
        Vec::<String>::new(),
        "別の names の照会を挟んでも読み直さない"
    );
    assert_eq!(student_ids(&third), [student(1), student(2)]);
    assert_eq!(student_ids(&third), student_ids(&first));
    assert!(third.iter().all(|r| r.name == REGISTERED));

    let fourth = log
        .events(&names(&[&published_name]), at(3600))
        .await
        .unwrap();
    assert_eq!(store.gets(), Vec::<String>::new());
    assert_eq!(fourth, second);
}

/// 消えたキーを落とすのは照会したプレフィックスの下だけ。ほかのイベントの照会では、消えたキーの行を返さず、
/// 残っているキーも読み直さない。
#[tokio::test]
async fn a_key_removed_under_one_name_is_dropped_without_rereading_the_others() {
    use object_store::{ObjectStoreExt, path::Path};
    let published_name = published(at(30)).name().to_string();
    let store = ProbeStore::new();
    put_event(&store, &registered(1, at(10)), "a").await;
    let gone = put_event(&store, &registered(2, at(20)), "b").await;
    put_event(&store, &published(at(30)), "c").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));
    log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();
    log.events(&names(&[&published_name]), at(3600))
        .await
        .unwrap();
    store.reset_gets();

    store.delete(&Path::from(gone.as_str())).await.unwrap();
    let published_rows = log
        .events(&names(&[&published_name]), at(3600))
        .await
        .unwrap();
    let registered_rows = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();

    assert_eq!(published_rows.len(), 1);
    assert_eq!(student_ids(&registered_rows), [student(1)]);
    assert_eq!(store.gets(), Vec::<String>::new());
}

/// (b) 1 回目の後に消えたキーの行は数えない。
#[tokio::test]
async fn rows_of_a_key_removed_since_the_last_query_are_not_returned() {
    use object_store::{ObjectStoreExt, path::Path};
    let store = ProbeStore::new();
    put_event(&store, &registered(1, at(10)), "a").await;
    let gone = put_event(&store, &registered(2, at(20)), "b").await;
    put_event(&store, &registered(3, at(30)), "c").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));
    let first = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();
    assert_eq!(first.len(), 3);
    store.reset_gets();

    store.delete(&Path::from(gone.as_str())).await.unwrap();
    let records = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();

    assert_eq!(student_ids(&records), [student(1), student(3)]);
    assert_eq!(
        store.gets(),
        Vec::<String>::new(),
        "消えたキーは読み直さない"
    );
}

/// (c) 2 回目に GET が 1 つ失敗したらエラー。キャッシュは前のままで、失敗を止めれば 1 回目の行は欠けない。
#[tokio::test]
async fn a_failed_get_returns_an_error_and_keeps_the_cache() {
    let store = ProbeStore::new();
    put_event(&store, &registered(1, at(10)), "a").await;
    put_event(&store, &registered(2, at(20)), "b").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));
    let first = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();
    assert_eq!(student_ids(&first), [student(1), student(2)]);

    put_event(&store, &registered(3, at(30)), "c").await;
    let broken = put_event(&store, &registered(4, at(40)), "d").await;
    store.fail_get(&broken);
    store.reset_gets();
    let failed = log.events(&names(&[REGISTERED]), at(3600)).await;

    let error = failed.expect_err("GET が失敗したら Err を返す（途中までの結果を返さない）");
    assert!(
        error
            .to_string()
            .starts_with("behavior event log unavailable"),
        "{error}"
    );
    assert!(
        store.gets().contains(&broken),
        "失敗させたキーを読もうとした"
    );

    store.stop_failing();
    let recovered = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();

    let ids = student_ids(&recovered);
    assert!(
        ids.contains(&student(1)) && ids.contains(&student(2)),
        "1 回目のキャッシュの行が欠けない: {ids:?}"
    );
    assert_eq!(
        ids,
        [student(1), student(2), student(3), student(4)],
        "失敗が止まれば足したキーも読める"
    );
}

#[tokio::test]
async fn events_not_in_names_are_not_returned() {
    let store = ProbeStore::new();
    put_event(&store, &registered(1, at(10)), "a").await;
    put_event(&store, &published(at(10)), "b").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));

    let records = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();

    assert_eq!(records.len(), 1);
    assert!(records.iter().all(|r| r.name == REGISTERED));
}

/// `until` までを返す。`until` ちょうどは入り、後は入らない。
#[tokio::test]
async fn rows_occurred_after_until_are_not_returned() {
    let store = ProbeStore::new();
    put_event(&store, &registered(1, at(100)), "a").await;
    put_event(&store, &registered(2, at(200)), "b").await;
    put_event(&store, &registered(3, at(201)), "c").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));

    let records = log.events(&names(&[REGISTERED]), at(200)).await.unwrap();

    assert_eq!(student_ids(&records), [student(1), student(2)]);
}

/// 同じ照会の間に `until` を変えても、キャッシュした行を `until` で絞り直す。
#[tokio::test]
async fn until_is_applied_to_cached_rows_too() {
    let store = ProbeStore::new();
    put_event(&store, &registered(1, at(100)), "a").await;
    put_event(&store, &registered(2, at(500)), "b").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));
    let all = log.events(&names(&[REGISTERED]), at(1000)).await.unwrap();
    assert_eq!(all.len(), 2);

    let early = log.events(&names(&[REGISTERED]), at(100)).await.unwrap();

    assert_eq!(student_ids(&early), [student(1)]);
}

#[tokio::test]
async fn an_empty_store_returns_no_rows() {
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(ProbeStore::new()));

    let records = log.events(&names(&[REGISTERED]), at(3600)).await.unwrap();

    assert!(records.is_empty());
}

/// 行から `BehaviorEventRecord` への写しは、`RecordingAnalyticsSink` から読んだものと同じ型の値になる
/// （`*_at` は Time、bool は Bool、数は Number、文字列は Text）。
#[tokio::test]
async fn a_line_becomes_the_typed_record() {
    let store = ProbeStore::new();
    put_event(&store, &call_ended(at(900)), "a").await;
    put_event(&store, &booking_created(at(60)), "b").await;
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store));

    let records = log
        .events(&names(&["call.ended", "booking.created"]), at(3600))
        .await
        .unwrap();

    let by_name: BTreeMap<_, _> = records.iter().map(|r| (r.name.as_str(), r)).collect();
    let call = &by_name["call.ended"].attributes;
    assert_eq!(call["occurred_at"], AttributeValue::Time(at(900)));
    assert_eq!(call["duration_sec"], AttributeValue::Number(1800.0));
    assert_eq!(call["packet_loss_rate"], AttributeValue::Number(1.5));
    assert_eq!(call["jitter_ms"], AttributeValue::Number(12.0));
    assert_eq!(call["disconnect_count"], AttributeValue::Number(2.0));
    assert_eq!(call["student_id"], AttributeValue::Text(student(1)));
    let booking = &by_name["booking.created"].attributes;
    assert_eq!(booking["is_trial"], AttributeValue::Bool(true));
    assert_eq!(booking["occurred_at"], AttributeValue::Time(at(60)));
}

/// 書いたもの（`ObjectStoreAnalyticsSink`）を読み戻すと、メモリの sink から読んだものと同じ記録になる。
#[tokio::test]
async fn reading_back_what_the_sink_wrote_equals_the_recorded_rows() {
    let store = Arc::new(ProbeStore::new());
    let sink = ObjectStoreAnalyticsSink::new(store.clone());
    let recording = RecordingAnalyticsSink::default();
    for event in [booking_created(at(60)), call_ended(at(900))] {
        sink.emit(event.clone()).await;
        recording.emit(event).await;
    }
    let from_store = ObjectStoreBehaviorEventLog::new(store);
    let from_memory = infra::RecordedBehaviorEventLog::new(recording);
    let wanted = names(&["booking.created", "call.ended"]);

    let mut stored = from_store.events(&wanted, at(3600)).await.unwrap();
    let mut recorded = from_memory.events(&wanted, at(3600)).await.unwrap();

    stored.sort_by(|a, b| a.name.cmp(&b.name));
    recorded.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(stored, recorded);
}

/// 初回の読み込みの測り（`cargo test -p infra --test it measure_ -- --ignored --nocapture`）。判定はせず、件数と時間を出す。
/// InMemory のストアなので、ネットワークと S3 の遅さは入らない（実物の staging は測っていない）。
#[tokio::test]
#[ignore = "測りだけ。--ignored で流す"]
async fn measure_first_and_second_query_with_10000_rows() {
    let store = ProbeStore::new();
    for object in 0..100u128 {
        let lines: String = (0..100u128)
            .map(|row| {
                let n = object * 100 + row;
                let event = registered(n, at(n as u64));
                format!(
                    "{}\n",
                    infra::analytics_event_payload::line(&event, &Default::default()).unwrap()
                )
            })
            .collect();
        let key = object_store::path::Path::from(format!(
            "events/{REGISTERED}/dt=1970-01-01/{object:032}.jsonl"
        ));
        object_store::ObjectStoreExt::put(&store, &key, lines.into())
            .await
            .unwrap();
    }
    let log = ObjectStoreBehaviorEventLog::new(Arc::new(store.clone()));

    let started = std::time::Instant::now();
    let first = log
        .events(&names(&[REGISTERED]), at(3600 * 24))
        .await
        .unwrap();
    let first_took = started.elapsed();
    let started = std::time::Instant::now();
    let second = log
        .events(&names(&[REGISTERED]), at(3600 * 24))
        .await
        .unwrap();
    let second_took = started.elapsed();

    println!(
        "測り: {} 行・100 オブジェクト 1 回目 {first_took:?}（GET {} 回）・2 回目 {second_took:?}",
        first.len(),
        store.gets().len()
    );
    assert_eq!(first.len(), 10_000);
    assert_eq!(second.len(), 10_000);
}
