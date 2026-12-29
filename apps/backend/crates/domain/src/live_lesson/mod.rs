//! live-lesson: 同期レッスン（specs/context-map.yaml）。
//!
//! 同期レッスン（glossary の live_lesson）の通話セッション（[`LiveLessonSession`]。結び付いた予約は [`SessionBooking`]、参加者の最初の入室は [`SessionJoin`]）と、終了時に記録する
//! 接続品質の生の指標（[`ConnectionQuality`]）。通話品質スコアの式はここに置かない（セマンティック層の
//! 1 か所。docs/adr/0002 Q1）。本部が見る、終わっていないまま時間の過ぎたセッションの基準は [`OverdueSessionCriteria`]、
//! 期間とコーチ・生徒・競技で見るセッションの記録の条件は [`SessionHistoryCriteria`]。本部が見る通話品質の条件（しきい値・期間・並べ方・
//! 上限・コーチ別の集計）は [`CallQualityCriteria`]、通話ごとのスコアの値は [`CallQualityScore`]（評価器が出した値を丸めたもの。式は持たない。
//! docs/adr/0018-call-quality-score-via-kpi-evaluator.md）。

mod call_quality_criteria;
mod call_quality_score;
mod coach_call_quality_summary;
mod connection_quality;
mod live_lesson_session;
mod overdue_session_criteria;
mod scored_call_session;
mod session_booking;
mod session_history_criteria;
mod session_id;
mod session_join;
mod session_status;

pub use call_quality_criteria::CallQualityCriteria;
pub use call_quality_score::CallQualityScore;
pub use coach_call_quality_summary::CoachCallQualitySummary;
pub use connection_quality::ConnectionQuality;
pub use live_lesson_session::LiveLessonSession;
pub use overdue_session_criteria::OverdueSessionCriteria;
pub use scored_call_session::ScoredCallSession;
pub use session_booking::SessionBooking;
pub use session_history_criteria::SessionHistoryCriteria;
pub use session_id::SessionId;
pub use session_join::SessionJoin;
pub use session_status::SessionStatus;
