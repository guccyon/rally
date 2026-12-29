use std::collections::{BTreeMap, BTreeSet};

use domain::{identity::AccountId, live_lesson::CallQualityCriteria};

use super::{
    CallQualityQuery, CallQualitySessionList, ListCallQualityError, LiveLessonSessionRepository,
    SessionCoachDisplayNameLookup, SessionStudentDisplayNameLookup,
    call_quality_scorer::CallQualityScorer,
};
use crate::{analytics::kpi::KpiCatalog, clock::Clock, scheduling::calendar_day};

/// 本部が通話品質の悪かった通話を見つける、通話品質の低い順のセッションの一覧のユースケース（admin-web の
/// `listCallQualitySessions`。本部だけが呼ぶ）。照会だけで、何も保存しない（スコアも保存しない）。
///
/// 終了の時刻の日付（日本時間）が期間に入る、終了して指標のあるセッションを読み（[`LiveLessonSessionRepository::find_ended_with_quality_between`]。
/// 選び方は domain の [`CallQualityCriteria::matches`]）、通話ごとのスコアを評価器で出す（式は kpi.yaml の
/// `call_quality_score`。[`CallQualityScorer`]）。期間の決め方は [`CallQualityQuery`]（省けば今日を含む 30 日。今日は
/// [`Clock`] の日本時間の日付）。件数は上限をかける前に数え、並べ方と上限は [`CallQualityCriteria::rank`]。残ったセッションの
/// コーチと代表の予約（開始した予約）の生徒の表示名を引いて添える。誰が呼べるか（本部だけ）は境界（interface）が確かめる。
pub struct ListCallQualitySessions<L, D, S, C> {
    sessions: L,
    coach_names: D,
    student_names: S,
    scorer: CallQualityScorer,
    clock: C,
}

impl<L, D, S, C> ListCallQualitySessions<L, D, S, C>
where
    L: LiveLessonSessionRepository,
    D: SessionCoachDisplayNameLookup,
    S: SessionStudentDisplayNameLookup,
    C: Clock,
{
    pub fn new(
        sessions: L,
        coach_names: D,
        student_names: S,
        catalog: KpiCatalog,
        clock: C,
    ) -> Self {
        Self {
            sessions,
            coach_names,
            student_names,
            scorer: CallQualityScorer::new(catalog),
            clock,
        }
    }

    pub async fn execute(
        &self,
        query: CallQualityQuery,
    ) -> Result<CallQualitySessionList, ListCallQualityError> {
        let (from, to, criteria) = query.resolve(|| calendar_day::of(self.clock.now()))?;
        let found = self
            .sessions
            .find_ended_with_quality_between(criteria.starts_at(), criteria.ends_at())
            .await?;
        let scored = self.scorer.score_all(
            found
                .into_iter()
                .filter(|session| criteria.matches(session))
                .collect(),
        )?;
        let total_count = scored.len();
        let low_quality_count = CallQualityCriteria::low_quality_count(&scored);
        let sessions = CallQualityCriteria::rank(scored);

        let (coach_display_names, student_display_names) = if sessions.is_empty() {
            (BTreeMap::new(), BTreeMap::new())
        } else {
            let coach_ids: BTreeSet<AccountId> =
                sessions.iter().map(|s| s.session().coach_id()).collect();
            let student_ids: BTreeSet<AccountId> =
                sessions.iter().map(|s| s.session().student_id()).collect();
            (
                self.coach_names
                    .find_coach_display_names(&coach_ids)
                    .await?,
                self.student_names
                    .find_student_display_names(&student_ids)
                    .await?,
            )
        };
        Ok(CallQualitySessionList {
            from,
            to,
            low_quality_threshold: CallQualityCriteria::LOW_QUALITY_THRESHOLD,
            limit: CallQualityCriteria::LIMIT,
            total_count,
            low_quality_count,
            sessions,
            coach_display_names,
            student_display_names,
        })
    }
}
