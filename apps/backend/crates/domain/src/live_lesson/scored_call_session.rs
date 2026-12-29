use super::{CallQualityScore, LiveLessonSession};

/// 終了して指標のある通話セッションと、その通話の品質スコア（本部が見る通話品質の一覧の 1 行。admin-web の
/// `CallQualitySession`）。スコアは application が評価器で出す（[`CallQualityScore`]）。
#[derive(Debug, Clone, PartialEq)]
pub struct ScoredCallSession {
    session: LiveLessonSession,
    score: CallQualityScore,
}

impl ScoredCallSession {
    pub const fn new(session: LiveLessonSession, score: CallQualityScore) -> Self {
        Self { session, score }
    }

    pub const fn session(&self) -> &LiveLessonSession {
        &self.session
    }

    pub const fn score(&self) -> CallQualityScore {
        self.score
    }
}
