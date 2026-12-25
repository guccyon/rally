# 製品の知識

## 生徒のログインコード

- 生徒のログインコードは 6 桁の数字で 10 分有効、再送は 60 秒あけ（429 と Retry-After）、5 回まちがえると 429。登録の有無やコーチのアドレスでも同じ 202 を返し、送るのは生徒のアドレスにだけ（アカウントの有無を漏らさない）。メールアドレスの大文字小文字は区別しない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/tests/it/student_login.rs#L140-L299

## 予約と受講権

- 体験予約は 1 回限りで、月額契約の生徒は体験予約できず（#1653）、月額契約の前の生徒は体験を使った後に通常の予約をできない（#1656）。予約の一覧の各予約には今キャンセルしたら枠を使うか（cancel_consumes_quota）と無料キャンセルの境目（free_cancel_until）を載せる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/tests/it/bookings.rs#L1-L17, guccyon/rally@e989ed1:apps/backend/crates/interface/tests/it/bookings.rs#L164-L177

## 予約の確定待ちの警告

- 本部の予約一覧は、確定待ち（pending）のまま開始まで 24 時間を切った予約を目立たせる。24 時間はキャンセル規定の境目と同じ
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/bookingPeriod.ts#L14-L48

## 利用者とロール

- admin-web の利用者はコーチと本部の 2 ロール。本部は予約・コーチの受付停止/再開・お休み・お知らせ・低評価の対応・メニューの非公開・枠の需給を見て操作し、コーチは枠の公開・レッスンメニュー・ビデオ通話・動画添削の返却・チャットを行う。ワンショット契約はゴルフだけ
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/session/session.ts#L5-L11, guccyon/rally@e989ed1:apps/admin-web/src/components/labels.ts#L67-L71, guccyon/rally@e989ed1:apps/admin-web/src/api/errorMessage.ts#L4-L31

## 端末の権限とプライバシー

- 生徒アプリは入室前チェックのためだけにカメラ・マイクを使い、映像・音は端末の中で映す・大きさを計るだけで録画・録音・送信しないと iOS の利用目的に書いている。入室前チェックで録る・送る機能を足すと利用目的の文と食い違う
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/ios/Runner/Info.plist#L29-L32

## 体験予約の可否

- 体験予約ができるのは、キャンセルされていない予約が無く、受けたレッスン（完了の記録）も無い生徒（サーバーの判定。テストの模擬はこの規則を写している）
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/test/support/fake_student_api.dart#L82-L88

## 表示の文言

- コーチの名前は「〇〇 コーチ」、名前が分からなければ「担当コーチ」と出す。評価は 1〜5 の整数で、各点に言葉の目安（不満だった〜とてもよかった）を添え、範囲外は受け付けない
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/test/ui/labels_test.dart#L24-L45

## KPI の定義

- north star「初回レッスン後の 1 ヶ月継続率」は、解約の行動イベントが無いため「初回レッスンから 30 日以内に月額契約を始め、31〜60 日目にもレッスンを完了した生徒の割合」で近似している。母集団は 60 日目を観測し終えた生徒だけ
  - 出どころ: guccyon/rally@e989ed1:specs/analytics/kpi.yaml#L27-L46
- コーチの予約枠充足率は、開始時刻を過ぎた公開枠のうちキャンセルされずに確定予約が残った割合。コーチが取り下げた枠（予約なし・未開始の枠だけ取り下げ可）は分母から除く
  - 出どころ: guccyon/rally@e989ed1:specs/analytics/kpi.yaml#L59-L76, guccyon/rally@e989ed1:specs/analytics/events.yaml#L32-L38
- 添削の返却リードタイムは動画ごとの返却までの時間の中央値（時間）で、未返却の動画は集計時点までの経過時間で数え、遅いコーチを隠さない
  - 出どころ: guccyon/rally@e989ed1:specs/analytics/kpi.yaml#L93-L107
- 通話品質スコアは call.ended の 4 指標からの 0〜100 の減点式（パケットロス率%×8、ジッタ 30ms 超、RTT 150ms 超、切断回数×10）の平均で、重みは仮の初期値
  - 出どころ: guccyon/rally@e989ed1:specs/analytics/kpi.yaml#L77-L92

## レッスンのリマインド

- 同期レッスンの確定予約には、開始の前日と 1 時間前に生徒と担当コーチへリマインドを作る（作る時点で確定のままのときだけ、同じ予約・時点・宛先に 1 回、生徒の lesson_reminder 設定が false ならその生徒には作らない）。キャンセルされた予約は対象から外す
  - 出どころ: guccyon/rally@e989ed1:specs/contracts/events/asyncapi.yaml#L14-L22, guccyon/rally@e989ed1:specs/contracts/events/asyncapi.yaml#L36-L38
- 確定したビデオ通話の予約に、開始の前日（24 時間前〜1 時間前）と 1 時間前の 2 回、生徒とコーチにリマインドを作る。生徒は受け取り設定 lesson_reminder が false なら作らない（後で true に戻しても作り直さない）。コーチには常に作る。プッシュに失敗しても送り直さない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0013-lesson-reminder-once-per-booking-timing-recipient.md#L16-L40
- 確定したビデオ通話の予約に、開始 24 時間前〜1 時間前の手前（前日）と開始 1 時間前〜開始（1 時間前）にリマインドを生徒と担当コーチへ送る。生徒は lesson_reminder 設定で止められ、コーチは常に受け取る。過ぎた窓や止めていた間のものは後から作らない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0013-lesson-reminder-once-per-booking-timing-recipient.md#L8-L21
- 確定したビデオ通話の予約について、開始の前日（24 時間前〜1 時間前の手前）と 1 時間前（1 時間前〜開始の手前）に生徒と担当コーチへリマインドを届ける。窓を過ぎたものは作らない（1 時間前に確定した予約に前日のリマインドは無い）。生徒は受け取り設定 lesson_reminder を切ればお知らせ自体も作られず、後で戻しても作り直さない。コーチには設定がなく常に届く
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0013-lesson-reminder-once-per-booking-timing-recipient.md#L7-L22

## チャット

- 生徒と担当コーチのチャットのスレッドは生徒とコーチの組に 1 つで、予約の確定で開く。Gen1 はマッチングが無いので確定した予約のコーチを担当コーチとみなす。月額の生徒の送信は回数を消費しない
  - 出どころ: guccyon/rally@e989ed1:specs/contracts/events/asyncapi.yaml#L15-L18, guccyon/rally@e989ed1:specs/analytics/events.yaml#L110-L117
- チャットは月額の生徒だけが送れる送り放題（月額前・ワンショットの生徒は 403）。コーチは生徒の契約に関わらず送れる。スレッドは予約の確定で生徒と担当コーチに 1 つ開き、キャンセルしても閉じない。本部は返信のないスレッドを件数と時間だけで見て中身は読まない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0007-messaging-minimal.md#L8-L36

## 対象のスポーツとアプリの分担

- スポーツは tennis・golf・baseball・soccer・basketball・swimming の 6 種類。student-app はゴルフを扱わず（golf-app の範囲）、ゴルフを指定すると 422、コーチの提供スポーツからもゴルフを除いて返す。admin-web は 6 種類すべてを扱う
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/src/contract.rs#L31-L86

## 予約と受講権の応答

- 予約の作成: 2 回目の体験予約は 409 trial_already_used、体験を使った月額契約前の生徒の通常の予約は 403 live_lesson_not_entitled、受付停止中のコーチの枠は 409 coach_not_accepting_bookings。確定: 月額の生徒のビデオ通話の暦月の枠が残っていなければ 409 live_lesson_quota_exceeded。キャンセルが回数を消費するかは応答に含めず、境界間イベント BookingCancelled の consumes_quota で entitlement に渡す
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/src/scheduling_error.rs#L7-L19, guccyon/rally@e989ed1:apps/backend/crates/interface/src/bookings.rs#L127-L162

## 動画添削の受講権

- 月額契約の前の生徒は体験（ビデオ通話か動画添削のどちらか 1 回）を使い終えると動画の添削を依頼できず 403 video_review_not_entitled。月額契約の生徒は送り放題
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/src/message.rs#L26-L29

## admin-web のログインとロール

- admin-web はコーチと本部が使う。ログインではロールを選びアクセストークンを入れ、トークンの役割が選んだロールと違えば、どのロールのトークンかを出して入れない。合えばトークンとロールを保存し /coach か /headquarters へ移る。本部以外のトークンの 403 は「権限がないためアクセスできません。」
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/tests/loginAndRoles.test.tsx#L34-L70, guccyon/rally@e989ed1:apps/admin-web/tests/headquartersApi.test.ts#L76-L80

## チャットの権利

- 生徒がチャット（本文・スタンプ）を送れるのは月額の受講権がある間だけ（送り放題・回数を消費しない）。受講権のない生徒・ワンショットの生徒は 403 chat_not_entitled。コーチの送信は生徒の契約に左右されない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0007-messaging-minimal.md#L8-L8, guccyon/rally@e989ed1:apps/backend/crates/application/src/messaging/chat_gate.rs#L1-L18

## 体験予約

- 体験予約は初回だけで、完了したレッスン・送った動画（添削待ちを含む）・月額の受講権のどれかがあれば使用済み。体験を使った月額契約の前の生徒（とワンショット）は通常のビデオ通話の予約もできない（LiveLessonNotEntitled）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/scheduling/create_booking.rs#L38-L62

## コーチの入室前チェック

- コーチは予約の開始 5 分前から入室前チェック（カメラ・マイク・スピーカーの確認）を開け、入室は開始時刻になってから（前だと 409 slot_not_started）
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/screenshots/fixtures.ts#L115-L116, guccyon/rally@e989ed1:apps/admin-web/screenshots/screens.ts#L94-L110, guccyon/rally@e989ed1:apps/admin-web/screenshots/screens.ts#L188-L201

## 予約の席と二重予約

- 枠には定員（capacity）があり、未確定（pending）と確定（confirmed）の予約が席を使う。同じ生徒が同じ枠に有効な予約を 2 つ持つことはできず、生徒の体験予約の判定のため予約の作成は生徒ごとに直列にする。受付を止めたコーチの枠・満席の枠・自分が予約済みの枠は検索に出ない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/infra/src/pg_booking_repository.rs#L41-L47, guccyon/rally@e989ed1:apps/backend/crates/infra/src/pg_slot_repository.rs#L38-L39

## アクセストークン

- 本部・コーチ・生徒のアクセストークンは 1 つの実装が発行・検証する。署名鍵（32 バイト以上）があれば署名付き、無ければ明示の opt-in があるときだけ署名なしのモック（mock.<役割>.<アカウント ID>）で、どちらも無ければサーバーは起動しない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/infra/src/access_token_backend.rs#L7-L47

## ビデオ通話の暦月の上限

- 月額契約の生徒のビデオ通話は暦月ごとに standard 2 回・plus 4 回まで（既定は standard）。月をまたぐと 0 から数え、同じ予約で 2 回は数えない。ワンショット（ゴルフ）には暦月の回数の制約がない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/subscription_plan.rs#L1-L25, guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/live_lesson_quota.rs#L6-L77, guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/entitlement.rs#L74-L82

## 契約種別とスポーツ

- 月額契約はゴルフ以外のスポーツ、ワンショット契約はゴルフだけで結べる。月額は動画とチャットが送り放題、ワンショットは残りの動画添削回数を持つ（Gen1 では型だけ）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/entitlement.rs#L8-L66

## キャンセル規定

- 生徒によるキャンセルは開始 24 時間前ちょうど以降（開始後を含む）なら月の回数を消費する。月額の枠を持たない生徒・体験予約・本部によるキャンセル（コーチのお休み）は、いつでも消費しない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/domain/src/scheduling/cancellation_policy.rs#L5-L58

## ビデオ通話の月の回数

- 月額の生徒のビデオ通話の上限は契約プランで決まる（standard 月 2 回・plus 月 4 回）。開始 24 時間前以降のキャンセルは回数を消費し、それより前のキャンセルは確定で使った回数が戻る。月をまたいだ戻しは行わない。受講権の無い間に取った無料の体験予約のキャンセルはいつでも回数を消費しない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0005-live-lesson-quota-consumption.md#L9-L32, guccyon/rally@e989ed1:apps/backend/crates/application/src/entitlement/live_lesson_quota_subscriber.rs#L11-L20

## 動画添削の受付

- 月額の生徒は動画添削を回数無制限で依頼できる。月額契約の前の生徒は完了したレッスンも送った動画も無いときだけ体験として 1 本送れ、そのとき未受講の体験予約は生徒のキャンセルとして解放される（体験は通話か動画添削のどちらか 1 回）。ゴルフはワンショット決済が確定した動画だけ添削に着手できる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/async_lesson/submit_video.rs#L81-L87, guccyon/rally@e989ed1:apps/backend/crates/application/src/entitlement/entitlement_video_review_gate.rs#L15-L22

## 生徒のログイン

- 生徒は 6 桁のワンタイムコードでログインする。送り直しは 60 秒待ち。登録の無いメールアドレスやコーチ・本部のメールにも同じくコードを保存して応答を変えず、登録の有無と役割を応答から推測させない（ADR 0012）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/identity/request_login_code.rs#L33-L39
- 生徒はパスワードを持たず、メールに送る 6 桁のコードでログインする（有効 10 分・再送は 60 秒あける・5 回間違えると 429）。登録の有無と役割は明かさない（未登録でも 202）。コーチのログインと同じ形
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0012-student-login-one-time-code.md#L14-L18

## コーチの探し方

- 生徒がコーチを探す一覧は、そのスポーツを提供するコーチを評価の平均の高い順（評価なしは最後）→表示名→ID で並べ、受付を止めているコーチは載せない。student-app はゴルフを扱わない（どのスポーツを見せるかは境界が決める）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/matching/list_coaches_for_student.rs#L1-L30

## 月額契約

- Gen1 の月額契約の開始は決済（billing）を扱わず、決済手段もプランの料金も受け取らない。プランの指定を省くと standard。開始と同時に今の暦月の未使用の通話枠ができる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/entitlement/start_subscription.rs#L19-L30

## 合成シードの規模と継続の分布

- 合成シードは本部 1・コーチ 30・生徒 1000・直近 30 日に活動する生徒 100・12 ヶ月の履歴を作り、生徒の離脱は初回レッスン後 30 日以内が最多の分布（NoLesson / 30 日以内 / 31〜90 / 91〜180 / 181 日以降 / Active）。月額の解約は Gen1 の行動イベントに無いので離脱は「以後の出来事が無い」で表す
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/seed/Cargo.toml#L2-L3, guccyon/rally@e989ed1:apps/backend/crates/seed/src/retention.rs#L1-L40

## 受講権の規則（組み立ての説明より）

- 月額契約の生徒はチャット・動画の添削依頼が送り放題、月額契約の前は動画の添削は体験として 1 本だけ（使い終えたら 403 video_review_not_entitled）。体験で動画を受け付けると未受講の体験予約は解放される。ゴルフの添削の返却は通さない。ビデオ通話は契約プランの暦月の回数が上限
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/server/src/lib.rs#L90-L104, guccyon/rally@e989ed1:apps/backend/crates/server/tests/it/walking_skeleton.rs#L9-L10

## 行動分析の KPI の入力

- 行動イベントが入力になる KPI: コーチの予約枠充足率（slot.published・slot.withdrawn・booking.confirmed・booking.cancelled）、初回レッスンまでの日数（booking.created・lesson.completed）、添削の返却リードタイム（video_review.returned の occurred_at − submitted_at）、通話品質スコア（call.ended）、north star の初回レッスン後の 1 ヶ月継続率（lesson.completed の is_first_lesson と subscription.started）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/analytics.rs#L31-L133

## キャンセルの記録

- booking.cancelled の hours_before_start は、キャンセルした時刻から開始時刻までを時間単位で切り捨てた値で、開始後のキャンセルは負になる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/analytics.rs#L64-L72

## コーチの入口

- コーチは coach-app（モバイル、メールアドレスと確認コード）にログインするが、予約枠の登録・添削の返却・通話・チャットなどが coach-app に移るまでは admin-web の /coach/login（PC）を移行中だけ使う（ADR 0011）
  - 出どころ: guccyon/rally@e989ed1:specs/stories/actors.yaml#L11-L16, guccyon/rally@e989ed1:docs/adr/0011-entrance-split-coach-app-admin-web.md#L1-L1

## 予約の確定待ちと枠

- 確定待ちの体験予約は確定するまでスロットを押さえたままで、ほかのスロットで体験予約を取り直せない。確定待ちのキャンセルはキャンセル規定で回数を使わない。確定待ちに期限を設けてサーバーが自動解放する決まりは今は無い（open_questions の 3 で未決）
  - 出どころ: guccyon/rally@e989ed1:specs/ux/issue-1436.yaml#L161-L167, guccyon/rally@e989ed1:specs/ux/issue-1436.yaml#L350-L355, guccyon/rally@e989ed1:specs/ux/issue-1436.yaml#L748-L749

## 対象スポーツとブランド

- rally の対象はテニス・野球・サッカー・バスケットボール・水泳の生徒。ゴルフは別ブランドの golf-app で、このデザイン正本の対象外
  - 出どころ: guccyon/rally@e989ed1:specs/design/principles.yaml#L12-L14, guccyon/rally@e989ed1:specs/stories/student-resumes-next-action.yaml#L10-L10

## 事業の形と課金

- Rally は生徒とコーチをつなぐ C2C のオンラインレッスン。月額（ゴルフ以外）は動画とチャットが送り放題でビデオ通話だけ暦月の上限（standard 2 回・plus 4 回）。ワンショット（動画添削 1 回ごとの都度課金）はゴルフだけで、ゴルフは別アプリ・別ブランドにする想定（2026-10-29 オーナー）
  - 出どころ: guccyon/rally@e989ed1:specs/product-context.md#L5-L18, guccyon/rally@e989ed1:specs/product-context.md#L28-L34

## 通知とリマインド

- 通知の受け取り設定のオフが止めるのはプッシュ通知だけで、お知らせ（一覧の記録）は残す。例外はレッスンのリマインド（前日と開始 1 時間前）で、生徒がオフならお知らせも作らない（#1463）
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L111-L129

## 本部の運営操作

- 本部の運営操作（コーチの受付の停止・メニューの本部による非公開・お知らせの取り下げ・コーチのお休み）は本部だけが解くか、戻せない。止めた・非公開にした記録は書き換えず残し、理由は任意で 200 文字まで
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L141-L150, guccyon/rally@e989ed1:specs/glossary.yaml#L183-L219, guccyon/rally@e989ed1:specs/glossary.yaml#L276-L287

## コーチのお休み

- コーチのお休みは日本時間の日付で始まりと終わりを含み 31 日まで・明日以降。期間に始まる有効な予約をすべて本部のキャンセルにし（回数を消費しない）、期間の枠を取り下げ、全部か何もしないか。重なるお休みは 409 で断る
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L276-L287

## 同期レッスンの入室

- 通話セッションは予約したスロットの開始時刻ちょうどから開始でき（環境ごとの例外なし）、入室前チェックは開始 5 分前から開ける。本部が終わったことにした通話は品質の指標を持たず、完了したレッスンとして数えない
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L227-L251

## 生徒アプリの出し方

- 生徒アプリは P0〜P1 では iOS と、スマートフォンのブラウザで開く Web 版（staging の student-web。URL か QR から）で出す。Android アプリは対象外
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/README.md#L3-L3, guccyon/rally@e989ed1:apps/student-app/README.md#L16-L18

## ビデオ通話の回数

- 月額の生徒のビデオ通話は暦月の回数に上限がある（standard 2 回・plus 4 回）。上限を超える予約は確定の時点で 409 live_lesson_quota_exceeded。開始 24 時間前以降のキャンセルは回数を消費し、それより前なら戻る。月額契約の前の無料の体験予約のキャンセルはいつでも消費しない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0005-live-lesson-quota-consumption.md#L14-L25

## 非同期レッスン（動画添削）

- 事業主は動画添削をコアで競合との優位性と位置づける。動画はチャットのメッセージでなく添削依頼の形で上げさせ、添削の回数を管理する。結果はチャットにインラインで出し、やり取りの履歴を大事にする
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0009-subdomain-types.md#L20-L30

## 契約の種別

- 月額契約はゴルフ以外のスポーツ（standard/plus）、ワンショットはゴルフだけで、ゴルフの添削はワンショット決済が確定した動画だけ返せる
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0004-schema-expand-contract.md#L77-L94

## 本部の絞り込みの URL

- 本部の一覧の絞り込み（コーチ・メニュー・スポーツ・キャンセルした人・生徒）は URL のクエリに残して再読み込み・共有で再現する。履歴は積まず replace し、手で書き換えた不正な値は「すべて」で開く（一部の ID は API の 422 理由をそのまま出す）
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/CancelledBookingsHome.tsx#L29-L83, guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/OverdueLiveSessionsHome.tsx#L43-L80

## ビデオ通話の暦月の回数

- 月額の生徒のビデオ通話は暦月に standard 2 回・plus 4 回まで。暦月は日本時間（UTC+9）で区切り、どの月の枠かはレッスンの開始日ではなく確定・キャンセルの出来事の時刻で決まる。上限を超える予約は作成（pending）では止めず確定で 409 live_lesson_quota_exceeded。開始 24 時間前以降のキャンセルは回数を消費し、無料の体験予約のキャンセルはいつでも消費しない
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0005-live-lesson-quota-consumption.md#L14-L25

## 製品の位置づけ

- rally（オンラインスポーツレッスン Rally）は工場建設のためのデモアプリ（架空）で、運営会社の管理システム（backoffice）の分離は Gen1 では見送り、作るなら別の工場でフルスクラッチの v2 になる見込み（建設者 2026-10-27）。ADR 0008 は将来の参考として残っている
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0008-backoffice-separation.md#L3-L3, guccyon/rally@0005c3a:docs/architecture/product.md#L3-L3

## 体験（無料の 1 回）

- 体験は月額契約の前に無料で受けられる、ビデオ通話か動画の添削のどちらか 1 回。月額契約・キャンセルされていない予約・完了したレッスン・送った動画のどれかがあれば体験予約はできない。添削は月額なら常に、未契約なら完了したレッスンも送った動画もないときだけ 1 本。未受講の体験予約を持つ生徒が動画を送ると、その予約は生徒のキャンセルとして解放される
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0014-trial-usage-single-rule.md#L8-L22

## ログイン

- 生徒とコーチはパスワードを持たず、メールに送る 6 桁のワンタイムコードでログインする。コードの有効期限 10 分、送り直しは 60 秒あける、1 つのコードで 5 回間違えると 429、送り直すと前のコードは無効。登録のないメールでも同じ 202 を返し登録の有無を明かさない。トークンに期限・失効は無く、署名鍵を替えると全トークンが無効になる
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0012-student-login-one-time-code.md#L14-L18, guccyon/rally@0005c3a:docs/adr/0013-signed-access-tokens.md#L14-L20

## プライバシー（入室前チェック）

- 生徒アプリの入室前チェックはカメラ・マイクを端末の中で映す・音量を計るだけに使い、録画・録音・送信はしないと利用者に約束している（iOS の許可を求める文）。入室前チェックで映像・音を送る機能を足すと、この約束の文と食い違う
  - 出どころ: guccyon/rally@0a83752:apps/student-app/ios/Runner/Info.plist#L29-L32

## KPI と行動イベント

- 行動イベントは KPI の入力として定義されている: 予約枠充足率（slot.published/withdrawn・booking.confirmed/cancelled。取り下げた枠は分母から除く）、初回レッスンまでの日数（booking.created・lesson.completed）、通話品質スコア（call.ended）、添削の返却リードタイム（video.submitted・video_review.returned）、north star の初回レッスン後 1 ヶ月継続率（lesson.completed の is_first_lesson と subscription.started）
  - 出どころ: guccyon/rally@a73092b:apps/backend/crates/application/src/analytics.rs#L197-L299

## キャンセル

- 予約のキャンセルは生徒によるものと本部によるもの（コーチのお休み）がある。回数（暦月のビデオ通話の枠）を消費するかはキャンセル規定で scheduling が判定し、消費は entitlement が行う。本部のキャンセルは予約した生徒に通知する。hours_before_start は時間単位の切り捨てで開始後のキャンセルは負
  - 出どころ: guccyon/rally@a73092b:apps/backend/crates/application/src/domain_event.rs#L23-L48, guccyon/rally@a73092b:apps/backend/crates/application/src/analytics.rs#L228-L238

## ビデオ通話の暦月の枠

- 月額の生徒のビデオ通話は暦月にプランの live_lessons_per_month 回まで（standard 2・plus 4）。暦月は日本時間で区切り、どの月の枠かはレッスン開始時刻ではなく確定・キャンセルの出来事の時刻で決める。開始 24 時間前以降のキャンセルは回数を消費する。受講権のない生徒・ワンショット・体験予約のキャンセルは消費しない。上限超えは予約の作成ではなく確定で 409 live_lesson_quota_exceeded
  - 出どころ: guccyon/rally@b3a9062:docs/adr/0005-live-lesson-quota-consumption.md#L12-L31

## 本部の返信のないスレッド

- 本部の返信のないスレッドの一覧は、コーチの最後の発言のあとの最初の生徒の発言から経過を数える（生徒が催促しても経過はリセットしない。2026-11-02 の人の判断）。既定 24 時間・1〜168 時間。本部は本文を読まない
  - 出どころ: guccyon/rally@b3a9062:docs/adr/0007-messaging-minimal.md#L44-L50

## 予約の流れ

- 予約は作成で確定前（pending）になり、スロットは埋めず受講権も消費しない。確定で上限を確かめて confirmed にし、確定した予約が定員に達するとスロットが booked になる。体験予約は体験を使っていない生徒の初回だけで、体験を使い終えた枠のない生徒（月額前・ワンショット）は通常の予約もできない。受付を止めたコーチの枠には新しい予約を入れられないが、入っている予約の確定・キャンセルは止めない
  - 出どころ: guccyon/rally@b3a9062:apps/backend/crates/application/src/scheduling/create_booking.rs#L39-L61, guccyon/rally@b3a9062:apps/backend/crates/application/src/scheduling/confirm_booking.rs#L33-L39

## 管理画面の認証（Gen1）

- Gen1 の管理画面には本物の認証がなく、モックのアクセストークンを貼り付けてロール（コーチ／本部）を選ぶ。保存前に /me（getMyAccount）でトークンの役割と選んだロールが合うかを確かめ、生徒のトークンでは入れない
  - 出どころ: guccyon/rally@154445e:apps/admin-web/src/session/session.ts#L1-L13, guccyon/rally@154445e:apps/admin-web/src/components/LoginForm.tsx#L12-L69

## コーチの対応待ち

- コーチの「対応待ち」は、添削中（review_status=in_progress）の動画・確定待ち（pending）で終了時刻がまだ来ていない予約・未読のあるスレッドの合計。終わった予約は対応できないので数えず、読めなかった一覧は 0 件として数えて残りは出す
  - 出どころ: guccyon/rally@154445e:apps/admin-web/src/components/coach/pendingTasks.ts#L14-L66

## 管理画面の利用者と画面

- 管理画面（admin-web）の利用者はコーチと本部の 2 ロール。コーチは枠の公開・レッスンメニュー・動画の添削・チャット・通話への参加・自分の評価・自己紹介を 1 画面のタブで扱い、本部は予約・コーチの受付と休み・レッスンメニューの公開・お知らせ・生徒の様子・低評価・未返信などを一覧の画面で見回る
  - 出どころ: guccyon/rally@154445e:apps/admin-web/src/components/coach/CoachHome.tsx#L32-L41, guccyon/rally@154445e:apps/admin-web/src/session/session.ts#L5-L11

## チャットのメッセージ

- チャットのメッセージは種類（文・動画の添削の依頼・添削の返却・スタンプ）を持ち、送り手は生徒・コーチ・システムの 3 つ。スタンプは決まった 8 種類（thanks・good・got_it・lets_go・nice_shot・tired・question・ok）で、送るときは本文かスタンプのどちらかが要る（API が 422 で守る）
  - 出どころ: guccyon/rally@154445e:apps/admin-web/tests/messageSchema.test.ts#L14-L35

## 管理画面のログイン

- 管理画面（admin-web）はアクセストークンとロール（コーチ／本部）を選んで入り、トークンの持ち主のロールと選んだロールが違うと「このトークンはコーチのものです…」と出して入れない。入れたらロールの画面（/coach・/headquarters）へ移る。トークンの前後の空白は除く
  - 出どころ: guccyon/rally@154445e:apps/admin-web/tests/loginAndRoles.test.tsx#L34-L70

## 利用者と画面の原則

- 利用者は 3 種: 生徒（部活・趣味でテニス・野球・サッカー・バスケ・水泳。スマホの student-app）、コーチ（副業が多い。PC の admin-web）、本部の運営（PC の admin-web）。ゴルフは別ブランド golf-app で対象外。原則の優先は 勢いより正確さ（回数・日時・キャンセル規定）> 次の一手を一番前に > 熱い場所は 1 か所 > だれでも使える（48px・200%）> 管理画面は静かに
  - 出どころ: guccyon/rally@154445e:specs/design/principles.yaml#L7-L62

## 生徒のログアウト

- 生徒のログアウトは端末に残した登録の結果を消すだけで、サーバーのトークンは失効させない（失効の API が無い）。ログインの画面も無いので、ログアウトした生徒は同じアカウントに戻れない。そのため確かめを必ず出し、確定待ちの予約はキャンセルしてからログアウトする
  - 出どころ: guccyon/rally@154445e:specs/stories/student-logs-out.yaml#L19-L24, guccyon/rally@154445e:specs/stories/student-logs-out.yaml#L58-L61
