//! messaging のユースケースとポート。

mod chat_gate;
pub mod coach_reply_phrase_id_uuid;
mod coach_reply_phrase_repository;
mod create_my_reply_phrase;
mod create_my_reply_phrase_command;
mod create_my_reply_phrase_error;
mod delete_my_reply_phrase;
mod delete_my_reply_phrase_command;
mod delete_my_reply_phrase_error;
mod list_message_threads;
mod list_messages;
mod list_my_reply_phrases;
mod list_unanswered_message_threads;
mod mark_message_thread_read;
pub mod message_id_uuid;
pub mod message_thread_id_uuid;
mod message_thread_list;
mod message_thread_subscriber;
mod message_thread_subscriber_error;
mod messaging_coach_unanswered_message_thread_count_lookup;
mod messaging_student_unanswered_message_thread_count_lookup;
mod new_coach_reply_phrase;
mod open_message_thread;
mod reply_phrase_create_error;
mod reply_phrase_save_error;
#[cfg(test)]
mod reply_phrase_test_support;
mod repository;
mod send_message;
mod thread_coach_display_name_lookup;
mod thread_student_display_name_lookup;
mod unanswered_thread_list;
mod update_message_thread_error;
mod update_my_reply_phrase;
mod update_my_reply_phrase_command;
mod update_my_reply_phrase_error;

pub use chat_gate::ChatGate;
pub use coach_reply_phrase_repository::CoachReplyPhraseRepository;
pub use create_my_reply_phrase::CreateMyReplyPhrase;
pub use create_my_reply_phrase_command::CreateMyReplyPhraseCommand;
pub use create_my_reply_phrase_error::CreateMyReplyPhraseError;
pub use delete_my_reply_phrase::DeleteMyReplyPhrase;
pub use delete_my_reply_phrase_command::DeleteMyReplyPhraseCommand;
pub use delete_my_reply_phrase_error::DeleteMyReplyPhraseError;
pub use list_message_threads::{
    ListMessageThreads, ListMessageThreadsError, ListMessageThreadsQuery,
};
pub use list_messages::{ListMessages, ListMessagesError, ListMessagesQuery};
pub use list_my_reply_phrases::ListMyReplyPhrases;
pub use list_unanswered_message_threads::ListUnansweredMessageThreads;
pub use mark_message_thread_read::{
    MarkMessageThreadRead, MarkMessageThreadReadCommand, MarkMessageThreadReadError,
};
pub use message_thread_list::MessageThreadList;
pub use message_thread_subscriber::MessageThreadSubscriber;
pub use message_thread_subscriber_error::MessageThreadSubscriberError;
pub use messaging_coach_unanswered_message_thread_count_lookup::MessagingCoachUnansweredMessageThreadCountLookup;
pub use messaging_student_unanswered_message_thread_count_lookup::MessagingStudentUnansweredMessageThreadCountLookup;
pub use new_coach_reply_phrase::NewCoachReplyPhrase;
pub use open_message_thread::{
    OpenMessageThread, OpenMessageThreadCommand, OpenMessageThreadError,
};
pub use reply_phrase_create_error::ReplyPhraseCreateError;
pub use reply_phrase_save_error::ReplyPhraseSaveError;
pub use repository::MessageThreadRepository;
pub use send_message::{SendMessage, SendMessageCommand, SendMessageError, SentMessage};
pub use thread_coach_display_name_lookup::ThreadCoachDisplayNameLookup;
pub use thread_student_display_name_lookup::ThreadStudentDisplayNameLookup;
pub use unanswered_thread_list::UnansweredThreadList;
pub use update_message_thread_error::UpdateMessageThreadError;
pub use update_my_reply_phrase::UpdateMyReplyPhrase;
pub use update_my_reply_phrase_command::UpdateMyReplyPhraseCommand;
pub use update_my_reply_phrase_error::UpdateMyReplyPhraseError;
