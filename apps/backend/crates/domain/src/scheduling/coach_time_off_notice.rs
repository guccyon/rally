use std::time::SystemTime;

use super::{
    BookingPeriod, CoachTimeOffMessage, CoachTimeOffNoticeError, CoachTimeOffNoticeId,
    CoachTimeOffStatus, TimeOffWindow,
};
use crate::identity::AccountId;

/// 休みの予告（glossary の coach_time_off_notice）。コーチが前もって生徒に知らせる、しばらくレッスンを休む期間と任意の
/// ひとこと。本部の「コーチのお休み」（[`super::CoachLeave`]）とは別の集約で、予約・枠には何も効かせない（ADR 0028）。
///
/// 期間は日付（日本時間）の始まりの日の 0 時から終わりの日の翌日の 0 時まで（[`BookingPeriod`]。1〜31 日）。状態は保存せず
/// 今から導く（[`Self::status`]）。規則:
/// - 始まりの日は今日から 365 日先まで（お休み中に直すときは、始まりの日を変えないので見ない）
/// - 同じコーチの終わっていないほかの予告と重ならない（開始を含み終了を含まない比べ方。隣り合うのはよい）
/// - お休み中に直せるのは終わりの日（今日以降）とひとことだけ（ADR 0028 の案 A）。この範囲の判定は [`Self::revise`] の 1 か所
/// - 終わった予告は直せず、取り消せない
///
/// 判定の順は [`CoachTimeOffNoticeError::Ended`] → [`CoachTimeOffNoticeError::StartLockedInProgress`] → 日付 →
/// [`CoachTimeOffNoticeError::Overlaps`]。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachTimeOffNotice {
    id: CoachTimeOffNoticeId,
    coach_id: AccountId,
    period: BookingPeriod,
    message: CoachTimeOffMessage,
    created_at: SystemTime,
    updated_at: SystemTime,
}

impl CoachTimeOffNotice {
    /// 新しい予告。`others` はそのコーチの保存済みの予告（終わったものは重なりに数えない）。作った・直した時刻は `window.now`。
    pub fn create(
        id: CoachTimeOffNoticeId,
        coach_id: AccountId,
        period: BookingPeriod,
        message: CoachTimeOffMessage,
        window: &TimeOffWindow,
        others: &[CoachTimeOffNotice],
    ) -> Result<Self, CoachTimeOffNoticeError> {
        ensure_start_in_range(period, window)?;
        ensure_no_overlap(id, period, window, others)?;
        Ok(Self {
            id,
            coach_id,
            period,
            message,
            created_at: window.now,
            updated_at: window.now,
        })
    }

    /// 保存先から読み戻す（規則は確かめない）。
    pub fn restore(
        id: CoachTimeOffNoticeId,
        coach_id: AccountId,
        period: BookingPeriod,
        message: CoachTimeOffMessage,
        created_at: SystemTime,
        updated_at: SystemTime,
    ) -> Self {
        Self {
            id,
            coach_id,
            period,
            message,
            created_at,
            updated_at,
        }
    }

    /// 期間とひとことを置き換えた予告（ID・コーチ・作った時刻は同じ、直した時刻は `window.now`）。`others` に自分が
    /// 入っていても重なりには数えない。
    pub fn revise(
        &self,
        period: BookingPeriod,
        message: CoachTimeOffMessage,
        window: &TimeOffWindow,
        others: &[CoachTimeOffNotice],
    ) -> Result<Self, CoachTimeOffNoticeError> {
        match self.status(window.now) {
            CoachTimeOffStatus::Ended => return Err(CoachTimeOffNoticeError::Ended),
            CoachTimeOffStatus::InProgress => {
                // お休み中に直せる範囲（ADR 0028 の案 A: 終わりの日とひとこと）。範囲の判定はここの 1 か所だけ
                if period.starts_at() != self.period.starts_at() {
                    return Err(CoachTimeOffNoticeError::StartLockedInProgress);
                }
                if period.ends_at() <= window.today_start {
                    return Err(CoachTimeOffNoticeError::EndsBeforeToday);
                }
            }
            CoachTimeOffStatus::Upcoming => ensure_start_in_range(period, window)?,
        }
        ensure_no_overlap(self.id, period, window, others)?;
        Ok(Self {
            period,
            message,
            updated_at: window.now,
            ..self.clone()
        })
    }

    /// 終わる前なら取り消せる（これから・お休み中）。終わっていれば [`CoachTimeOffNoticeError::Ended`]。
    pub fn ensure_withdrawable(&self, now: SystemTime) -> Result<(), CoachTimeOffNoticeError> {
        match self.status(now) {
            CoachTimeOffStatus::Ended => Err(CoachTimeOffNoticeError::Ended),
            CoachTimeOffStatus::Upcoming | CoachTimeOffStatus::InProgress => Ok(()),
        }
    }

    /// `now` の状態（始まりちょうどからお休み中、終わりちょうどから終わった）。
    pub fn status(&self, now: SystemTime) -> CoachTimeOffStatus {
        if now < self.period.starts_at() {
            CoachTimeOffStatus::Upcoming
        } else if now < self.period.ends_at() {
            CoachTimeOffStatus::InProgress
        } else {
            CoachTimeOffStatus::Ended
        }
    }

    /// 生徒・コーチの一覧に出るか（終わっていない）。
    pub fn is_visible(&self, now: SystemTime) -> bool {
        self.status(now) != CoachTimeOffStatus::Ended
    }

    pub fn id(&self) -> CoachTimeOffNoticeId {
        self.id
    }

    pub fn coach_id(&self) -> AccountId {
        self.coach_id
    }

    pub fn period(&self) -> BookingPeriod {
        self.period
    }

    pub fn message(&self) -> &CoachTimeOffMessage {
        &self.message
    }

    pub fn created_at(&self) -> SystemTime {
        self.created_at
    }

    pub fn updated_at(&self) -> SystemTime {
        self.updated_at
    }
}

/// 始まりが今日の 0 時から今日 + 365 日の 0 時まで（両端を含む）。
fn ensure_start_in_range(
    period: BookingPeriod,
    window: &TimeOffWindow,
) -> Result<(), CoachTimeOffNoticeError> {
    if period.starts_at() < window.today_start {
        return Err(CoachTimeOffNoticeError::StartsInPast);
    }
    if period.starts_at() > window.latest_start {
        return Err(CoachTimeOffNoticeError::TooFarAhead);
    }
    Ok(())
}

/// `id` 以外の、終わっていない予告と重ならない。
fn ensure_no_overlap(
    id: CoachTimeOffNoticeId,
    period: BookingPeriod,
    window: &TimeOffWindow,
    others: &[CoachTimeOffNotice],
) -> Result<(), CoachTimeOffNoticeError> {
    let overlaps = others.iter().any(|other| {
        other.id != id
            && other.is_visible(window.now)
            && period.starts_at() < other.period.ends_at()
            && other.period.starts_at() < period.ends_at()
    });
    if overlaps {
        return Err(CoachTimeOffNoticeError::Overlaps);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::{
        identity::AccountId,
        scheduling::{
            BookingPeriod, CoachTimeOffMessage, CoachTimeOffNoticeError, CoachTimeOffNoticeId,
            CoachTimeOffStatus, TimeOffWindow,
        },
    };

    use CoachTimeOffNoticeError as E;

    const COACH: AccountId = AccountId::from_u128(7);
    const ID: CoachTimeOffNoticeId = CoachTimeOffNoticeId::from_u128(1);
    const OTHER_ID: CoachTimeOffNoticeId = CoachTimeOffNoticeId::from_u128(2);

    /// 日本時間の 0 時に見立てた「n 日目」。
    fn day(n: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + BookingPeriod::DAY * n as u32
    }

    /// `[start, end_exclusive)` 日目の期間（始まりの日の 0 時から終わりの日の翌日の 0 時まで）。
    fn period(start: u64, end_exclusive: u64) -> BookingPeriod {
        BookingPeriod::new(day(start), day(end_exclusive)).unwrap()
    }

    /// 「今日」が `today` 日目で、その 3 時の窓。始まりは今日から 365 日先まで。
    fn window(today: u64) -> TimeOffWindow {
        TimeOffWindow {
            today_start: day(today),
            latest_start: day(today + 365),
            now: day(today) + Duration::from_secs(3 * 3600),
        }
    }

    fn message(text: &str) -> CoachTimeOffMessage {
        CoachTimeOffMessage::parse(Some(text.to_owned())).unwrap()
    }

    fn no_message() -> CoachTimeOffMessage {
        CoachTimeOffMessage::parse(None).unwrap()
    }

    /// 今日が `today` 日目のときに、期間 `[start, end)` で残した予告。
    fn created(today: u64, start: u64, end: u64) -> CoachTimeOffNotice {
        CoachTimeOffNotice::create(
            ID,
            COACH,
            period(start, end),
            message("旅行です"),
            &window(today),
            &[],
        )
        .unwrap()
    }

    /// 別の予告（`OTHER_ID`）。重なりの相手。
    fn other(start: u64, end: u64) -> CoachTimeOffNotice {
        CoachTimeOffNotice::create(
            OTHER_ID,
            COACH,
            period(start, end),
            no_message(),
            // 始まりの日を「今日」にした窓で作る（470 日目からの相手も 1 年先の上限に掛からない）
            &window(start),
            &[],
        )
        .unwrap()
    }

    // ---- create: 日付の境目 ----

    #[test]
    fn create_keeps_the_input_and_stamps_the_time() {
        let notice = created(100, 110, 117);
        assert_eq!(notice.id(), ID);
        assert_eq!(notice.coach_id(), COACH);
        assert_eq!(notice.period(), period(110, 117));
        assert_eq!(notice.message().as_str(), Some("旅行です"));
        assert_eq!(notice.created_at(), window(100).now);
        assert_eq!(notice.updated_at(), window(100).now);
    }

    #[test]
    fn create_accepts_a_start_today_and_a_start_exactly_365_days_ahead() {
        // 今日（100 日目）から始まる
        assert!(
            CoachTimeOffNotice::create(
                ID,
                COACH,
                period(100, 101),
                no_message(),
                &window(100),
                &[]
            )
            .is_ok()
        );
        // 今日 + 365 日（465 日目）から始まる
        assert!(
            CoachTimeOffNotice::create(
                ID,
                COACH,
                period(465, 466),
                no_message(),
                &window(100),
                &[]
            )
            .is_ok()
        );
    }

    #[test]
    fn create_rejects_a_start_before_today_or_after_365_days() {
        let w = window(100);
        let create = |start: SystemTime, end: SystemTime| {
            CoachTimeOffNotice::create(
                ID,
                COACH,
                BookingPeriod::new(start, end).unwrap(),
                no_message(),
                &w,
                &[],
            )
        };
        // 昨日から
        assert_eq!(create(day(99), day(101)).unwrap_err(), E::StartsInPast);
        // 今日の 0 時の 1 秒前から
        assert_eq!(
            create(day(100) - Duration::from_secs(1), day(101)).unwrap_err(),
            E::StartsInPast
        );
        // 今日 + 365 日の 1 秒後から
        assert_eq!(
            create(day(465) + Duration::from_secs(1), day(467)).unwrap_err(),
            E::TooFarAhead
        );
        // 366 日目から
        assert_eq!(create(day(466), day(467)).unwrap_err(), E::TooFarAhead);
    }

    #[test]
    fn create_accepts_the_longest_period_of_31_days() {
        let longest = CoachTimeOffNotice::create(
            ID,
            COACH,
            period(110, 110 + u64::from(BookingPeriod::MAX_DAYS)),
            no_message(),
            &window(100),
            &[],
        );
        assert!(longest.is_ok());
    }

    // ---- 重なり ----

    #[test]
    fn create_rejects_any_overlap_with_an_existing_notice() {
        // 相手は 110 日目から 116 日目まで（[110, 117)）
        let others = [other(110, 117)];
        for (start, end) in [
            (110, 117), // 同じ
            (109, 111), // 前から 1 日かかる
            (116, 120), // 最後の日だけ重なる
            (112, 113), // 中に入る
            (105, 130), // 包む
            (110, 111), // 1 日だけで始まりの日と同じ
        ] {
            assert_eq!(
                CoachTimeOffNotice::create(
                    ID,
                    COACH,
                    period(start, end),
                    no_message(),
                    &window(100),
                    &others
                )
                .unwrap_err(),
                E::Overlaps,
                "[{start}, {end})"
            );
        }
    }

    #[test]
    fn adjacent_periods_do_not_overlap() {
        let others = [other(110, 117)];
        // 前の終わりの日（116）の翌日（117）から始まる
        assert!(
            CoachTimeOffNotice::create(
                ID,
                COACH,
                period(117, 120),
                no_message(),
                &window(100),
                &others
            )
            .is_ok()
        );
        // 次の始まりの日（110）の前日（109）までで終わる
        assert!(
            CoachTimeOffNotice::create(
                ID,
                COACH,
                period(105, 110),
                no_message(),
                &window(100),
                &others
            )
            .is_ok()
        );
    }

    #[test]
    fn create_checks_every_existing_notice() {
        let others = [other(110, 112), other(120, 125)];
        assert_eq!(
            CoachTimeOffNotice::create(
                ID,
                COACH,
                period(124, 126),
                no_message(),
                &window(100),
                &others
            )
            .unwrap_err(),
            E::Overlaps
        );
        assert!(
            CoachTimeOffNotice::create(
                ID,
                COACH,
                period(112, 120),
                no_message(),
                &window(100),
                &others
            )
            .is_ok()
        );
    }

    // ---- 状態の導出 ----

    #[test]
    fn status_is_derived_from_now_at_the_boundaries() {
        let notice = created(100, 110, 117);
        let tick = Duration::from_nanos(1);
        let cases = [
            (day(110) - tick, CoachTimeOffStatus::Upcoming, true),
            (day(110), CoachTimeOffStatus::InProgress, true),
            (day(117) - tick, CoachTimeOffStatus::InProgress, true),
            (day(117), CoachTimeOffStatus::Ended, false),
            (day(200), CoachTimeOffStatus::Ended, false),
        ];
        for (now, status, visible) in cases {
            assert_eq!(notice.status(now), status, "{now:?}");
            assert_eq!(notice.is_visible(now), visible, "{now:?}");
        }
    }

    #[test]
    fn withdrawable_until_the_last_instant_before_it_ends() {
        let notice = created(100, 110, 117);
        assert_eq!(notice.ensure_withdrawable(day(105)), Ok(()));
        assert_eq!(notice.ensure_withdrawable(day(110)), Ok(()));
        assert_eq!(
            notice.ensure_withdrawable(day(117) - Duration::from_nanos(1)),
            Ok(())
        );
        assert_eq!(notice.ensure_withdrawable(day(117)), Err(E::Ended));
    }

    // ---- revise: これから ----

    #[test]
    fn revising_an_upcoming_notice_replaces_everything_and_keeps_the_identity() {
        let notice = created(100, 110, 117);
        let revised = notice
            .revise(period(120, 125), message("やっぱり延期"), &window(105), &[])
            .unwrap();
        assert_eq!(revised.id(), ID);
        assert_eq!(revised.coach_id(), COACH);
        assert_eq!(revised.period(), period(120, 125));
        assert_eq!(revised.message().as_str(), Some("やっぱり延期"));
        assert_eq!(revised.created_at(), notice.created_at());
        assert_eq!(revised.updated_at(), window(105).now);
    }

    #[test]
    fn revise_applies_the_same_date_rules_to_an_upcoming_notice() {
        let notice = created(100, 110, 117);
        let w = window(100);
        assert_eq!(
            notice
                .revise(period(99, 101), no_message(), &w, &[])
                .unwrap_err(),
            E::StartsInPast
        );
        assert_eq!(
            notice
                .revise(period(466, 467), no_message(), &w, &[])
                .unwrap_err(),
            E::TooFarAhead
        );
        assert!(
            notice
                .revise(period(100, 131), no_message(), &w, &[])
                .is_ok()
        );
        assert!(
            notice
                .revise(period(465, 466), no_message(), &w, &[])
                .is_ok()
        );
    }

    #[test]
    fn revise_ignores_itself_but_not_the_other_notices() {
        let notice = created(100, 110, 117);
        // others に自分が入っていても重なりにならない（同じ期間のまま直せる・延ばせる）
        let with_self = [notice.clone()];
        assert!(
            notice
                .revise(period(110, 120), no_message(), &window(100), &with_self)
                .is_ok()
        );
        // 別の予告とは重なる
        let with_other = [notice.clone(), other(120, 125)];
        assert_eq!(
            notice
                .revise(period(110, 121), no_message(), &window(100), &with_other)
                .unwrap_err(),
            E::Overlaps
        );
        // 隣り合うのはよい
        assert!(
            notice
                .revise(period(110, 120), no_message(), &window(100), &with_other)
                .is_ok()
        );
    }

    // ---- revise: お休み中（案 A: 始まりの日は変えられない。終わりの日とひとことは直せる） ----

    /// 今日は 100 日目。95 日目から 104 日目まで（[95, 105)）のお休み中の予告。
    fn in_progress() -> CoachTimeOffNotice {
        created(90, 95, 105)
    }

    #[test]
    fn in_progress_notice_can_change_the_end_and_the_message() {
        let notice = in_progress();
        let w = window(100);
        assert_eq!(notice.status(w.now), CoachTimeOffStatus::InProgress);
        // 延ばす
        let longer = notice
            .revise(period(95, 110), message("延びます"), &w, &[])
            .unwrap();
        assert_eq!(longer.period(), period(95, 110));
        assert_eq!(longer.message().as_str(), Some("延びます"));
        assert_eq!(longer.created_at(), notice.created_at());
        assert_eq!(longer.updated_at(), w.now);
        // 終わりの日を今日にする（早く戻る。ends_at は 101 日目 0 時）
        assert!(
            notice
                .revise(period(95, 101), message("旅行です"), &w, &[])
                .is_ok()
        );
        // ひとことだけ消す
        assert!(
            notice
                .revise(period(95, 105), no_message(), &w, &[])
                .is_ok()
        );
    }

    #[test]
    fn in_progress_notice_cannot_move_its_start() {
        let notice = in_progress();
        let w = window(100);
        for start in [94, 96, 100, 101] {
            assert_eq!(
                notice
                    .revise(period(start, 105), message("旅行です"), &w, &[])
                    .unwrap_err(),
                E::StartLockedInProgress,
                "start {start}"
            );
        }
    }

    #[test]
    fn in_progress_notice_keeps_its_past_start_without_tripping_starts_in_past() {
        // 始まりの日（95）は今日（100）より前だが、変えていなければ StartsInPast にならない
        assert!(
            in_progress()
                .revise(period(95, 120), no_message(), &window(100), &[])
                .is_ok()
        );
    }

    #[test]
    fn in_progress_notice_cannot_end_before_today() {
        let notice = in_progress();
        let w = window(100);
        // 終わりの日が昨日（99 日目。ends_at は 100 日目 0 時）
        assert_eq!(
            notice
                .revise(period(95, 100), no_message(), &w, &[])
                .unwrap_err(),
            E::EndsBeforeToday
        );
        // 終わりの日が今日（ends_at は 101 日目 0 時）は通る
        assert!(
            notice
                .revise(period(95, 101), no_message(), &w, &[])
                .is_ok()
        );
    }

    #[test]
    fn in_progress_notice_still_checks_overlaps_with_the_other_notices() {
        let notice = in_progress();
        let others = [other(110, 115)];
        assert_eq!(
            notice
                .revise(period(95, 111), no_message(), &window(100), &others)
                .unwrap_err(),
            E::Overlaps
        );
        assert!(
            notice
                .revise(period(95, 110), no_message(), &window(100), &others)
                .is_ok()
        );
    }

    #[test]
    fn a_notice_that_starts_today_is_in_progress_and_its_start_is_locked() {
        let notice = created(100, 100, 103);
        let w = window(100);
        assert_eq!(notice.status(w.now), CoachTimeOffStatus::InProgress);
        assert_eq!(
            notice
                .revise(period(101, 103), no_message(), &w, &[])
                .unwrap_err(),
            E::StartLockedInProgress
        );
        assert!(
            notice
                .revise(period(100, 105), no_message(), &w, &[])
                .is_ok()
        );
    }

    // ---- revise: 終わった ----

    #[test]
    fn an_ended_notice_cannot_be_revised_at_all() {
        // [95, 100) は 100 日目 0 時ちょうどに終わる
        let notice = created(90, 95, 100);
        let at_the_end = TimeOffWindow {
            now: day(100),
            ..window(100)
        };
        assert_eq!(notice.status(at_the_end.now), CoachTimeOffStatus::Ended);
        assert_eq!(
            notice
                .revise(period(95, 110), no_message(), &at_the_end, &[])
                .unwrap_err(),
            E::Ended
        );
        // 1 日あとでも同じ
        assert_eq!(
            notice
                .revise(period(95, 110), no_message(), &window(101), &[])
                .unwrap_err(),
            E::Ended
        );
    }

    // ---- 判定の順: Ended → StartLockedInProgress → 日付 → Overlaps ----

    #[test]
    fn ended_wins_over_every_other_reason() {
        let notice = created(90, 95, 100);
        // 始まりを変え（ロック）・過去で・重なる入力でも Ended
        let others = [other(95, 120)];
        assert_eq!(
            notice
                .revise(period(96, 97), no_message(), &window(101), &others)
                .unwrap_err(),
            E::Ended
        );
    }

    #[test]
    fn start_locked_wins_over_the_date_rules_and_overlaps() {
        let notice = in_progress(); // 今日は 100
        let others = [other(90, 94)];
        // 始まりを変えた（94: 今日より前・重なる）入力は、日付・重なりより先に StartLockedInProgress
        assert_eq!(
            notice
                .revise(period(93, 99), no_message(), &window(100), &others)
                .unwrap_err(),
            E::StartLockedInProgress
        );
    }

    #[test]
    fn date_rules_win_over_overlaps() {
        let w = window(100);
        // これから: 始まりが過去で、しかも重なる → StartsInPast
        let upcoming = created(100, 110, 117);
        let others = [other(90, 99)];
        assert_eq!(
            upcoming
                .revise(period(98, 99), no_message(), &w, &others)
                .unwrap_err(),
            E::StartsInPast
        );
        // これから: 始まりが 1 年より先で、しかも重なる → TooFarAhead
        let far = [other(470, 480)];
        assert_eq!(
            upcoming
                .revise(period(470, 471), no_message(), &w, &far)
                .unwrap_err(),
            E::TooFarAhead
        );
        // お休み中: 終わりの日が昨日以前で、しかも重なる → EndsBeforeToday
        let running = in_progress();
        let overlapping = [other(96, 97)];
        assert_eq!(
            running
                .revise(period(95, 99), no_message(), &w, &overlapping)
                .unwrap_err(),
            E::EndsBeforeToday
        );
    }

    #[test]
    fn create_checks_dates_before_overlaps() {
        let others = [other(90, 99)];
        assert_eq!(
            CoachTimeOffNotice::create(
                ID,
                COACH,
                period(98, 99),
                no_message(),
                &window(100),
                &others
            )
            .unwrap_err(),
            E::StartsInPast
        );
    }
}
