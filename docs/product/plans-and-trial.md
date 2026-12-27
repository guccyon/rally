# 契約の種類と無料の体験・動画添削を受けられる条件

同じ主題の文書:

- guccyon/rally の docs/adr/0014-trial-usage-single-rule.md
- guccyon/rally の docs/adr/0014-trial-defined-by-trial-available.md

ここには、上の文書に書かれていない点だけを書く。

## 契約種別とスポーツ

- 月額契約はゴルフ以外のスポーツ、ワンショット契約はゴルフだけで結べる。月額は動画とチャットが送り放題、ワンショットは残りの動画添削回数を持つ（Gen1 では型だけ）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/entitlement.rs#L8-L66

## 契約の種別

- 月額契約はゴルフ以外のスポーツ（standard/plus）、ワンショットはゴルフだけで、ゴルフの添削はワンショット決済が確定した動画だけ返せる
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0004-schema-expand-contract.md#L77-L94

## 課金の種類とスポーツ

- 契約種別は月額（ゴルフ以外。動画とチャットは送り放題、ビデオ通話は契約プランの暦月上限まで：standard 2 回・plus 4 回）とワンショット（ゴルフだけ。動画添削 1 回ごとの都度課金で、決済が確定した動画だけ添削に着手できる）の 2 つ
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/domain/src/entitlement/contract_type.rs#L5-L60, guccyon/rally@6c72ea5:docs/adr/0005-live-lesson-quota-consumption.md#L14-L14

## 月額契約

- Gen1 の月額契約の開始は決済（billing）を扱わず、決済手段もプランの料金も受け取らない。プランの指定を省くと standard。開始と同時に今の暦月の未使用の通話枠ができる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/entitlement/start_subscription.rs#L19-L30

## 体験予約の可否

- 体験予約ができるのは、キャンセルされていない予約が無く、受けたレッスン（完了の記録）も無い生徒（サーバーの判定。テストの模擬はこの規則を写している）
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/test/support/fake_student_api.dart#L82-L88

## 体験予約

- 体験予約は初回だけで、完了したレッスン・送った動画（添削待ちを含む）・月額の受講権のどれかがあれば使用済み。体験を使った月額契約の前の生徒（とワンショット）は通常のビデオ通話の予約もできない（LiveLessonNotEntitled）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/scheduling/create_booking.rs#L38-L62

## 体験（無料の 1 回）

- 体験は月額契約の前に無料で受けられる、ビデオ通話か動画の添削のどちらか 1 回。月額契約・キャンセルされていない予約・完了したレッスン・送った動画のどれかがあれば体験予約はできない。添削は月額なら常に、未契約なら完了したレッスンも送った動画もないときだけ 1 本。未受講の体験予約を持つ生徒が動画を送ると、その予約は生徒のキャンセルとして解放される
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0014-trial-usage-single-rule.md#L8-L22

## 体験（トライアル）

- 生徒は月額契約の前に、通話か動画添削のどちらか 1 回を無料で体験できる。月額の受講権・キャンセルされていない予約・完了したレッスン・送った動画のどれかがあれば体験は使えない
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/domain/src/entitlement/trial_usage.rs#L1-L50

## 動画添削の受講権

- 月額契約の前の生徒は体験（ビデオ通話か動画添削のどちらか 1 回）を使い終えると動画の添削を依頼できず 403 video_review_not_entitled。月額契約の生徒は送り放題
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/src/message.rs#L26-L29

## 動画添削の受付

- 月額の生徒は動画添削を回数無制限で依頼できる。月額契約の前の生徒は完了したレッスンも送った動画も無いときだけ体験として 1 本送れ、そのとき未受講の体験予約は生徒のキャンセルとして解放される（体験は通話か動画添削のどちらか 1 回）。ゴルフはワンショット決済が確定した動画だけ添削に着手できる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/async_lesson/submit_video.rs#L81-L87, guccyon/rally@e989ed1:apps/backend/crates/application/src/entitlement/entitlement_video_review_gate.rs#L15-L22

## 受講権の規則（組み立ての説明より）

- 月額契約の生徒はチャット・動画の添削依頼が送り放題、月額契約の前は動画の添削は体験として 1 本だけ（使い終えたら 403 video_review_not_entitled）。体験で動画を受け付けると未受講の体験予約は解放される。ゴルフの添削の返却は通さない。ビデオ通話は契約プランの暦月の回数が上限
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/server/src/lib.rs#L90-L104, guccyon/rally@e989ed1:apps/backend/crates/server/tests/it/walking_skeleton.rs#L9-L10

## 受講権・予約

- 月額の生徒はビデオ通話に暦月の枠があり、確定時に残りが無ければ 409 live_lesson_quota_exceeded。体験は通話か動画添削のどちらか 1 回で、使い終えた未契約の生徒は通常予約が 403 live_lesson_not_entitled、動画添削が 403 video_review_not_entitled
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/interface/src/scheduling_error.rs#L7-L19, guccyon/rally@6c72ea5:apps/backend/crates/interface/src/message.rs#L26-L29
