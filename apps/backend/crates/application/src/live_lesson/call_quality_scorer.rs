use std::{collections::BTreeMap, time::Duration};

use domain::live_lesson::{CallQualityScore, LiveLessonSession, ScoredCallSession};

use super::session_id_uuid;
use crate::{
    Unavailable,
    analytics::{
        AnalyticsEvent,
        kpi::{
            AttributeValue, BehaviorEventRecord, BehaviorEventSnapshot, KpiCatalog, KpiId,
            KpiOutcome, KpiPeriod, KpiRequest, KpiScope,
        },
    },
};

/// kpi.yaml の通話品質スコアの KPI の id。
const CALL_QUALITY_SCORE: &str = "call_quality_score";

/// 通話 1 件の品質スコアを、評価器（[`KpiCatalog`]）で出す（docs/adr/0018-call-quality-score-via-kpi-evaluator.md の追記）。
///
/// セッションが終了のときに発火した `call.ended`（[`AnalyticsEvent::CallEnded`] と同じ値）を行動イベント 1 行にし、
/// `call_quality_score` をその 1 行だけのスナップショットで評価する（`avg` の 1 行＝その通話のスコア）。式の解析と評価は
/// 評価器のままで、ここは式を持たない。評価の時刻は、その 1 行の `occurred_at`（終了の時刻）が今の期間に入るように
/// [`KpiCatalog::window`] から決める（期間の長さやずらしが kpi.yaml で変わっても入る）。
#[derive(Debug, Clone)]
pub(crate) struct CallQualityScorer {
    catalog: KpiCatalog,
}

impl CallQualityScorer {
    pub(crate) fn new(catalog: KpiCatalog) -> Self {
        Self { catalog }
    }

    /// `session`（終了して指標のあるもの）のスコア。指標がない・評価器が値を出さない・値が 0〜100 の外なら
    /// [`Unavailable`]（定義か評価器の誤りで、呼んだ人には直せない）。
    pub(crate) fn score(&self, session: &LiveLessonSession) -> Result<CallQualityScore, Unavailable> {
        let record = call_ended_record(session)?;
        let Some(AttributeValue::Time(occurred_at)) = record.attributes.get("occurred_at").cloned()
        else {
            return Err(Unavailable::new("call.ended に occurred_at がない"));
        };
        let request = KpiRequest {
            kpi: KpiId::new(CALL_QUALITY_SCORE),
            period: KpiPeriod::Current,
            scope: KpiScope::All,
        };
        // 期間は [end - window, end)。end が occurred_at の 1 秒後になる評価の時刻を求める
        let window = self
            .catalog
            .window(&request, occurred_at)
            .map_err(Unavailable::new)?;
        let shift = occurred_at
            .duration_since(window.end)
            .unwrap_or(Duration::ZERO);
        let computed_at = occurred_at + shift + Duration::from_secs(1);
        let result = self.catalog.evaluate(
            &BehaviorEventSnapshot::new(vec![record]),
            &request,
            computed_at,
        );
        match result.outcome {
            KpiOutcome::Value(raw) => CallQualityScore::from_evaluated(raw).ok_or_else(|| {
                Unavailable::new(format!("call_quality_score が 0〜100 の外: {raw}"))
            }),
            other => Err(Unavailable::new(format!(
                "call_quality_score の値が出ない: {other:?}"
            ))),
        }
    }

    /// `sessions` のそれぞれにスコアを添える（順は変えない）。
    pub(crate) fn score_all(
        &self,
        sessions: Vec<LiveLessonSession>,
    ) -> Result<Vec<ScoredCallSession>, Unavailable> {
        sessions
            .into_iter()
            .map(|session| {
                let score = self.score(&session)?;
                Ok(ScoredCallSession::new(session, score))
            })
            .collect()
    }
}

/// `session` の終了で発火した `call.ended` の 1 行（属性の名前は `specs/analytics/events.yaml` の `call.ended`）。
fn call_ended_record(session: &LiveLessonSession) -> Result<BehaviorEventRecord, Unavailable> {
    let (Some(quality), Some(ended_at), Some(duration)) =
        (session.quality(), session.ended_at(), session.duration())
    else {
        return Err(Unavailable::new("終了して指標のあるセッションでない"));
    };
    let event = AnalyticsEvent::CallEnded {
        student_id: session.student_id(),
        coach_id: session.coach_id(),
        booking_id: session.booking_id(),
        session_id: session.id(),
        duration_sec: duration.as_secs(),
        packet_loss_rate: quality.packet_loss_rate(),
        jitter_ms: quality.jitter_ms(),
        round_trip_ms: quality.round_trip_ms(),
        disconnect_count: quality.disconnect_count(),
        occurred_at: ended_at,
    };
    let number = |v: f64| AttributeValue::Number(v);
    let attributes: BTreeMap<String, AttributeValue> = [
        (
            "session_id",
            AttributeValue::Text(session_id_uuid::format(session.id())),
        ),
        ("duration_sec", number(duration.as_secs() as f64)),
        ("packet_loss_rate", number(quality.packet_loss_rate())),
        ("jitter_ms", number(f64::from(quality.jitter_ms()))),
        ("round_trip_ms", number(f64::from(quality.round_trip_ms()))),
        (
            "disconnect_count",
            number(f64::from(quality.disconnect_count())),
        ),
        ("occurred_at", AttributeValue::Time(ended_at)),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect();
    Ok(BehaviorEventRecord {
        name: event.name().to_owned(),
        attributes,
    })
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use domain::{
        identity::AccountId,
        live_lesson::{ConnectionQuality, SessionId},
        scheduling::BookingId,
    };

    use super::*;
    use crate::analytics::kpi::KpiDefinition;

    fn catalog(formula: &str, window: &str) -> KpiCatalog {
        KpiCatalog::parse(vec![KpiDefinition {
            id: KpiId::new(CALL_QUALITY_SCORE),
            ja: "通話品質スコア".to_owned(),
            north_star: false,
            formula: formula.to_owned(),
            inputs: vec!["call.ended".to_owned()],
            window: window.to_owned(),
            window_on: "e.occurred_at".to_owned(),
            direction: "up_is_good".to_owned(),
            note: None,
        }])
        .unwrap()
    }

    fn session(quality: Option<ConnectionQuality>) -> LiveLessonSession {
        let ended_at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        LiveLessonSession::restore(
            SessionId::from_u128(1),
            BookingId::from_u128(2),
            AccountId::from_u128(3),
            AccountId::from_u128(4),
            vec![],
            ended_at - Duration::from_secs(1800),
            quality.map(|q| (ended_at, q)),
        )
        .unwrap()
    }

    #[test]
    fn evaluates_the_formula_of_the_catalog_on_the_one_row() {
        // 式はテストの定義のもの（kpi.yaml と同じ式の突き合わせは tests/it/call_quality_score.rs）
        let scorer = CallQualityScorer::new(catalog(
            "from call.ended as e\navg(clamp(100 - 1 * e.disconnect_count - e.jitter_ms / 10, 0, 100))",
            "30d",
        ));
        let quality = ConnectionQuality::new(1.0, 25, 0, 3).unwrap();
        assert_eq!(scorer.score(&session(Some(quality))).unwrap().value(), 95);
    }

    #[test]
    fn the_one_row_is_in_the_window_whatever_its_length() {
        let quality = ConnectionQuality::new(0.0, 0, 0, 0).unwrap();
        for window in ["1d", "30d", "90d"] {
            let scorer = CallQualityScorer::new(catalog(
                "from call.ended as e\navg(100 - 10 * e.disconnect_count)",
                window,
            ));
            assert_eq!(
                scorer.score(&session(Some(quality))).unwrap().value(),
                100,
                "{window}"
            );
        }
    }

    #[test]
    fn a_session_without_quality_or_without_the_kpi_is_unavailable() {
        let scorer = CallQualityScorer::new(catalog(
            "from call.ended as e\navg(100 - 10 * e.disconnect_count)",
            "30d",
        ));
        assert!(scorer.score(&session(None)).is_err());
        let other = KpiCatalog::parse(vec![]).unwrap();
        let quality = ConnectionQuality::new(0.0, 0, 0, 0).unwrap();
        assert!(
            CallQualityScorer::new(other)
                .score(&session(Some(quality)))
                .is_err()
        );
    }

    #[test]
    fn a_value_out_of_0_to_100_is_unavailable() {
        let scorer = CallQualityScorer::new(catalog(
            "from call.ended as e\navg(100 + 10 * e.disconnect_count)",
            "30d",
        ));
        let quality = ConnectionQuality::new(0.0, 0, 0, 5).unwrap();
        assert!(scorer.score(&session(Some(quality))).is_err());
    }
}
