use std::collections::{BTreeMap, BTreeSet};

use domain::{identity::AccountId, live_lesson::CallQualityCriteria};

use super::{
    CallQualityQuery, CoachCallQualityList, ListCallQualityError, LiveLessonSessionRepository,
    SessionCoachDisplayNameLookup, call_quality_scorer::CallQualityScorer,
};
use crate::{analytics::kpi::KpiCatalog, clock::Clock, scheduling::calendar_day};

/// 本部がどのコーチに低品質の通話が偏っているかを見る、コーチ別の通話品質の集計のユースケース（admin-web の
/// `listCoachCallQuality`。本部だけが呼ぶ）。照会だけで、何も保存しない。
///
/// 対象・期間・スコアは [`super::ListCallQualitySessions`] と同じ（上限はかけない）。集め方と並べ方は domain の
/// [`CallQualityCriteria::summarize_by_coach`]。平均は通話ごとの整数のスコアの平均。載せたコーチの表示名を引いて添える。
pub struct ListCoachCallQuality<L, D, C> {
    sessions: L,
    coach_names: D,
    scorer: CallQualityScorer,
    clock: C,
}

impl<L, D, C> ListCoachCallQuality<L, D, C>
where
    L: LiveLessonSessionRepository,
    D: SessionCoachDisplayNameLookup,
    C: Clock,
{
    pub fn new(sessions: L, coach_names: D, catalog: KpiCatalog, clock: C) -> Self {
        Self {
            sessions,
            coach_names,
            scorer: CallQualityScorer::new(catalog),
            clock,
        }
    }

    pub async fn execute(
        &self,
        query: CallQualityQuery,
    ) -> Result<CoachCallQualityList, ListCallQualityError> {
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
        let coaches = CallQualityCriteria::summarize_by_coach(&scored);
        let coach_display_names = if coaches.is_empty() {
            BTreeMap::new()
        } else {
            let coach_ids: BTreeSet<AccountId> = coaches.iter().map(|c| c.coach_id()).collect();
            self.coach_names
                .find_coach_display_names(&coach_ids)
                .await?
        };
        Ok(CoachCallQualityList {
            from,
            to,
            low_quality_threshold: CallQualityCriteria::LOW_QUALITY_THRESHOLD,
            coaches,
            coach_display_names,
        })
    }
}
