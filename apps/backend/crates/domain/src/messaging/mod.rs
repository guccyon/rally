//! messaging: メッセージ（specs/context-map.yaml）。
//!
//! 生徒と担当コーチの 1 対 1 のチャット。スレッド（glossary の message_thread。[`MessageThread`]）が集約で、
//! メッセージ（glossary の message。[`Message`]）の送信時刻と既読を持つ。チャットは会話でありレッスンのログでもあり、
//! メッセージには種類（[`MessageKind`]）がある: 本文、添削依頼、添削の返却（docs/adr/0009 の答え合わせ）、スタンプ
//! （[`Stamp`]。決まった 8 種類のどれかで、本文は持たない）。
//! 添削の有無・回数・状態は async-lesson の持ち物で、メッセージは動画・添削を ID で指すだけ。
//! 生徒が送ってよいか（月額はチャットが送り放題）の規則は
//! [`crate::entitlement::ContractType::unlimited_video_and_chat`] の 1 か所に置き、スレッドは答えに従う。
//! 不変条件の違反は [`MessagingError`] で返す（表示名など複数のコンテキストが共有する値の違反は [`crate::DomainError`]）。
//! 本部が見る、返信のないまま時間の過ぎたスレッドの基準は [`UnansweredThreadCriteria`]（本部はメッセージを読まない）で、
//! コーチ 1 人の様子に添えるその数（[`CoachUnansweredMessageThreadCount`]）と生徒 1 人の利用の様子に添えるその数
//! （[`StudentUnansweredMessageThreadCount`]）も同じ基準で数える。生徒の一覧を返事を待っているメッセージのある生徒に絞る
//! 条件（[`UnansweredStudentFilter`]）はその生徒の数で、コーチの一覧を返事のないメッセージのあるコーチに絞る条件
//! （[`UnansweredCoachFilter`]）はそのコーチの数で決める。
//! 通知（notification）と添付ファイルは扱わない。

mod coach_reply_phrase;
mod coach_reply_phrase_body;
mod coach_reply_phrase_change;
mod coach_reply_phrase_id;
mod coach_reply_phrase_revision;
mod coach_reply_phrase_title;
mod coach_unanswered_message_thread_count;
mod message;
mod message_author;
mod message_body;
mod message_content;
mod message_id;
mod message_kind;
mod message_sender;
mod message_thread;
mod message_thread_id;
mod messaging_error;
mod stamp;
mod student_unanswered_message_thread_count;
mod unanswered_coach_filter;
mod unanswered_student_filter;
mod unanswered_thread_criteria;

pub use coach_reply_phrase::CoachReplyPhrase;
pub use coach_reply_phrase_body::CoachReplyPhraseBody;
pub use coach_reply_phrase_change::CoachReplyPhraseChange;
pub use coach_reply_phrase_id::CoachReplyPhraseId;
pub use coach_reply_phrase_revision::CoachReplyPhraseRevision;
pub use coach_reply_phrase_title::CoachReplyPhraseTitle;
pub use coach_unanswered_message_thread_count::CoachUnansweredMessageThreadCount;
pub use message::Message;
pub use message_author::MessageAuthor;
pub use message_body::MessageBody;
pub use message_content::MessageContent;
pub use message_id::MessageId;
pub use message_kind::MessageKind;
pub use message_sender::MessageSender;
pub use message_thread::MessageThread;
pub use message_thread_id::MessageThreadId;
pub use messaging_error::MessagingError;
pub use stamp::Stamp;
pub use student_unanswered_message_thread_count::StudentUnansweredMessageThreadCount;
pub use unanswered_coach_filter::UnansweredCoachFilter;
pub use unanswered_student_filter::UnansweredStudentFilter;
pub use unanswered_thread_criteria::UnansweredThreadCriteria;
