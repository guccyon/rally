# 予約の流れと体験（無料の 1 回）

同じ主題の文書:

- guccyon/rally の docs/adr/0014-trial-usage-single-rule.md
- guccyon/rally の docs/adr/0014-trial-defined-by-trial-available.md

ここには、上の文書に書かれていない点だけを書く。

## 予約と受講権

- 体験予約は 1 回限りで、月額契約の生徒は体験予約できず（#1653）、月額契約の前の生徒は体験を使った後に通常の予約をできない（#1656）。予約の一覧の各予約には今キャンセルしたら枠を使うか（cancel_consumes_quota）と無料キャンセルの境目（free_cancel_until）を載せる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/tests/it/bookings.rs#L1-L17, guccyon/rally@e989ed1:apps/backend/crates/interface/tests/it/bookings.rs#L164-L177

## 予約の確定待ちの警告

- 本部の予約一覧は、確定待ち（pending）のまま開始まで 24 時間を切った予約を目立たせる。24 時間はキャンセル規定の境目と同じ
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/bookingPeriod.ts#L14-L48

## 体験予約の可否

- 体験予約ができるのは、キャンセルされていない予約が無く、受けたレッスン（完了の記録）も無い生徒（サーバーの判定。テストの模擬はこの規則を写している）
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/test/support/fake_student_api.dart#L82-L88

## 予約と受講権の応答

- 予約の作成: 2 回目の体験予約は 409 trial_already_used、体験を使った月額契約前の生徒の通常の予約は 403 live_lesson_not_entitled、受付停止中のコーチの枠は 409 coach_not_accepting_bookings。確定: 月額の生徒のビデオ通話の暦月の枠が残っていなければ 409 live_lesson_quota_exceeded。キャンセルが回数を消費するかは応答に含めず、境界間イベント BookingCancelled の consumes_quota で entitlement に渡す
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/src/scheduling_error.rs#L7-L19, guccyon/rally@e989ed1:apps/backend/crates/interface/src/bookings.rs#L127-L162

## 体験予約

- 体験予約は初回だけで、完了したレッスン・送った動画（添削待ちを含む）・月額の受講権のどれかがあれば使用済み。体験を使った月額契約の前の生徒（とワンショット）は通常のビデオ通話の予約もできない（LiveLessonNotEntitled）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/scheduling/create_booking.rs#L38-L62

## 予約の席と二重予約

- 枠には定員（capacity）があり、未確定（pending）と確定（confirmed）の予約が席を使う。同じ生徒が同じ枠に有効な予約を 2 つ持つことはできず、生徒の体験予約の判定のため予約の作成は生徒ごとに直列にする。受付を止めたコーチの枠・満席の枠・自分が予約済みの枠は検索に出ない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/infra/src/pg_booking_repository.rs#L41-L47, guccyon/rally@e989ed1:apps/backend/crates/infra/src/pg_slot_repository.rs#L38-L39

## コーチの探し方

- 生徒がコーチを探す一覧は、そのスポーツを提供するコーチを評価の平均の高い順（評価なしは最後）→表示名→ID で並べ、受付を止めているコーチは載せない。student-app はゴルフを扱わない（どのスポーツを見せるかは境界が決める）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/matching/list_coaches_for_student.rs#L1-L30

## 予約の確定待ちと枠

- 確定待ちの体験予約は確定するまでスロットを押さえたままで、ほかのスロットで体験予約を取り直せない。確定待ちのキャンセルはキャンセル規定で回数を使わない。確定待ちに期限を設けてサーバーが自動解放する決まりは今は無い（open_questions の 3 で未決）
  - 出どころ: guccyon/rally@e989ed1:specs/ux/issue-1436.yaml#L161-L167, guccyon/rally@e989ed1:specs/ux/issue-1436.yaml#L350-L355, guccyon/rally@e989ed1:specs/ux/issue-1436.yaml#L748-L749

## 予約の流れ

- 予約は作成で確定前（pending）になり、スロットは埋めず受講権も消費しない。確定で上限を確かめて confirmed にし、確定した予約が定員に達するとスロットが booked になる。体験予約は体験を使っていない生徒の初回だけで、体験を使い終えた枠のない生徒（月額前・ワンショット）は通常の予約もできない。受付を止めたコーチの枠には新しい予約を入れられないが、入っている予約の確定・キャンセルは止めない
  - 出どころ: guccyon/rally@b3a9062:apps/backend/crates/application/src/scheduling/create_booking.rs#L39-L61, guccyon/rally@b3a9062:apps/backend/crates/application/src/scheduling/confirm_booking.rs#L33-L39

## 体験（無料の 1 回）

- 体験は月額契約の前に無料で受けられる、ビデオ通話か動画の添削のどちらか 1 回。月額契約・キャンセルされていない予約・完了したレッスン・送った動画のどれかがあれば体験予約はできない。添削は月額なら常に、未契約なら完了したレッスンも送った動画もないときだけ 1 本。未受講の体験予約を持つ生徒が動画を送ると、その予約は生徒のキャンセルとして解放される
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0014-trial-usage-single-rule.md#L8-L22
