use domain::scheduling::SchedulingError;

use crate::Unavailable;

/// 毎週のまとめ公開（確かめる・公開する）の失敗。
#[derive(Debug)]
pub enum PublishWeeklySlotsError {
    /// 入力がドメインの不変条件を満たさない（回数・長さ・開始と終了、外す週が並びに無い・全部の週を外す、
    /// 結びつけるメニューが枠に合わない）
    Invalid(SchedulingError),
    /// 結びつけるレッスンメニューがない
    LessonMenuNotFound,
    /// 保存先の障害
    Unavailable(Unavailable),
}

impl From<SchedulingError> for PublishWeeklySlotsError {
    fn from(error: SchedulingError) -> Self {
        Self::Invalid(error)
    }
}
