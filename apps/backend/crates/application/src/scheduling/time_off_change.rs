use domain::scheduling::{CoachTimeOffNotice, CoachTimeOffNoticeId};

/// 休みの予告の保存先（[`super::CoachTimeOffNoticeRepository::change`]）に、判定（`decide`）が返す書き込み。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeOffChange {
    /// 足す。同じ ID があれば置き換える
    Save(CoachTimeOffNotice),
    /// 消す（無くても成功）
    Delete(CoachTimeOffNoticeId),
    /// 何も変えない
    Nothing,
}
