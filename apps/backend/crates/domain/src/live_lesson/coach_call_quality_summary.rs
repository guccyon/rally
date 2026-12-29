use crate::identity::AccountId;

/// コーチ 1 人の、期間内に終了して指標のあるセッションの通話品質の集計（admin-web の `CoachCallQuality`）。集め方と並べ方は
/// [`super::CallQualityCriteria::summarize_by_coach`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoachCallQualitySummary {
    coach_id: AccountId,
    session_count: u32,
    score_sum: u32,
    low_quality_count: u32,
}

impl CoachCallQualitySummary {
    /// セッションが 0 件の集計（[`Self::add`] で 1 件ずつ足す）。
    pub(super) const fn empty(coach_id: AccountId) -> Self {
        Self {
            coach_id,
            session_count: 0,
            score_sum: 0,
            low_quality_count: 0,
        }
    }

    /// スコア `score`（整数）のセッションを 1 件足す。`low_quality` は低品質か。
    pub(super) fn add(&mut self, score: u8, low_quality: bool) {
        self.session_count += 1;
        self.score_sum += u32::from(score);
        if low_quality {
            self.low_quality_count += 1;
        }
    }

    pub const fn coach_id(&self) -> AccountId {
        self.coach_id
    }

    /// 期間内に終了して指標のあるセッションの数（1 以上）。
    pub const fn session_count(&self) -> u32 {
        self.session_count
    }

    /// そのうち低品質のセッションの数。
    pub const fn low_quality_count(&self) -> u32 {
        self.low_quality_count
    }

    /// 通話ごとのスコア（整数）の平均（丸めない）。
    pub fn average_score(&self) -> f64 {
        f64::from(self.score_sum) / f64::from(self.session_count)
    }

    /// 低品質の割合（`low_quality_count` ÷ `session_count`。0〜1）。
    pub fn low_quality_rate(&self) -> f64 {
        f64::from(self.low_quality_count) / f64::from(self.session_count)
    }
}
