use std::time::SystemTime;

use domain::{
    identity::AccountId,
    scheduling::{
        Booking, BookingCanceller, BookingId, CancellationDecision, SchedulingError,
        StudentCancelAnswer,
    },
};
use uuid::Uuid;

use super::{BookingRepository, QuotaGate, UpdateBookingError};
use crate::{
    Unavailable,
    analytics::{AnalyticsEvent, AnalyticsSink},
    clock::Clock,
    domain_event::{DomainEvent, DomainEventPublisher},
};

/// 予約のキャンセルの入力。`student_id` は認証した生徒のアカウント（役割の確認は境界が行う）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CancelBookingCommand {
    pub student_id: AccountId,
    pub booking_id: BookingId,
    /// 生徒が任意で付けた理由と一言（答えなしは `None`）。キャンセルの成否・回数の消費・イベントには効かない
    pub answer: Option<StudentCancelAnswer>,
}

#[derive(Debug)]
pub enum CancelBookingError {
    /// 予約がない
    BookingNotFound,
    /// キャンセルがドメインの不変条件を満たさない（別の生徒の予約、キャンセル済み）
    Invalid(SchedulingError),
    /// 保存先の障害
    Unavailable(Unavailable),
}

/// 予約のキャンセルのユースケース（student-app の `cancelBooking`）。
///
/// 予約とそのスロットを読み、domain の [`Booking::cancel`] でキャンセルして（確定済みならスロットを
/// `open` に戻す）、両方を保存する。回数を消費するかはキャンセル規定（domain の `CancellationPolicy`）が
/// 判定し、ここでは判定しない。判定に渡す「生徒がビデオ通話の枠を持つか」は、本人の予約の一覧の見込みと同じく
/// entitlement に問い合わせる（[`QuotaGate::has_live_lesson_quota`]。持たない生徒のキャンセルと、体験予約のキャンセルは回数を使わない）。保存したら判定を載せた境界間イベント `BookingCancelled` を発行し、行動イベント
/// `booking.cancelled` を 1 回発火する。拒否・保存の失敗ではどちらも出さない。受講権の消費は entitlement が
/// `BookingCancelled` を購読して行う。
pub struct CancelBooking<B, G, A, P, C> {
    bookings: B,
    quota: G,
    analytics: A,
    events: P,
    clock: C,
}

impl<B, G, A, P, C> CancelBooking<B, G, A, P, C>
where
    B: BookingRepository,
    G: QuotaGate,
    A: AnalyticsSink,
    P: DomainEventPublisher,
    C: Clock,
{
    pub fn new(bookings: B, quota: G, analytics: A, events: P, clock: C) -> Self {
        Self {
            bookings,
            quota,
            analytics,
            events,
            clock,
        }
    }

    pub async fn execute(
        &self,
        command: CancelBookingCommand,
    ) -> Result<Booking, CancelBookingError> {
        let now = self.clock.now();
        let has_live_lesson_quota = self
            .quota
            .has_live_lesson_quota(command.student_id)
            .await
            .map_err(CancelBookingError::Unavailable)?;
        let mut decision: Option<CancellationDecision> = None;
        let booking = self
            .bookings
            .update(command.booking_id, |booking, slot| {
                decision = Some(booking.cancel(
                    command.student_id,
                    slot,
                    now,
                    has_live_lesson_quota,
                    command.answer.clone(),
                )?);
                Ok(())
            })
            .await
            .map_err(|error| match error {
                UpdateBookingError::BookingNotFound => CancelBookingError::BookingNotFound,
                UpdateBookingError::Rejected(error) => CancelBookingError::Invalid(error),
                UpdateBookingError::Unavailable(error) => CancelBookingError::Unavailable(error),
            })?;
        let decision = decision.ok_or_else(|| {
            CancelBookingError::Unavailable(Unavailable::new(
                "保存先がキャンセルを適用せずに成功を返した",
            ))
        })?;

        self.events
            .publish(DomainEvent::BookingCancelled {
                event_id: Uuid::new_v4(),
                occurred_at: now,
                student_id: booking.student_id(),
                coach_id: booking.coach_id(),
                booking_id: booking.id(),
                consumes_quota: decision.consumes_quota,
                cancelled_at: now,
                cancelled_by: BookingCanceller::Student,
            })
            .await;
        self.analytics
            .emit(AnalyticsEvent::BookingCancelled {
                student_id: booking.student_id(),
                coach_id: booking.coach_id(),
                booking_id: booking.id(),
                slot_id: booking.slot_id(),
                hours_before_start: hours_before_start(booking.starts_at(), now),
                occurred_at: now,
            })
            .await;

        Ok(booking)
    }

    pub fn bookings(&self) -> &B {
        &self.bookings
    }

    pub fn analytics(&self) -> &A {
        &self.analytics
    }

    pub fn events(&self) -> &P {
        &self.events
    }
}

/// `booking.cancelled` の `hours_before_start`。`at` から `starts_at` までの時間を時間単位で切り捨てる
/// （`at` が開始後なら負）。
fn hours_before_start(starts_at: SystemTime, at: SystemTime) -> i64 {
    const NANOS_PER_HOUR: i128 = 3600 * 1_000_000_000;
    let nanos = match starts_at.duration_since(at) {
        Ok(before) => before.as_nanos() as i128,
        Err(after) => -(after.duration().as_nanos() as i128),
    };
    nanos.div_euclid(NANOS_PER_HOUR) as i64
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use domain::{
        catalog::Sport,
        entitlement::{
            Entitlement, EntitlementId, LiveLessonQuota, SubscriptionId, SubscriptionPlan,
            YearMonth,
        },
        scheduling::{
            BookingCancelReason, BookingCancelReasonNote, BookingStatus, Slot, SlotId, SlotStatus,
            StudentCancelAnswer,
        },
    };

    use super::*;
    use crate::{
        catalog::CatalogLessonMenuLookup,
        entitlement::EntitlementQuotaGate,
        in_memory::{
            FixedClock, InMemoryBookingRepository, InMemoryEntitlementRepository,
            InMemoryLessonMenuRepository, InMemorySlotRepository, RecordingAnalyticsSink,
            RecordingDomainEventPublisher,
        },
        scheduling::{ConfirmBooking, ConfirmBookingCommand, CreateBooking, CreateBookingCommand},
    };

    type UseCase = CancelBooking<
        InMemoryBookingRepository,
        EntitlementQuotaGate<InMemoryEntitlementRepository>,
        RecordingAnalyticsSink,
        RecordingDomainEventPublisher,
        FixedClock,
    >;

    const HOUR: Duration = Duration::from_secs(3600);
    const CREATED_AT: SystemTime = SystemTime::UNIX_EPOCH;
    const COACH: AccountId = AccountId::from_u128(7);
    const STUDENT: AccountId = AccountId::from_u128(1);
    const OTHER_STUDENT: AccountId = AccountId::from_u128(2);
    const SLOT: SlotId = SlotId::from_u128(10);

    /// スロットの開始時刻（作成の 100 時間後）
    fn starts_at() -> SystemTime {
        CREATED_AT + 100 * HOUR
    }

    /// `STUDENT` の月額（standard）の受講権（ビデオ通話の暦月の枠を持つ）。
    fn monthly() -> Entitlement {
        Entitlement::monthly(
            EntitlementId::from_u128(100),
            STUDENT,
            Sport::Tennis,
            SubscriptionId::from_u128(200),
            LiveLessonQuota::restore(
                SubscriptionPlan::Standard,
                YearMonth::new(1970, 1).unwrap(),
                [],
            )
            .unwrap(),
        )
        .unwrap()
    }

    /// 月額の受講権のある生徒で [`use_case_with`] する。
    async fn use_case(confirm: bool, before_start: Duration) -> (UseCase, Booking) {
        use_case_with(confirm, before_start, [monthly()]).await
    }

    /// 通常の予約で [`use_case_of`] する。
    async fn use_case_with(
        confirm: bool,
        before_start: Duration,
        entitlements: impl IntoIterator<Item = Entitlement>,
    ) -> (UseCase, Booking) {
        use_case_of(false, confirm, before_start, entitlements).await
    }

    /// 公開中のスロットを 1 つ置き、受講権のない生徒がそれを予約した状態（`is_trial` なら体験予約、`confirm` なら
    /// 確定済み）から始め、キャンセルの時点では受講権 `entitlements` を持つ生徒が開始の `before_start` 前に
    /// キャンセルするユースケースを返す。
    async fn use_case_of(
        is_trial: bool,
        confirm: bool,
        before_start: Duration,
        entitlements: impl IntoIterator<Item = Entitlement>,
    ) -> (UseCase, Booking) {
        let entitlements = InMemoryEntitlementRepository::with_entitlements(entitlements);
        let slots = InMemorySlotRepository::with_slots([Slot::publish(
            SLOT,
            COACH,
            Sport::Tennis,
            starts_at(),
            starts_at() + HOUR,
            domain::scheduling::SlotCapacity::ONE,
        )
        .unwrap()]);
        let bookings = InMemoryBookingRepository::new(slots);
        let mut booking = CreateBooking::new(
            bookings.clone(),
            CatalogLessonMenuLookup::new(InMemoryLessonMenuRepository::default()),
            crate::in_memory::FixedTrialUsage::default(),
            EntitlementQuotaGate::new(InMemoryEntitlementRepository::default()),
            RecordingAnalyticsSink::default(),
            FixedClock(CREATED_AT),
        )
        .execute(CreateBookingCommand {
            student_id: STUDENT,
            slot_id: SLOT,
            is_trial,
        })
        .await
        .unwrap();
        if confirm {
            booking = ConfirmBooking::new(
                bookings.clone(),
                EntitlementQuotaGate::new(InMemoryEntitlementRepository::default()),
                RecordingAnalyticsSink::default(),
                RecordingDomainEventPublisher::default(),
                FixedClock(CREATED_AT),
            )
            .execute(ConfirmBookingCommand {
                student_id: STUDENT,
                booking_id: booking.id(),
            })
            .await
            .unwrap();
        }
        let use_case = CancelBooking::new(
            bookings,
            EntitlementQuotaGate::new(entitlements),
            RecordingAnalyticsSink::default(),
            RecordingDomainEventPublisher::default(),
            FixedClock(starts_at() - before_start),
        );
        (use_case, booking)
    }

    fn command(student_id: AccountId, booking_id: BookingId) -> CancelBookingCommand {
        CancelBookingCommand {
            student_id,
            booking_id,
            answer: None,
        }
    }

    fn command_with(
        student_id: AccountId,
        booking_id: BookingId,
        answer: StudentCancelAnswer,
    ) -> CancelBookingCommand {
        CancelBookingCommand {
            answer: Some(answer),
            ..command(student_id, booking_id)
        }
    }

    fn consumes_quota(use_case: &UseCase) -> bool {
        match use_case.events().events().as_slice() {
            [DomainEvent::BookingCancelled { consumes_quota, .. }] => *consumes_quota,
            other => panic!("BookingCancelled が 1 件でない: {other:?}"),
        }
    }

    #[tokio::test]
    async fn cancelling_reopens_the_slot_and_publishes_booking_cancelled() {
        let before_start = 23 * HOUR;
        let (use_case, confirmed) = use_case(true, before_start).await;
        let cancelled_at = starts_at() - before_start;

        let booking = use_case
            .execute(command(STUDENT, confirmed.id()))
            .await
            .unwrap();

        assert_eq!(booking.status(), BookingStatus::Cancelled);
        assert_eq!(booking.cancelled_at(), Some(cancelled_at));
        assert_eq!(use_case.bookings().all(), vec![booking.clone()]);
        assert_eq!(
            use_case.bookings().slots().all()[0].status(),
            SlotStatus::Open,
            "キャンセルでスロットが公開中に戻る"
        );

        let events = use_case.events().events();
        assert_eq!(events.len(), 1, "BookingCancelled は 1 回だけ発行する");
        let DomainEvent::BookingCancelled {
            event_id,
            occurred_at,
            student_id,
            coach_id,
            booking_id,
            consumes_quota,
            cancelled_at: event_cancelled_at,
            cancelled_by,
        } = &events[0]
        else {
            panic!("{:?}", events[0]);
        };
        assert!(!event_id.is_nil());
        assert_eq!(
            (
                *occurred_at,
                *student_id,
                *coach_id,
                *booking_id,
                *event_cancelled_at
            ),
            (cancelled_at, STUDENT, COACH, booking.id(), cancelled_at)
        );
        assert!(
            *consumes_quota,
            "開始の 23 時間前のキャンセルは回数を消費する"
        );
        assert_eq!(*cancelled_by, BookingCanceller::Student);
        assert_eq!(events[0].name(), "BookingCancelled");

        let analytics = use_case.analytics().events();
        assert_eq!(
            analytics,
            vec![AnalyticsEvent::BookingCancelled {
                student_id: STUDENT,
                coach_id: COACH,
                booking_id: booking.id(),
                slot_id: SLOT,
                hours_before_start: 23,
                occurred_at: cancelled_at,
            }]
        );
        assert_eq!(analytics[0].name(), "booking.cancelled");
    }

    #[tokio::test]
    async fn cancelling_one_of_a_full_group_slot_reopens_it() {
        let slots = InMemorySlotRepository::with_slots([Slot::publish(
            SLOT,
            COACH,
            Sport::Tennis,
            starts_at(),
            starts_at() + HOUR,
            domain::scheduling::SlotCapacity::new(2).unwrap(),
        )
        .unwrap()]);
        let bookings = InMemoryBookingRepository::new(slots);
        let create = CreateBooking::new(
            bookings.clone(),
            CatalogLessonMenuLookup::new(InMemoryLessonMenuRepository::default()),
            crate::in_memory::FixedTrialUsage::default(),
            EntitlementQuotaGate::new(InMemoryEntitlementRepository::default()),
            RecordingAnalyticsSink::default(),
            FixedClock(CREATED_AT),
        );
        let confirm = ConfirmBooking::new(
            bookings.clone(),
            EntitlementQuotaGate::new(InMemoryEntitlementRepository::default()),
            RecordingAnalyticsSink::default(),
            RecordingDomainEventPublisher::default(),
            FixedClock(CREATED_AT),
        );
        let slot = || bookings.slots().all()[0].clone();
        let mut confirmed = Vec::new();
        for student_id in [STUDENT, OTHER_STUDENT] {
            let booking = create
                .execute(CreateBookingCommand {
                    student_id,
                    slot_id: SLOT,
                    is_trial: false,
                })
                .await
                .unwrap();
            assert_eq!(slot().status(), SlotStatus::Open);
            confirmed.push(
                confirm
                    .execute(ConfirmBookingCommand {
                        student_id,
                        booking_id: booking.id(),
                    })
                    .await
                    .unwrap(),
            );
        }
        assert_eq!(
            slot().status(),
            SlotStatus::Booked,
            "確定した予約が定員に達した"
        );

        let use_case = CancelBooking::new(
            bookings.clone(),
            EntitlementQuotaGate::new(InMemoryEntitlementRepository::default()),
            RecordingAnalyticsSink::default(),
            RecordingDomainEventPublisher::default(),
            FixedClock(starts_at() - 48 * HOUR),
        );
        use_case
            .execute(command(OTHER_STUDENT, confirmed[1].id()))
            .await
            .unwrap();
        assert_eq!(
            slot().status(),
            SlotStatus::Open,
            "空きができたら公開中に戻る"
        );
        assert_eq!(slot().remaining_seats(), 1);
        assert_eq!(
            bookings
                .find(confirmed[0].id())
                .await
                .unwrap()
                .unwrap()
                .status(),
            BookingStatus::Confirmed,
            "ほかの生徒の予約はそのまま"
        );
    }

    #[tokio::test]
    async fn consumes_quota_follows_the_cancellation_policy() {
        for (confirm, before_start, expected) in [
            (true, 23 * HOUR, true),
            (true, 25 * HOUR, false),
            (false, 23 * HOUR, true),
            (false, 25 * HOUR, false),
        ] {
            let (use_case, booking) = use_case(confirm, before_start).await;
            use_case
                .execute(command(STUDENT, booking.id()))
                .await
                .unwrap();
            assert_eq!(
                consumes_quota(&use_case),
                expected,
                "確定済み {confirm}・開始の {before_start:?} 前"
            );
            assert_eq!(
                use_case.bookings().slots().all()[0].status(),
                SlotStatus::Open
            );
        }
    }

    #[tokio::test]
    async fn cancelling_without_the_live_lesson_quota_never_consumes_quota() {
        // 受講権がない・ワンショットだけの生徒は、開始の 24 時間前より後でも回数を使わない（本人の予約の一覧の
        // cancel_consumes_quota と同じ判定）
        let one_shot =
            Entitlement::one_shot(EntitlementId::from_u128(101), STUDENT, Sport::Golf, 1).unwrap();
        for entitlements in [vec![], vec![one_shot]] {
            for (confirm, before_start) in
                [(true, 23 * HOUR), (false, 23 * HOUR), (true, 25 * HOUR)]
            {
                let (use_case, booking) =
                    use_case_with(confirm, before_start, entitlements.clone()).await;
                let cancelled = use_case
                    .execute(command(STUDENT, booking.id()))
                    .await
                    .unwrap();
                assert!(
                    !consumes_quota(&use_case),
                    "確定済み {confirm}・開始の {before_start:?} 前"
                );
                assert_eq!(
                    cancelled
                        .status_changes()
                        .last()
                        .and_then(|change| change.cancellation_decision()),
                    Some(CancellationDecision {
                        consumes_quota: false
                    }),
                    "getBooking が返す判定も同じ"
                );
            }
        }
    }

    #[tokio::test]
    async fn cancelling_a_trial_booking_after_subscribing_never_consumes_quota() {
        // 月額契約の前に取った体験予約は、月額契約して枠を持ったあとに開始の 24 時間前より後でキャンセルしても
        // 回数を使わない（#1798）
        for (confirm, before_start) in [(true, 23 * HOUR), (false, 23 * HOUR), (true, 25 * HOUR)] {
            let (use_case, trial) = use_case_of(true, confirm, before_start, [monthly()]).await;
            assert!(trial.is_trial());
            let cancelled = use_case
                .execute(command(STUDENT, trial.id()))
                .await
                .unwrap();
            assert!(
                !consumes_quota(&use_case),
                "確定済み {confirm}・開始の {before_start:?} 前"
            );
            assert_eq!(
                cancelled
                    .status_changes()
                    .last()
                    .and_then(|change| change.cancellation_decision()),
                Some(CancellationDecision {
                    consumes_quota: false
                })
            );
        }
    }

    #[tokio::test]
    async fn rejected_cancellation_changes_nothing_and_emits_nothing() {
        let (use_case, confirmed) = use_case(true, 25 * HOUR).await;

        let result = use_case
            .execute(command(OTHER_STUDENT, confirmed.id()))
            .await;
        assert!(
            matches!(
                result,
                Err(CancelBookingError::Invalid(
                    SchedulingError::BookingOfAnotherStudent
                ))
            ),
            "{result:?}"
        );
        let result = use_case
            .execute(command(STUDENT, BookingId::from_u128(99)))
            .await;
        assert!(
            matches!(result, Err(CancelBookingError::BookingNotFound)),
            "{result:?}"
        );
        assert_eq!(use_case.bookings().all(), vec![confirmed.clone()]);
        assert_eq!(
            use_case.bookings().slots().all()[0].status(),
            SlotStatus::Booked
        );
        assert!(use_case.events().events().is_empty());
        assert!(use_case.analytics().events().is_empty());

        // 2 回目のキャンセルは拒否し、イベントは最初の 1 回だけ
        use_case
            .execute(command(STUDENT, confirmed.id()))
            .await
            .unwrap();
        let result = use_case.execute(command(STUDENT, confirmed.id())).await;
        assert!(
            matches!(
                result,
                Err(CancelBookingError::Invalid(
                    SchedulingError::BookingAlreadyCancelled
                ))
            ),
            "{result:?}"
        );
        assert_eq!(use_case.events().events().len(), 1);
        assert_eq!(use_case.analytics().events().len(), 1);
    }

    fn answer(reason: BookingCancelReason, note: Option<&str>) -> StudentCancelAnswer {
        let note = note.map(|raw| BookingCancelReasonNote::new(raw).unwrap().unwrap());
        StudentCancelAnswer::new(reason, note).unwrap()
    }

    #[tokio::test]
    async fn the_answer_is_kept_on_the_returned_and_the_stored_booking() {
        for (confirm, given) in [
            (true, answer(BookingCancelReason::ScheduleConflict, None)),
            (false, answer(BookingCancelReason::AppTrouble, None)),
            (true, answer(BookingCancelReason::Other, None)),
            (
                true,
                answer(BookingCancelReason::Other, Some("引っ越しました")),
            ),
        ] {
            let (use_case, booking) = use_case(confirm, 23 * HOUR).await;
            let cancelled = use_case
                .execute(command_with(STUDENT, booking.id(), given.clone()))
                .await
                .unwrap();

            assert_eq!(cancelled.cancel_reason(), Some(given.reason()), "{given:?}");
            assert_eq!(cancelled.cancel_reason_note(), given.note(), "{given:?}");
            assert_eq!(
                use_case.bookings().all(),
                vec![cancelled],
                "保存した予約にも同じ答えが残る"
            );
        }
    }

    #[tokio::test]
    async fn no_answer_keeps_no_reason_and_no_note() {
        let (use_case, booking) = use_case(true, 23 * HOUR).await;
        let cancelled = use_case
            .execute(command(STUDENT, booking.id()))
            .await
            .unwrap();
        assert_eq!(cancelled.cancel_reason(), None);
        assert_eq!(cancelled.cancel_reason_note(), None);
    }

    #[tokio::test]
    async fn the_answer_does_not_change_the_events_or_the_decision() {
        for (confirm, before_start) in [
            (true, 23 * HOUR),
            (true, 25 * HOUR),
            (false, 23 * HOUR),
            (false, 25 * HOUR),
        ] {
            let (plain, booking) = use_case(confirm, before_start).await;
            plain.execute(command(STUDENT, booking.id())).await.unwrap();
            let expected_quota = consumes_quota(&plain);

            for given in [
                answer(BookingCancelReason::IllnessOrInjury, None),
                answer(BookingCancelReason::Other, Some("一言")),
            ] {
                let (use_case, booking) = use_case(confirm, before_start).await;
                use_case
                    .execute(command_with(STUDENT, booking.id(), given.clone()))
                    .await
                    .unwrap();

                assert_eq!(
                    consumes_quota(&use_case),
                    expected_quota,
                    "確定済み {confirm}・開始の {before_start:?} 前・{given:?}"
                );
                // `event_id` は毎回違うので、残りの中身を答えなしと並べる
                let strip = |events: Vec<DomainEvent>| -> Vec<(bool, SystemTime)> {
                    events
                        .into_iter()
                        .map(|event| match event {
                            DomainEvent::BookingCancelled {
                                consumes_quota,
                                cancelled_at,
                                ..
                            } => (consumes_quota, cancelled_at),
                            other => panic!("{other:?}"),
                        })
                        .collect()
                };
                assert_eq!(
                    strip(use_case.events().events()),
                    strip(plain.events().events())
                );
                // 予約 ID は毎回違うので、それ以外の中身を答えなしと並べる
                let strip_analytics = |events: Vec<AnalyticsEvent>| -> Vec<_> {
                    events
                        .into_iter()
                        .map(|event| match event {
                            AnalyticsEvent::BookingCancelled {
                                student_id,
                                coach_id,
                                slot_id,
                                hours_before_start,
                                occurred_at,
                                ..
                            } => (
                                student_id,
                                coach_id,
                                slot_id,
                                hours_before_start,
                                occurred_at,
                            ),
                            other => panic!("{other:?}"),
                        })
                        .collect()
                };
                assert_eq!(
                    strip_analytics(use_case.analytics().events()),
                    strip_analytics(plain.analytics().events()),
                    "booking.cancelled の中身も答えで変わらない"
                );
                assert_eq!(
                    use_case.bookings().slots().all()[0].status(),
                    plain.bookings().slots().all()[0].status()
                );
            }
        }
    }

    #[tokio::test]
    async fn a_rejected_cancellation_keeps_no_answer() {
        let (use_case, booking) = use_case(true, 23 * HOUR).await;
        let result = use_case
            .execute(command_with(
                OTHER_STUDENT,
                booking.id(),
                answer(BookingCancelReason::CoachMismatch, None),
            ))
            .await;
        assert!(matches!(result, Err(CancelBookingError::Invalid(_))));
        let stored = use_case.bookings().all();
        assert_eq!(stored[0].status(), BookingStatus::Confirmed);
        assert_eq!(stored[0].cancel_reason(), None);
        assert!(use_case.events().events().is_empty());
    }

    #[test]
    fn hours_before_start_rounds_down() {
        let start = starts_at();
        let minute = Duration::from_secs(60);
        assert_eq!(hours_before_start(start, start - 23 * HOUR), 23);
        assert_eq!(
            hours_before_start(start, start - 23 * HOUR - 59 * minute),
            23
        );
        assert_eq!(hours_before_start(start, start - minute), 0);
        assert_eq!(hours_before_start(start, start), 0);
        assert_eq!(hours_before_start(start, start + minute), -1);
        assert_eq!(hours_before_start(start, start + HOUR), -1);
        assert_eq!(hours_before_start(start, start + HOUR + minute), -2);
    }
}
