/// 予約（[`super::Booking`]）をキャンセルした理由。外部での文字列表現は境界のアダプタが決める。
///
/// 本部のキャンセル（コーチのお休み）は [`Self::CoachLeave`] を残す。生徒が自分でしたキャンセルは、任意の答え
/// （[`super::StudentCancelAnswer`]）があれば生徒が付けられる理由（[`Self::is_student_selectable`]）を持ち、答えなかった・
/// 理由を残し始める前のキャンセルは理由を持たない（[`super::Booking::cancel_reason`] が `None`）。どのキャンセルにどの理由を
/// 付けるかは [`super::Booking`] の 1 か所で決める。値は足しうる（値を消す・意味を変えると過去の行の読みが変わる）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BookingCancelReason {
    /// コーチのお休み（[`super::CoachLeave`]）で本部がキャンセルした
    CoachLeave,
    /// 生徒の予定が合わなくなった
    ScheduleConflict,
    /// 生徒の体調やけが
    IllnessOrInjury,
    /// 生徒がコーチと合わなかった
    CoachMismatch,
    /// 生徒がアプリを使いにくい・うまく動かない
    AppTrouble,
    /// そのほか（生徒が一言 [`super::BookingCancelReasonNote`] を添えられる）
    Other,
}

impl BookingCancelReason {
    /// 生徒が自分のキャンセルに付けられる理由か（本部のキャンセルの理由 [`Self::CoachLeave`] は付けられない）。
    /// 生徒・コーチ向けの応答に出さない理由の判定もこれを使う（本部だけが読む）。
    pub const fn is_student_selectable(self) -> bool {
        match self {
            Self::CoachLeave => false,
            Self::ScheduleConflict
            | Self::IllnessOrInjury
            | Self::CoachMismatch
            | Self::AppTrouble
            | Self::Other => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_coach_leave_is_not_selectable_by_students() {
        assert!(!BookingCancelReason::CoachLeave.is_student_selectable());
        for reason in [
            BookingCancelReason::ScheduleConflict,
            BookingCancelReason::IllnessOrInjury,
            BookingCancelReason::CoachMismatch,
            BookingCancelReason::AppTrouble,
            BookingCancelReason::Other,
        ] {
            assert!(reason.is_student_selectable(), "{reason:?}");
        }
    }
}
