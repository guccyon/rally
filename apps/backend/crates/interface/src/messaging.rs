//! `/message-threads`。student-app と admin-web（コーチ）の、生徒と担当コーチの 1 対 1 のチャット
//! （`listMessageThreads`・`listMessages`・`sendMessage`・`markMessageThreadRead`）。両方のアプリで同じ操作・同じ形で、
//! admin-web の `MessageThread` だけに、コーチがまだ返事をしていないか（`unanswered`）が足してある（担当コーチが
//! 呼んだときだけ出す）。student-app の `MessageThread` だけに、担当コーチの表示名（`coach_display_name`）が足してある
//! （一覧を生徒が呼び、コーチのアカウントが引けたときだけ出す。引けなければ項目ごと出さない）。
//!
//! 役割では絞らず、スレッドの当事者（生徒・担当コーチ）かをユースケースが確かめる。当事者でないアカウントには
//! スレッドがあることも知らせない（404）。生徒がチャットの送り放題（月額）を持たなければ送信は 403
//! `chat_not_entitled`。
//!
//! メッセージは種類（`kind`）と種類ごとの中身を返す: 本文（`text`）、添削依頼（`video_review_request`。`video_id`）、
//! 添削の返却（`video_review_returned`。`video_id`・`review_id`）、スタンプ（`stamp`。`stamp_id`）。添削依頼・返却
//! （messaging が async-lesson の境界間イベントから足す）とスタンプの `body` には、種類を知らない版のクライアント向けの
//! 短い説明（[`message::message_content_text`]）を入れる（契約の `body` は必須）。
//!
//! 送信（`sendMessage`）は本文（`body`）かスタンプ（`stamp_id`）のどちらか 1 つ。両方・どちらもなし・知らないスタンプの
//! ID は 422。
//! システムが流したメッセージ（今は流す処理がない）は `sender_role` を `system`、`sender_id` を nil UUID で返す。

use std::sync::Arc;

use application::{
    analytics::AnalyticsSink,
    async_lesson::{video_id_uuid, video_review_id_uuid},
    clock::Clock,
    domain_event::DomainEventPublisher,
    identity::{TokenVerifier, account_id_uuid},
    messaging::{
        ChatGate, ListMessageThreads, ListMessageThreadsError, ListMessageThreadsQuery,
        ListMessages, ListMessagesError, ListMessagesQuery, MarkMessageThreadRead,
        MarkMessageThreadReadCommand, MarkMessageThreadReadError, MessageThreadRepository,
        SendMessage, SendMessageCommand, SendMessageError, ThreadCoachDisplayNameLookup,
        ThreadStudentDisplayNameLookup, message_id_uuid, message_thread_id_uuid,
    },
};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    routing::{get, post},
};
use domain::{
    identity::AccountId,
    messaging::{Message, MessageBody, MessageContent, MessageThread, MessageThreadId},
};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{AuthenticatedAccount, TokenVerification},
    contract::{
        SYSTEM_MESSAGE_SENDER_ID, date_time_to_contract, message_author_to_contract,
        message_kind_to_contract, stamp_from_contract, stamp_to_contract,
    },
    error::ApiError,
    message,
    messaging_error::thread_not_found,
};

/// `/message-threads` のハンドラーが使うユースケース。
pub struct MessagingState<T, N, Nc, G, A, P, C> {
    pub list_message_threads: ListMessageThreads<T, N, Nc>,
    pub list_messages: ListMessages<T>,
    pub send_message: SendMessage<T, G, A, P, C>,
    pub mark_message_thread_read: MarkMessageThreadRead<T, C>,
}

/// ハンドラーが共有する [`MessagingState`]。
type Shared<T, N, Nc, G, A, P, C> = Arc<MessagingState<T, N, Nc, G, A, P, C>>;

/// student-app・admin-web の `SendMessageRequest`。本文かスタンプのどちらか 1 つ（[`send_message_content`]）。
#[derive(Deserialize)]
pub struct SendMessageRequest {
    body: Option<String>,
    stamp_id: Option<String>,
}

/// student-app・admin-web の `Message`（domain の [`MessageBody`] と名前が重ならないよう `Json` を付ける）。
/// `video_id`・`review_id`・`stamp_id` は種類（`kind`）が持つときだけ出す。
#[derive(Serialize)]
pub struct MessageJson {
    message_id: String,
    thread_id: String,
    sender_id: String,
    sender_role: &'static str,
    kind: &'static str,
    body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    video_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    review_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stamp_id: Option<&'static str>,
    sent_at: String,
    read_at: Option<String>,
}

/// student-app・admin-web の `MessageThread`。`unread_count` は呼んだアカウントにとっての未読の数。
/// `unanswered`（admin-web だけの項目）は呼んだのが担当コーチのときだけ出す（student-app の契約は変えない）。
/// `student_display_name`（admin-web だけの項目）は一覧を担当コーチが呼び、生徒のアカウントが引けたときだけ出す。
/// `coach_display_name`（student-app だけの項目）は `listMessageThreads` を生徒が呼び、担当コーチのアカウントが引けたときだけ出す
/// （`markMessageThreadRead` の応答と、コーチが呼んだ応答には出さない）。
#[derive(Serialize)]
pub struct MessageThreadJson {
    thread_id: String,
    student_id: String,
    coach_id: String,
    opened_at: String,
    last_message: Option<MessageJson>,
    unread_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    unanswered: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    student_display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    coach_display_name: Option<String>,
}

/// student-app・admin-web の `MessageThreadList`。
#[derive(Serialize)]
pub struct MessageThreadListJson {
    threads: Vec<MessageThreadJson>,
}

/// student-app・admin-web の `MessageList`。
#[derive(Serialize)]
pub struct MessageListJson {
    thread_id: String,
    messages: Vec<MessageJson>,
}

/// `GET /message-threads`。認証したアカウントが当事者のスレッドを返す。担当コーチには未返信のスレッドを上に、
/// 残りを最後の出来事の新しい順に（並べ方は [`ListMessageThreads`]）。
pub async fn list_message_threads<T, N, Nc, G, A, P, C>(
    State(state): State<Shared<T, N, Nc, G, A, P, C>>,
    account: AuthenticatedAccount,
) -> Result<Json<MessageThreadListJson>, ApiError>
where
    T: MessageThreadRepository,
    N: ThreadStudentDisplayNameLookup,
    Nc: ThreadCoachDisplayNameLookup,
    G: ChatGate,
    A: AnalyticsSink,
    P: DomainEventPublisher,
    C: Clock,
{
    let threads = state
        .list_message_threads
        .execute(ListMessageThreadsQuery {
            account_id: account.account_id(),
        })
        .await
        .map_err(|error| match error {
            ListMessageThreadsError::Unavailable(error) => ApiError::internal(error),
        })?;
    Ok(Json(MessageThreadListJson {
        threads: threads
            .threads
            .iter()
            .map(|thread| {
                let mut json = thread_json(thread, account.account_id())?;
                if thread.coach_id() == account.account_id() {
                    json.student_display_name = threads
                        .student_display_names
                        .get(&thread.student_id())
                        .map(|name| name.as_str().to_string());
                }
                if thread.student_id() == account.account_id() {
                    json.coach_display_name = threads
                        .coach_display_names
                        .get(&thread.coach_id())
                        .map(|name| name.as_str().to_string());
                }
                Ok(json)
            })
            .collect::<Result<_, ApiError>>()?,
    }))
}

/// `GET /message-threads/{thread_id}/messages`。スレッドの当事者がメッセージを送った順に読む（既読にはしない）。
pub async fn list_messages<T, N, Nc, G, A, P, C>(
    State(state): State<Shared<T, N, Nc, G, A, P, C>>,
    account: AuthenticatedAccount,
    Path(thread_id): Path<String>,
) -> Result<Json<MessageListJson>, ApiError>
where
    T: MessageThreadRepository,
    N: ThreadStudentDisplayNameLookup,
    Nc: ThreadCoachDisplayNameLookup,
    G: ChatGate,
    A: AnalyticsSink,
    P: DomainEventPublisher,
    C: Clock,
{
    let thread = state
        .list_messages
        .execute(ListMessagesQuery {
            account_id: account.account_id(),
            thread_id: parse_thread_id(&thread_id)?,
        })
        .await
        .map_err(|error| match error {
            ListMessagesError::ThreadNotFound => thread_not_found(),
            // 当事者でないスレッドは、あることも知らせない（crate::messaging_error）
            ListMessagesError::Invalid(error) => error.into(),
            ListMessagesError::Unavailable(error) => ApiError::internal(error),
        })?;
    Ok(Json(MessageListJson {
        thread_id: message_thread_id_uuid::format(thread.id()),
        messages: thread
            .messages()
            .iter()
            .map(|message| message_json(&thread, message))
            .collect::<Result<_, _>>()?,
    }))
}

/// `POST /message-threads/{thread_id}/messages`。スレッドの当事者がメッセージ（本文かスタンプ）を送る。月額の生徒は
/// 送り放題。
pub async fn send_message<T, N, Nc, G, A, P, C>(
    State(state): State<Shared<T, N, Nc, G, A, P, C>>,
    account: AuthenticatedAccount,
    Path(thread_id): Path<String>,
    request: Result<Json<SendMessageRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<MessageJson>), ApiError>
where
    T: MessageThreadRepository,
    N: ThreadStudentDisplayNameLookup,
    Nc: ThreadCoachDisplayNameLookup,
    G: ChatGate,
    A: AnalyticsSink,
    P: DomainEventPublisher,
    C: Clock,
{
    let thread_id = parse_thread_id(&thread_id)?;
    let Json(request) =
        request.map_err(|rejection| ApiError::validation_failed(rejection.body_text()))?;
    let command = SendMessageCommand {
        sender_id: account.account_id(),
        thread_id,
        content: send_message_content(request)?,
    };

    let sent = state
        .send_message
        .execute(command)
        .await
        .map_err(|error| match error {
            SendMessageError::ThreadNotFound => thread_not_found(),
            // 状態と code は crate::messaging_error が決める
            SendMessageError::Invalid(error) => error.into(),
            SendMessageError::Unavailable(error) => ApiError::internal(error),
        })?;
    Ok((
        StatusCode::CREATED,
        Json(message_json(&sent.thread, &sent.message)?),
    ))
}

/// `POST /message-threads/{thread_id}/read`。スレッドの当事者が、相手から届いたメッセージをすべて既読にする。
pub async fn mark_message_thread_read<T, N, Nc, G, A, P, C>(
    State(state): State<Shared<T, N, Nc, G, A, P, C>>,
    account: AuthenticatedAccount,
    Path(thread_id): Path<String>,
) -> Result<Json<MessageThreadJson>, ApiError>
where
    T: MessageThreadRepository,
    N: ThreadStudentDisplayNameLookup,
    Nc: ThreadCoachDisplayNameLookup,
    G: ChatGate,
    A: AnalyticsSink,
    P: DomainEventPublisher,
    C: Clock,
{
    let thread = state
        .mark_message_thread_read
        .execute(MarkMessageThreadReadCommand {
            reader_id: account.account_id(),
            thread_id: parse_thread_id(&thread_id)?,
        })
        .await
        .map_err(|error| match error {
            MarkMessageThreadReadError::ThreadNotFound => thread_not_found(),
            MarkMessageThreadReadError::Invalid(error) => error.into(),
            MarkMessageThreadReadError::Unavailable(error) => ApiError::internal(error),
        })?;
    Ok(Json(thread_json(&thread, account.account_id())?))
}

/// 送るメッセージの中身。本文とスタンプのどちらか 1 つで、両方・どちらもなしは 422。本文の不変条件の違反と知らない
/// スタンプの ID も 422。
fn send_message_content(request: SendMessageRequest) -> Result<MessageContent, ApiError> {
    match (request.body, request.stamp_id) {
        (Some(body), None) => Ok(MessageContent::Text(MessageBody::new(body)?)),
        (None, Some(stamp_id)) => Ok(MessageContent::Stamp(stamp_from_contract(&stamp_id)?)),
        (Some(_), Some(_)) => Err(ApiError::validation_failed(
            "本文とスタンプはどちらか 1 つだけ送る",
        )),
        (None, None) => Err(ApiError::validation_failed("本文かスタンプを送る")),
    }
}

/// 契約に 422 はない（パスの ID）ので、UUID でない ID はないスレッドとして扱う。
fn parse_thread_id(text: &str) -> Result<MessageThreadId, ApiError> {
    message_thread_id_uuid::parse(text).map_err(|_| thread_not_found())
}

fn thread_json(thread: &MessageThread, reader: AccountId) -> Result<MessageThreadJson, ApiError> {
    Ok(MessageThreadJson {
        thread_id: message_thread_id_uuid::format(thread.id()),
        student_id: account_id_uuid::format(thread.student_id()),
        coach_id: account_id_uuid::format(thread.coach_id()),
        opened_at: date_time_to_contract(thread.opened_at())?,
        last_message: thread
            .last_message()
            .map(|message| message_json(thread, message))
            .transpose()?,
        unread_count: thread.unread_count_for(reader),
        unanswered: (thread.coach_id() == reader).then(|| thread.is_unanswered()),
        student_display_name: None,
        coach_display_name: None,
    })
}

fn message_json(thread: &MessageThread, message: &Message) -> Result<MessageJson, ApiError> {
    let content = message.content();
    Ok(MessageJson {
        message_id: message_id_uuid::format(message.id()),
        thread_id: message_thread_id_uuid::format(thread.id()),
        sender_id: match message.author().participant() {
            Some(sender) => account_id_uuid::format(thread.account_of(sender)),
            None => SYSTEM_MESSAGE_SENDER_ID.to_string(),
        },
        sender_role: message_author_to_contract(message.author()),
        kind: message_kind_to_contract(content.kind()),
        body: message::message_content_text(content),
        video_id: content.video_id().map(video_id_uuid::format),
        review_id: content.review_id().map(video_review_id_uuid::format),
        stamp_id: content.stamp().map(stamp_to_contract),
        sent_at: date_time_to_contract(message.sent_at())?,
        read_at: message.read_at().map(date_time_to_contract).transpose()?,
    })
}

/// 生徒と担当コーチのチャット（student-app・admin-web の `/message-threads`）のルーター。組み立て用のクレートは他の
/// 機能のルーターと `merge` する（同じ検証器を渡す）。
///
/// 役割で絞らず、スレッドの当事者かをユースケースが確かめる（生徒がチャットの送り放題を持たない送信だけが 403）。
pub fn messaging_router<X, N, Nc, H, A, P, C, T>(
    list_message_threads: ListMessageThreads<X, N, Nc>,
    list_messages: ListMessages<X>,
    send_message: SendMessage<X, H, A, P, C>,
    mark_message_thread_read: MarkMessageThreadRead<X, C>,
    tokens: T,
) -> Router
where
    X: MessageThreadRepository + 'static,
    N: ThreadStudentDisplayNameLookup + 'static,
    Nc: ThreadCoachDisplayNameLookup + 'static,
    H: ChatGate + 'static,
    A: AnalyticsSink + 'static,
    P: DomainEventPublisher + 'static,
    C: Clock + 'static,
    T: TokenVerifier + 'static,
{
    let tokens: Arc<dyn TokenVerifier> = Arc::new(tokens);
    Router::new()
        .route(
            "/message-threads",
            get(self::list_message_threads::<X, N, Nc, H, A, P, C>),
        )
        .route(
            "/message-threads/{thread_id}/messages",
            get(self::list_messages::<X, N, Nc, H, A, P, C>)
                .post(self::send_message::<X, N, Nc, H, A, P, C>),
        )
        .route(
            "/message-threads/{thread_id}/read",
            post(self::mark_message_thread_read::<X, N, Nc, H, A, P, C>),
        )
        .with_state(Arc::new(MessagingState {
            list_message_threads,
            list_messages,
            send_message,
            mark_message_thread_read,
        }))
        .layer(TokenVerification::layer(tokens))
}
