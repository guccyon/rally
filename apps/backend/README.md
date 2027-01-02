# apps/backend

Rally のバックエンド（Rust / axum / PostgreSQL）の Cargo ワークスペース。層の規約と依存方向は [ADR 0003](../../docs/adr/0003-backend-layers.md)。

## 構成

| パス | 層 | 依存してよいクレート |
|---|---|---|
| `crates/domain/` | ドメイン。純粋（I/O なし）。`identity`（アカウント・役割と不変条件・生徒のログインの確認コード `LoginCode` とメールアドレスごとの送ったコード `LoginCodeChallenge`）・`profile`（表示名 `DisplayName`・コーチの自己紹介文 `CoachBio`）・`scheduling`（スロットと、重なりを判定する集約 `CoachCalendar`・予約 `Booking`・キャンセル規定 `CancellationPolicy`・スポーツごとの予約枠の需給 `SlotSupply`・コーチの受付 `CoachAcceptance`・本部がコーチの期間の予約をまとめてキャンセルし枠を取り下げるお休み `CoachLeave`（対象の選び方は `CoachLeaveTargets`。本部のキャンセルは `Booking::cancel_by_headquarters` で回数を消費しない判定は `CancellationPolicy::decide_for_headquarters`））・`entitlement`（契約種別 `ContractType`・受講権 `Entitlement`・通話の暦月の枠 `LiveLessonQuota`・暦月 `YearMonth`・月額契約 `Subscription`・契約プラン `SubscriptionPlan`）・`live_lesson`（通話セッション `LiveLessonSession`（本部による終了 `LiveLessonSession::end_by_headquarters` を含む）・接続品質の生の指標 `ConnectionQuality`）・`async_lesson`（動画 `Video`・添削 `VideoReview`・添削コメント `ReviewComment`・動画の形式 `VideoContentType`・AI の一次フィードバック `AiFeedback`・本部が見る返却待ちの動画添削の選び方（経過時間の数え方・絞り込み・並べ方） `PendingVideoReviewFilter`・本部が見る返した動画添削の記録の選び方（期間の規則・コーチの絞り込み・並べ方） `ReturnedVideoReviewFilter`。送付から返却までにかかった時間（KPI `video_review_lead_time` の 1 件分）は `Video::review_lead_hours` の 1 か所）・`lesson`（live-lesson と async-lesson が共有するレッスンの完了記録 `LessonCompletion`・`LessonCompletionId`・`LessonType`・`LessonSource`・完了したレッスンのメニューの写し `LessonCompletionMenu`・コーチの完了したレッスンの種類ごとの数 `CoachLessonCount`。コンテキストではない）・`notification`（プッシュ通知 `PushNotification`・通知の種類 `NotificationKind`・レッスンのリマインドの時点 `LessonReminderTiming`（前日と 1 時間前の窓の判定 `LessonReminderTiming::due_at`）・通知の受け取り設定 `NotificationSettings`・お知らせ `Notification`・`NotificationId`・お知らせの不変条件の違反 `NotificationError`）・`catalog`（スポーツ `Sport`・コーチのレッスンメニュー（glossary の lesson）の集約 `LessonMenu`・`LessonMenuId`・中身 `LessonMenuContent`・名前 `LessonMenuName`・説明 `LessonMenuDescription`・形式 `LessonFormat`（同期は 1 回の時間 `LessonDuration` を持つ）・本部による非公開 `HeadquartersUnpublish` とその理由 `HeadquartersUnpublishReason`・本部が非公開にした・公開に戻した記録 `LessonMenuPublicationChange` とその操作 `LessonMenuPublicationAction`）・`matching`（生徒のお気に入りのコーチ `FavoriteCoach`・お気に入りの不変条件の違反 `MatchingError`） | なし |
| `crates/application/` | ユースケースとポート（`identity::RegisterAccount`・`GetAccount`・`RequestLoginCode`・`CreateSession`（生徒のログイン。ADR 0012）・`LoginCodeRepository`・`LoginCodeSender`・`ListStudents`（本部が見る生徒の一覧）・`StudentContractLookup`（実装は `entitlement::EntitlementStudentContractLookup`）・`StudentLastBookingLookup`（実装は `scheduling::SchedulingStudentLastBookingLookup`）・`AccountRepository`・`TokenIssuer`・`TokenVerifier`・`profile::ListCoaches`・`GetCoachOverview`（本部が見るコーチ 1 人の様子。受付の状態と、`GetCoachReviewSummary`・`GetMyLessonStats`・`ListCoachLessonMenus` の結果を組み合わせる）・`UpdateCoachProfile`・`ProfileStudentDisplayNameLookup`（scheduling・async-lesson に生徒の表示名を渡す）・`scheduling::PublishSlot`・`PreviewWeeklySlots`・`PublishWeeklySlots`（コーチの毎週のまとめ公開の確かめると公開。判定は domain の `WeeklySlotSeries::plan`、保存は `SlotRepository::add_series_to_calendar`）・`WithdrawSlot`（コーチの枠の取り下げ）・`SuspendCoach`・`ResumeCoach`（本部によるコーチの受付の停止・再開）・`PreviewCoachLeave`・`StartCoachLeave`（本部が見るコーチのお休みの期間の予約と枠と、お休みにする操作。保存先は `CoachLeaveRepository` で、予約の保存先と同じ実装が持つ）・`SchedulingCoachLeaveNoticeLookup`（notification の `CoachLeaveNoticeLookup` の実装。生徒へのお知らせの本文に日時と一言を添える）・`CoachAcceptanceRepository`・`SchedulingCoachAcceptanceLookup`（matching の `SuspendedCoachLookup` と profile の `CoachAcceptanceLookup` の実装）・`SearchSlots`・`SlotRepository`・`CoachIntroductionLookup`（スロットの検索に添えるコーチの紹介。実装は `profile::ProfileCoachIntroductionLookup`）・`LessonMenuLookup`（枠に結びつけるレッスンメニューの確認と、枠の一覧に添えるメニューと、予約に写すメニュー。実装は `catalog::CatalogLessonMenuLookup`）・`CreateBooking`・`ConfirmBooking`・`CancelBooking`・`GetSlotSupply`・`ListMyBookings`（自分の予約の一覧）・`BookingRepository`・`QuotaGate`・`entitlement::GetEntitlement`・`StartSubscription`・`ConsumeLiveLessonQuota`・`ReleaseLiveLessonQuota`・`LiveLessonQuotaSubscriber`・`EntitlementQuotaGate`・`EntitlementRepository`・`live_lesson::StartLiveLessonSession`・`EndLiveLessonSession`・`EndLiveLessonSessionByHeadquarters`（終了の記録がないまま残ったセッションを本部が終わったことにする。指標を受け取らず、終わらせた本部のアカウントを残す）・`LiveLessonSessionRepository`・`VideoCallProvider`・`BookingLookup`（実装は `scheduling::SchedulingBookingLookup`）・`async_lesson::SubmitVideo`・`GetVideoReview`・`ReturnVideoReview`・`ListPendingVideoReviews`（本部が見る返却待ちの動画添削の一覧。担当のコーチと生徒の表示名は `VideoCoachDisplayNameLookup`・`VideoStudentDisplayNameLookup`）・`ListReturnedVideoReviews`（本部が見る返した動画添削の記録。返却の日付は `scheduling::calendar_day` で区切る）・`VideoRepository`・`VideoStorage`・`AiFeedbackGenerator`（AI の一次フィードバック。材料は `AiFeedbackRequest`）・`VideoLessonMenuLookup`（送付で選んだ非同期のレッスンメニューの確認と、動画に写すメニュー。実装は `catalog::CatalogLessonMenuLookup`）・`ReviewGate`（実装は `entitlement::EntitlementReviewGate`）・`lesson::RecordLessonCompletion`・`LessonCompletionRepository`・`GetMyLessonStats`（コーチの今月と先月のレッスンの実績）・`MonthlyReviewSummaryLookup`（実績に添える暦月ごとの評価の件数と平均。実装は `review::ReviewMonthlyReviewSummaryLookup`）・`ListMyLessonCompletions`（生徒が受けたレッスンの一覧。コーチの表示名 `LessonCompletionCoachDisplayNameLookup` は `profile::ProfileCoachDisplayNameLookup`、評価済みの印 `LessonCompletionReviewLookup` は `review::ReviewLessonCompletionReviewLookup` が実装）・`notification::PushNotificationSubscriber`・`PushSender`・`SendLessonReminders`（レッスンのリマインドを作る定期の処理。対象の確定した予約は `LessonReminderTargetLookup`（実装は `scheduling::SchedulingLessonReminderTargetLookup`）。重複は保存先の (予約, 時点, 宛先) の一意で防ぐ。ADR 0013）・`GetNotificationSettings`・`UpdateNotificationSettings`・`NotificationSettingsRepository`・`NotificationRepository`・`ListMyNotifications`・`MarkMyNotificationsRead`・`catalog::CreateLessonMenu`・`UpdateLessonMenu`・`ListMyLessonMenus`・`ListCoachLessonMenus`（公開中だけ）・`ListLessonMenus`（本部が見るすべてのコーチの横断の一覧）・`UnpublishLessonMenu`・`RepublishLessonMenu`（本部によるメニューの非公開・公開に戻す操作）・`ListLessonMenuPublicationChanges`（その記録の照会）・`LessonMenuCoachDisplayNameLookup`（横断の一覧に添えるコーチの表示名。実装は `profile::ProfileCoachDisplayNameLookup`）・`LessonMenuRepository`・`AnalyticsSink`・`DomainEventPublisher`・`DomainEventSubscriber`・`Clock`）。ポートのインメモリ実装（`in_memory`）。ID と UUID の変換（`identity::account_id_uuid`・`scheduling::slot_id_uuid`・`scheduling::booking_id_uuid`・`entitlement::entitlement_id_uuid`・`entitlement::subscription_id_uuid`・`live_lesson::session_id_uuid`・`async_lesson::video_id_uuid`・`async_lesson::video_review_id_uuid`・`lesson::lesson_completion_id_uuid`・`catalog::lesson_menu_id_uuid`・`notification::notification_id_uuid`）・時刻から暦月と暦月の始まりの時刻（`entitlement::calendar_month`。日本時間）・障害の型（`Unavailable`） | domain |
| `crates/infra/` | Postgres（`migrations/`・`PgSlotRepository`・`PgCoachAcceptanceRepository`・起動時に `MIGRATOR` を当てる `run_migrations`（DB に当たっていて知らない版は飛ばす））・アクセストークン（`AccessTokenBackend`: `ACCESS_TOKEN_SIGNING_KEY` で選ぶ、`SignedTokenService`: 署名付き、`MockTokenService`: 署名なしのモック）・モックの外部連携（`LoggingDomainEventPublisher`: 境界間イベントを標準出力に書く、`InMemoryDomainEventBus`: 境界間イベントを同じプロセスの購読側に渡す、`MockVideoCallProvider`: 通話基盤（Twilio Video 相当）。終了時に接続品質の指標を乱数で生成する、`MockAltVideoCallProvider`: 別の通話基盤を想定したモック。生の値の単位が違い、アダプタの中でポートの単位に換算する、`MockVideoStorage`: 動画の保存先。固定の形のアップロード URL を返す、`MockAiFeedbackGenerator`: AI の一次フィードバック。スポーツごとの決まった文を返し、外に出ない、`MockPushSender`: プッシュ通知の送り先。送った通知を記録して標準出力に書く、`MockLoginCodeMailer`: 生徒のログインの確認コードのメール。送らずに記録して標準出力に書く、`ObjectStoreAnalyticsSink`: 行動トラッキングの配信先。S3 API のオブジェクトストアに JSON Lines で書く）・DB とトークンと境界間イベント・行動イベントのペイロードの文字列の対応表（`identity_values`・`scheduling_values`・`catalog_values`・`domain_event_payload`・`analytics_event_payload`） | domain・application |
| `crates/interface/` | axum の HTTP。機能ごとのルーター（`<機能>_router`。例: `slots_router`・`catalog_router`）を、その機能のハンドラーと同じモジュールに置き、`lib.rs` は `mod` と再公開の並び（名前の順）だけ。どのパスをどの役割が呼べるかは各ルーターの関数の説明に書く。API の一覧は契約（`specs/contracts/api/<app>/openapi.yaml`）を見る（運用の口の `GET /healthz`・`GET /version` は契約に載せない）。認証（`AuthenticatedAccount`・`require_role`）・契約の文字列の対応表と API の文言 | domain・application（infra は不可） |
| `crates/server/` | 組み立て用（composition root）。interface に infra の実装を渡し、HTTP サーバーを起動する。機能ごとの組み立ては `src/features/<機能>.rs`（interface の機能のルーターにポートの実装（`Ports`）を渡す）で、`src/features.rs` の一覧（名前の順）がすべてを `merge` する。新しい API は、interface の機能のモジュールと `features/` のファイルを足し、interface の `lib.rs` と server の `features.rs` の並び（名前の順）に足す（この表は変えない）。行動イベントの配信先（`AnalyticsDestination`）と通話基盤（`VideoCallBackend`）とアクセストークン（`AccessTokenBackend`）を環境変数で選ぶ。保存先をすべて Postgres にした組み立ては `router_with_postgres`（一周シナリオの E2E が使う）と、通話基盤も選ぶ `router_with_postgres_and_video_call`、アクセストークンも選ぶ `router_with_postgres_and_access_tokens`。インメモリでアクセストークンも選ぶのは `router_with_access_tokens`。`main` はルーターとレッスンのリマインドの定期の処理（`App::lesson_reminders`。`LESSON_REMINDER_INTERVAL` の 60 秒ごと）を一緒に返す `app_with_postgres_and_access_tokens`（`DATABASE_URL` があるとき）・`app_with_access_tokens` を使い、定期の処理を tokio のタスクで回す | domain・application・infra・interface |
| `crates/architecture/` | 依存方向の検査（テストだけ） | なし |

ツールチェーンは `rust-toolchain.toml`（stable、rustfmt・clippy 付き）。

## 結合テストの置き方と絞り込み

結合テストはクレートごとに 1 つのテストバイナリ `it` にまとめる（Issue #1634。`tests/` のファイルごとに別のバイナリを作るとリンクの時間と `target` の容量がかさむため）。`crates/<クレート>/tests/it/main.rs` が `tests/it/` の各ファイルを `mod` で読み、共通の部品も `tests/it/support/` の `mod support` として同じバイナリに入れる（各ファイルからは `use crate::support;`）。テストのファイルを足したら `main.rs` に `mod` を足す（足さないとそのファイルはビルドもされない）。`tests/it/` の外の `tests/*.rs` に置くと別のバイナリになるので置かない。テストが 1 ファイルだけのクレート（`architecture`）はそのまま。

テストの名前の頭にファイル名のモジュールが付く（例: `startup::starts_in_memory_without_database_url`）。ファイル単位の絞り込みは `--test <ファイル名>` ではなく、バイナリ `it` とモジュールの名前で行う。

```sh
cargo test -p server --test it startup::                        # server の startup.rs のテストだけ
cargo test -p server --test it startup:: -- --include-ignored   # Postgres が要るものも
cargo test -p server --test it -- --exact startup::starts_in_memory_without_database_url   # 1 本だけ
cargo test -p server --test it -- --list                         # 名前の一覧
```

絞り込みの語は名前の部分一致なので、`slots::` は `coach_slots::` のテストも拾う。1 ファイルだけにしたいときは `--exact` で名前を書くか、`--skip coach_slots::` を足す。

## データベース

ローカルの Postgres は `compose.yaml`（Docker Compose）で起動する。スキーマは `crates/infra/migrations/` の sqlx のマイグレーションで、変更は expand → 移行 → contract の 3 段に分ける（[ADR 0004](../../docs/adr/0004-schema-expand-contract.md)）。

```sh
docker compose up -d --wait                       # 127.0.0.1:5432 に Postgres 16、127.0.0.1:9090 にオブジェクトストア（下の「行動イベントの配信先」）
export DATABASE_URL=postgres://rally@127.0.0.1:5432/rally
cargo install sqlx-cli --no-default-features --features postgres,rustls   # 初回だけ
cargo sqlx migrate run --source crates/infra/migrations
cargo sqlx migrate info --source crates/infra/migrations
```

マイグレーションのファイル名は `<14 桁の版>_<段>_<説明>.sql`（段は `expand` / `migrate` / `contract`）。規約は `crates/infra/tests/it/migration_conventions.rs` が `cargo test` で検査する。

スキーマの検証（`crates/infra/tests/it/schema.rs`）は Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して次で走らせる（テストごとに新しい DB を作ってマイグレーションを当てる）。

```sh
cargo test -p infra -- --include-ignored
```

## 起動

アクセストークンの署名の鍵（`ACCESS_TOKEN_SIGNING_KEY`）がないと起動しない。ローカルでは署名なしのモックを明示して選ぶ（`ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK=1`）か、使い捨ての鍵を渡す（下の「認証と認可」）。以下の例はシェルで `export ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK=1` してある前提。

```sh
export ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK=1   # ローカルだけ。署名なしのモックのトークンで動かす
cargo run -p server               # 127.0.0.1:8080 で待ち受ける
BIND_ADDR=0.0.0.0:3000 cargo run -p server
curl -i http://127.0.0.1:8080/healthz   # 200 ok
curl -i -X POST http://127.0.0.1:8080/accounts -H 'content-type: application/json' \
  -d '{"email":"taro@example.com","display_name":"たろう","sport":"tennis"}'   # 201
DATABASE_URL=postgres://rally@127.0.0.1:5432/rally APP_VERSION=0.1.0 cargo run -p server   # 保存先を Postgres にする
curl -i http://127.0.0.1:8080/version   # 200 {"app_version":"0.1.0"}
```

ポートは組み立て用のクレート `server` で組み立てる（ADR 0003 の決定 5）。

| 環境変数 | 意味 |
|---|---|
| `DATABASE_URL` | あれば保存先をすべて Postgres にし（`server::app_with_postgres_and_access_tokens`）、待ち受ける前に `infra::run_migrations` で `infra::MIGRATOR` を当てる。DB に当たっていて自分の知らないマイグレーション（新しい版が当てたもの）は飛ばして起動する（前の版のイメージに戻す Rollback のため。[ADR 0004](../../docs/adr/0004-schema-expand-contract.md) の 1）。DB につなげない・マイグレーションを当てられない（当て済みのものが書き換えられていたなど）ときは、原因を標準エラー出力に書いて 0 以外で終わる。なければ保存先は `application::in_memory` のインメモリ実装で、登録したアカウントや公開した枠はプロセスを止めると消える |
| `CLOCK_OFFSET_SECONDS` | サーバーの時計を実際より進める秒数（0 以上の整数。ないか空なら 0）。ユースケースが読む時刻（`application::clock::Clock`。レッスンのリマインドの定期の処理の窓も）だけが進み、DB の `now()` の既定値は進まない。触れる環境（staging）で QA が「翌日」「暦月の境」をまたぐ流れを確かめるためのもので、工場の shipper が環境変数で渡す（factory-engine の ADR 0028 の scenario_time）。本番には渡さない。整数でない値では起動しない |
| `ACCESS_TOKEN_SIGNING_KEY` | アクセストークンの署名の鍵（秘密情報。32 バイト以上）。**必須**。本部・コーチ・生徒のトークンを署名付き（`infra::SignedTokenService`）で発行・検証し、手で作った `mock.` のトークンや改ざんしたトークンは 401。ないか空で、下の `ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK=1` もなければ、原因を標準エラー出力に書いて 0 以外で終わる（起動しない。Issue #1785・[ADR 0016](../../docs/adr/0016-require-access-token-signing-key.md)）。32 バイトより短いと起動しない（鍵の値はどこにも書き出さない）。下の「認証と認可」 |
| `ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK` | `1` のときだけ、鍵がなければ署名なしのモック（`infra::MockTokenService`）で動く（ローカルの起動とテストだけ。起動時に `access tokens are unsigned mock tokens` と標準エラー出力に書く）。鍵があれば読まず、鍵で署名する。`1` 以外の値では起動しない。`deploy/compose.yaml` は渡さない |
| `APP_VERSION` | `GET /version`（認証なし）が `{"app_version": "..."}` で返す版。ないか空なら `"unknown"`。出荷した版を確かめる運用の口で、`/healthz` と同じく生徒・本部の API の契約（`specs/contracts`）には載せない |

起動の試験（バイナリを起動して HTTP で確かめる）は `crates/server/tests/it/startup.rs`。Postgres を使うものは `DATABASE_URL` を設定して `cargo test -p server --test it startup:: -- --include-ignored` で走らせる。
行動イベントの配信先は環境変数 `ANALYTICS_SINK` で選ぶ（既定はインメモリ。下の「行動イベントの配信先」）。
通話基盤は環境変数 `VIDEO_CALL_PROVIDER` で選ぶ（既定は `twilio`。下の「通話基盤の切り替え」）。

## identity の不変条件

`domain::identity`（表示名・自己紹介文は `domain::profile`）がモデルの生成時に検証し、破れば `DomainError` を返す。

- 役割（生徒・コーチ・本部）とスポーツの組み合わせ: 生徒はちょうど 1 つ、コーチは 1 つ以上（提供スポーツの集合）、本部はなし
- スポーツは提供スポーツの 6 種類（Blueprint の tennis / golf / baseball / soccer / basketball と、変更シナリオ cs-001 で足した swimming）のどれか。student-app の `POST /accounts` はさらにゴルフを 422 で断る（契約の `Sport` がゴルフを含まない）。水泳は DB の sport の CHECK 制約の付け直し（`20261028000003_expand_swimming.sql`）で足し、月額（ゴルフ以外）の規則（`ContractType::covers`）は変えずに月額に入る。水泳の一周（コーチ・枠・月額の受講権・予約）は `crates/server/tests/it/swimming.rs`（Postgres。`--include-ignored`）
- コーチの自己紹介文（profile の `CoachBio`）は空でもよく 400 文字まで（契約の `maxLength`。前後の空白も削らずに持つ）。登録したばかりのコーチは空
- 表示名（profile の `DisplayName`）は空（空白だけ）でなく 50 文字まで（契約の `maxLength`）。メールアドレスは `@` の前後が空でない最小の形で、一意性は大文字小文字を区別しない

domain は列挙型と値（`AccountId` は `u128`）だけを持ち、外部の文字列表現を知らない。対応表と文言は境界に置く。

| 何の文字列か | 置き場所 |
|---|---|
| 契約（OpenAPI）の `Sport` の値 | `interface` の `contract.rs` |
| API の `message`（`DomainError` の変種・役割の呼び名から組み立てる） | `interface` の `message.rs` |
| catalog の失敗のうち本部による非公開に関わるもの（`DomainError` の `LessonMenuUnpublishedByHeadquarters`・`LessonMenuAlreadyUnpublishedByHeadquarters`・`LessonMenuNotUnpublishedByHeadquarters`）の 409 と `code` | `interface` の `catalog_error.rs`（`lesson_menu_error`。それ以外の `DomainError` は今までどおり 422 `validation_failed`） |
| messaging の失敗（`domain::messaging::MessagingError`）の API の `message`・HTTP の状態・`code` | `interface` の `messaging_error.rs`（`From<MessagingError> for ApiError`。ハンドラーは変種を個別に拾わない） |
| review の失敗（`domain::review::ReviewError`）の API の `message`・HTTP の状態・`code` | `interface` の `review_error.rs`（`From<ReviewError> for ApiError`。ハンドラーは変種を個別に拾わない） |
| entitlement の失敗（`domain::entitlement::EntitlementError` と、受講権がない 404・すでにある 409）の API の `message`・HTTP の状態・`code` | `interface` の `entitlement_error.rs`（`From<EntitlementError> for ApiError` と `entitlement_not_found`・`already_subscribed`・`live_lesson_quota_exceeded`。予約の確定の 409 `live_lesson_quota_exceeded` の応答もここ。ハンドラーは変種を個別に拾わない） |
| scheduling の失敗（`domain::scheduling::SchedulingError` と、予約の作成・確定・キャンセルと枠の公開のユースケースの失敗）の API の `message`・HTTP の状態・`code` | `interface` の `scheduling_error.rs`（`From<SchedulingError>`・`From<CreateBookingError>`・`From<ConfirmBookingError>`・`From<CancelBookingError>`・`From<PublishSlotError>`・`From<ListBookingsError>` for `ApiError`。同じ変種でも操作で応答が違うのでユースケースの失敗ごとに写し、どれも変種を漏れなく並べる。ハンドラーは変種を個別に拾わない） |
| DB の `identity.accounts.role` / `sport` の値・モックのトークンの役割 | `infra::identity_values`（CHECK との一致は `crates/infra/tests/it/schema.rs`） |
| アカウント ID の UUID のテキスト形式（契約の `format: uuid`・トークン） | `application::identity::account_id_uuid`（`uuid` クレートに任せる。interface と infra の両方から使うので application に置く） |

保存先の障害は `application::Unavailable`（原因を `source` に持つ）で返す。interface は 500 `internal` に固定の文言だけを返し、原因はクライアントに出さない（標準エラー出力に書く。統合テストは `crates/interface/tests/it/internal_error.rs`）。

`POST /accounts` の統合テスト（`crates/interface/tests/it/accounts.rs`）は、レスポンスを `specs/contracts/api/student-app/openapi.yaml` のスキーマで検査する。生徒の登録で行動イベント `account.registered` が 1 回発火することもここで確かめる。トークンは `TokenIssuer` が発行する（このテストではテスト用の偽物）。

## profile: プロフィールの置き場所

- プロフィール（profile。docs/adr/0009）は domain の `profile`（`DisplayName`・`CoachBio`）と application の `profile`（`ListCoaches`・`GetCoachProfile`・`GetCoachBio`・`UpdateCoachProfile`・`ProfileStudentDisplayNameLookup`・`ProfileCoachIntroductionLookup` と、ポート `CoachProfileRepository`）に置く。identity に残るのは登録・本人のアカウントの照会・認証で、`Account` は表示名を profile の型として持つ。`Coach` は提供スポーツだけを持ち、自己紹介文は持たない（D130）
- **profile のデータは当面 identity の表にある**（`identity.accounts.display_name`・`identity.coaches.bio`）。自己紹介文は profile のポート `CoachProfileRepository` で読み書きし、表示名・提供スポーツは identity のポート `AccountRepository` から読む（実装はどちらも `PgAccountRepository`。インメモリは `InMemoryAccountRepository`）。表を分けるのは別の段

## profile: 本部向けのコーチの一覧

- `GET /coaches`（admin-web の `listCoaches`）: 本部が呼べる（コーチは 403）。同じパスを生徒が呼ぶと student-app の `listCoachesForStudent`（下の matching）の形で返す（ルーターは `interface::coaches_router`。`require_role(&[Role::Headquarters, Role::Student])` のうえで、ハンドラーがトークンの役割で形を選ぶ）。コーチの役割のアカウントの `coach_id` と `display_name` と受付の状態（scheduling に問い合わせる）と、直近 30 日に終わったレッスンの数 `recent_lesson_count`（同期・非同期の合計。完了記録を `LessonCoachRecentLessonCountLookup` で読み、domain の `CoachLessonCount::tally_recent` で数える。期間は `RecentLessonPeriod`）を返す。任意の `acceptance_status`・`sport` で絞る。ページングはせず、行動イベントは発火しない
- 並べ方の正本は契約（表示名の Unicode のコードポイントの順、同じ表示名は `coach_id` の順）。保存先のポート `AccountRepository::list_coaches` が並べて返す。Postgres は `ORDER BY display_name COLLATE "C", account_id`（DB の照合順序に依らない。UTF-8 のバイト順はコードポイントの順と同じ）、インメモリは `(表示名の文字列, AccountId)` の順で、両方が同じ並びになる。読んだ行は `Account`（提供スポーツを含む）に戻す
- テスト: `application::profile::list_coaches`（コーチだけ・並べ方）、`crates/interface/tests/it/coaches.rs`（契約の形・並べ方・403 / 401）、`crates/infra/tests/it/pg_account_repository.rs`（Postgres。照合順序に依らない並びとスポーツの復元。`--include-ignored`）

## identity: 本部が見る生徒の一覧（D118）

- `GET /students`（admin-web の `listStudents`）: 本部だけが呼べる（`interface::students_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。生徒の役割のアカウントごとに `student_id`・表示名・スポーツ・受講権の契約種別 `contract_type` と契約プラン `plan`（受講権がなければどちらも null。ワンショットは `plan` が null）・最後に予約を作った時刻 `last_booked_at`（予約の状態を問わない。なければ null）・登録した時刻 `registered_at` を返す。メールアドレスは返さない。任意の条件で絞れる: 表示名の検索語 `q`・スポーツ `sport`・その日（`YYYY-MM-DD`。日本時間）の始まり以降に予約を作っていない（一度も予約していない生徒を含む）`not_booked_since`。付けた条件をすべて満たす生徒だけで、どれも付けなければすべての生徒。不正な値は 422 `validation_failed`。ページング・件数の上限はなく、行動イベントは発火しない（読み取りだけ）
- 並べ方の正本は契約（登録の新しい順、同じ時刻は `student_id` の順）。保存先のポート `AccountRepository::list_students` が並べて返す（Postgres は `ORDER BY created_at DESC, account_id`）
- ユースケースは `application::identity::ListStudents`（条件は `ListStudentsQuery`。スポーツと最後に予約した時刻での絞り込みはユースケースの中でし、日付の始まりは `scheduling::calendar_day` で決める。entitlement には絞り込んだあとの生徒だけを問い合わせる）。他のコンテキストの表は直接読まず、ポートで生徒の ID をまとめて問い合わせる: 受講権の契約種別と契約プラン `StudentContractLookup`（実装は `entitlement::EntitlementStudentContractLookup`。`EntitlementRepository::find_by_student` を生徒ごとに読む）、最後に予約した時刻 `StudentLastBookingLookup`（実装は `scheduling::SchedulingStudentLastBookingLookup`。`BookingRepository::last_booked_at_of_students`。Postgres は `scheduling.bookings` の `max(created_at)` を生徒ごとに 1 回の問い合わせで）。DB の変更はない
- テスト: `application::identity::list_students`（生徒だけ・並べ方・まとめて 1 回の問い合わせ・生徒がいなければ問い合わせない・障害・表示名の検索語・スポーツでの絞り込み（そのスポーツの生徒だけを問い合わせ、いなければ問い合わせない）・日本時間の日付の始まりちょうどの境界と一度も予約していない生徒・条件の組み合わせ（残る生徒だけを entitlement に問い合わせる））と各ポートの実装の単体テスト、`crates/interface/tests/it/students.rs`（契約の形・本部 200・空・`q`・`sport`・`not_booked_since`（日本時間の日付）とその組み合わせ・不正な `q`・`sport`・`not_booked_since` は 422・コーチ / 生徒 403（条件を付けても）・401・500 に理由を出さない）、`crates/infra/tests/it/pg_account_repository.rs`・`pg_booking_repository.rs`（Postgres の並び・最後に予約した時刻。`--include-ignored`）、`crates/server/tests/it/students.rs`（Postgres の組み立てで登録 → 月額契約 → 予約が一覧に出る・`sport` と `not_booked_since` とその組み合わせで絞れる・条件を付けてもコーチ / 生徒は 403。`--include-ignored`）。パスパラメータを受けないので 404 はない。`q`・`sport`・`not_booked_since` が不正なら 422 `validation_failed`

## identity: 本部が見る生徒 1 人の利用の様子（D139）

- `GET /students/{student_id}/activity`（admin-web の `getStudentActivity`）: 本部だけが呼べる（`interface::student_activity_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。生徒の `student_id`・表示名と、これからの予約 `upcoming_bookings`（未確定・確定で開始が現在時刻より後。開始の古い順。上限なし）・直近の受けたレッスン `recent_lessons`（完了の新しい順に最大 20 件）・キャンセルした予約の件数 `cancelled_booking_count`（これまでのすべて）・返信のないまま既定の時間（24 時間）の過ぎたスレッドの数 `unanswered_message_thread_count`（`listUnansweredMessageThreads` に `student_id` だけを付けた一覧の件数と同じ。domain の `StudentUnansweredMessageThreadCount` が `UnansweredThreadCriteria` の既定で数える。本文は返さない）・その生徒がつけた直近の低い評価の件数 `low_rated_review_count` とそのうち本部が未対応の件数 `unhandled_low_rated_review_count`（`listLowRatedLessonReviews` に `student_id` だけ（と `handled=false`）を付けた一覧の件数と同じ。domain の `StudentLowRatedReviewCount` が `LowRatedReviewCriteria` で数える。評価されたコーチを問わない。評価の本文は返さない）を返す。予約とレッスンにはコーチの表示名を添える（引けなければ載せない）。生徒を特定する情報は表示名と ID だけ。`student_id` が UUID でない・ない・生徒でなければ 404。行動イベントは発火しない（読み取りだけ）
- ユースケースは `application::identity::GetStudentActivity`（件数の上限は `GetStudentActivity::RECENT_LESSON_LIMIT`）。他のコンテキストの表は直接読まず、ポートで問い合わせる: これからの予約とキャンセルの件数 `StudentBookingActivityLookup`（実装は `scheduling::SchedulingStudentBookingActivityLookup`。`BookingRepository::bookings_of_student`）、直近の受けたレッスン `StudentLessonHistoryLookup`（実装は `lesson::LessonStudentLessonHistoryLookup`。`LessonCompletionRepository::completions_of_student`）、コーチの表示名 `StudentActivityCoachDisplayNameLookup`（実装は `profile::ProfileCoachDisplayNameLookup`）。DB の変更はない
- テスト: `application::identity::get_student_activity`（組み立て・404・問い合わせの回数・障害）と各ポートの実装の単体テスト、`crates/interface/tests/it/student_activity.rs`（契約の形・20 件の上限・404・403 / 401）、`crates/server/tests/it/student_activity.rs`（Postgres の組み立てで予約 → キャンセル → 動画添削の完了が出る。`--include-ignored`）

## review: 本部が見る低い評価の一覧（D122）

- `GET /lesson-reviews/low`（admin-web の `listLowRatedLessonReviews`）: 本部だけが呼べる（`interface::low_rated_reviews_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。直近 30 日（照会した時刻の 30 × 24 時間前（含む）から照会した時刻（含む）まで）に送られた★2 以下の評価を、コーチを問わず送った時刻の新しい順（同じ時刻は `review_id` の順）に返す。各評価に `review_id`・`lesson_id`・コーチの ID と表示名・生徒の ID と表示名（引けなければ表示名の項目を載せない）・点・一言・送った時刻・レッスンメニューの写し（なければ null）を載せ、一覧にしきい値 `max_rating` と期間 `period_days` を添える。ページング・件数の上限はなく、行動イベントは発火しない（読み取りだけ）
- しきい値（2）と期間（30 日）の正本は契約で、実装は domain の `review::LowRatedReviewCriteria` の 1 か所（選び方と並べ方も `LowRatedReviewCriteria::select`）。interface はレスポンスの `max_rating` / `period_days` にその定数をそのまま載せる
- ユースケースは `application::review::ListLowRatedReviews`。保存先のポート `LessonReviewRepository::find_submitted_since`（期間の始まり以降の評価を点で絞らずに読む。Postgres は `submitted_at >= $1`）で読み、domain で選ぶ。メニューは評価の一覧と同じ `ReviewedLessonMenuLookup`（実装は `lesson::LessonCompletionMenuLookup`）、表示名はポート `review::ReviewedCoachDisplayNameLookup` / `review::ReviewerDisplayNameLookup`（実装は `profile::ProfileCoachDisplayNameLookup` / `profile::ProfileStudentDisplayNameLookup`）で、載せる評価のコーチ・生徒の ID をまとめて問い合わせる。DB の変更はない
- テスト: `domain::review::low_rated_review_criteria`（★2 と★3 の境目・30 日の両端・並べ方）、`application::review::list_low_rated_reviews`（コーチを問わない・メニューと表示名・低い評価がなければ表示名を問い合わせない）、`crates/interface/tests/it/low_rated_reviews.rs`（契約の形・本部 200・空・コーチ / 生徒 403・401・500 に理由を出さない）、`crates/infra/tests/it/pg_lesson_review_repository.rs`（Postgres の `find_submitted_since` の境目と一覧。`--include-ignored`）、`crates/server/tests/it/low_rated_reviews.rs`（Postgres の組み立てで一覧と 403。`--include-ignored`）。パスパラメータを受けないので 404 はない（422 はクエリ `sport`・`handled` の値の誤り）

## review: 評価へのコーチの返信（D131）

- `PUT /lesson-reviews/{review_id}/reply`（admin-web の `replyToLessonReview`）: コーチだけが呼べる（`interface::review_replies_router`。`require_role(&[Role::Coach])`。本部・生徒は 403）。返信できるのは評価されたコーチだけで、他のコーチは 403（評価は一覧で誰でも読めるので、あることは隠さない）。評価 1 件に返信は 1 つで、2 回目は文と時刻を上書きする。返信の削除はない。ない評価・UUID でない `review_id` は 404、空・200 文字を超える返信は 422。レスポンスは返信（`comment`・`replied_at`）。行動イベントは発火しない
- 返信できるかと上書きは domain の `review::LessonReview::write_reply`、文の規則（空でない・200 文字まで）は `review::LessonReviewReplyComment` の 1 か所。ユースケースは `application::review::ReplyToLessonReview`（保存先のポート `LessonReviewRepository::find_by_id` で読み、`save_reply` で返信だけを書く）
- 返信は評価の一覧（admin-web・student-app の `listCoachReviews`、admin-web の `listLowRatedLessonReviews`）の評価ごとの `reply` に載る（なければ null）
- DB は `review.lesson_reviews` に `reply_comment` / `replied_at` を足す expand（`20261101000002_expand_lesson_review_reply.sql`。ADR 0004 の 3）
- テスト: `domain::review::lesson_review`・`lesson_review_reply_comment`（評価されたコーチだけ・上書き・文の境目）、`application::review::reply_to_lesson_review`（保存・上書き・403 にあたる拒否・ない評価）、`crates/interface/tests/it/review_replies.rs`（契約の形・200・上書き・他のコーチ / 本部 / 生徒 403・401・404・422・500 に理由を出さない）、`crates/interface/tests/it/reviews.rs`・`low_rated_reviews.rs`（一覧の `reply`）、`crates/infra/tests/it/pg_lesson_review_repository.rs`・`schema.rs`（Postgres の保存と上書き・制約。`--include-ignored`）、`crates/server/tests/it/coach_reviews.rs`（Postgres の組み立てで返信して生徒の一覧に載る。`--include-ignored`）

## review: 低い評価への本部の対応済みの印（D148）

- `PUT /lesson-reviews/{review_id}/handling`（admin-web の `markLowRatedLessonReviewHandled`）: 本部だけが呼べる（`interface::low_rated_review_handlings_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。本文は読まない。評価に「対応済み」の印（付けた本部のアカウントの ID `handled_by` と時刻 `handled_at`）を付けて返す。2 回目以降（別の本部のアカウントでも）は何も変えず最初の印を 200 で返す。点が 3 以上の評価は 409 `lesson_review_not_low_rated`（一覧の期間は問わない）、ない評価・UUID でない `review_id` は 404。行動イベントは発火しない
- 印を付けられるかと 2 回目の扱いは domain の `review::LessonReview::mark_handled`（低い点の判定は `LowRatedReviewCriteria::is_low_rating` の 1 か所）、印は `review::LowRatedReviewHandling`。ユースケースは `application::review::MarkLowRatedReviewHandled`（`LessonReviewRepository::find_by_id` で読み、`save_handling` で印だけを書き、読み直して返す。Postgres は `WHERE handled_at IS NULL` で最初の印だけを残す）
- `listLowRatedLessonReviews` の各評価に `handling`（印。なければ null）を載せ、任意のクエリ `handled`（`false` で未対応だけ、`true` で対応済みだけ。`true` / `false` でなければ 422）で絞れる。`sport` と合わせられ、しきい値・期間・並べ方は変わらない
- DB は `review.lesson_reviews` に `handled_at` / `handled_by` / `handled_by_role` を足す expand（`20261102000003_expand_lesson_review_handling.sql`。ADR 0004 の 3）
- テスト: `domain::review::lesson_review`・`low_rated_review_criteria`（低い点だけ・2 回目は最初の印・期間を問わない）、`application::review::mark_low_rated_review_handled`・`list_low_rated_reviews`（保存・2 回目・409 にあたる拒否・ない評価・`handled` の絞り込み）、`crates/interface/tests/it/low_rated_review_handlings.rs`（契約の形・200・2 回目・409・404・403 / 401・500 に理由を出さない）、`crates/interface/tests/it/low_rated_reviews.rs`（一覧の `handling` と `handled`・422）、`crates/infra/tests/it/pg_lesson_review_repository.rs`（Postgres の保存・最初の印が残る・絞り込み・制約。`--include-ignored`）、`crates/server/tests/it/low_rated_reviews.rs`（Postgres の組み立てで印を付けて未対応だけに絞る。`--include-ignored`）

## profile: コーチの自己紹介文（D18）

- `PUT /me/profile`（admin-web の `updateMyCoachProfile`）: コーチだけが呼べる（`require_role(&[Role::Coach])`。本部・生徒は 403）。トークンのコーチの自己紹介文を `bio` で丸ごと置き換え、`GET /me` と同じ形の `Account` を返す。`bio` がない・文字列でない・400 文字を超えると 422（何も変えない）。トークンのコーチのアカウントがなければ `GET /me` と同じく 401。行動イベントは発火しない
- `GET /me`（`getMyAccount`）はコーチのときだけ `bio` を返す（書いていなければ空文字列）。本部・生徒の応答には載らない
- 自己紹介文は `profile::CoachBio` で、ユースケースは `application::profile::UpdateCoachProfile`（書き換え）と `GetCoachBio`（`GET /me` に添える）。保存先は profile のポート `CoachProfileRepository`（`find_coach_bio`・`update_coach_bio`。コーチのアカウントがなければ読み書きとも `None`）。`/me` のハンドラーは identity の `GetAccount` で読んだアカウントに自己紹介文を添えて応答を組み立てる。Postgres は `identity.coaches.bio`（マイグレーション `20261028000002_expand_coach_bio.sql`。既定は空、`coaches_bio_length` で 400 文字まで）
- テスト: `crates/domain/src/profile/coach_bio.rs`（空・上限・超過）、`application::profile::update_coach_profile`（置き換え・空に戻す・超過で変えない・コーチ以外）・`get_coach_bio`（書いた文・空・コーチ以外）、`crates/infra/tests/it/pg_account_repository.rs`（Postgres の往復・コーチ以外は読み書きとも `None`）・`schema.rs`（既定の空・`coaches_bio_length`）、`crates/interface/tests/it/me.rs`（契約の形・コーチ / 本部 / 生徒・422・401）、`crates/server/tests/it/coach_profile.rs`（Postgres の組み立てで保存される。`--include-ignored`）

## profile: 本部が見るプロフィールの書きかけのコーチ（D176）

- `GET /coaches/incomplete-profiles`（admin-web の `listIncompleteCoachProfiles`）: 本部だけが呼べる（`interface::incomplete_coach_profiles_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。コーチのアカウント（受付を止めているコーチも含む）のうち、プロフィールに足りない項目があるものを、`coach_id`・表示名・足りない項目の名前 `missing_fields`・最後に更新した時刻 `updated_at`・登録した時刻 `registered_at` で、登録の古い順（同じ時刻は `coach_id` の順）に返す。任意の `sport` でそのスポーツを提供するコーチだけに絞る（D196。`Sport` の値でなければ 422 `validation_failed`）。照会だけで、行動イベント・境界間イベントは発火しない
- 競技での絞り込みは `listCoaches` の `sport` と同じ規則で、コーチの競技の決め方は domain の `profile::CoachSportFilter` の 1 か所（両方のユースケースが使う）。値の読み取りと 422 は interface の `contract.rs` の `admin_web_sport`
- 「足りない」の判定は domain の `profile::MissingCoachProfileFields` の 1 か所（今は自己紹介文 `bio` が空か空白だけのとき）。項目は `profile::CoachProfileField`、契約の文字列（`bio`）は interface の `contract.rs` の対応表。表示名と提供スポーツは空にできないので対象にしない
- `updated_at` は、プロフィールの更新の時刻を保存していない（`identity.coaches` に列がない）ので今は常に null。DB の変更はしていない
- ユースケースは `application::profile::ListIncompleteCoachProfiles`。コーチは `AccountRepository::list_coaches`、自己紹介文は `CoachProfileRepository::list_coach_bios`（Postgres は `identity.coaches` の `coach_id, bio`）で読む
- テスト: `crates/domain/src/profile/missing_coach_profile_fields.rs`（空・空白だけ・書いた文）、`crates/domain/src/profile/coach_sport_filter.rs`（複数の提供スポーツ・生徒と本部・絞らない）、`application::profile::list_incomplete_coach_profiles`（対象と並び・消せばまた載る・0 件・競技で絞る）、`crates/infra/tests/it/pg_account_repository.rs`（`list_coach_bios`）、`crates/interface/tests/it/incomplete_coach_profiles.rs`（契約の形・競技で絞る・422・403・401）、`crates/server/tests/it/incomplete_coach_profiles.rs`（Postgres の組み立て。`--include-ignored`）

## matching: 生徒がスポーツでコーチを探す（D96）

- `GET /coaches`（student-app の `listCoachesForStudent`）: 生徒が呼ぶ（本部は admin-web の `listCoaches` の形、コーチは 403）。`sport`（省いたら生徒自身のスポーツ）を提供するコーチを、`coach_id`・表示名・スポーツ・評価の件数と平均・そのスポーツの公開中のレッスンメニューの数で返す。ページングはせず、行動イベントは発火しない（読み取りだけ）
- 並べ方の正本は契約（評価の平均の高い順、評価のないコーチは最後。同じなら表示名の Unicode のコードポイントの順、同じ表示名は `coach_id` の順）。並べるのはユースケース `application::matching::ListCoachesForStudent`
- ゴルフは golf-app の範囲: `sport=golf` は 422（student-app の `Sport` にない）。生徒自身のスポーツがゴルフ（student-app からは登録できない）なら空の配列。`sport` を省いて生徒のアカウントがなければ 401
- 各項目に、生徒のお気に入り（下の D126）に入っているか `is_favorite` を添える（お気に入りの保存先 `FavoriteCoachRepository::find_by_student` を 1 回読む）
- matching の保存先はお気に入りだけで、ほかは他のコンテキストの持ち物をポートで読む: 生徒のスポーツ `StudentSportLookup`（実装は `profile::ProfileStudentSportLookup`）、提供スポーツと表示名 `CoachCandidateLookup`（`profile::ProfileCoachCandidateLookup`）、評価の件数と平均 `CoachReviewSummaryLookup`（`review::ReviewCoachReviewSummaryLookup`。数え方は domain の `CoachReviewSummary::tally`）、公開中のメニューの数 `PublishedLessonMenuCountLookup`（`catalog::CatalogPublishedLessonMenuCountLookup`）。DB の変更はない
- テスト: `application::matching::list_coaches_for_student`（絞り込み・並べ方・生徒がいない）と各ポートの実装の単体テスト、`crates/interface/tests/it/coaches.rs`（両方の契約の形・生徒 200・`sport` の絞り込み・422・コーチ 403・401）

## matching: 生徒のお気に入りのコーチ（D126）

- `PUT /favorite-coaches/{coach_id}`（student-app の `addFavoriteCoach`）・`DELETE /favorite-coaches/{coach_id}`（`removeFavoriteCoach`）・`GET /favorite-coaches`（`listFavoriteCoaches`）: 生徒だけが呼べる（`interface::favorite_coaches_router`。`require_role(&[Role::Student])`。コーチ・本部は 403）。入れる・外すは、変えたあとの一覧を返す。一覧の各項目は `coach_id`・表示名・提供スポーツ（ゴルフは載せない）・評価の件数と平均・入れた時刻 `favorited_at` で、入れた時刻の新しい順（同じ時刻は `coach_id` の順）。行動イベントは発火しない
- 同じコーチを何度入れても 1 件で、`favorited_at` は最初のまま（Postgres は `matching.favorite_coaches` の主キー `(student_id, coach_id)` に `ON CONFLICT DO NOTHING`）。外すのは何度でもでき、入っていないコーチを外しても 200
- 入れる: コーチでない ID・ない ID・ゴルフだけのコーチ（`getCoachProfile` が 404 のコーチ）・UUID でない ID は 404、トークンの生徒のアカウントがなければ 401。生徒がコーチを入れるかは domain の `matching::FavoriteCoach::new`（`MatchingError::NotAStudent` / `NotACoach`）、ゴルフを除くのはユースケース `application::matching::AddFavoriteCoach` に境界が渡す student-app のスポーツ（`AddFavoriteCoachCommand::sports`）
- お気に入りは matching の持ち物（Postgres の `matching` スキーマ。マイグレーション `20261101000001_expand_favorite_coaches.sql`。生徒は役割つきの外部キー、相手は `identity.coaches`）。入れる・一覧のコーチの表示名と提供スポーツは catalog の `CreateLessonMenu` と同じく `AccountRepository::find` で読み、評価の件数と平均は `CoachReviewSummaryLookup`
- テスト: `crates/domain/src/matching/favorite_coach.rs`（生徒だけ・相手はコーチだけ）、`application::matching::add_favorite_coach`（1 件で最初の時刻・ない / ゴルフだけのコーチ・生徒でない・コーチでない）・`remove_favorite_coach`・`list_favorite_coaches`（並べ方・表示名・評価・ないコーチは載せない）、`crates/interface/tests/it/favorite_coaches.rs`（契約の形・200・404・401・403）、`crates/infra/tests/it/pg_favorite_coach_repository.rs`・`schema.rs`（Postgres の往復・組で 1 件・役割の外部キー。`--include-ignored`）、`crates/server/tests/it/favorite_coaches.rs`（Postgres の組み立てで `is_favorite` まで通す。`--include-ignored`）

## matching: コーチの生徒のメモ（t-602 の c2・c3）

- 保存先は Postgres の `matching.coach_student_notes`（移行 `20261231000001_expand_coach_student_notes.sql`。新しい表を足すだけ）。コーチと生徒の組で 1 行、版 `revision` は 1 から
- 実装は 2 つ。`infra::PgCoachStudentNoteRepository`（Create は `INSERT ... ON CONFLICT DO NOTHING`、Update・Delete は `WHERE coach_id・student_id・revision = 前の版` で 0 行なら `NoteSaveError::Conflict`）と、`infra::PgCoachStudentLookup`（「自分の生徒」= そのコーチのスロットへの予約〈状態を問わない〉か、`async_lesson.videos.coach_id` が本人の動画。`lessons_around` はキャンセル済みを除く）。本文（body）はログにも誤りの文にも出さない
- テスト: `crates/infra/tests/it/pg_coach_student_note_repository.rs`・`pg_coach_student_lookup.rs`・`schema.rs`（Postgres が要るので既定では走らない）。`DATABASE_URL` を設定して `cargo test -p infra -- --include-ignored` で流す
- API（c3。`interface::coach_student_notes_router`。コーチだけで本部・生徒は 403、トークンなしは 401）: `GET /coaches/me/student-notes`（`listMyStudentNotes`。`note=with|without`・ほかの値は 422。各生徒に冒頭 `excerpt` と `updated_at`）、`GET`・`PUT`・`DELETE /coaches/me/students/{student_id}/note`（`getMyStudentNote`・`saveMyStudentNote`・`deleteMyStudentNote`。詳細に `next_lesson`・`previous_lesson`）。UUID でない・自分の生徒でない・いない・ほかのコーチの生徒は本文のない 404 `not_found`。2000 文字（コードポイント）まで、2001 文字・`expected_revision` の欠け・型違い・値違い（`DELETE` は必須の整数）は 422 `validation_failed`、古い版（同時の 2 つ目の保存を含む）は 409 `note_revision_conflict` で変えない。本文はログにも誤りの文にも出さない。ハンドラーは `crates/interface/src/coach_student_notes.rs`、組み立ては `crates/server/src/features/coach_student_notes.rs`（インメモリは `InMemoryCoachStudentNoteRepository`・`InMemoryCoachStudentLookup`、Postgres は上の 2 つの実装）
- API のテスト: `crates/interface/tests/it/coach_student_notes.rs`（インメモリの偽物で組み、応答を admin-web の契約で検査。`cargo test -p interface --test it coach_student_notes`）、`crates/server/tests/it/coach_student_notes.rs`（`server::router_with_postgres` を通す結合。作る・直す・消す・一覧・詳細・403 / 404・409・同時の 2 つの保存・2000 / 2001 文字。Postgres が要るので既定では走らない。`DATABASE_URL` を設定して `cargo test -p server -- --include-ignored` で流す）

## scheduling: 予約の「やりたいこと」（t-700・tk-142）

- 生徒が予約 1 件に任意で付ける本文（1〜300 文字）。domain `BookingLessonGoal`（「書けるか」の規則は `editable_until` / `is_writable` の 1 か所。`write` の断る順は本人でない → キャンセル済み → 開始後。開始ちょうどは書けない）。application は `SaveMyBookingLessonGoal` と一覧（`ListMyBookings`・`ListCoachBookings`）への `lesson_goals`（キャンセル済みは入れない）・生徒側の `lesson_goal_editable_until`。一覧の `new` の引数は変えず、`with_lesson_goals(保存先)` で差し替える（既定は空の `NoBookingLessonGoals`。server の組み立てと応答は tk-143）。interface は `my_booking_lesson_goals.rs`（`PUT /bookings/{booking_id}/lesson-goal`。生徒だけ。失敗の写し方と code の `invalid_booking_state`・`booking_already_started` はここだけ。保存先の障害は他の機能と同じ 500 `internal`）と、`my_bookings.rs` の `lesson_goal`・`lesson_goal_editable_until`、`coach_bookings.rs` の `lesson_goal`。本部の `Booking`・`getBooking`・`listBookings` には出さない。server は `features/my_booking_lesson_goals.rs` と、2 つの一覧の `with_lesson_goals` で保存先（in_memory と Postgres）を渡す
- 保存先: 表 `scheduling.booking_lesson_goals`（移行 `20270102000001_expand_booking_lesson_goals.sql`。expand だけ）。`infra::PgBookingLessonGoalRepository::save` は予約の行を `PgBookingRepository::update` と同じ `FOR UPDATE OF b` で読み、1 つのトランザクションで upsert する。メモリは `InMemoryBookingLessonGoalRepository`。本文はログに出さない
- テスト: `crates/domain/src/scheduling/booking_lesson_goal*.rs`・`application::scheduling::{list_my_bookings,list_coach_bookings,save_my_booking_lesson_goal}`、`crates/infra/tests/it/pg_booking_lesson_goal_repository.rs`・`schema.rs`（Postgres が要るので既定では走らない。`DATABASE_URL` を設定して `cargo test -p infra -- --include-ignored` で流す）

## scheduling: 予約の「次までの練習」（t-746 の t2・tk-148）

- コーチがレッスンのあとに予約 1 件へ任意で残す本文（1〜300 文字）と、生徒が付ける「やった」の印（`done_at`）。domain `BookingPractice`（「残せるか」の規則は `editable_from` / `is_writable` の 1 か所で、キャンセル済みでなく開始時刻ちょうど以降。`write` の断る順は 自分のスロットでない → キャンセル済み → 開始前。直しても `created_at`・`done_at` は残る。`mark_done`・`unmark_done` は冪等。記録・取り消しの断る順は 予約が無い → 本人の予約でない（`NotOwnBooking`）→ キャンセル済み（`BookingCancelled`）→ 練習が無い（`PracticeNotFound`）で、練習が無い予約でも先に `BookingPractice::ensure_markable` で予約を確かめる）。本文は `BookingPracticeBody`（`BookingPracticeBodyError`）、断る理由は `BookingPracticeError`。前回の回の決め方は `PreviousPracticeLessons::pick` の 1 か所（(生徒, コーチ) ごとに、次の回 = キャンセル済みでない開始前の一番早い 1 件、前回の回 = キャンセル済みでない開始後の一番遅い 1 件。練習の有無は見ない）。`RecentStudentBookings`・`CoachBookedStudents` は流用しない
- application は `SaveMyCoachBookingPractice`（検査済みの `BookingPracticeBody` を受ける）・`MarkMyBookingPracticeDone`（`done: bool`）と、保存先のポート `BookingPracticeRepository`（`find_many`・`save_body`・`save_done`）、失敗の `SaveBookingPracticeError`・`MarkBookingPracticeError`（`PracticeNotFound` は記録だけ）。読むだけの既定は空の `NoBookingPractices`、メモリは `InMemoryBookingPracticeRepository`。一覧への項目と経路・server の組み立ては tk-149
- 保存先: 表 `scheduling.booking_practices`（移行 `20270103000001_expand_booking_practices.sql`。expand だけ）。`infra::PgBookingPracticeRepository` は予約の行を `PgBookingRepository::update` と同じ `FOR UPDATE OF b` で読み、1 つのトランザクションで保存する。本文の保存は `INSERT … ON CONFLICT DO UPDATE SET body, updated_at`（`done_at` に触れない）、記録は `UPDATE … SET done_at`（本文に触れない）。本文はログに出さない
- テスト: `crates/domain/src/scheduling/{booking_practice,booking_practice_body,previous_practice_lessons}.rs`・`application::scheduling::{save_my_coach_booking_practice,mark_my_booking_practice_done}`、`crates/infra/tests/it/pg_booking_practice_repository.rs`・`schema.rs`（Postgres が要るので既定では走らない。`DATABASE_URL` を設定して `cargo test -p infra -- --include-ignored` で流す）
- 遅れの知らせ（tk-157）: 生徒が確定した予約に任意で付ける「遅れの見込み」（5・10・15・20・30 分）。domain `BookingLateness`（`notify` の断る順は本人でない → 確定でない → 開始後 → 開始の 2 時間前より前。`ensure_withdrawable` は確定待ちも通り、キャンセル済みと開始後を断る。境目は 2 時間前ちょうどと開始ちょうど）。application は `NotifyMyBookingLateness`・`WithdrawMyBookingLateness` とポート `BookingLatenessRepository`（`find_many`・`save`・`withdraw`。知らせ直しは置き換え、取り消しは冪等）。interface・server・一覧は tk-158 で足した（下の「経路と一覧の項目（tk-158）」）
- 保存先: 表 `scheduling.booking_latenesses`（移行 `20270104000001_expand_booking_latenesses.sql`。expand だけ）。`infra::PgBookingLatenessRepository` の `save`・`withdraw` は予約の行を `PgBookingRepository::update` と同じ `FOR UPDATE OF b` で読み、1 つのトランザクションで upsert・DELETE する。メモリは `InMemoryBookingLatenessRepository`（既定の空は `NoBookingLatenesses`）
- 休みの予告の保存先（tk-161）: 表 `scheduling.coach_time_off_notices`（移行 `crates/infra/migrations/20270105000001_expand_coach_time_off_notices.sql`。expand だけ）と索引 `coach_time_off_notices_coach_ends_idx (coach_id, ends_at)`。列は `notice_id`（主キー）・`coach_id`（`identity.coaches` への外部キー）・`starts_at`・`ends_at`・`message`（NULL 可）・`created_at`・`updated_at`。期間・重なり・文字数は domain とユースケースが守り、CHECK・排他制約は付けない。
- 休みの予告の API（t-843・tk-162。`interface::coach_time_off_notices_router` と `interface::student_coach_time_off_notices_router`）: コーチだけ（本部・生徒は 403、トークンなしは 401）の `GET`・`POST /coaches/me/time-off-notices`（`listMyCoachTimeOffNotices`・`createMyCoachTimeOffNotice`。201）と `PUT`・`DELETE /coaches/me/time-off-notices/{notice_id}`（`updateMyCoachTimeOffNotice`・`withdrawMyCoachTimeOffNotice`）、生徒だけの `GET /coaches/{coach_id}/time-off-notices`（`listCoachTimeOffNotices`）。一覧の応答には `earliest_starts_on`・`latest_starts_on`・`max_days`・`max_message_length` を入れる。`PUT` の断る順は 403 → UUID でない `notice_id` の 404 → 本文・日付の形・ひとこと 100 字超の 422 → 無い・ほかのコーチのの 404 → 409 `time_off_notice_ended` → `time_off_notice_started` → 日付の理由の 422 → 409 `time_off_notice_overlaps`。`DELETE` は無い・ほかのコーチの・UUID でない ID も 204 で、終わった予告だけ 409 `time_off_notice_ended`。生徒の 404（コーチでない ID・ゴルフだけのコーチ・UUID でない ID）はユースケースが `GetCoachProfile` を通して決める（`getCoachProfile` と同じ）。エラーから 422・409 と code の文字列への対応は `crates/interface/src/coach_time_off_notice_error.rs` の 1 か所だけ。ひとこと（message）はログにも誤りの文にも出さない。ハンドラーは `crates/interface/src/coach_time_off_notices.rs`・`student_coach_time_off_notices.rs`、組み立ては `crates/server/src/features/coach_time_off_notices.rs`。試験は `crates/interface/tests/it/coach_time_off_notices.rs`・`crates/server/tests/it/coach_time_off_notices.rs`
- 経路と一覧の項目（tk-158）: 生徒の `PUT`・`DELETE /bookings/{booking_id}/lateness`（`my_booking_latenesses.rs`。断る順は `require_role` の 403 → UUID でない 404 → 本文の 422 `validation_failed` → 予約が無い・本人のでない 404 → 409 `invalid_booking_state` → `booking_already_started` → `lateness_not_yet_notifiable`。`PUT` は後勝ちで 200、`DELETE` は冪等で 204）。一覧は `ListMyBookings`・`ListCoachBookings` の `with_latenesses(保存先)`（既定は `NoBookingLatenesses`）で、`find_many` を 1 回だけ呼び、キャンセル済みの予約には載せない。生徒の一覧は `lateness`・`lateness_notifiable_from`（開始の 2 時間前）・`lateness_notifiable_until`（開始時刻。確定済みだけ）、コーチの一覧は `lateness` を返す。本部の応答・境界間イベントには出さず、予約・キャンセル・入室は知らせの有無で変わらない。code の文字列は `my_booking_latenesses.rs` のマッパーだけに置く
- 経路と一覧の項目（tk-149）: 経路は 3 つ。コーチの `PUT /coaches/me/bookings/{booking_id}/practice`（`coach_booking_practices.rs`。断る順は `require_role` の 403 → UUID でない 404 → 本文の 422 → 予約の 404 → 409 `invalid_booking_state` → 409 `slot_not_started`）、生徒の `PUT`・`DELETE /bookings/{booking_id}/practice/done`（`my_booking_practices.rs`。403 → UUID でない 404 → 予約の 404 → 409 `invalid_booking_state` → 練習が無い 404。どちらも冪等）。code の文字列はこの 2 ファイルのマッパーだけに置く。一覧は `ListMyBookings`・`ListCoachBookings` の `with_practices(保存先)`（既定は `NoBookingPractices`）で、`practices`・`previous_practices`（次の回 → 前回の回と練習。コーチの一覧は期間で絞っても全予約を `PreviousPracticeLessons::pick` に渡すので、前回の回が期間の外でも載る。開始時刻は `previous_practice_starts_at`）・コーチのみ `practice_editable_from` を返し、`my_bookings.rs`・`coach_bookings.rs` が `practice`・`previous_practice`（・`practice_editable_from`）に写す（時刻は RFC 3339）。本部の `Booking`・`getBooking`・`listBookings` には出さない。server は `features/{coach_booking_practices,my_booking_practices}.rs` と 2 つの一覧の `with_practices` で保存先を渡す

## messaging: コーチの定型文（t-658 の t2・tk-134）

- コーチが返信に呼び出せる自分用の定型文。コーチ 1 人に最大 30 件（`CoachReplyPhrase::MAX_PER_COACH`）。domain・application・in_memory・保存先（Postgres。下の「保存先」）・API（下の「API」）まで入っている
- domain（`crates/domain/src/messaging/`）: `CoachReplyPhraseTitle`（1〜50 コードポイント）・`CoachReplyPhraseBody`（1〜200 コードポイント）は空白だけを断り、前後の空白・改行を含め書いたとおりに保つ。`CoachReplyPhraseRevision`（1 から。直すたびに +1、内容が同じでも上げる）・`CoachReplyPhraseId`（`u128`。UUID との変換は境界のアダプタ）。判定は `CoachReplyPhrase::decide_create`（件数が 30 以上なら `ReplyPhraseLimitReached`）・`decide_update`（無い・他人のものは `ReplyPhraseNotFound`、版違いは `ReplyPhraseRevisionConflict`）・`decide_delete`（無ければ `Unchanged`、版違いは衝突）で、結果は `CoachReplyPhraseChange`。誤りは `MessagingError` の 7 変種（文言・HTTP の状態・ErrorCode の文字列は interface が決める）
- application（`crates/application/src/messaging/`）: ポート `CoachReplyPhraseRepository`（`list_by_coach`・`find`・`create`・`apply`）、ユースケース `ListMyReplyPhrases`・`CreateMyReplyPhrase`・`UpdateMyReplyPhrase`・`DeleteMyReplyPhrase`。誤りの順は 題・本文の誤り → 版 0（衝突）→ 無い・他人の定型文 → 版違い。保存先が断った同時の 2 つ目（`ReplyPhraseSaveError::Conflict`）も同じ衝突で返す。消すは消したあとの一覧を返す
- in_memory: `InMemoryCoachReplyPhraseRepository`（`create` は件数を数えて `decide_create`、`apply` は持ち主と版が合うときだけ反映）。一覧は `created_at` の新しい順・同じなら `phrase_id` の順
- 保存先（t-670・tk-135）: 表 `messaging.coach_reply_phrases`（移行 `crates/infra/migrations/20270101000001_expand_coach_reply_phrases.sql`。expand だけで、題・本文の長さと件数の CHECK は付けない）と索引 `coach_reply_phrases_coach_created_idx (coach_id, created_at DESC, phrase_id)`。実装は `infra::PgCoachReplyPhraseRepository`（`crates/infra/src/pg_coach_reply_phrase_repository.rs`）。`create` は 1 つのトランザクションの中でコーチごとの advisory lock（キー `messaging.coach_reply_phrases:<コーチの ID>`。枠の `scheduling.slots:<コーチの ID>` とは名前空間を分ける）を取り、件数を数えて `decide_create` で判定してから INSERT する（同時の 2 件目は 30 件を超えない）。`apply` は `WHERE phrase_id AND coach_id AND revision = 前の版` の UPDATE / DELETE で、0 行なら `ReplyPhraseSaveError::Conflict`。`find`・`list_by_coach` はコーチの ID で絞り、他人の行は見えない。`phrase_id` と UUID の変換は `application::messaging::coach_reply_phrase_id_uuid`
- API（t-671・tk-136。`interface::coach_reply_phrases_router`。コーチだけで本部・生徒は 403、トークンなしは 401）: `GET /coaches/me/reply-phrases`（`listMyReplyPhrases`。新しい順・本文は全文・`max_phrases`=30）、`POST`（`createMyReplyPhrase`。201・版 1）、`PUT /coaches/me/reply-phrases/{phrase_id}`（`updateMyReplyPhrase`。200・版 +1）、`DELETE`（`deleteMyReplyPhrase`。`expected_revision` はクエリで必須。200 で消したあとの一覧）。誤りの対応は `crates/interface/src/messaging_error.rs`（題・本文の誤り・`expected_revision` の欠け・型違い・0 は 422 `validation_failed`で件数・版より先、30 件で 409 `reply_phrase_limit_reached`、古い版で 409 `reply_phrase_revision_conflict`）。直すで UUID でない・ない・ほかのコーチの `phrase_id` は 404 `not_found`、消すはどれも何も消さず 200。`phrase_id` の変換は `coach_reply_phrase_id_uuid`。題・本文はログにも誤りの文にも出さない。ハンドラーは `crates/interface/src/coach_reply_phrases.rs`、組み立ては `crates/server/src/features/coach_reply_phrases.rs`
- API の試験: `crates/interface/tests/it/coach_reply_phrases.rs`（インメモリの偽物で組み、応答を admin-web の契約で検査。DB は要らない。`cd apps/backend && cargo test -p interface --test it coach_reply_phrases`）、`crates/server/tests/it/coach_reply_phrases.rs`（`server::router_with_postgres` を通す結合。並び・403 / 401・404・409・422 の順・29 件で同時の 2 件作成。Postgres が要るので既定では走らない。`DATABASE_URL` を設定して `cd apps/backend && cargo test -p server -- --include-ignored`。この試験だけなら `cargo test -p server --test it -- --include-ignored coach_reply_phrases`）
- Postgres の試験: `crates/infra/tests/it/pg_coach_reply_phrase_repository.rs`（一覧の並び・他人の行・古い版の Update / Delete・29 件への同時の 2 件）。`#[ignore]` なので既定の `cargo test` と CI は流さない。`DATABASE_URL` を設定して `cd apps/backend && cargo test -p infra -- --include-ignored`（この表だけなら `cargo test -p infra --test it -- --include-ignored pg_coach_reply_phrase`）
- テスト: 各ファイルの `#[cfg(test)]`（題 0/1/50/51・本文 0/1/200/201・30 件・版・並び）と `in_memory.rs` の `coach_reply_phrase_tests`。DB は要らない。`cd apps/backend && cargo test -p domain -p application`（messaging の絞り込みは `cargo test -p domain -p application reply_phrase`）

## profile: 生徒が見るコーチの紹介（D98）

- `GET /coaches/{coach_id}`（student-app の `getCoachProfile`）: 生徒だけが呼べる（`require_role(&[Role::Student])`。コーチ・本部は 403）。コーチの `coach_id`・`display_name`・`bio`（書いていなければ null）・`sports`（提供スポーツを `Sport` の順で。ゴルフは載せない）・`is_favorite`（トークンの生徒のお気に入りか。profile のポート `CoachFavoriteLookup` を matching の `MatchingCoachFavoriteLookup` が実装する）を返す。行動イベントは発火しない
- コーチでない ID・ない ID・UUID でない ID・ゴルフだけのコーチは 404。ゴルフを除くのは境界（interface）で、ユースケース `application::profile::GetCoachProfile` は `AccountRepository::find` で読んだコーチの紹介（`CoachProfile`。ゴルフも含む）をそのまま返す。ルーターは `catalog_router` などと同じく別の `coach_profile_router`
- テスト: `application::profile::get_coach_profile`（コーチの紹介・空の自己紹介文・コーチ以外は `None`）、`crates/interface/tests/it/coach_profiles.rs`（契約の形・null の `bio`・ゴルフを除く・404・403 / 401）、`crates/server/tests/it/coach_profile.rs`（Postgres の組み立てで書いた自己紹介文が出る。`--include-ignored`）

## profile: 生徒の自分の表示名（D100）

- `GET /me/profile`（student-app の `getMyStudentProfile`）・`PATCH /me/profile`（`updateMyStudentProfile`）: 生徒だけが呼べる（`require_role(&[Role::Student])`。コーチ・本部は 403）。応答は登録（`POST /accounts`）の `student` と同じ `Student`（`student_id`・`display_name`・`sport`・`created_at`。形は `accounts::student_body` の 1 か所）。`PATCH` は `display_name` だけを置き換える。表示名の規則は登録と同じ domain の `profile::DisplayName`（空・空白だけ・50 文字超は 422。何も変えない）。`display_name` がない・文字列でないときも 422。トークンの生徒のアカウントがなければ 401。行動イベントは発火しない
- 取得のユースケースは admin-web の `GET /me` と同じ `application::identity::GetAccount`、変更は `application::profile::UpdateStudentProfile`（admin-web の `UpdateCoachProfile` の生徒の分）。保存先はポート `AccountRepository::update_student_display_name`（生徒のアカウントがなければ何も変えずに `None`）。Postgres は既存の `identity.accounts.display_name` を書き換えるだけで、DB の変更はない
- 同じパスの `PUT /me/profile`（コーチ）は `interface::me_router`、生徒の `GET`・`PATCH` は別のルーター `interface::my_profile_router` にし、`server` が `merge` する（axum は同じパスのメソッドを 1 つにまとめる）
- テスト: `application::profile::update_student_profile`（置き換え・上限ちょうど・空 / 空白だけ / 超過で変えない・生徒以外）、`crates/interface/tests/it/my_profile.rs`（契約の形・取得・変更・422・403・401）、`crates/infra/tests/it/pg_account_repository.rs`（Postgres の往復・生徒以外は変えない）、`crates/server/tests/it/student_profile.rs`（Postgres の組み立てで保存される・コーチの `PUT /me/profile` と並んで動く。`--include-ignored`）

## identity: 生徒のログイン（ADR 0012）

- student-app の `requestLoginCode`（`POST /login-codes`）と `createSession`（`POST /sessions`）。メールアドレスに 6 桁の確認コードを送り、そのコードを確かめて `registerAccount` の 201 と同じ形（`student` と `access_token`）を 200 で返す。トークンの発行は `registerAccount` と同じ `Ports::tokens`
- 確認コードは `domain::identity::LoginCode`（6 桁の数字。形が違えば `DomainError::InvalidLoginCode` で 422）、メールアドレスごとの送ったコードと間違いの回数は `LoginCodeChallenge`。有効期限 10 分（`EXPIRES_IN`）・送り直しの待ち 60 秒（`RESEND_INTERVAL`）・間違いの上限 5 回（`MAX_FAILED_ATTEMPTS`）はここの定数が正で、DB は持たない。上限・期限・コードの順に確かめる
- 登録の有無と役割を明かさない: 生徒のアカウントのないメールアドレス（登録がない・コーチや本部のもの）にも、送らないコードを `account_id` なしで同じように保存する。送り直しの 429・期限切れの 401・5 回の間違いの 429 が登録の有無で変わらず、`createSession` はコードが何でも `login_code_invalid`
- ユースケースは `application::identity::RequestLoginCode`（コードは `rand` の乱数で作る）と `CreateSession`。保存先のポートは `LoginCodeRepository`（アカウントの保存先が兼ねる。Postgres は `PgAccountRepository`（`pg_login_code_repository.rs`）、インメモリは `InMemoryAccountRepository`）。間違いの数え上げ（`failed_attempts + 1`）と使い終わり（行を消す）は、読んだときと同じコード（メールアドレス・コード・送った時刻が同じ行）にだけ効かせ、同じコードで 2 回ログインさせない。メールアドレスでのアカウントの読み取りは `AccountRepository::find_by_email`（`lower(email)`）
- メールの送信はポート `LoginCodeSender`。実装はモックの `infra::MockLoginCodeMailer`（送らずに `login_code <メールアドレス> <コード>` を標準出力に書く。触れる環境でコードを確かめるのはこの行）。組み立ては `Ports::login_code_mailer`、テストで送ったコードを読むのは `server::router_with_login_code_mailer`
- Postgres は `identity.login_codes`（マイグレーション `20261116000002_expand_login_codes.sql`。主キーは `lower(email)`、`account_id` は生徒のアカウントだけを指す役割つきの外部キーで、なければ NULL）
- 429 は `Retry-After`（秒。端数は切り上げ）を付ける（`interface::ApiError::too_many_requests`）。5 回間違えたコードの 429 の `Retry-After` は、新しいコードを送れるまでの秒数（もう送れるなら 0）
- `registerAccount` の 409 `email_already_registered` には、リクエストのメールアドレスと `requestLoginCode` のパスを `login_guidance` に載せる（`ApiError::with_login_guidance`）
- coach-app の契約も同じパス（`POST /login-codes`・`POST /sessions`）でコーチのログイン（`requestCoachLoginCode`・`verifyCoachLoginCode`）を持つが、backend にはまだない（#1416）。同じサーバーで両方を出すときは、パスの出し分けか応答の形の揃え方を決める必要がある
- テスト: `domain::identity::login_code`・`login_code_challenge`（形・期限・上限・送り直しの待ち）、`application::identity::request_login_code`・`create_session`、`crates/interface/tests/it/student_login.rs`（契約の形・202 が登録の有無で同じ・200・401 の 2 種・429 と `Retry-After`・422）、`crates/interface/tests/it/accounts.rs`（409 の `login_guidance`）、`crates/infra/tests/it/pg_login_code_repository.rs`・`schema.rs`（`--include-ignored`）、`crates/server/tests/it/student_login.rs`（ログインしたトークンで `GET /me/profile` が通る。Postgres の版は `--include-ignored`）

## 認証と認可

- アクセストークンはアカウント ID と役割を載せた不透明な文字列で、`Authorization: Bearer <access_token>` で送る（契約の `bearerAuth`）。発行・検証は application のポート `identity::TokenIssuer` / `TokenVerifier`。実装は `server` の起動時に環境変数 `ACCESS_TOKEN_SIGNING_KEY` と `ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK` で選ぶ（`infra::AccessTokenBackend`。Issue #1593・#1785）。本部・コーチ・生徒のどの機能も、組み立て（`server` の `Ports::tokens`）から同じ実装を受け取る。確認コードでのログイン（coach-app の `/login-codes`・`/sessions`、#1416）と admin-web の本部のログイン（#1418）を足すときも、発行は同じ `Ports::tokens` を使う

  | `ACCESS_TOKEN_SIGNING_KEY` | `ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK` | 実装 | 形 |
  |---|---|---|---|
  | 32 バイト以上の値 | 何でも（読まない） | `infra::SignedTokenService`（HMAC-SHA256） | `v1.<役割>.<アカウント ID>.<署名>`。署名は `v1.<役割>.<アカウント ID>` の HMAC-SHA256 を base64url（パディングなし）にしたもの。鍵を知らなければ作れず、役割・ID を書き換えると通らない。`mock.` のトークンは通らない |
  | なし・空 | `1` | `infra::MockTokenService`（**署名なし**。ローカルの起動とテスト用） | `mock.<役割>.<アカウント ID>`。誰でも任意の役割のトークンを作れる |
  | なし・空 | なし・空 | 起動しない（`infra::AccessTokenConfigError`。原因を標準エラー出力に書いて 0 以外で終わる） | — |

- 鍵がなければ既定で起動しない（fail-closed。[ADR 0016](../../docs/adr/0016-require-access-token-signing-key.md)。ADR 0013 の「鍵がなければモック」を改めた）。staging で生徒が見えるコーチの ID から `mock.coach.<ID>` を作り、ほかの生徒の予約・動画・チャットを見られた（#1785）ため

- 本番と staging は署名付きにする。鍵は秘密情報で、工場は作らず、リポジトリに置かない。値は環境ごとに人（提供元）が用意した置き場から、shipper が `deploy/compose.yaml` の `ACCESS_TOKEN_SIGNING_KEY` に渡す（渡さなければ compose が起動を止める。`ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK` は渡さない）。本番と staging は別の鍵にする（staging のトークンで本番に入れないように）
- 署名付きのトークンにも期限と失効はない。鍵を替えると、それまでに発行したトークンはすべて 401 になる（生徒は登録し直せないので、ログイン（ADR 0012）ができるまでは鍵を替えると入り直せない）。パスワード・外部 IdP は扱わない
- テスト: `crates/infra/src/signed_token_service.rs`（発行と検証・`mock.` の拒否・改ざん・別の鍵・短い鍵）、`crates/infra/tests/it/access_token_backend.rs`（環境変数での選び方。鍵も opt-in もなければ失敗・opt-in の `1` でだけモック・鍵が opt-in より優先）、`crates/server/tests/it/startup.rs`（鍵も opt-in もなければバイナリが起動しない・鍵と opt-in があれば署名付きで、`mock.coach.<ID>` で `GET /coaches/me/bookings` が 401・`deploy/compose.yaml` が鍵を必須にし opt-in を渡さない）、`crates/seed/tests/it/access_token_command.rs`（`access-token` も鍵も opt-in もなければ失敗）、`crates/server/tests/it/signed_access_tokens.rs`（鍵ありの設定で組み立てたルーターで、本部・コーチ・生徒の操作が署名付きのトークンで通り、手で作った `mock.` のトークンと改ざんしたトークンはどの役割でも 401）

### staging でトークンを作る（runbook）

触れる環境（staging）の QA・合成の利用者でのテストは、サーバーと同じ鍵で発行したトークンを使う。鍵は backend のコンテナにだけあるので、トークンは backend のコンテナの中で `access-token`（`crates/seed/src/bin/access-token.rs`。同じイメージに入っている）で作る。DB からアカウントの役割を読み、サーバーと同じ実装（鍵で署名付き）で発行する。鍵がなく opt-in もなければ、サーバーと同じく失敗する（0 以外で終わり、トークンを出さない）。DB には書かない。

```sh
# 本部 1 人とコーチ 3 人の手がかり（[{"label": ..., "value": <トークン>}]）。shipper の touch.accounts と同じもの
docker compose -p rally-staging -f deploy/compose.yaml exec backend access-token --hints
# 1 つのアカウントのトークン（役割は DB のもの。登録のない ID は失敗）
docker compose -p rally-staging -f deploy/compose.yaml exec backend access-token --account <アカウント ID>
```

- `--hints` は本部 1 人とコーチ 3 人がそろっていないと、足りない役割と件数を標準エラーに書いて失敗する（終了コード 1。本部のない手がかりを出荷しない）。直し方は staging の DB をシードから入れ直すこと
- 生徒は今までどおり、生徒アプリで登録（`POST /accounts`）すれば署名付きのトークンを受け取る。合成シードの生徒になるときは、`identity.accounts` で ID を引いて `--account` で作る
- 合成シード（`seed`）はユースケースを直接呼び、トークンを使わないので、鍵があってもなくても今までどおり書ける
- 鍵が配られていない環境は backend が起動しない（compose の段で止まる）。そのときは鍵の置き場を用意して shipper に渡すまで出荷できない（人の作業。工場は鍵を作らない）。署名なしのモックで staging を立てて回避しない
- ローカル（`cargo run -p server`）では `ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK=1` で署名なしのモックにできる（`cargo run -p seed --bin access-token` にも同じものを渡す）。鍵を試すときは、自分で作った使い捨ての値（例: `openssl rand -base64 48`）を `ACCESS_TOKEN_SIGNING_KEY` に渡し、`cargo run -p seed --bin access-token -- --hints` にも同じ値を渡す。その値を staging・本番に使い回さない
- `POST /accounts`・`POST /login-codes`・`POST /sessions` と `GET /healthz` 以外のエンドポイントは認証必須にする。ハンドラーの引数に `interface::AuthenticatedAccount` を取れば、トークンがない・無効なら 401 `unauthorized`（`WWW-Authenticate: Bearer`）。役割で絞るルートは `route_layer(interface::require_role(&[Role::Coach]))` を重ね、役割が合わなければ 403 `forbidden`（admin-web の本部とコーチの同居。ADR 0002 Q3）
- モックのトークンはどの ID でも通るが、本部の操作の記録（コーチのお休みの `scheduling.coach_leaves.created_by` など）は実在の本部のアカウントへの外部キーを持つので、登録のない ID の本部のトークンではその操作は保存できずに 500 になる（Issue #1480。`crates/server/tests/it/coach_leaves.rs`）。触れる環境の本部のログインの手がかりは、下の「合成シード」が登録した本部を指す
- 401 / 403 / 200 の統合テストは `crates/server/tests/it/auth.rs`（infra のモックで発行したトークンと、`POST /accounts` が返したトークンを使う）

### 本部の最初のアカウントを作る（運用コマンド）

本番の空の DB には本部のアカウントがない。backend のコンテナの中で `headquarters-account`（`crates/seed/src/bin/headquarters-account.rs`。同じイメージに入っている）を実行すると、`RegisterAccount`（`Role::Headquarters`）で本部のアカウントを作る。冪等で、同じメールアドレスの本部のアカウントがあれば何もせず、その ID を出す。トークンは発行しない（トークンは上の `access-token --account <ID>`）。

```sh
docker compose -p rally-staging -f deploy/compose.yaml exec backend headquarters-account --email <メールアドレス> [--display-name <表示名>]
```

- アカウント ID は標準出力に 1 行だけ書く。説明は標準エラーに書く。表示名の既定は「本部」
- 同じメールアドレスの本部でないアカウントがあるときは、理由を標準エラーに書いて 0 以外で終わる。`DATABASE_URL` がない・引数が誤りのときも同じ
- 本部が作ったら、`POST /coaches`（`registerCoach`。本部だけ）でコーチを登録できる

### 空の本番 DB から事業を始める（runbook）

本番の空の DB から、本部の最初のアカウント → コーチの登録 → メニューと枠 → 生徒の体験予約までを、backend のコンテナのコマンドと admin-web・student-app の今ある画面だけでたどる手順。トークンはどの段も、backend のコンテナで発行する署名付きのもの（ADR 0016・0013）。

- 範囲外: ログイン画面とログイン API（本部・コーチの本物のログイン）はこの手順で扱わない。admin-web の「Rally 管理画面にログイン」は、発行したトークンを貼る入口として使うだけ
- `ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK` と `mock.<役割>.<ID>` のモックのトークンは本番で使わない（この手順は使わない）
- 合成シード（`seed`）は空の本番 DB の手順では使わない。`access-token --hints` も本部 1 人とコーチ 3 人を前提にするので使わない
- 下の `-p` のプロジェクト名 `<本番のプロジェクト名>` は本番の compose のものに置き換える（staging の `rally-staging` を写さない）

**1. 本部を作る**

```sh
docker compose -p <本番のプロジェクト名> -f deploy/compose.yaml exec backend headquarters-account --email <メールアドレス> [--display-name <表示名>]
docker compose -p <本番のプロジェクト名> -f deploy/compose.yaml exec backend access-token --account <出た本部の ID>
```

- 確かめ方: 1 つめのコマンドの標準出力に本部のアカウント ID が 1 行だけ出る（同じメールアドレスで再実行しても同じ ID）。2 つめの標準出力にトークンが 1 行出る。失敗したときは 0 以外で終わり、標準エラーに理由が出る

**2. 本部がコーチを登録する**

1. admin-web のトップ「Rally 管理画面にログイン」で、ロール「本部」を選び、「アクセストークン」に本部のトークンを貼って「ログイン」を押す
2. 本部の画面の「コーチの受付」（`/headquarters/coaches`）の「コーチの登録」で「コーチを登録する」を押し、メールアドレス・表示名・提供スポーツを入れて「登録する」を押す（`CoachRegistration`。`POST /coaches`）
3. コーチの ID を控える。登録した画面には ID が出ないので、「コーチの受付」の一覧のコーチの表示名のリンク（`/headquarters/coach-overview?coach_id=<コーチの ID>`）の `coach_id` を読む

- 確かめ方: 「コーチ「<表示名>」を登録しました。一覧を読み直しました。」と出て、一覧にそのコーチが出る。同じメールアドレスの再登録は重複の知らせが出る

**3. コーチがメニューと枠を作る**

1. 手順 2 で控えたコーチの ID で、backend のコンテナから `access-token --account <コーチの ID>` を実行してコーチのトークンを得る
2. admin-web のログイン画面（ログアウトしてから）で、ロール「コーチ」を選び、コーチのトークンを貼ってログインする
3. コーチの画面（`/coach`）のタブ「レッスンメニュー」で「メニューを登録」の欄に入力し「登録する」を押す（`POST /coaches/me/lesson-menus`）。一覧で「公開中」でなければ「公開する」を押す
4. タブ「予約枠」の「枠を公開」のフォームで、スポーツ（メニューと同じもの）・開始・終了などを入れ、「枠を公開」を押す（`PublishSlotForm`。`POST /slots`。枠を公開できるのはコーチだけで、本部のトークンは 403。開始は今より後、公開する時刻から 1 年（366 日）まで）

- 確かめ方: メニューは「「<メニュー名>」を公開しました。」または一覧の「公開中」。枠は「枠を公開しました。」と出て、「これからの枠」の表に載る

**4. 生徒が体験予約を取る**

1. student-app のアカウント登録で、メールアドレス・表示名・習いたいスポーツを入れて「登録する」を押す（`POST /accounts`。署名付きのトークンがアプリに保持される。生徒のトークンは `access-token` では作らない）
2. ホームの「スロットを探して予約する」を押し、スポーツで枠を探す（`GET /slots`。コーチで絞ることもできる）。または「コーチを探す」からコーチを選ぶ
3. 手順 3 の枠で「体験予約する」を押し（`POST /bookings`）、「予約を確定する」を押す（`POST /bookings/{booking_id}/confirm`）

- 確かめ方: 枠が検索の結果に出る。確定すると「予約が確定しました」の画面になり、その枠は検索に出なくなる。コーチの admin-web の「予約枠」の表でも枠の状態が変わる

この手順を実環境で通した記録ではない。コマンド名・引数・エンドポイント・画面の文言はコードと突き合わせて書いた。

## scheduling: スロットの公開と検索

- `POST /slots`（admin-web の `publishSlot`。`specs/contracts/api/admin-web/openapi.yaml`）: コーチだけが呼べる（`require_role(&[Role::Coach])`。生徒・本部は 403）。枠のコーチはトークンのアカウント。開始は公開する時刻（サーバーの現在時刻）より後で、366 日（1 年）先ちょうどまで（過去は `SlotStartsInThePast`、先すぎるのは `SlotStartsTooFarAhead` で、どちらも 422 `validation_failed`。枠は保存せず `slot.published` も発火しない。保存した枠の読み戻しでは確かめない）。公開すると行動イベント `slot.published` を 1 回発火する
- `POST /coaches/me/slots/{slot_id}/withdraw`（admin-web の `withdrawMySlot`）: コーチだけが呼べる。取り下げの規則は domain の `Slot::withdraw` の 1 か所（自分の・公開中の・有効な予約がない・まだ始まっていない枠だけを `closed` にする）で、ユースケース `WithdrawSlot` は判定しない。他のコーチの枠（`SlotOfAnotherCoach`）とない枠は 404、予約が入っている（`SlotHasActiveBookings`）は 409 `slot_has_active_booking`、始まった（`SlotAlreadyStarted`）は 409 `slot_already_started`、閉じた枠は 409 `slot_already_closed`。取り下げると行動イベント `slot.withdrawn` を 1 回発火する。保存先の `SlotRepository::update` は、Postgres ではスロットの行を `FOR UPDATE` でロックしてから席を数える（予約の保存先と同じ `lock_slot`）ので、並行な予約と取り下げの両方が通ることはない
- `POST /slots/weekly-preview`・`POST /slots/weekly`（admin-web の `previewWeeklySlots`・`publishWeeklySlots`。`interface::weekly_slots_router`）: コーチだけが呼べる（生徒・本部は 403、トークン無しは 401）。判定の規則は domain の `WeeklySlotSeries::plan` の 1 か所で、確かめ（`PreviewWeeklySlots`。保存せず `slot.published` も発火しない。本文の `excluded_starts_at` は読み捨てる）と公開（`PublishWeeklySlots`）は同じ outcome を返し、`Publishable` だけが確かめでは `publishable`、公開では `published`（`slot_id` つき）になる。本文↔コマンドの変換と outcome↔契約の文字列の対応は `crates/interface/src/weekly_slots.rs` だけに置く。過去・366 日より先・重なり（`overlapping_slot_id` つき）・外した回は公開せず 200（判定の結果で 0 件でも 200・`published_count` 0）。条件の誤り・並びに無い外す時刻・全部の週を外す・ないメニューは 422 `validation_failed`、保存先の障害は 500。公開した回ごとに `slot.published` を保存の後に 1 回発火する
- `GET /slots`（student-app の `searchSlots`）: 認証した利用者なら誰でも呼べる。公開中（`open`）の枠をスポーツ（必須。ゴルフは 422）・コーチ・開始時刻の期間（`starts_after` 以上 `starts_before` 未満。`starts_after` の既定は現在時刻）で絞り、（開始時刻, スロット ID）の昇順で返す。`limit` は 1〜100（既定 20）、`next_cursor` は次のページの位置（クライアントには不透明。形は `interface` の `contract.rs`）
- 不変条件は `domain::scheduling` が持ち、破れば `domain::scheduling::SchedulingError` を返す（枠・定員・席・カレンダー・予約・枠へのメニューの結びつけ。集約・値オブジェクトと、ユースケースの `PublishSlotError::Invalid`・`WithdrawSlotError::Invalid`・`CreateBookingError::Invalid`・`ConfirmBookingError::Invalid`・`CancelBookingError::Invalid`、保存先のクロージャもこれ）: 開始 < 終了（期間は終了を含まない）、Gen1 の定員は 1、同じコーチの時間を占める枠（`open` / `booked`）は重ならない（集約 `CoachCalendar`。`closed` は時間を占めない）。重なりは 409 `slot_overlaps`
- 重なりの判定は domain だけに置き、DB の排他制約は置かない。Postgres の実装（`infra::PgSlotRepository`）はコーチごとの advisory lock で並行な公開を直列にする（ADR 0004 の 4）
- `server` はスロットの保存先も当面インメモリ（`InMemorySlotRepository`）。`scheduling.slots.coach_id` が `identity.coaches` を指すので、アカウントの保存先を Postgres にするときに一緒に差し替える
- 統合テスト: `crates/interface/tests/it/slots.rs`（契約の形・403・絞り込み・ページング）、`crates/server/tests/it/slots.rs`（モックのトークンで通す）、`crates/infra/tests/it/pg_slot_repository.rs`（Postgres。重なりの拒否と並行な公開・検索・取り下げと並行な予約。`--include-ignored`）、`crates/interface/tests/it/slot_withdrawals.rs`（取り下げの 200・404・409・403）、`crates/interface/tests/it/weekly_slots.rs`（毎週のまとめ公開の契約の形・outcome・422・403 / 401・500 に理由を出さない）、`crates/server/tests/it/weekly_slots.rs`（Postgres の組み立てで確かめと公開の outcome が同じ・公開した枠だけが `listMyCoachSlots` に出る・`slot.published` の数。`--include-ignored`）

| 何の文字列か | 置き場所 |
|---|---|
| 契約の `Sport`（admin-web は 6 種類、student-app はゴルフを除く 5 種類）・`SlotStatus`・`date-time`・`next_cursor` | `interface` の `contract.rs` |
| DB の `scheduling.slots.status` の値 | `infra::scheduling_values`（CHECK との一致は `crates/infra/tests/it/schema.rs`） |
| スロット ID の UUID のテキスト形式 | `application::scheduling::slot_id_uuid` |

## scheduling: 予約の作成と確定（体験予約を含む）

- `POST /bookings`（student-app の `createBooking`）: 生徒だけが呼べる（`require_role(&[Role::Student])`。コーチ・本部は 403）。予約する生徒はトークンのアカウント。作成直後は `pending` で、スロットはまだ `open` のまま（受講権も消費しない）。作成すると行動イベント `booking.created` を 1 回発火する
- `POST /bookings/{booking_id}/confirm`（`confirmBooking`）: 生徒だけが呼べ、確定できるのは自分の予約だけ（別の生徒の予約・UUID でない ID は 404）。月額の生徒でその暦月のビデオ通話の枠が残っていなければ 409 `live_lesson_quota_exceeded`（下の entitlement の節）。確定するとスロットが `booked` になり（検索に出なくなる）、境界間イベント `BookingConfirmed` を発行し、行動イベント `booking.confirmed` を 1 回発火する。`pending` でなければ 409 `invalid_booking_state`
- 不変条件は `domain::scheduling::Booking` が持つ: 公開中（`open`）のスロットにしか予約できない（予約済みは 409 `slot_already_booked`、閉じた枠はない枠と同じ 404）、1 スロットに有効な（キャンセルされていない）予約は 1 件（二重予約は 409 `slot_already_booked`）、体験予約は体験をまだ使っていない生徒だけ（キャンセルされていない予約が 1 件でもあるか、完了したレッスン（lesson_completion）か送った動画（添削待ちを含む）が 1 件でもあるか、月額の受講権があれば 409 `trial_already_used`。受け終えた体験予約をあとでキャンセルしても使用済みのまま。規則は domain の `entitlement::TrialUsage` の 1 か所で、`Booking::is_trial_available` は予約の有無を足してそれに任せる。`CreateBooking` は体験予約と、ビデオ通話の暦月の枠を持たない生徒の通常の予約のときだけ、予約のほかの材料を照会 `application::entitlement::TrialUsageLookup`（実装は `EntitlementTrialUsageLookup`。受講権・完了記録・動画の保存先を読む）から読む。`listMyBookings` の `trial_available` と動画の送付の門も同じ照会と規則。ADR 0014）。通常の予約（`is_trial: false`）は、ビデオ通話の暦月の枠を持たない生徒（月額契約の前・ワンショット。entitlement に `QuotaGate::has_live_lesson_quota` で問い合わせる）が体験をすでに使っていれば（`is_trial_available` と同じ規則と照会。送った動画も使用済みに数える）403 `live_lesson_not_entitled`（体験を使い終えた生徒が通常の予約で無料のビデオ通話を受け続けないため。判定は `Booking::is_regular_booking_available`。#1656）。月額契約の生徒の通常の予約は今までどおり（暦月の上限は確定で確かめる）
- ポート `BookingRepository` は予約とスロットを一緒に読み書きし、判定は domain に任せて読み取りから保存までを直列にする。`server` は当面インメモリ（`InMemoryBookingRepository`。スロットの保存先と中身を共有）。Postgres の実装はアカウント・スロットの保存先を Postgres にするときに足す（DB は `bookings_one_active_per_slot` でも二重予約を防ぐ）
- 境界間イベントはポート `DomainEventPublisher`（発行の失敗でユースケースを失敗させない）。Gen1 はメッセージ基盤を選定していないので、`server` は infra の `InMemoryDomainEventBus`（`LoggingDomainEventPublisher` と同じ `domain_event BookingConfirmed {...}` の 1 行を標準出力に書き、同じプロセスの購読側（entitlement）に渡す）で組み立てる
- 統合テスト: `crates/interface/tests/it/bookings.rs`（契約の形・二重予約・体験予約の 1 回限り・確定でスロットが埋まること・403 / 404 / 409）、`crates/server/tests/it/bookings.rs`（モックのトークンで一周の入口を通す。予約をせずに動画の添削を受け終えて完了を記録した生徒は `trial_available` が false で、体験予約は 409 `trial_already_used`・月額契約の前なら通常の予約も 403 `live_lesson_not_entitled`・月額契約を始めれば通常の予約は通る。体験予約を取っただけの月額契約の前の生徒も、別の枠の通常の予約は 403）、`crates/infra/tests/it/domain_event_payload.rs`（`BookingConfirmed` のペイロードが AsyncAPI の `required` と一致すること）

| 何の文字列か | 置き場所 |
|---|---|
| 契約の `BookingStatus` | `interface` の `contract.rs` |
| 予約 ID の UUID のテキスト形式 | `application::scheduling::booking_id_uuid` |
| 境界間イベントのペイロード（AsyncAPI） | `infra::domain_event_payload` |

## scheduling: 予約のキャンセルとキャンセル規定

- `POST /bookings/{booking_id}/cancel`（`cancelBooking`）: 生徒だけが呼べ、キャンセルできるのは自分の予約（`pending` / `confirmed`）だけ（別の生徒の予約・UUID でない ID は 404、キャンセル済みは 409 `invalid_booking_state`）。確定済みならスロットを `open` に戻す（検索に戻り、別の生徒が予約できる）。本文は任意（省く・空・`{}`・Content-Type なしは答えなしで、今までと同じ結果）。生徒が任意で付ける `cancel_reason`（`schedule_conflict`・`illness_or_injury`・`coach_mismatch`・`app_trouble`・`other` の 5 値）と、`other` のときだけの一言 `cancel_reason_note`（前後の空白を除いて 500 字まで。空白だけは一言なし）は予約に残り、本部の一覧・詳細で読める。`coach_leave`・未知の値・`other` 以外への一言・501 字以上の一言・読めない JSON は、予約を読む前に 422 `validation_failed` にしてキャンセルしない。答えはキャンセルの成否・`consumes_quota`・イベントに効かない。廃止した `reason` は今までどおり捨てる
- キャンセル規定（開始の何時間前以降なら回数を消費するか）は `domain::scheduling::CancellationPolicy` の 1 か所だけに置く（不変条件 3。ADR 0002 Q2）。判定の境界（ちょうどの時刻は消費する側）と前後のテストもそこにある。閾値を application・interface・infra や entitlement に写さない
- 判定の結果は境界間イベント `BookingCancelled` の `consumes_quota` に載せて発行する（scheduling → entitlement / notification / analytics）。受講権（ビデオ通話の暦月の枠）の消費の実行は entitlement が購読して行う（下の「entitlement: 月額契約の開始と通話の枠の消費」）。API のレスポンスと行動イベントには判定を載せない
- 行動イベント `booking.cancelled` を 1 回発火する。`hours_before_start` はキャンセルした時刻から開始時刻までの時間を時間単位で切り捨てた整数（開始後のキャンセルは負）
- 統合テスト: `crates/interface/tests/it/bookings.rs`（契約の形・23 / 25 時間前の `consumes_quota`・スロットが空くこと・403 / 404 / 409）、`crates/server/tests/it/bookings.rs`（モックのトークンで通す）、`crates/infra/tests/it/domain_event_payload.rs`（`BookingCancelled` のペイロードが AsyncAPI の `required` と一致すること）

## scheduling: 生徒の次の操作（ADR 0010）

- `GET /me/next-actions`（student-app の `getMyNextActions`）: 生徒だけが呼べる（コーチ・本部は 403、トークンがなければ 401）。トークンの生徒の予約と予約した枠・予約が結び付いた通話セッション・送った動画・完了記録・受講権の有無を読み、次の操作を優先の順に 3 件まで返す。なければ空の配列（200）。照会だけで何も保存せず、ビデオ通話の枠も消費しない（ADR 0005）。行動イベントは発火しない
- 決め方（確定待ち → 入室前チェックを開ける同期レッスン → 完了の記録のないレッスン → 次の同期レッスン 1 件 → 添削待ちの動画 → 完了したレッスンがあり受講権がない）は `domain::scheduling::NextAction::decide` の 1 か所だけに置く（契約の `getMyNextActions` の説明が正）。入室前チェックを開けるのは開始の 5 分前から（`NextAction::PREJOIN_CHECK_LEAD`）。完了したかは完了記録だけで決め、通話の終了や添削の返却から推し量らない（ADR 0006）。どの入力も本人のものだけを使う
- ユースケースは `application::scheduling::GetMyNextActions`。通話セッションは、確定済みで枠の開始時刻を過ぎた予約のものだけを予約ごとに読む（`LiveLessonSessionRepository::find_by_booking`）。コーチの表示名は profile に問い合わせる（`BookingCoachDisplayNameLookup`。`server` は `ProfileCoachDisplayNameLookup`）
- テスト: `domain::scheduling::next_action`（各状態の kind と順・5 分前の境目・進行中 / 終了したセッション・完了の記録の有無・受講権・3 件まで・他の生徒の記録を使わない）、`application::scheduling::get_my_next_actions`（保存先から読んで決める・表示名をまとめて 1 回で問い合わせる・操作がなければ問い合わせない）、`crates/interface/tests/it/student_next_actions.rs`（契約の形・各 kind の項目・他の生徒の分を返さない・空・403 / 401）、`crates/server/tests/it/student_next_actions.rs`（インメモリと Postgres の組み立てで予約 → 確定に沿って返る。Postgres は `--include-ignored`）

## scheduling: スポーツごとの予約枠の需給

- `GET /slot-supply`（admin-web の `getSlotSupply`）: 本部だけが呼べる（`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。コーチの採用計画に使う。スポーツ 6 種類すべてについて、公開した枠の数 `published_slots`・予約しようとした生徒の数 `booking_students` と、判定 `status`（`sufficient` / `insufficient` / `no_activity` / `not_applicable`）を返す。行動イベントは発火しない
- 任意の `from`・`to`（日本時間の日付）で期間を指定できる。省いた日付の決め方と期間の規則は `listBookings` と同じ `application::scheduling::calendar_day::period` の 1 か所（違反は `ListBookingsError` で 422）。両方省けば今までどおり `SlotSupply::default_period`（集計した時刻までの `WINDOW`）で、応答に `from`・`to` を載せない
- 任意の `lesson_menu_id` で、そのレッスンメニューに結びついた枠（`Slot::lesson_menu_id`）とそれらへの予約だけを数える（D291）。メニューのない枠は数えず、予約の側のメニューの写しでは決めない（規則は `Slot::matches_lesson_menu` の 1 か所）。UUID でなければ 422、ないメニューの ID はどのスポーツも 0。期間・`coach_id`・`sport` と組み合わせられる
- 判定の式と期間の正本は契約（`specs/contracts/api/admin-web/openapi.yaml` の `getSlotSupply`）。実装は `domain::scheduling::SlotSupply` の 1 か所だけ（期間 `WINDOW` = 30 日、閾値 `SHORTAGE_PERCENT` = 60）で、数え方（`tally`）も domain が持つ。保存先は期間に開始する枠とその予約を読むだけ（`BookingRepository::slots_starting_between`）で、数えない。閾値と期間を application・interface・infra に写さない
- 期間（指定しなければ）は現在時刻の 30 日前（含む）から現在時刻（含まない）に開始する枠。`published_slots` は `open` / `booked` の枠、`booking_students` は（閉じた枠を含む）その枠に予約を作った生徒（予約の状態を問わず、同じ生徒は 1 人）。判定は上から順に、月額の契約の対象でないスポーツ（ゴルフ。`ContractType::Monthly.covers`）は数を問わず `not_applicable`、枠も生徒も 0 なら `no_activity`、生徒が 1 人以上で `booking_students >= published_slots × 0.6` なら `insufficient`、それ以外は `sufficient`
- スロットの検索は記録していない（行動イベントにも DB にもない）ので、需要は予約の作成だけから数える
- テスト: `domain::scheduling::slot_supply`（閾値の境界・0 の扱い・ゴルフの対象外・数え方・指定しないときの期間 `default_period`）、`application::scheduling::calendar_day`（`period` の既定・両端・31 日の上限・`to` だけで今日より前）、`application::scheduling::get_slot_supply`（期間の端・日付の指定・片方を省いたとき・違反）、`crates/interface/tests/it/slot_supply.rs`（契約の形・期間の外を数えないこと・`from`・`to` の指定と省略・422・403 / 401）、`crates/server/tests/it/slot_supply.rs`（モックのトークンで通す。Postgres の組み立てで来週の日付を指定して数える・既定の期間・422 の `headquarters_reads_the_supply_of_next_week_from_postgres` は `--include-ignored`）、`crates/infra/tests/it/pg_booking_repository.rs`（Postgres。期間の枠と予約の読み取り。`--include-ignored`）、`crates/seed/tests/it/slot_supply.rs`（合成シードの種 42 で `insufficient` のスポーツがあり、すべてではないこと。Postgres。`cargo test -p seed -- --include-ignored`）

## scheduling: 本部が見る予約の一覧（D120）

- `GET /bookings`（admin-web の `listBookings`）: 本部だけが呼べる（`interface::headquarters_bookings_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。同じパスの `POST /bookings`（student-app の予約の作成。生徒だけ）とは `merge` で 1 つのパスにまとまる。すべてのコーチの枠への予約を、状態を問わず開始の古い順（同じ開始は予約の作成の新しい順、次に `booking_id`）に返し、各行に予約（`Booking`。体験予約か・予約した時点のレッスンメニューを含む）とコーチ・生徒の表示名（profile から。引けなければ載せない）を載せる。行動イベントは発火しない
- 期間は日付（日本時間）の `from` から `to` まで（両端を含む）。省いた `from` は今日、省いた `to` は `from` から 7 日目。期間の規則（1 日以上 31 日まで）は `domain::scheduling::BookingPeriod` の 1 か所、日付と時刻の変換は `application::scheduling::calendar_day`（タイムゾーンは暦月と同じ `entitlement::calendar_month` の日本時間）。違反と `YYYY-MM-DD` でない値は 422 `validation_failed`。予約がなければ空の配列（404 はない）
- 保存先は予約枠の需給と同じ `BookingRepository::slots_starting_between` を読むだけで、DB の変更はない
- テスト: `domain::scheduling::booking_period`（1 日・31 日・逆転・超過・端）、`application::scheduling::list_bookings`（日本時間の日付の境目・既定の 7 日・並べ方・違反・0 件で表示名を問い合わせない）、`crates/interface/tests/it/headquarters_bookings.rs`（契約の形・既定の期間・403 / 401・422）、`crates/server/tests/it/bookings.rs`（`POST /bookings` と同じパスで通す）、`crates/server/tests/it/headquarters_bookings.rs`（Postgres の組み立て。`--include-ignored`）

## scheduling: 本部が見るキャンセルされた予約の一覧（D185）

- `GET /bookings/cancelled`（admin-web の `listCancelledBookings`）: 本部だけが呼べる（`interface::headquarters_cancelled_bookings_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。同じ階層の `GET /bookings/{booking_id}`（`getBooking`）とは `merge` で並び、固定のパスが先に当たる。キャンセルした時刻が期間に入る予約を（任意の `coach_id` でそのコーチの枠への予約だけに絞れる。検証は `listBookings` と同じ `interface::contract::account_id_from_contract`、絞り込みは domain の `Booking::matches_coach`。任意の `lesson_menu_id` で予約した時点のレッスンメニューの予約だけにも絞れる。検証は `listBookings` と同じ `interface::contract::lesson_menu_id_from_contract`、絞り込みは domain の `Booking::matches_lesson_menu`。任意の `cancelled_by` でキャンセルした人がその値の予約だけにも絞れる。検証は `interface::contract::booking_canceller_from_contract`（`BookingCanceller` の値でなければ 422）、絞り込みは domain の `Booking::matches_canceller`。任意の `cancel_reason` でキャンセルの理由がその値の予約だけにも絞れる。値は `BookingCancelReason` の 6 値か理由の記録がないことを表す `none` で、検証は `interface::contract::cancel_reason_filter_from_contract`（それ以外は大文字・空も 422）、絞り込みは domain の `Booking::matches_cancel_reason`）、キャンセルの新しい順（同じ時刻は `booking_id` の順）に返し、各行に予約の ID・生徒とコーチの ID と表示名（profile から。引けなければ載せない）・枠の開始・キャンセルした時刻・キャンセルした人 `cancelled_by`・キャンセルの理由 `cancel_reason`（記録がなければ null）・理由「そのほか」の一言 `cancel_reason_note`（あるときだけ）を載せる。行動イベントは発火しない
- 期間は日付（日本時間）の `from` から `to` まで（両端を含む）で、規則は `listBookings` と同じ `domain::scheduling::BookingPeriod`（1 日以上 31 日まで。違反と日付でない値は 422）。省いたときは今日までの 7 日（`from` だけなら `from` から、`to` だけなら `to` までの 7 日）。ユースケースは `application::scheduling::ListCancelledBookings`（失敗は `ListBookingsError` を共有）
- キャンセルした人は domain の `Booking::cancelled_by`（`BookingCanceller`）。今キャンセルできるのは予約した生徒（`Booking::cancel`。`student`）と、コーチのお休みで本部（`Booking::cancel_by_headquarters`。`headquarters`）。DB は `scheduling.bookings.cancelled_by` に持ち（値の対応は infra の `scheduling_values::booking_canceller_value`）、記録を残し始める前にキャンセルした行（NULL）は予約した生徒のまま `student` で読む（`Booking::with_restored_canceller`）。契約の値は `interface::contract::booking_canceller_to_contract`
- キャンセルの理由は domain の `Booking::cancel_reason`（`BookingCancelReason`。本部のお休みの `coach_leave` と、生徒が任意で付ける `schedule_conflict`・`illness_or_injury`・`coach_mismatch`・`app_trouble`・`other`。生徒が付けられるかは `BookingCancelReason::is_student_selectable`）、「そのほか」の一言は `Booking::cancel_reason_note`（`BookingCancelReasonNote`。前後の空白を除いて 500 文字まで）。本部がキャンセルして理由の記録がない予約（理由を残し始める前のお休みのキャンセル）は、`getBooking` と同じく `CoachLeaveRepository::coach_leaves_of_bookings` でお休みの記録をまとめて読み、`Booking::with_restored_coach_leave` で `coach_leave` に戻してから絞る（`none` に入らない）。DB は `scheduling.bookings.cancel_reason`（値の CHECK なし。読み書きは infra の `scheduling_values::booking_cancel_reason_value` の表だけ。K-0007）と `cancel_reason_note`（マイグレーション `20261230000001_expand_booking_cancel_reason_note.sql`。理由が `other` のキャンセルだけ・500 文字までの CHECK）。tk-110 は読む版で、生徒の `POST /bookings/{booking_id}/cancel` はまだ本文を読まず、理由も一言も書かない（書く版は tk-111）。生徒・コーチ向けの応答には理由も一言も載せない（契約の値は `interface::contract::booking_cancel_reason_to_contract`。本部の一覧と詳細だけが使う）
- 保存先は `BookingRepository::bookings_cancelled_between`（Postgres は `scheduling.bookings.cancelled_at` の範囲で読む）と、理由を戻すときの `CoachLeaveRepository::coach_leaves_of_bookings`
- テスト: `domain::scheduling::booking`（`cancelled_by`・`cancel_reason_note`・`matches_cancel_reason`）、`domain::scheduling::{booking_cancel_reason, booking_cancel_reason_note, student_cancel_answer}`、`application::scheduling::list_cancelled_bookings`（日本時間の日付の境目・既定の期間・並べ方・違反・0 件で表示名を問い合わせない・キャンセルした人で絞る・お休みを戻して理由で絞る）、`crates/infra/tests/it/pg_booking_repository.rs`（期間の端・キャンセルしていない予約を読まない・列に直に入れた 5 つの理由と一言を読む・一言の列の CHECK。`--include-ignored`）、`crates/interface/tests/it/headquarters_cancelled_bookings.rs`（契約の形・既定の期間・`cancelled_by` とほかの条件の組み合わせ・`cancel_reason` の値と 422・403 / 401・422・`getBooking` と並べること）、`crates/server/tests/it/headquarters_cancelled_bookings.rs`（Postgres の組み立てで `cancelBooking` から通す。`--include-ignored`）、`crates/server/tests/it/headquarters_cancel_reasons.rs`（Postgres に直に入れた 5 つの理由と一言を一覧と詳細で読む・各理由と `none`・`coach_leave` で絞る・古いお休みのキャンセルが `coach_leave` に入る・422・生徒とコーチの応答に出ない。`--include-ignored`）

## scheduling: コーチの受付の停止・再開（D116）

- `POST /coaches/{coach_id}/suspend`（admin-web の `suspendCoach`）・`POST /coaches/{coach_id}/resume`（`resumeCoach`）: 本部だけが呼べる（`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。コーチの受付（glossary の coach_acceptance。受付中・停止中）を止める・再開し、`{ coach_id, acceptance_status }` を返す。コーチでない・ない・UUID でない ID は 404、停止中の停止は 409 `coach_already_suspended`、受付中の再開は 409 `coach_not_suspended`。行動イベント・境界間イベントは発火しない
- 受付の状態の持ち主は scheduling。規則は domain の `CoachAcceptance`（`suspend`・`resume`・`ensure_accepting_bookings`）の 1 か所で、ユースケース `SuspendCoach`・`ResumeCoach` はコーチがいるかを profile に問い合わせ（`CoachIntroductionLookup`）、保存先 `CoachAcceptanceRepository::update` に判定を渡すだけ
- 停止中のコーチは: 枠の検索から除く（`SlotRepository::search`。Postgres は `NOT EXISTS` で除いた後に `LIMIT`）、予約の作成は枠の状態の判定の後で 409 `coach_not_accepting_bookings`（`CreateBooking` が `BookingRepository::find_coach_acceptance` で読む）、コーチを探す一覧（matching）から除く（`SuspendedCoachLookup`）。本部のコーチの一覧（profile の `ListCoaches`）は 1 件ごとに状態を添える（`CoachAcceptanceLookup`）。入っている予約の確定・キャンセルと、コーチの枠の公開・取り下げは止めない
- 受付の状態は予約を保存するトランザクションの前に読むので、止めた直後の並行な予約が 1 件通ることはある（止めた後の予約を止めるのが目的で、厳密な排他はしない）
- DB は `scheduling.coach_acceptances`（マイグレーション `20261031000006_expand_coach_acceptances.sql`。コーチ 1 人に 0 か 1 行、行がなければ受付中）。Postgres の停止・再開はコーチごとの advisory lock の中で読み、`INSERT ... ON CONFLICT` で書く。インメモリの `InMemoryCoachAcceptanceRepository` はスロットの保存先と共有する（`InMemorySlotRepository::coach_acceptances`）
- テスト: `domain::scheduling::coach_acceptance`、`application::scheduling`（`suspend_coach`・`resume_coach`・`scheduling_coach_acceptance_lookup`・`search_slots`・`create_booking`）・`matching::list_coaches_for_student`・`profile::list_coaches`、`crates/infra/tests/it/pg_coach_acceptance_repository.rs`（往復・並行な停止・検索から除く）・`schema.rs`（CHECK と外部キー）、`crates/interface/tests/it/coach_acceptances.rs`（200・404・409・403・401）・`coaches.rs`・`bookings.rs`、`crates/server/tests/it/coach_acceptance.rs`（Postgres の組み立てで一周。`--include-ignored`）

| 何の文字列か | 置き場所 |
|---|---|
| 契約の `CoachAcceptanceStatus` | `interface` の `contract.rs` |
| DB の `scheduling.coach_acceptances.status`・`scheduling.coach_acceptance_changes.status` の値 | `infra::scheduling_values`（CHECK との一致は `crates/infra/tests/it/schema.rs`） |

## scheduling: コーチの受付を止めた・再開した記録（D147）

- `GET /coaches/{coach_id}/acceptance-changes`（admin-web の `listCoachAcceptanceChanges`）: 本部だけが呼べる（停止・再開と同じ `coach_acceptance_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。コーチ 1 人の受付を止めた・再開した記録を、変えた時刻の新しい順（同じ時刻は後に保存した方が先）に `{ coach_id, changes: [{ acceptance_status, changed_by, changed_at }] }` で返す。`acceptance_status` は変えた後の状態、`changed_by` は操作した本部のアカウント。コーチでない・ない・UUID でない ID は 404、記録がなければ空の配列。行動イベント・境界間イベントは発火しない
- 記録は domain の `CoachAcceptanceChange`。作るのは `CoachAcceptance::suspend`・`resume`（操作した本部のアカウントと時刻を受け取り、状態を変えたときだけ記録を返す）の 1 か所で、409 の違反では作らない。`SuspendCoach`・`ResumeCoach` はトークンのアカウントと時計（`Clock`）の今を渡す。照会は `ListCoachAcceptanceChanges`（コーチがいるかは停止・再開と同じく `CoachIntroductionLookup`）
- 保存は `CoachAcceptanceRepository::update` が受付と記録を同じ保存の中で書き（Postgres は同じトランザクション。記録が書けなければ受付も変えない）、`CoachAcceptanceRepository::changes` が新しい順に読む。DB は `scheduling.coach_acceptance_changes`（マイグレーション `20261102000001_expand_coach_acceptance_changes.sql`。追記だけで、操作したのは `role = 'headquarters'` のアカウントだけ: 役割つきの外部キー）。この表を足す前の停止・再開の記録はない
- テスト: `domain::scheduling::coach_acceptance`、`application::scheduling`（`suspend_coach`・`resume_coach`・`list_coach_acceptance_changes`）、`crates/infra/tests/it/pg_coach_acceptance_repository.rs`（記録と並べ方・違反は残さない・記録が書けなければ受付も変えない）・`schema.rs`（CHECK と外部キー）、`crates/interface/tests/it/coach_acceptances.rs`（200・404・403・401）、`crates/server/tests/it/coach_acceptance.rs`（Postgres の組み立てで一周。`--include-ignored`）

## catalog: 本部がレッスンメニューを非公開にした・公開に戻した記録（D187）

- `GET /lesson-menus/{lesson_menu_id}/publication-changes`（admin-web の `listLessonMenuPublicationChanges`）: 本部だけが呼べる（非公開・公開に戻す操作と同じ `lesson_menu_publication_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。メニュー 1 件を本部が非公開にした・公開に戻した記録を、操作した時刻の新しい順（同じ時刻は後に保存した方が先）に `{ lesson_menu_id, changes: [{ action, reason, changed_by, changed_at }] }` で返す。`action` は `unpublished` / `republished`、`reason` は非公開にしたときの理由（書かなければ空文字列。公開に戻した記録は null）、`changed_by` は操作した本部のアカウント。ない・UUID でない ID は 404、記録がなければ空の配列。コーチが自分で公開・非公開を変えたことは載らない。行動イベント・境界間イベントは発火しない
- 記録は domain の `LessonMenuPublicationChange`（操作は `LessonMenuPublicationAction`）。作るのは `LessonMenu::unpublish_by_headquarters`・`republish_by_headquarters`（操作した本部のアカウントと時刻を受け取り、メニューを変えたときだけ記録を返す）の 1 か所で、409 の違反では作らない。`UnpublishLessonMenu`・`RepublishLessonMenu` はトークンのアカウントと時計（`Clock`）の今を渡す。照会は `ListLessonMenuPublicationChanges`（メニューがあるかは `LessonMenuRepository::find`）
- 保存は `LessonMenuRepository::change_publication` がメニューと記録を同じ保存の中で書き（Postgres は行を `FOR UPDATE` で取った同じトランザクション。記録が書けなければメニューも変えず、並行な非公開は 1 つだけ通る）、`LessonMenuRepository::publication_changes` が新しい順に読む。DB は `catalog.lesson_menu_publication_changes`（マイグレーション `20261104000001_expand_lesson_menu_publication_changes.sql`。追記だけで、操作したのは `role = 'headquarters'` のアカウントだけ: 役割つきの外部キー）。この表を足す前の非公開・公開に戻す操作の記録はない
- 文字列の対応: 契約の `LessonMenuPublicationAction` は `interface` の `contract.rs`、DB の `action` は `infra::catalog_values`（CHECK との一致は `crates/infra/tests/it/schema.rs`）
- テスト: `domain::catalog::lesson_menu`、`application::catalog`（`unpublish_lesson_menu`・`republish_lesson_menu`・`list_lesson_menu_publication_changes`）、`crates/infra/tests/it/pg_lesson_menu_repository.rs`（記録と並べ方・違反は残さない・記録が書けなければメニューも変えない・並行な非公開）・`schema.rs`（CHECK と外部キー）、`crates/interface/tests/it/lesson_menu_publications.rs`（200・404・403・401）、`crates/server/tests/it/lesson_menu_publications.rs`（Postgres の組み立てで一周。`--include-ignored`）

## entitlement: 契約種別と利用権の型

- 契約種別は `domain::entitlement::ContractType`（`Monthly` / `OneShot`）。Gen1 で実装するのは月額だけだが、ワンショットも型として持つ。どの契約種別でどのスポーツを結べるか（月額はゴルフ以外、ワンショットはゴルフだけ）は `ContractType::covers` の 1 か所に置き、`Entitlement::monthly` / `Entitlement::one_shot`・`Subscription::new` は破れば `EntitlementError::SportNotCoveredByContract` を返す。受講権と契約の不変条件の違反は `domain::entitlement::EntitlementError`（契約種別とスポーツ・暦月・通話の枠）で、集約・値オブジェクト・ユースケース（`StartSubscriptionError::Invalid`・`ConsumeLiveLessonQuotaError::Invalid`・`EntitlementRepository::update_by_student` のクロージャ）はこれを返す。予約の確定で `QuotaGate` が否と答えたときの拒否は scheduling の失敗として `SchedulingError::LiveLessonQuotaExceeded`（応答は同じ 409 `live_lesson_quota_exceeded`）
- 受講権 `Entitlement`: 月額は元の契約（`SubscriptionId`）・動画とチャットの送り放題・ビデオ通話の暦月の枠 `LiveLessonQuota`（契約プランと `month` と、その月に枠を使った予約の集合。`used` はその数）を持つ。ワンショットは残りの動画添削回数を持ち、通話の枠はない
- 契約プラン `SubscriptionPlan`（変更シナリオ cs-003。glossary の `subscription_plan`）: 月額契約 `Subscription` と通話の枠 `LiveLessonQuota` が持つ。`Standard`（既定）と `Plus`。暦月の上限（standard 2 回・plus 4 回。不変条件 1）は `SubscriptionPlan::live_lessons_per_month` の 1 か所だけで、`LiveLessonQuota::limit` はそこから受け取る。月をまたいでもプランは変わらない。料金・決済・契約の途中でのプランの変更は扱わない
- 月をまたいだら `used` は 0 から数える（`LiveLessonQuota::in_month` / `Entitlement::in_month`）。時刻がどの暦月かは `application::entitlement::calendar_month` の 1 か所で決める。暦月は日本時間（UTC+9）で区切る（ADR 0005）
- `GET /entitlements/me`（student-app の `getMyEntitlement`）: 生徒だけが呼べる（コーチ・本部は 403）。照会するのはトークンのアカウントの受講権で、通話の枠は今の暦月のもの。受講権がなければ 404。照会だけで何も保存しない
- ポート `EntitlementRepository`（受講権と月額契約）。`server` は当面インメモリ（`InMemoryEntitlementRepository`）。Postgres の実装はアカウントの保存先を Postgres にするときに足す（枠を予約ごとに持つので、`live_lesson_quotas` に予約ごとの行を expand で足す。ADR 0005）
- 統合テスト: `crates/interface/tests/it/entitlements.rs`（契約の形・月をまたいだ枠のリセット・ワンショットの形・403 / 404）、`crates/server/tests/it/entitlements.rs`（モックのトークンで通す）

| 何の文字列か | 置き場所 |
|---|---|
| 契約の `ContractType`（月額は `subscription`）・`SubscriptionPlan`（`standard` / `plus`。省けば standard）・`LiveLessonQuota.month`（`YYYY-MM`） | `interface` の `contract.rs` |
| DB の `entitlement.subscriptions.plan` | `infra` の `entitlement_values.rs` |
| 受講権 ID の UUID のテキスト形式 | `application::entitlement::entitlement_id_uuid` |
| 月額契約 ID の UUID のテキスト形式 | `application::entitlement::subscription_id_uuid` |
| 契約の `SubscriptionStatus` | `interface` の `contract.rs` |

## entitlement: 月額契約の開始と通話の枠の消費（不変条件 1）

いつ・どの予約で枠を消費するか、暦月の区切りは [ADR 0005](../../docs/adr/0005-live-lesson-quota-consumption.md)。

- `POST /subscriptions`（student-app の `startSubscription`）: 生徒だけが呼べる（コーチ・本部は 403）。トークンのアカウントの月額契約（`active`）と、それによる受講権（今の暦月のまだ使っていない、プランの上限の枠）を作る（`application::entitlement::StartSubscription`）。任意の `plan`（`standard` / `plus`）で契約プランを選び、省けば standard。受講権がすでにあれば 409 `subscription_already_active`、ゴルフと未知のプランは 422。境界間イベント `SubscriptionStarted` を発行し、行動イベント `subscription.started` を 1 回発火する。決済（billing）は Gen1 の範囲外で、`payment_method_token` は受け取るだけで使わない
- 枠の消費は entitlement が境界間イベントを購読して行う（`LiveLessonQuotaSubscriber`）。`BookingConfirmed` で `ConsumeLiveLessonQuota`、`BookingCancelled` の `consumes_quota: true` でも `ConsumeLiveLessonQuota`（確定で使った予約ならそのまま）、`false` なら `ReleaseLiveLessonQuota`（確定で使った分を戻す）。同じ予約で 2 回は使わない
- 上限を超える回（standard の 3 回目・plus の 5 回目）の拒否: `ConfirmBooking` は確定の前に scheduling のポート `QuotaGate` で entitlement に「もう 1 回予約してよいか」を問い合わせ（実装は `EntitlementQuotaGate`。規則は `Entitlement::may_book_live_lesson`）、否なら 409 `live_lesson_quota_exceeded`（確定しない）。scheduling は回数も上限も知らない。受講権のない生徒（月額契約の前の体験予約など）は制約を受けない
- 購読のつなぎ込み: `server` は境界間イベントを infra の `InMemoryDomainEventBus`（メッセージ基盤のモック。標準出力に 1 行書き、同じプロセスの購読側にその場で渡す。購読側の失敗は標準エラー出力に書いて捨てる）で発行する。現在時刻は `server::router_at(clock)` で差し替えられる（`router()` は OS の時計）
- Postgres では契約プランを `entitlement.subscriptions.plan`（`20261028000005_expand_subscription_plan.sql`。既存の契約は standard）に持ち、受講権を読むときに元の契約から引く。`live_lesson_quotas.remaining_live_lessons` の CHECK は 0 以上だけで、上限の数は DB に書かない
- 統合テスト: `crates/server/tests/it/live_lesson_quota.rs`（一周: standard は同じ暦月の 3 回目の確定が 409、翌月は再び確定できる、plus は 4 回目まで確定でき 5 回目が 409、23 時間前のキャンセルで枠が減り 25 時間前のキャンセルで戻る）、`crates/server/tests/it/subscription_plan.rs`（Postgres の組み立てで plus の 5 回目と standard の 3 回目が 409。`--include-ignored`）、`crates/interface/tests/it/subscriptions.rs`（契約の形・プラン・409・422・403 / 401）、`crates/interface/tests/it/bookings.rs`（409 `live_lesson_quota_exceeded`）、`crates/infra/tests/it/in_memory_domain_event_bus.rs`（購読側への配送）、`crates/infra/tests/it/domain_event_payload.rs`（`SubscriptionStarted` のペイロード）

## live-lesson: 通話セッションの開始・終了

- `POST /live-lesson-sessions`（student-app の `startLiveLessonSession`）: 予約の参加者（生徒・コーチ）だけが呼べる（役割では絞らない。参加者でないアカウントには予約がないのと同じ 404）。予約は scheduling の保存先から読み（ポート `live_lesson::BookingLookup`、実装は `scheduling::SchedulingBookingLookup`）、通話基盤にルームを作らせて参加用の `room_token` を返す。開始すると行動イベント `call.started` を 1 回発火する。その予約の通話中のセッションがすでにあれば（相手が先に入室した。マンツーマンでもグループレッスンでも）、新しく開始せずに同じセッションと呼んだアカウントの `room_token` を 201 で返し、`call.started` は発火しない（判定は `LiveLessonSession::ensure_can_join`。#1471）。終了したセッションの予約は 409 `invalid_session_state`
- `GET /live-lesson-sessions/{session_id}`（student-app の `getLiveLessonSession`。#1654）: セッションの参加者（コーチと、結び付いた予約の生徒）だけが読める（役割では絞らない。それ以外のアカウントと UUID でない ID には、セッションがないのと同じ 404）。入室した参加者が相手の入室や終了を取り直して知るのに使う。読むだけで、入室の記録・`call.started` の発火・通話への参加はせず、`room_token` は通話中でも null（ユースケースは `live_lesson::GetLiveLessonSession`、ルーターは開始・終了と別の `interface::live_lesson_session_reads_router`）
- `LiveLessonSession` のレスポンス（開始・取得・終了）の `coach_joined_at`・`bookings` の各項目の `student_joined_at` は、その参加者が最初に入室した時刻（入り直しても変わらない。`LiveLessonSession::coach_joined_at`・`joined_at`）。まだ入室していない・入室を記録する前に始まったセッションでは null
- `POST /live-lesson-sessions/{session_id}/end`（`endLiveLessonSession`）: 参加者が終了する。通話基盤がルームを閉じて接続品質の生の指標（`packet_loss_rate`（百分率 0〜100）・`jitter_ms`・`round_trip_ms`・`disconnect_count`）を返し、セッションに記録して行動イベント `call.ended`（4 属性と `duration_sec`）を 1 回発火する。指標と通話品質スコアはレスポンスに載せない。スコアの式はセマンティック層の 1 か所で、バックエンドには置かない（ADR 0002 Q1）
- `GET /live-lesson-sessions/overdue`（admin-web の `listOverdueLiveLessonSessions`。D150）: 本部だけが呼べる（`interface::overdue_live_lesson_sessions_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。終了の記録がなく、照会した時刻に開始から `older_than_hours` 時間（省けば 3。1〜168 の外・整数でなければ 422）以上たったセッションを、開始の古い順（同じ時刻は `session_id` の順）に返す。任意の `coach_id`（D226）でそのコーチのセッションだけに絞れ、時間と組み合わせられる（UUID でなければ 422、ない ID・コーチでない ID は空の配列。`listLiveLessonSessions` の `coach_id` と同じ扱い）。各行はセッションの ID・開始した予約の ID・コーチと開始した予約の生徒の ID と表示名（引けなければ表示名の項目を載せない。ポート `live_lesson::SessionCoachDisplayNameLookup` / `SessionStudentDisplayNameLookup`、実装は profile）・開始の時刻・経過時間 `elapsed_sec`。既定・範囲・境界は domain の `live_lesson::OverdueSessionCriteria` の 1 か所で、保存先は `LiveLessonSessionRepository::find_in_progress_started_at_or_before`（`ended_at IS NULL AND started_at <= $1 AND ($2::uuid IS NULL OR coach_id = $2)`）。照会だけで、セッションを終了させない。DB の変更はない
- 不変条件は `domain::live_lesson::LiveLessonSession` が持つ: 確定した予約にしか開始できない（確定前・キャンセル済みは 409 `invalid_booking_state`）、同じ予約のセッションは 1 つ（2 回目の開始は、通話中なら新しく開始せずに同じセッションに入り、終了済みなら 409 `invalid_session_state`。#1471）、終了は開始の後（同じ時刻は許す）、終了は 1 回（409 `invalid_session_state`）。並行な開始は保存先が予約ごとに 1 つに絞る（DB では `sessions_booking_id_key`）
- 通話基盤はポート `live_lesson::VideoCallProvider`。`server` は既定で infra の `MockVideoCallProvider` で組み立てる（もう 1 つのモックへの切り替えは次の項）。Blueprint の「回線品質の低いセッションを 15% 混ぜる」に合わせ、15% の確率で品質の低い回線（損失 2〜12%・ジッタ 40〜150 ms・往復 200〜600 ms・切断 0〜3 回）、それ以外は良好な回線（損失 0〜1%・ジッタ 30 ms 以内・往復 150 ms 以内・切断なし）の一様分布から引く。テストは種を固定できる（`MockVideoCallProvider::with_seed`）。録画と実際の Twilio 連携は扱わない
- 通話基盤の切り替え（変更シナリオ cs-007）: `server` の起動時に環境変数 `VIDEO_CALL_PROVIDER` で選ぶ（`infra::VideoCallBackend`。`server::VideoCallBackend` でも公開）。知らない値（空文字列・大文字を含む）では起動しない。ポート `VideoCallProvider` の形・API の契約・行動イベント・通話品質スコアの式は、どちらを選んでも変わらない

  | `VIDEO_CALL_PROVIDER` | 通話基盤 |
  |---|---|
  | なし・`twilio` | Twilio Video 相当のモック（`MockVideoCallProvider`）。基盤の生の値がポートの単位（損失は百分率、ジッタと往復の遅延はミリ秒） |
  | `alt` | 別の通話基盤を想定したモック（`MockAltVideoCallProvider`）。基盤の生の値は損失が 0〜1 の割合、ジッタと往復の遅延が秒で、アダプタの中でポートの単位に換算する（割合 × 100、秒 × 1000 をミリ秒に四捨五入）。範囲外・負・NaN の生の値は障害（`Unavailable`）。分布は `twilio` と同じ（15% が品質の低い回線） |

  ```sh
  VIDEO_CALL_PROVIDER=alt cargo run -p server
  ```

  組み立ては `server::router_with_video_call`（`main` はアクセストークンも選ぶ `server::router_with_access_tokens`）。`router_at` / `router_with_analytics` / `router_with_push_sender` / `router_with_postgres` は `twilio` のまま
- 保存先はポート `LiveLessonSessionRepository`。`server` は当面インメモリ（`InMemoryLiveLessonSessionRepository`）。Postgres のテーブル `live_lesson.sessions`（expand）は置いたが、実装は予約の保存先を Postgres にするときに足す。予約は scheduling の持ち物なので外部キーは張らない（ADR 0004 の 3）
- 統合テスト: `crates/interface/tests/it/live_lesson_sessions.rs`（契約の形・確定前の予約の 409・終了で 4 属性が `call.ended` に載ること・取得で最初の入室時刻が読めること・参加者以外の 404・422 / 401）、`crates/server/tests/it/live_lesson_sessions.rs`（モックのトークンと通話基盤のモックで一周。コーチの入室前後の取得）、`crates/infra/tests/it/mock_video_call_provider.rs`（低品質が 15% 前後。種ごとに ±0.03 の幅で見る）、`crates/infra/tests/it/mock_alt_video_call_provider.rs`（別の基盤の生の値からの換算を境界の値で・範囲外は障害・分布）、`crates/infra/tests/it/video_call_provider_contract.rs`（ポートの契約を両方のモックと `VideoCallBackend` が満たすこと）、`crates/server/tests/it/video_call_backend.rs`（環境変数での切り替えと、選んだ基盤で組み立てたルーターで通話を一周。`room_token` の形で基盤を見分ける）、`crates/infra/tests/it/schema.rs`（`live_lesson.sessions` の制約。`--include-ignored`）

| 何の文字列か | 置き場所 |
|---|---|
| 契約の `LiveLessonSessionStatus` | `interface` の `contract.rs` |
| 通話セッション ID の UUID のテキスト形式 | `application::live_lesson::session_id_uuid` |
| モックの `room_token`（`mock-room.<セッション ID>.<参加者 ID>`） | `infra` の `MockVideoCallProvider` |
| 別の基盤のモックの `room_token`（`mock-alt-room.<セッション ID>.<参加者 ID>`） | `infra` の `MockAltVideoCallProvider` |
| `VIDEO_CALL_PROVIDER` の値（`twilio` / `alt`） | `infra` の `VideoCallBackend` |

## async-lesson: 動画の送付と添削の返却

- `POST /videos`（student-app の `submitVideo`）: 生徒だけが呼べる（コーチ・本部は 403）。送る生徒はトークンのアカウント。動画の保存先（ポート `async_lesson::VideoStorage`）に本体の PUT 先を発行させ、`upload_url` で返す。動画本体はクライアントが保存先に直接 PUT し、バックエンドは通さない。送付すると境界間イベント `VideoReviewRequested` を発行し（messaging がその生徒とコーチのスレッドに、なければ開いて添削依頼のメッセージを足す。docs/adr/0007 の決定 7）、行動イベント `video.submitted` を 1 回発火する。送付の回数は数えない（月額は送り放題）。ゴルフ（golf-app の範囲）・`content_type` が `video/mp4` / `video/quicktime` でない・`coach_id` が UUID でない・`note` が 1000 文字を超えるときは 422。Gen1 はアップロードの完了を受け取らないので、レスポンスの `status` は常に `awaiting_upload`。`note` は長さだけを見て保存しない（AI の一次フィードバックの材料に渡すだけ）
- `GET /videos/{video_id}/review`（`getVideoReview`）: 動画の当事者（送った生徒・送り先のコーチ）だけが読める（役割では絞らない。当事者でないアカウント・ない動画・UUID でない ID には 404）。コーチが返すまでは `status: in_progress`（未返却）で、`review_id`・`comment`・`returned_at` は null
- `POST /videos/{video_id}/review`（admin-web の `returnVideoReview`）: コーチだけが呼べ（生徒・本部は 403）、返せるのは自分に送られた動画だけ（それ以外は 404）。返却は 1 回（2 回目は 409 `invalid_video_state`）、コメントが空か 4000 文字を超えると 422。返却すると境界間イベント `VideoReviewReturned` を発行し（notification が生徒に通知し、messaging がスレッドに添削の返却のメッセージを足す）、行動イベント `video_review.returned` を 1 回発火する。返却のリードタイムをセマンティック層で `occurred_at - submitted_at` と計算できるよう、送付の時刻 `submitted_at` も載せる
- `GET /videos/me`（student-app の `listMyVideos`。D74）: 生徒だけが呼べ（コーチ・本部は 403）、トークンの生徒が送った動画だけを、添削待ちも返却済みも含めて送った時刻の新しい順（同じ時刻は動画 ID の順）に返す。ユースケースは `ListMyVideos`（保存先の `VideoRepository::videos_of_student`）で、送り先のコーチの表示名はポート `async_lesson::VideoCoachDisplayNameLookup`（実装は `profile::ProfileCoachDisplayNameLookup`）で添える。添削の状態は `review_status`（`contract.rs` の `video_review_status_to_contract`）。添削のコメント・AI の一次フィードバックは載せず、ゴルフの動画（golf-app の範囲）は interface で除く。`router_with` の引数を増やさないよう別のルーター `interface::my_videos_router` にし、`server` が `merge` する。統合テストは `crates/interface/tests/it/my_videos.rs`
- `GET /coaches/me/videos`（admin-web の `listMyCoachVideos`）: コーチだけが呼べ（生徒・本部は 403）、トークンのコーチに送られた動画を添削待ち（送られた時刻の古い順）→ 返却済み（返却の新しい順）に返す（ユースケースは `ListCoachVideos`）。任意のクエリ `pending_only=true`（D206）なら添削を返していない動画だけを同じ並びで返す。「返却待ち」の判定は `domain::async_lesson::Video::is_awaiting_review` の 1 か所で、本部の返却待ちの一覧（`PendingVideoReviewFilter`）も同じ関数を通す。省いたとき・`false` は絞らず、`true` / `false` でなければ 422 `validation_failed`。DB の変更はない（`VideoRepository::videos_of_coach` を読んでから絞る）。テスト: `domain::async_lesson::video`、`application::async_lesson::list_coach_videos`、`crates/interface/tests/it/videos.rs`（契約の形・422）、`crates/server/tests/it/coach_videos.rs`（Postgres の組み立て。`--include-ignored`）
- 不変条件は `domain::async_lesson::Video` が持つ: 返せるのは送り先のコーチだけ、返却は 1 回、返却は送付の後（同じ時刻は許す）、着手できない動画は返せない。状態（`Submitted` / `Reviewed`）は添削の有無で決まる
- 不変条件 2（ゴルフの添削はワンショット決済が確定した動画にしか着手できない）: 規則は `domain::entitlement::ContractType::may_start_review` の 1 か所（月額は常に可、ワンショットは決済が確定した動画だけ）。返却の前にポート `async_lesson::ReviewGate` で問い合わせ、実装の `entitlement::EntitlementReviewGate` は動画のスポーツの契約種別（`ContractType::for_sport`）で答える。Gen1 はワンショットの決済（billing）を実装しないので、ゴルフの動画には常に 409 `review_payment_not_confirmed`。Gen1 は着手と返却を分けないので、返却が着手を兼ねる
- 保存先はポート `VideoRepository`。`server` は当面インメモリ（`InMemoryVideoRepository`）で、動画の保存先は infra の `MockVideoStorage`（`https://mock-storage.invalid/videos/<動画 ID>` を返す。署名・有効期限はなく、PUT しても何も保存されない）。Postgres のテーブル `async_lesson.videos` / `video_reviews`（expand）は置いたが、実装はアカウントの保存先を Postgres にするときに足す
- AI の一次フィードバック（変更シナリオ cs-006。glossary の `ai_feedback`）: `SubmitVideo` は動画を保存した直後に同じ処理の中でポート `async_lesson::AiFeedbackGenerator` を呼び（材料は `AiFeedbackRequest`: 動画の ID・スポーツ・形式・生徒の一言 `note`）、返った文と作った時刻（`Clock` の今）を `domain::async_lesson::AiFeedback` として動画に付けて保存する（`Video::record_ai_feedback`。1 本に 1 つ、送付の後）。AI・保存先のどちらが失敗しても送付は成功させ、一次フィードバックは空のまま（失敗の理由は `SubmittedVideo::ai_feedback_failure` で返し、interface が標準エラー出力に書く。application は書かない）。コーチの添削とは別の項目で、返却で上書きされず、添削の着手条件（`ReviewGate`）にも関わらない。`getVideoReview`・`returnVideoReview`・`listMyCoachVideos` の応答の `ai_feedback`（`comment`・`created_at`。なければ null）で返す。Gen1 の実装は infra の `MockAiFeedbackGenerator`（スポーツごとの決まった文。外に出ない）。Postgres は `async_lesson.videos` の `ai_feedback_comment` / `ai_feedback_created_at`（`20261028000004_expand_video_ai_feedback.sql`）。テスト: `crates/application/src/async_lesson/submit_video.rs`（成功・AI の失敗で送付は成功）、`crates/infra/tests/it/mock_ai_feedback_generator.rs`、`crates/infra/tests/it/pg_video_repository.rs`・`schema.rs`（Postgres）、`crates/interface/tests/it/videos.rs`（契約の形）、`crates/server/tests/it/ai_feedback.rs`（Postgres の組み立てで一周。`--include-ignored`）
- 送付で選ぶレッスンメニュー（D67）: `submitVideo` の任意の `lesson_menu_id` を `SubmitVideo` がポート `async_lesson::VideoLessonMenuLookup` で引き、`Video::submit_with_lesson_menu` が選べるか（送り先のコーチの・公開中の・非同期の・動画と同じスポーツのメニュー）を確かめて、送った時点の ID・名前を `domain::async_lesson::VideoLessonMenu` として動画に写す（後でメニューが直されても変わらない）。選べない・メニューがないときは何も保存せずイベントも発火せず 422 `validation_failed`。`submitVideo`・`getVideoReview`・`returnVideoReview`・`listMyCoachVideos` の応答の `lesson_menu`（`lesson_menu_id`・`name`。なければ null）で返す。Postgres は `async_lesson.videos` の `lesson_menu_id` / `lesson_menu_name`（`20261031000003_expand_video_lesson_menu.sql`。外部キーは張らない）。テスト: `crates/domain/src/async_lesson/video.rs`・`video_lesson_menu.rs`、`crates/application/src/async_lesson/submit_video.rs`、`crates/infra/tests/it/pg_video_repository.rs`・`schema.rs`（Postgres）、`crates/interface/tests/it/videos.rs`（両アプリの契約の形）
- 添削を依頼できるか（#1653・#1658・ADR 0014）: `SubmitVideo` はメニューを確かめた後・何かを保存する前に、ポート `async_lesson::VideoReviewGate`（messaging の `ChatGate` と同じ形）に問い合わせる。実装は `application::entitlement::EntitlementVideoReviewGate` で、体験の使用状況（`TrialUsageLookup`）を読んで domain の `TrialUsage::may_request_video_review` に答えさせる。月額の生徒は送り放題、月額契約の前の生徒は完了したレッスンも送った動画もないときだけ体験として 1 本。断られたら何も保存せずイベントも発火せず 403 `video_review_not_entitled`（文言は interface の `message.rs`）。体験として受け付けるときは、まだ受けていない（キャンセルされていない）体験予約を scheduling の `CancelBooking` で生徒のキャンセルとして解放する（枠が戻り、`BookingCancelled`・`booking.cancelled` も出る）。既存の動画はさかのぼって触らず、添削待ちの動画は今までどおり返せる。合成シードは門ができる前の計画を書くので、動画の送付だけ `FixedVideoReviewGate(true)` で門を通さない。テスト: `crates/domain/src/entitlement/trial_usage.rs`、`crates/application/src/entitlement/entitlement_trial_usage_lookup.rs`・`entitlement_video_review_gate.rs`、`crates/application/src/async_lesson/submit_video.rs`、`crates/interface/tests/it/videos.rs`・`bookings.rs`、`crates/server/tests/it/bookings.rs`
- 生徒の相談内容（#1635）: `submitVideo` の任意の `note` を interface が `domain::async_lesson::VideoNote` にし（空白だけなら無し。1000 文字を超えれば 422 `validation_failed`）、`SubmitVideo` が `Video::with_note` で動画に添えて保存する（AI の一次フィードバックの材料にも今までどおり渡す）。送った時点のまま変わらず、返却でも変わらない。送り先のコーチだけが `listMyCoachVideos` の各項目の `note`（なければ null）で読み、本部の一覧には載せない。`VideoNote` の `Debug` は文字数だけを出し、本文はログに書かない。Postgres は `async_lesson.videos` の `note`（`20261115000001_expand_video_note.sql`。既存の動画は NULL）。テスト: `crates/domain/src/async_lesson/video_note.rs`・`video.rs`、`crates/application/src/async_lesson/submit_video.rs`、`crates/infra/tests/it/pg_video_repository.rs`・`schema.rs`（Postgres）、`crates/interface/tests/it/videos.rs`・`pending_video_reviews.rs`・`returned_video_reviews.rs`
- 送り先のコーチがいるか・生徒のスポーツと合うかは確かめない（アカウントを読むポートがまだない。Postgres の実装では `videos.coach_id` の外部キーが `identity.coaches` を指す）。契約の `submitVideo` の 404 はそのときに返す
- 統合テスト: `crates/interface/tests/it/videos.rs`（契約の形・送付 → 返却の一連と返却前の未返却・`video.submitted` / `video_review.returned` の属性・ゴルフの 409・403 / 404 / 409 / 422 / 401）、`crates/server/tests/it/videos.rs`（モックのトークンと保存先のモックで一周）、`crates/infra/tests/it/mock_video_storage.rs`、`crates/infra/tests/it/schema.rs`（`async_lesson` の制約。`--include-ignored`）

| 何の文字列か | 置き場所 |
|---|---|
| 契約の `content_type`・`VideoReviewStatus`・送付のレスポンスの `VideoStatus`（`awaiting_upload`） | `interface` の `contract.rs` |
| 動画 ID・添削 ID の UUID のテキスト形式 | `application::async_lesson::video_id_uuid`・`video_review_id_uuid` |
| モックのアップロード URL | `infra` の `MockVideoStorage` |
| モックの AI の一次フィードバックの文（スポーツごと） | `infra` の `MockAiFeedbackGenerator` |

## messaging: 本部が見る、返信のないまま時間の過ぎたスレッド（D169）

- `GET /message-threads/unanswered`（admin-web の `listUnansweredMessageThreads`）: 本部だけが呼べる（`interface::unanswered_message_threads_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。最後の発言が生徒のもので、照会した時刻に返信を待ち始めてから（コーチの最後の発言のあとの最初の生徒の発言から。催促してもリセットされない）`older_than_hours` 時間（省けば 24。1〜168 の外・整数でなければ 422）以上たったスレッドを、経過の長い順（待ち始めの古い順。同じ時刻は `thread_id` の順）に返す。各行はスレッドの ID・担当コーチと生徒の ID と表示名（引けなければ表示名の項目を載せない。ポート `messaging::ThreadCoachDisplayNameLookup` / `ThreadStudentDisplayNameLookup`、実装は profile）・待ち始め `waiting_since`・経過時間 `elapsed_sec`。**メッセージの本文・種類・スタンプは返さない**（本部は件数と時間だけを見る）。照会だけで、既読にしない。DB の変更はない
- 発言は当事者がチャットとして送ったメッセージ（本文・スタンプ。`MessageKind::is_chat`）だけで、添削依頼・添削の返却とシステムのメッセージは数えない。判定は domain の `MessageThread::awaiting_coach_reply_since`、既定・範囲・境界と並べ方は `messaging::UnansweredThreadCriteria` の 1 か所。範囲の外は `MessagingError::UnansweredThreadHoursOutOfRange`（interface の `messaging_error.rs` で 422）
- ユースケースは `application::messaging::ListUnansweredMessageThreads`。保存先のポート `MessageThreadRepository::list_all`（すべてのスレッドをメッセージごと読む。ページングなし。docs/adr/0007 の決定 6・10）で読み、domain で選ぶ
- `GET /message-threads`（`listMessageThreads`）: 呼んだアカウントが当事者のスレッドを返す。生徒として呼んだとき（student-app）は、各スレッドに担当コーチの表示名 `coach_display_name` を添える（ポート `messaging::ThreadCoachDisplayNameLookup`、実装は profile の `ProfileCoachDisplayNameLookup`。引けなければ項目ごと載せない。コーチが呼んだときは載せず、表示名の取得もしない。コーチには従来どおり生徒の表示名 `student_display_name` を添える）。DB の変更はない
- テスト: `domain::messaging::message_thread`（発言の数え方・待ち始め・催促で変わらないこと）・`unanswered_thread_criteria`（24 時間ちょうどの境界・範囲・並べ方）、`application::messaging::list_unanswered_message_threads`（基準の時間・表示名をまとめて 1 回・空なら問い合わせない・既読にしない）、`crates/interface/tests/it/unanswered_message_threads.rs`（契約の形・本文を返さない・422・403 / 401）、`crates/infra/tests/it/pg_message_thread_repository.rs`（`list_all`）、`crates/server/tests/it/unanswered_message_threads.rs`（Postgres の組み立てで 23 時間 59 分では出ず 24 時間 30 分で出て、コーチが返すと消える。`--include-ignored`）

## async-lesson: 本部が見る返した動画添削の記録（D174）

- `GET /video-reviews/returned`（admin-web の `listReturnedVideoReviews`）: 本部だけが呼べる（`interface::returned_video_reviews_router`。`require_role(&[Role::Headquarters])`。コーチ・生徒は 403）。返却の日付（日本時間）が `from`〜`to`（両端を含む）の返却済みの動画を、コーチを問わず返却の新しい順（同じ時刻は `video_id`）に返し、各行に動画の ID・スポーツ・生徒とコーチの ID と表示名（profile から。引けなければ載せない）・送った時刻・返した時刻・かかった時間 `lead_time_hours` を載せる。任意の `coach_id` でそのコーチの動画だけ、任意の `sport` でそのスポーツの動画だけ（D198。期間・`coach_id` と組み合わせられる）、任意の `student_id` でその生徒が送った動画だけ（D225。期間・`coach_id`・`sport` と組み合わせられ、UUID でなければ 422、ない ID・生徒でない ID は空の一覧）、任意の `lesson_menu_id` で送った時点のレッスンメニューがそのメニューの動画だけ（D303。返却待ちの一覧の `lesson_menu_id` と同じ `Video::matches_lesson_menu` を通す。メニューを選ばずに送った動画は付ければ出ない。期間・`coach_id`・`sport`・`student_id` と組み合わせられ、UUID でなければ 422、ないメニューの ID は空の一覧）。添削のコメントは載せない。行動イベントは発火しない
- かかった時間（送付から返却まで。時間で端数は切り捨て）は KPI `video_review_lead_time`（`specs/analytics/kpi.yaml`）の 1 件分で、数え方は `domain::async_lesson::Video::review_lead_hours` の 1 か所（返却待ちの一覧の経過時間 `PendingVideoReviewFilter::elapsed_hours` も同じ関数を通す）
- 期間の規則（1 日以上 31 日まで）と絞り込み・並べ方は `domain::async_lesson::ReturnedVideoReviewFilter`、日付と時刻の変換は予約の一覧と同じ `application::scheduling::calendar_day`。両方を省けば今日までの 7 日、片方だけならもう片方はそこから 7 日目。動画のスポーツ（送ったときのスポーツ）での絞り込みは返却待ちの一覧と同じ `Video::is_in_sport` の 1 か所、`sport` の値の読み方も同じ `interface` の `admin_web_sport`。違反と `YYYY-MM-DD` でない値・UUID でない `coach_id`・`Sport` の値でない `sport` は 422 `validation_failed`。該当がなければ空の配列（404 はない）
- 保存先は `VideoRepository::videos_returned_between`（Postgres は `async_lesson.video_reviews.returned_at` で期間を絞って `videos` と結ぶ）。DB の変更はない
- テスト: `domain::async_lesson::video`（かかった時間の端・スポーツ）、`domain::async_lesson::returned_video_review_filter`（期間の規則・端・コーチ・スポーツ・並べ方）、`application::async_lesson::list_returned_video_reviews`（日本時間の日付の境目・既定の 7 日・片方だけの期間・スポーツと期間・コーチの組み合わせ・違反・0 件で表示名を問い合わせない）、`crates/interface/tests/it/returned_video_reviews.rs`（契約の形・403 / 401・422・500）、`crates/infra/tests/it/pg_video_repository.rs`・`crates/server/tests/it/returned_video_reviews.rs`（Postgres。`--include-ignored`）

## レッスンの完了記録（is_first_lesson と LessonCompleted）

置き場所の判断（集約の外に lesson のコンテキストを作らない・テーブルは元の集約のスキーマ）と、glossary の `lesson.context` を見直す Question は [ADR 0006](../../docs/adr/0006-lesson-completion-placement.md)。

- `POST /lessons/completions`（student-app の `recordLessonCompletion`）: 同期レッスンは `{"lesson_type": "live_lesson", "session_id": ...}`、非同期レッスンは `{"lesson_type": "async_lesson", "video_id": ...}`。記録できるのは元の通話セッション・動画の当事者（生徒・コーチ）だけで、役割では絞らない（それ以外のアカウント・ない ID は 404）。ID が UUID でない・判別子に合わない ID・知らない項目は 422。終了していないセッションは 409 `invalid_session_state`、添削が返されていない動画は 409 `invalid_video_state`、同じセッション・動画の 2 回目は 409 `lesson_already_completed`
- 完了記録は元の集約が発行する: `domain::live_lesson::LiveLessonSession::complete` と `domain::async_lesson::Video::complete` が `domain::lesson::LessonCompletion` を返す。`is_first_lesson` はその生徒の完了記録が同期・非同期あわせて 0 件のときだけ true で、判定は `LessonCompletion` の 1 か所
- `application::lesson::RecordLessonCompletion` は元の集約を読み、保存先（ポート `LessonCompletionRepository::record`。同じ生徒の既存の記録を渡し、読み取りから保存までを生徒ごとに直列にする）に保存してから、行動イベント `lesson.completed`（`lesson_type`・`is_first_lesson`）を 1 回発火し、境界間イベント `LessonCompleted`（billing・review・analytics 向け）を 1 回発行する。billing・review の購読はまだない
- 保存先は当面インメモリ（`InMemoryLessonCompletionRepository`）で、通話セッション・動画の保存先と同じ中身を読む。Postgres のテーブル `live_lesson.lesson_completions` / `async_lesson.lesson_completions`（expand）は置いたが、実装は通話セッション・動画の保存先を Postgres にするときに足す（2 つのテーブルをまたいだ初回の重なりは生徒ごとの advisory lock で防ぐ）
- `GET /lessons/completions/me`（student-app の `listMyLessonCompletions`。D104）: 生徒だけが呼べ（コーチ・本部は 403）、トークンの生徒の完了したレッスンを通話・動画添削の両方とも完了した時刻の新しい順（同じ時刻は完了記録の ID の順）に返す。ページングと件数の上限はない。ユースケースは `application::lesson::ListMyLessonCompletions`（保存先の `LessonCompletionRepository::completions_of_student`）で、ほかのコンテキストの保存先は直接読まない: コーチの表示名はポート `lesson::LessonCompletionCoachDisplayNameLookup`（実装は `profile::ProfileCoachDisplayNameLookup`）、評価を付けたかはポート `lesson::LessonCompletionReviewLookup`（実装は `review::ReviewLessonCompletionReviewLookup`）、レッスンメニューは完了記録の元（通話セッションに結び付いたその生徒の予約・動画）が持つ写し（読み方は評価の一覧の `LessonCompletionMenuLookup` と共有の `lesson_completion_menus.rs`。予約は `SchedulingBookingLookup`）。行動イベントは発火しない。`router_with` の引数を増やさないよう別のルーター `interface::my_lesson_completions_router` にし、`server` が `merge` する。統合テストは `crates/interface/tests/it/my_lesson_completions.rs`（契約の形・並び・評価済みの印・403 / 401）と `crates/server/tests/it/lessons.rs` の一周の最後
- 統合テスト: `crates/interface/tests/it/lessons.rs`（契約の形・通話と動画の両方からの完了・同じ生徒の 2 回目で `is_first_lesson` が false・イベント・409 / 404 / 422 / 401）、`crates/server/tests/it/lessons.rs`（予約 → 通話 → 完了、動画 → 添削 → 完了の一周）、`crates/infra/tests/it/domain_event_payload.rs`（`LessonCompleted` のペイロード）、`crates/infra/tests/it/schema.rs`（`lesson_completions` の制約。`--include-ignored`）

| 何の文字列か | 置き場所 |
|---|---|
| 契約の `LessonType`（`live_lesson` / `async_lesson`） | `interface` の `contract.rs` |
| 完了記録 ID の UUID のテキスト形式 | `application::lesson::lesson_completion_id_uuid` |

## notification: 予約の確定・添削の返却・メッセージの受信でのプッシュ通知（モック）

- 通知のきっかけは境界間イベントの購読だけで、他のコンテキストは notification を直接呼ばない（`specs/context-map.yaml` の向き）。`application::notification::PushNotificationSubscriber` が次の 3 つを購読し、`domain::notification::PushNotification` を送る（受け取る人は `recipient()`）。ほかのイベントでは送らない（キャンセルの通知はまだない）
  - `BookingConfirmed`（scheduling）→ 生徒に `PushNotification::BookingConfirmed`（予約の確定）、予約を受けたコーチに `PushNotification::BookingReceived`（新しい予約）の 2 件（どちらもコーチ・予約の ID）
  - `VideoReviewReturned`（async-lesson。添削の返却 `ReturnVideoReview` が発行）→ 動画を送った生徒に `PushNotification::VideoReviewReturned`（コーチ・動画・添削の ID）
  - `MessageSent`（messaging。メッセージの送信 `SendMessage` が発行）→ 受け手（送り手でない側の当事者。`sender_role` が student ならコーチ、coach なら生徒）に `PushNotification::MessageReceived`（スレッド・メッセージの ID と送り手。本文は載せない）
- 送り先の基盤はポート `PushSender`。Gen1 の実装は infra の `MockPushSender`（実際の端末には届けず、送った通知を `sent()` で読めるように記録し、`push_notification <受け取るアカウントの ID> <種類> <対象の ID>` の 1 行で標準出力に書く。種類と対象は `booking_confirmed <予約の ID>`・`booking_received <予約の ID>`・`booking_cancelled_by_headquarters <予約の ID>`・`video_review_returned <動画の ID>`・`message_received <スレッドの ID>`）。テスト用に `in_memory::RecordingPushSender`。表示する文言は扱わない（本物の基盤につなぐときに infra のアダプタで決める）
- 受け取る人の通知の受け取り設定（下の「通知の受け取り設定」）を先に読む。読めなければお知らせを残さず送らない。次にお知らせを残し（下の「お知らせ」）、新しく残せたとき（`insert` が true）だけ、その通知の種類（`PushNotification::kind()`）がオンなら送る（オフなら送らない）
- 同じイベントの再送・再起動・複数台でも 1 回だけ送るよう、二重送信は保存先の一意で防ぐ（`NotificationRepository::insert` が true を返したとき、つまり新しくお知らせを残せたときだけ送る。プロセスにメモリの印は持たない）。受け取り設定がオフで送らなかった通知もお知らせは残るので、あとでオンに戻しても再送では送らない。送信に失敗した通知は再送でも送り直さない（at most once。ADR 0013 と同じ）。受け取り設定を読めなかったときは、お知らせを残さず送りもせず障害を返し、再送で両方やり直す。1 イベントで 2 件送る予約の確定は通知ごとに判定し、1 件が失敗しても残りは送り、障害を返す
- 組み立ては `server` の `InMemoryDomainEventBus` の購読側（`MessageThreadSubscriber` と組にして足した）。`ReturnVideoReview`・`SendMessage` にも同じバスを発行先として渡す。テストから送り先を差し替える組み立ては `server::router_with_push_sender`
- テスト: `crates/domain/src/notification/push_notification.rs`（受け取る人）、`crates/application/src/notification/push_notification_subscriber.rs`（予約の確定は生徒とコーチに 1 件ずつ・1 イベント 1 回・メッセージは送り手でない側へ・ほかのイベントで送らない・送信に失敗した通知は同じイベントが再送されても送り直さない（at most once）・片方だけ失敗したときも失敗した方は送り直さず、もう片方は送る・同じ保存先を共有する再起動後の購読側や 2 台の購読側でも 1 回だけ送る）、`crates/application/src/async_lesson/return_video_review.rs`・`messaging/send_message.rs`（保存したら発行し、拒否では発行しない）、`crates/infra/tests/it/domain_event_payload.rs`（`VideoReviewReturned` / `MessageSent` のペイロードが AsyncAPI の `required` と一致すること）、`crates/infra/tests/it/mock_push_sender.rs`（記録と 1 行の形）、`crates/server/tests/it/notifications.rs`（予約の作成では送らず、確定で生徒とコーチに 1 件ずつ、キャンセルでは送らない。動画の送付では送らず、返却で生徒に 1 件。コーチの送信は生徒へ、生徒の送信はコーチへ、拒否された送信では送らない）

### 通知の受け取り設定（D16）

- アカウントごと・通知の種類ごとに受け取るか（オン / オフ）を決める（glossary の `notification_settings`、domain の `NotificationSettings`）。既定はすべてオンで、変えたことのない種類は保存しない。種類（`NotificationKind`）は通知のきっかけごとに 3 つ: `BookingConfirmed`（予約の確定。生徒への `BookingConfirmed` とコーチへの `BookingReceived` の両方）・`VideoReviewReturned`（添削の返却）・`MessageReceived`（メッセージの受信）
- student-app の `GET /notification-settings/me`（`getMyNotificationSettings`）と `PUT /notification-settings/me`（`updateMyNotificationSettings`）。生徒だけ（ほかの役割は 403）。PUT は書いた種類だけを変え、書かなかった種類は今のまま（真偽値でなければ 422）。行動イベントは発火しない。契約の項目名（`booking_confirmed` / `booking_cancelled_by_headquarters` / `video_review_returned` / `message_received` / `announcement`）との対応は `interface` の `notification_settings.rs` だけ
- 保存先はポート `NotificationSettingsRepository`（保存していなければ既定を返す。変更は読み取りから保存までを直列にする）。Postgres は `notification.notification_settings`（アカウント × 種類で 1 行。マイグレーション `20261028000001_expand_notification_settings.sql`、種類の文字列は `infra::notification_values`）。`PgNotificationSettingsRepository` はアカウントごとの advisory lock の中で読み、すべての種類の行を upsert する。`router_at` などの組み立ては当面インメモリ（`InMemoryNotificationSettingsRepository`）、`router_with_postgres` は Postgres
- コーチの受け取り設定を変える操作（admin-web）はまだない。コーチへの通知（`BookingReceived`・コーチへの `MessageReceived`）も同じ表を読むので、行がなければすべて送る
- テスト: `crates/domain/src/notification/notification_settings.rs`（既定はすべてオン・オフとオンの切り替え）、`crates/application/src/notification/`（`get_notification_settings.rs`・`update_notification_settings.rs`、`push_notification_subscriber.rs` のオフなら送らず再送でも送らない・オフの種類だけを止める・設定を読めなければお知らせを残さず送らず、再送で両方やり直す）、`crates/infra/tests/it/pg_notification_settings_repository.rs`（既定・往復・並行な変更が互いを消さない）・`schema.rs`（種類の CHECK・1 アカウント 1 種類 1 行・アカウントへの外部キー）、`crates/interface/tests/it/notification_settings.rs`（契約の形・既定・部分の変更・422・403・401）、`crates/server/tests/it/notifications.rs`（オフにした生徒には送らずコーチには送る・Postgres の組み立てで保存される）

### お知らせ（D108）

- 送ったプッシュ通知を、受け取る人があとで一覧で見られるように残す（glossary の `notification`、domain の `Notification`。中身の `PushNotification`・作った時刻・既読の時刻）。`PushNotificationSubscriber` が受け取り設定を読んでから残し（作った時刻は `Clock` の今）、新しく残せたときだけ送る。受け取り設定でオフの種類も残す（オフが止めるのはプッシュ通知だけ）。お知らせを残せなければ送らずに障害を返し、再送でやり直す。コーチへの通知（`BookingReceived`・コーチへの `MessageReceived`）も残すが、コーチが読む API はまだない
- student-app の `GET /notifications/me`（`listMyNotifications`。作った時刻の新しい順、同じ時刻は後に残したものが先。ページングなし）と `POST /notifications/me/read`（`markMyNotificationsRead`。すべて既読にして一覧を返す）。生徒だけ（ほかの役割は 403）。各行は `notification_id`・`kind`（`NotificationKind` と同じ綴り）・`body`・`created_at`・`is_read`。本文（利用者に見せる文言）と種類の値の対応は `interface` の `notifications.rs` だけ。行動イベントは発火しない
- 既読は domain の `Notification::mark_read`（最初に読んだ時刻のまま。既読にする時刻より後に作ったものは読まない）。保存先から戻す `Notification::restore` も、既読が作った時刻より前なら `NotificationError::NotificationReadBeforeCreated` で断る（DB の `notifications_read_after_created` と同じ不変条件）。ユースケースは `ListMyNotifications`・`MarkMyNotificationsRead`
- 保存先はポート `NotificationRepository`（同じプッシュ通知のお知らせは 1 件。再送や送り直しで 2 件にしない）。Postgres は `notification.notifications`（マイグレーション `20261031000004_expand_notifications.sql`。種類の文字列は `infra::notification_values` の `push_notification_kind_value`）。`PgNotificationRepository` は `ON CONFLICT DO NOTHING` で残し（`notifications_one_per_push`）、既読は受け取る人のまだ読んでいない行を `FOR UPDATE` で読んで `mark_read` に通してから書く。`router_at` などの組み立ては当面インメモリ（`InMemoryNotificationRepository`）、`router_with_postgres` は Postgres
- テスト: `crates/domain/src/notification/notification.rs`（既読の時刻）、`crates/application/src/notification/`（`list_my_notifications.rs`・`mark_my_notifications_read.rs`、`push_notification_subscriber.rs` の送った通知を 1 件ずつ残す・オフでも残す・送り直しで 2 件にしない・残せなければ送らない）、`crates/infra/tests/it/pg_notification_repository.rs`（変種ごとの往復・受け取る人ごとの新しい順・同じプッシュ通知は 1 件・既読）・`schema.rs`（種類の CHECK・中身の形・1 通知 1 件・既読は作った後）、`crates/interface/tests/it/notifications.rs`（契約の形・自分の分だけ・新しい順・すべて既読・403・401）、`crates/server/tests/it/notifications.rs`（オフにした種類もお知らせに残り、既読にできる）

### 本部からのお知らせ（D124）

- 本部が生徒全員か、あるスポーツの生徒全員にお知らせを送る（glossary の `announcement`、domain の `Announcement`。題 `AnnouncementTitle`（1〜50 文字）・本文 `AnnouncementBody`（1〜2000 文字）・対象のスポーツ・受け取った生徒の数・送った時刻）。admin-web の `POST /announcements`（`sendAnnouncement`。201）と `GET /announcements`（`listAnnouncements`。送った時刻の新しい順）。本部だけ（ほかの役割は 403）。行動イベントは発火しない
- 本部の `listAnnouncements` は任意の `from`・`to`（送った日付。日本時間、両端を含む）で絞れる。両方省けば今までどおりすべて、片方だけなら 7 日（`listCancelledBookings` と同じ）。日付の区切りは `application::scheduling::calendar_day`、期間の規則（1〜31 日。違反は 422 `validation_failed`、文言も同じ）は `listBookings` と同じ domain の `BookingPeriod` で、`Announcement::is_sent_in` が送った時刻を当てる。保存先は `AnnouncementRepository::find_sent_between`（Postgres は `notification.announcements.sent_at` の範囲。DB の変更はない）
- ユースケース `SendAnnouncement` は対象の生徒を profile に問い合わせ（ポート `AnnouncementRecipientLookup`、実装 `ProfileAnnouncementRecipientLookup`）、いなければ `NotificationError::AnnouncementWithoutRecipients`（404）で何も残さない。送った記録を残してから生徒ごとにお知らせ（`PushNotification::Announcement`、種類 `NotificationKind::Announcement`）を残し、受け取り設定でオンの生徒にだけプッシュ通知を送る。プッシュ通知を送れなくても止めない（お知らせは残っている）
- 生徒のお知らせの本文は送った記録の題と本文を改行でつないだもの。`ListMyNotifications`・`MarkMyNotificationsRead` は本部からのお知らせに送った記録を添えて返す（`MyNotification`）。student-app の通知の受け取り設定に `announcement` を足した
- 保存先はポート `AnnouncementRepository`。Postgres は `notification.announcements`（マイグレーション `20261101000004_expand_announcements.sql`）。同じマイグレーションで `notification.notifications` に `announcement_id`（送った記録への外部キー）を足し、`coach_id` の NOT NULL を外して種類ごとの形（`notifications_kind_shape`）で守り、同じお知らせは 1 人に 1 件（`notifications_one_per_announcement`）。`router_at` などの組み立ては当面インメモリ（`InMemoryAnnouncementRepository`）、`router_with_postgres` は Postgres
- テスト: `crates/domain/src/notification/`（`announcement.rs`・`announcement_title.rs`・`announcement_body.rs`）、`crates/application/src/notification/`（`send_announcement.rs`・`list_announcements.rs`・`list_my_notifications.rs`）と `crates/application/src/profile/profile_announcement_recipient_lookup.rs`、`crates/infra/tests/it/pg_announcement_repository.rs`・`pg_notification_repository.rs`・`schema.rs`、`crates/interface/tests/it/announcements.rs`（契約の形・全員とスポーツ・受け取り設定・一覧・404・422・403・401）・`notifications.rs`、`crates/server/tests/it/notifications.rs`（生徒のお知らせに届く・Postgres の組み立てで保存される）
- 本部が送ったお知らせを取り下げる（glossary の `announcement_withdrawal`、domain の `AnnouncementWithdrawal`。取り下げた本部のアカウントと時刻）。admin-web の `POST /announcements/{announcement_id}/withdraw`（`withdrawAnnouncement`。200 で取り下げたあとの記録）。本部だけ（ほかの役割は 403）、ない・UUID でないお知らせは 404、取り下げ済みは `NotificationError::AnnouncementAlreadyWithdrawn`（409 `announcement_already_withdrawn`。最初の取り下げを残す）。判定は `Announcement::withdraw` の 1 か所で、ユースケース `WithdrawAnnouncement` は読んで取り下げて保存するだけ（失敗は `WithdrawAnnouncementError`）。行動イベント・境界間イベントは発火しない
- 取り下げたお知らせは `MyNotification::attach`（`ListMyNotifications`・`MarkMyNotificationsRead` の共通の 1 か所）で生徒の一覧から外す。生徒ごとのお知らせの行と既読は消さない。本部の `listAnnouncements` には残り、admin-web の `Announcement.withdrawal`（取り下げていなければ null）で分かる。保存先は `AnnouncementRepository` に `find`・`update` を足し、Postgres は `notification.announcements` に `withdrawn_by`・`withdrawn_at` を足す（マイグレーション `20261102000002_expand_announcement_withdrawal.sql`。両方 NULL か両方あり。`update` は取り下げ済みの行を上書きしない）
- テスト: `crates/domain/src/notification/`（`announcement.rs`・`announcement_withdrawal.rs`）、`crates/application/src/notification/`（`withdraw_announcement.rs`・`list_my_notifications.rs`・`mark_my_notifications_read.rs`）、`crates/infra/tests/it/pg_announcement_repository.rs`・`schema.rs`、`crates/interface/tests/it/announcements.rs`（取り下げ・一覧の `withdrawal`・409・404・403・401）、`crates/server/tests/it/notifications.rs`（生徒のお知らせから外れる・Postgres の組み立て）
- 本部が送る前のお知らせを下書きとして残す（glossary の `announcement_draft`、domain の `AnnouncementDraft`。作った本部のアカウント・題・本文・対象のスポーツ・作った時刻・最後に直した時刻）。admin-web の `POST /announcement-drafts`（`createAnnouncementDraft`。201）・`GET /announcement-drafts`（`listAnnouncementDrafts`。最後に直した時刻の新しい順）・`PUT /announcement-drafts/{announcement_draft_id}`（`updateAnnouncementDraft`）・`DELETE`（`deleteAnnouncementDraft`。残った一覧を返す）・`POST /announcement-drafts/{announcement_draft_id}/send`（`sendAnnouncementDraft`。201 で送った記録）。本部だけ（ほかの役割は 403）、ない・UUID でない下書きは 404。下書きは生徒に届かない。行動イベント・境界間イベントは発火しない
- 書きかけなので題・本文は空でもよく、上限（`AnnouncementTitle::MAX_CHARS`・`AnnouncementBody::MAX_CHARS`）だけを `AnnouncementDraft::new`・`revise` で守る（超えれば 422）。送るときの検証は `AnnouncementDraft::sendable`（送るお知らせの `AnnouncementTitle::new`・`AnnouncementBody::new` と同じ規則）で、ユースケース `SendAnnouncementDraft` は送るのを `SendAnnouncement` に任せ（対象の生徒がいなければ 404）、送れたら下書きを消す（消せなくても送ったことは失敗にしない）。失敗は `AnnouncementDraftError`
- 保存先はポート `AnnouncementDraftRepository`（`update`・`delete` はないとき `false`）。Postgres は `notification.announcement_drafts`（マイグレーション `20261103000001_expand_announcement_drafts.sql`。表を足す expand だけ）。`router_at` などの組み立ては当面インメモリ（`InMemoryAnnouncementDraftRepository`）、`router_with_postgres` は Postgres
- テスト: `crates/domain/src/notification/announcement_draft.rs`、`crates/application/src/notification/`（`create_announcement_draft.rs`・`update_announcement_draft.rs`・`delete_announcement_draft.rs`・`list_announcement_drafts.rs`・`send_announcement_draft.rs`）、`crates/infra/tests/it/pg_announcement_draft_repository.rs`・`schema.rs`、`crates/interface/tests/it/announcement_drafts.rs`（契約の形・空の下書き・書き直し・削除・下書きから送る・422・404・403・401）、`crates/server/tests/it/notifications.rs`（Postgres の組み立てで下書きから送ると生徒に届く）

## 行動イベントの配信先（モック）と発火の網羅

行動イベントは `specs/analytics/events.yaml` が正で、KPI の式（セマンティック層）は `specs/analytics/kpi.yaml` の 1 か所に置く。バックエンドは式を持たず、生の属性を発火するだけ。

- 発火はポート `application::analytics::AnalyticsSink`。配信先は `server` が環境変数で選ぶ（`server::AnalyticsDestination`）。知らない `ANALYTICS_SINK` の値では起動しない

  | 環境変数 | 値 |
  |---|---|
  | `ANALYTICS_SINK` | `memory`（既定。プロセスの中に記録するだけ）・`object_store`（オブジェクトストアに書く） |
  | `ANALYTICS_OBJECT_STORE_ENDPOINT` | S3 API のエンドポイント（既定 `http://127.0.0.1:9090`。compose の `objectstore`） |
  | `ANALYTICS_OBJECT_STORE_BUCKET` | バケット（既定 `rally-analytics`。compose が作る） |
  | `ANALYTICS_RELEASE_ID` | 共通の任意属性 `release_id`（版の ID。例: `guccyon/rally@0.1.0`）。ないか空なら付けない |
  | `ANALYTICS_APP_VERSION` | 共通の任意属性 `app_version`（アプリの版。例: `0.1.0`）。ないか空なら付けない |

- `object_store` は infra の `ObjectStoreAnalyticsSink`（Firebase / GA 相当のモック）。発火 1 回で 1 オブジェクト `events/<name>/dt=<UTC の日付>/<UUID>.jsonl` を書き、中身は JSON Lines の 1 行 `{"name": ..., "attributes": {...}}`（属性は events.yaml の `required` に、共通の任意属性 `common_optional`（`release_id`・`app_version`）のうち値が分かるものを足したもの。値は `ANALYTICS_RELEASE_ID` / `ANALYTICS_APP_VERSION` から読み（`infra::AnalyticsCommonAttributes`）、分からなければ付けずに発火する。対応表は `infra::analytics_event_payload`）。ローカルのファイルシステムには何も残さない。モックなので認証情報は持たず署名しない。書けなければ標準エラー出力に書いて捨て、ユースケースは失敗させない（タイムアウトと再試行を短くして、配信先が止まっていても数秒で戻る）
- compose の `objectstore` は S3 互換のモック（`adobe/s3mock`。認証なし。中身は Docker のボリューム `objectstore-data`）

```sh
docker compose up -d --wait objectstore
ANALYTICS_SINK=object_store cargo run -p server
curl -s 'http://127.0.0.1:9090/rally-analytics?list-type=2'   # 書かれたオブジェクトの一覧（S3 の ListObjectsV2）
```

| 何の文字列か | 置き場所 |
|---|---|
| 行動イベントの属性（events.yaml の `required` と `common_optional`）・`lesson_type` の値・JSON Lines の 1 行 | `infra::analytics_event_payload`（`sport` は `infra::identity_values`、時刻は `domain_event_payload` と同じ RFC 3339） |

- 読み出し側（KPI の評価用。`application::analytics::kpi::BehaviorEventLog`）は `AnalyticsDestination::behavior_event_log()` が書く側に合うほうを返す。`object_store` では infra の `ObjectStoreBehaviorEventLog` が同じストアの `events/<name>/` を一覧し、まだ読んでいないキーだけを GET してキャッシュに貯める（消えたキーは落とし、失敗してもキャッシュは前のまま）。`memory` では `RecordedBehaviorEventLog` が同じ `RecordingAnalyticsSink` を読む。JSON Lines の行から `BehaviorEventRecord` への変換は `infra::behavior_event_row` の 1 か所。試験は `crates/infra/tests/it/{object_store,recorded}_behavior_event_log.rs`・`analytics_destination.rs`
- テスト: `crates/infra/tests/it/analytics_event_payload.rs`（全イベントの属性が events.yaml の `required` とちょうど一致すること・形・共通の任意属性は値が分かるときだけ付き、どのイベントの `required` にもないこと）、`crates/infra/tests/it/analytics_common_attributes.rs`（環境変数から共通の任意属性を読むこと）、`crates/infra/tests/it/object_store_analytics_sink.rs`（インメモリのストアと偽の S3 で、1 行ずつ書くこと・パス形式の PUT・止まった配信先で数秒で戻ること）、`crates/server/tests/it/analytics_destination.rs`（環境変数での切り替えと、`POST /accounts` で `account.registered` が偽の S3 に届く一周。版の環境変数があれば `release_id` / `app_version` が付くこと）
- 発火の網羅: `crates/application/tests/it/analytics_emission.rs` がソースを静的に読み、events.yaml の planned_by の付いたイベントを除く全イベントに発火するユースケースがあることを、テストの中の対応表（イベント名 → `AnalyticsEvent` の変種 → ユースケースとファイル）で確かめる。イベントを足したら表に 1 行足す。planned_by の付いたイベント（発火するユースケースが後続にある）は EMITTERS の表に載せない（載せると planned_events_are_not_in_the_table で落ちる）。発火を作る PR で events.yaml の planned_by を外し、表に 1 行足す。表にない `emit` も落とす
- 埋め込みの写し: `crates/infra/kpi/kpi.yaml` は `specs/analytics/kpi.yaml` と同じファイルで（`KpiCatalogSource::embedded()` が `include_str!` で読む）、`crates/infra/tests/it/kpi_catalog_source.rs` が 1 バイトの違いも見つけて落ちる。kpi.yaml を直したら `cp specs/analytics/kpi.yaml apps/backend/crates/infra/kpi/kpi.yaml`
- セマンティック層: `crates/application/tests/it/kpi_semantic_layer.rs` が kpi.yaml を読み、6 つの KPI の式が events.yaml にある名前（イベント名と `required` の属性）と語彙だけを参照し、`inputs` が式の読むイベントと一致すること、events.yaml の `kpi` がその KPI の `inputs` に入っていることを確かめる。CI は `apps/backend` のほか、backend のテストが読む specs（`specs/contracts/api`・`specs/contracts/events`・`specs/analytics`・`specs/stories`・`specs/glossary.yaml`）に変更があるときも走る。それ以外の specs だけを変えたときは手元で `cargo test -p application` を走らせる

## 合成シード

`crates/seed/`（T18）。application のユースケースを通して、空の DB に合成データ（本部 1・コーチ 30・生徒 1000・12 ヶ月の履歴）を書く。計画は乱数の種だけで決まる（`seed::SeedPlan`）。触れる環境（staging）には shipper が 1 回だけ書く。

```sh
cargo run -p seed -- --seed 42
```

- 本部のアカウント `本部 01`（`headquarters.seed<種>@example.com`）を、コーチと同じ時刻に登録する。触れる環境のログインの手がかりは、staging の shipper が backend のコンテナで実行する `access-token --hints`（`seed::LoginHint`）が出す。本部・コーチとも DB に登録したアカウントのトークンをサーバーと同じ実装で出す（鍵で署名付き。ローカルで `ACCESS_TOKEN_ALLOW_UNSIGNED_MOCK=1` なら `mock.<役割>.<アカウント ID>`。上の「staging でトークンを作る」）
- テスト（Postgres。`cargo test -p seed -- --include-ignored`）: `tests/it/slot_supply.rs`（需給の足りていないスポーツ）、`tests/it/touch_accounts.rs`（staging の shipper が手がかりを backend のコンテナ上の `access-token --hints` で作ること、その手がかりを種 42 の DB で作り、すべて実在のアカウントをその役割で指すこと、署名付きの手がかりが署名付きの検証に通り、同じアカウントの `mock.` のトークンは通らないこと、本部の手がかりで確定した予約を持つコーチをお休みにでき、予約の詳細にお休みの経緯が出ること。Issue #1480）

## 一周シナリオの E2E（API レベル）

Walking Skeleton の完了条件（段 7 の T19）。`crates/server/tests/it/walking_skeleton.rs` が、保存先をすべて Postgres にした組み立て（`server::router_with_postgres`。通話基盤・動画の保存先・アクセストークンはモック、境界間イベントはインメモリのイベントバス、行動イベントはインメモリの `RecordingAnalyticsSink`）を TCP で待ち受けさせ、HTTP だけで次を通す。

1. 生徒の登録 → コーチが枠を公開 → 生徒が検索して体験予約 → 確定
2. 通話の開始 → 終了 → 完了記録（`is_first_lesson=true`）
3. 同じ生徒が月額契約 → 動画を送付 → コーチが添削を返す → 完了記録（`is_first_lesson=false`）
4. 同じ暦月に上限を超える通話予約の確定が 409 `live_lesson_quota_exceeded`（上限は契約プランの `live_lessons_per_month`。この一周はプランを選ばない standard の契約なので、月額契約の前に確定した体験予約は枠を使わず、契約後の 2 回を確定してからの 3 回目）

最後に、発火した行動イベントの名前の並びが期待した列（events.yaml の `name`）と一致することを確かめる。コーチの登録は契約に HTTP の操作がない（`POST /accounts` は生徒だけ）ので、同じ DB に `RegisterAccount` で登録してモックのトークンを発行する。

Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` がなければ skip ではなく失敗する（テストごとに新しい DB を作ってマイグレーションを当てる）。CI に Postgres のサービスを足すまでは手元で走らせる。

```sh
export DATABASE_URL=postgres://rally@127.0.0.1:5432/rally   # docker compose up -d --wait の Postgres
cargo test -p server --test it walking_skeleton:: -- --include-ignored
```

## CI で走らせるコマンド

`apps/backend/` で次の 3 つを順に走らせ、どれかが落ちたらマージしない（L1）。依存方向の検査は `cargo test` に含まれる（`crates/architecture/tests/dependency_direction.rs`）。

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

L2（テストの実質強度）として、PR の差分に cargo-mutants の差分ミューテーションを走らせる（`.github/workflows/mutation.yml`。shadow で PR は落とさない）。手元では `cargo install cargo-mutants` の後に `cargo mutants -p domain` などで確かめる（結果は `mutants.out/`）。等価な変異（どのテストでも振る舞いが変わらない変異）だけを `.cargo/mutants.toml` の `exclude_re` で除き、理由を書き添える。
