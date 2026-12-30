use super::{Slot, SlotId};

/// まとめ公開の 1 回の判定の結果。1 回に理由は 1 つ（外した → 過去 → 遠すぎ → 重なり の前の理由）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeriesOccurrenceOutcome {
    /// 公開できる（作ったスロット。判定の中でカレンダーに入っている）
    Publishable(Slot),
    /// 公開しない週として外した
    Excluded,
    /// 開始が現在時刻以前
    StartsInThePast,
    /// 開始が公開する時刻から 366 日より先
    StartsTooFarAhead,
    /// 既存の枠（`existing`）と重なる
    Overlaps { existing: SlotId },
}
