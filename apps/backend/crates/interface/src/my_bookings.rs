//! `/bookings/me`。student-app の `GET /bookings/me`（`listMyBookings`。自分の予約の一覧）。生徒だけが呼べる。

use std::sync::Arc;

use application::{
    clock::Clock,
    entitlement::TrialUsageLookup,
    identity::TokenVerifier,
    scheduling::{
        BookingLatenessRepository, BookingLessonGoalRepository, BookingPracticeRepository,
        BookingRepository, CoachIntroductionLookup, ListMyBookings, QuotaGate,
    },
};
use axum::{Json, Router, extract::State, routing::get};
use domain::identity::Role;
use serde::Serialize;

use crate::{
    auth::{AuthenticatedAccount, TokenVerification, require_role},
    bookings::{BookingBody, student_app_booking_body},
    contract::date_time_to_contract,
    error::ApiError,
    my_booking_latenesses::{BookingLatenessResponse, lateness_body},
    my_booking_lesson_goals::{BookingLessonGoalResponse, lesson_goal_body},
    my_booking_practices::{
        BookingPracticeResponse, PreviousBookingPracticeResponse, practice_body,
        previous_practice_body,
    },
    slots::{StudentAppSlotBody, student_app_slot_body},
};

/// `/bookings/me` のハンドラーが使うユースケース。
pub struct MyBookingsState<B, I, G, R, C, L, P, N> {
    pub list_my_bookings: ListMyBookings<B, I, G, R, C, L, P, N>,
}

/// ハンドラーが共有する [`MyBookingsState`]。
type Shared<B, I, G, R, C, L, P, N> = Arc<MyBookingsState<B, I, G, R, C, L, P, N>>;

/// student-app の `MyBookingList`。
#[derive(Serialize)]
pub struct MyBookingListBody {
    bookings: Vec<MyBookingBody>,
    /// 生徒が今体験予約できるか（サーバーの判定。`createBooking` の 409 `trial_already_used` と同じ条件の否定）
    trial_available: bool,
}

/// student-app の `MyBooking`。
#[derive(Serialize)]
pub struct MyBookingBody {
    booking: BookingBody,
    slot: StudentAppSlotBody,
    /// 今キャンセルしたらビデオ通話の暦月の枠を使うか。キャンセルできない予約（キャンセル済み）は null
    cancel_consumes_quota: Option<bool>,
    /// この時刻より前のキャンセルなら枠を使わない境目（開始の 24 時間前）。境目のない予約は null
    free_cancel_until: Option<String>,
    /// 生徒が書いた「やりたいこと」。書いていない・キャンセル済みの予約は null
    lesson_goal: Option<BookingLessonGoalResponse>,
    /// 「やりたいこと」を書ける境目（開始時刻）。書けない予約（キャンセル済み・開始後）は null
    lesson_goal_editable_until: Option<String>,
    /// コーチが残した「次までの練習」。残していない・キャンセル済みの予約は null
    practice: Option<BookingPracticeResponse>,
    /// 「次の回」の予約にだけ載せる前回の回の練習。載せない予約は null
    previous_practice: Option<PreviousBookingPracticeResponse>,
    /// 生徒が知らせた「遅れの知らせ」。知らせていない・キャンセル済みの予約は null
    lateness: Option<BookingLatenessResponse>,
    /// 遅れを知らせられる時間の始まり（この時刻ちょうど以降。開始の 2 時間前）。確定済みでない予約は null
    lateness_notifiable_from: Option<String>,
    /// 遅れを知らせられる・取り消せる時間の終わり（この時刻より前。開始時刻）。確定済みでない予約は null
    lateness_notifiable_until: Option<String>,
}

/// `GET /bookings/me`。生徒だけが呼べる（役割は `require_role` の層が確かめる）。照会するのはトークンのアカウントの予約。
#[allow(clippy::type_complexity)]
pub async fn list_my_bookings<B, I, G, R, C, L, P, N>(
    State(state): State<Shared<B, I, G, R, C, L, P, N>>,
    account: AuthenticatedAccount,
) -> Result<Json<MyBookingListBody>, ApiError>
where
    B: BookingRepository,
    I: CoachIntroductionLookup,
    G: QuotaGate,
    R: TrialUsageLookup,
    C: Clock,
    L: BookingLessonGoalRepository,
    P: BookingPracticeRepository,
    N: BookingLatenessRepository,
{
    let list = state
        .list_my_bookings
        .execute(account.account_id())
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(MyBookingListBody {
        bookings: list
            .items
            .iter()
            .map(|(booking, slot)| {
                let cancellation = list.cancellations.get(&booking.id());
                let editable_until = list.lesson_goal_editable_until.get(&booking.id());
                let window = list.lateness_windows.get(&booking.id());
                let coach = list.coaches.get(&slot.coach_id());
                Ok(MyBookingBody {
                    booking: student_app_booking_body(
                        booking,
                        slot,
                        coach.map(|coach| &coach.display_name),
                    )?,
                    slot: student_app_slot_body(slot, coach, None)?,
                    cancel_consumes_quota: cancellation.map(|preview| preview.consumes_quota()),
                    free_cancel_until: cancellation
                        .and_then(|preview| preview.free_cancel_until())
                        .map(date_time_to_contract)
                        .transpose()?,
                    // キャンセル済みは保存先の読みに載らず null。開始後は書いてあれば本文を返し、境目だけ null（ADR 0023 決定 5）
                    lesson_goal: list
                        .lesson_goals
                        .get(&booking.id())
                        .map(lesson_goal_body)
                        .transpose()?,
                    lesson_goal_editable_until: editable_until
                        .copied()
                        .map(date_time_to_contract)
                        .transpose()?,
                    practice: list
                        .practices
                        .get(&booking.id())
                        .map(practice_body)
                        .transpose()?,
                    previous_practice: previous_practice(&list, booking.id())?,
                    lateness: list
                        .latenesses
                        .get(&booking.id())
                        .map(lateness_body)
                        .transpose()?,
                    lateness_notifiable_from: window
                        .map(|(from, _)| date_time_to_contract(*from))
                        .transpose()?,
                    lateness_notifiable_until: window
                        .map(|(_, until)| date_time_to_contract(*until))
                        .transpose()?,
                })
            })
            .collect::<Result<_, ApiError>>()?,
        trial_available: list.trial_available,
    }))
}

/// 生徒の自分の予約の一覧（student-app の `GET /bookings/me`）のルーター。組み立て用のクレートは他の機能のルーターと
/// `merge` する（同じ検証器を渡す）。
///
/// `GET /bookings/me` は生徒だけ。
pub fn my_bookings_router<B, I, G, R, C, L, P, N, T>(
    list_my_bookings: ListMyBookings<B, I, G, R, C, L, P, N>,
    tokens: T,
) -> Router
where
    B: BookingRepository + 'static,
    I: CoachIntroductionLookup + 'static,
    G: QuotaGate + 'static,
    R: TrialUsageLookup + 'static,
    C: Clock + 'static,
    L: BookingLessonGoalRepository + 'static,
    P: BookingPracticeRepository + 'static,
    N: BookingLatenessRepository + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/bookings/me",
            get(self::list_my_bookings::<B, I, G, R, C, L, P, N>),
        )
        .route_layer(require_role(&[Role::Student]))
        .with_state(Arc::new(MyBookingsState { list_my_bookings }))
        .layer(TokenVerification::layer(tokens))
}

/// 「次の回」の予約 `next` に載せる前回の回の練習。
fn previous_practice(
    list: &application::scheduling::MyBookingList,
    next: domain::scheduling::BookingId,
) -> Result<Option<PreviousBookingPracticeResponse>, ApiError> {
    let Some((previous, practice)) = list.previous_practices.get(&next) else {
        return Ok(None);
    };
    let Some(starts_at) = list.previous_practice_starts_at.get(previous) else {
        return Ok(None);
    };
    previous_practice_body(*previous, *starts_at, practice).map(Some)
}
