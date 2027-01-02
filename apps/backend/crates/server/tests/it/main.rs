//! server の結合テストを 1 つのテストバイナリにまとめる入口（Issue #1634）。
//! tests/ のファイルごとにバイナリを作るとリンクの時間と target の容量がかさむので、各ファイルをここで `mod` として読む。
//! テストのファイルを足したら、ここにも `mod` を足す（名前の順）。

mod ai_feedback;
mod analytics_destination;
mod auth;
mod booking_latenesses;
mod booking_practices;
mod bookings;
mod coach_acceptance;
mod coach_bookings;
mod coach_leaves;
mod coach_overview;
mod coach_profile;
mod coach_registrations;
mod coach_reply_phrases;
mod coach_reviews;
mod coach_slots;
mod coach_student_notes;
mod coach_time_off_notices;
mod coach_videos;
mod coaches;
mod entitlements;
mod favorite_coaches;
mod group_live_lessons;
mod group_slots;
mod headquarters_booking_details;
mod headquarters_bookings;
mod headquarters_cancel_reasons;
mod headquarters_cancelled_bookings;
mod headquarters_live_lesson_session_ends;
mod headquarters_live_lesson_sessions;
mod headquarters_student_cancel_answers;
mod healthz;
mod incomplete_coach_profiles;
mod lesson_menu_publications;
mod lesson_menus;
mod lesson_stats;
mod lessons;
mod live_lesson_quota;
mod live_lesson_sessions;
mod low_rated_reviews;
mod messaging;
mod my_booking_lesson_goals;
mod notifications;
mod overdue_live_lesson_sessions;
mod pending_video_reviews;
mod returned_video_reviews;
mod server_date;
mod signed_access_tokens;
mod slot_coach_introduction;
mod slot_lesson_menus;
mod slot_supply;
mod slots;
mod startup;
mod student_activity;
mod student_login;
mod student_next_actions;
mod student_profile;
mod students;
mod subscription_plan;
mod subscription_plans;
mod swimming;
mod unanswered_message_threads;
mod version;
mod video_call_backend;
mod videos;
mod walking_skeleton;
mod weekly_slots;

/// 試験で公開する枠の開始の日からの、公開する時刻より先の日数。枠の公開は開始が公開する時刻から 1 年（366 日）
/// 以内でなければ断られる（#1872）ので、固定の遠い日付（2099 年など）は使わず、時計の時刻からの相対にする。
/// 公開より後に時計を進める試験（最長 30 日）でも枠が始まらない長さにしてある。
const START_AHEAD_DAYS: u64 = 90;

/// 時計の時刻 `base` の `START_AHEAD_DAYS + n` 日後の UTC の日付（`YYYY-MM-DD`）。時計を固定した試験で、その時計から
/// 相対の枠の日付を作る。
pub fn day_from(base: std::time::SystemTime, n: u64) -> String {
    let at = base + std::time::Duration::from_secs((START_AHEAD_DAYS + n) * 24 * 60 * 60);
    time::OffsetDateTime::from(at).date().to_string()
}

/// 実際の現在時刻（`SystemClock`）の `START_AHEAD_DAYS + n` 日後の UTC の日付。試験の 1 回の実行の中では同じ日を返す
/// （実行が UTC の日付の変わり目をまたいでも、公開した枠の日と問い合わせの日がずれない）。
pub fn future_day(n: u64) -> String {
    static STARTED: std::sync::OnceLock<std::time::SystemTime> = std::sync::OnceLock::new();
    day_from(*STARTED.get_or_init(std::time::SystemTime::now), n)
}
