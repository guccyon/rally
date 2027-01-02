/// 休みの予告（[`super::CoachTimeOffNotice`]）を残す・直す・取り消すときに断る理由。
/// 判定の順は 終わった（[`Self::Ended`]）→ お休み中に直せる範囲の外（[`Self::StartLockedInProgress`]）→ 日付 → 重なり
/// （[`Self::Overlaps`]）。利用者に見せる文言・HTTP の状態・契約の code は境界（interface）が変種から決める。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoachTimeOffNoticeError {
    /// 終わりの日が始まりの日より前（日付から期間を作るときに application が写す）
    EndsBeforeStart,
    /// 期間が [`super::BookingPeriod::MAX_DAYS`] 日より長い（日付から期間を作るときに application が写す）
    TooLong,
    /// 始まりの日が今日より前
    StartsInPast,
    /// 始まりの日が今日から 1 年（365 日）より先
    TooFarAhead,
    /// お休み中に、終わりの日を昨日以前にした
    EndsBeforeToday,
    /// お休み中に、直せる範囲の外を変えた（ADR 0028 の案 A: 始まりの日）
    StartLockedInProgress,
    /// 同じコーチの終わっていないほかの予告と期間が重なる
    Overlaps,
    /// ひとことが [`super::CoachTimeOffMessage::MAX_CHARS`] 文字より長い
    MessageTooLong,
    /// 終わった予告は直せない・取り消せない
    Ended,
}
