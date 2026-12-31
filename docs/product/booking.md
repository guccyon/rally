# 予約の流れとコーチの探し方

同じ主題の文書:

- guccyon/rally の docs/adr/0014-trial-usage-single-rule.md

ここには、上の文書に書かれていない点だけを書く。

## 予約と受講権

- 体験予約は 1 回限りで、月額契約の生徒は体験予約できず（#1653）、月額契約の前の生徒は体験を使った後に通常の予約をできない（#1656）。予約の一覧の各予約には今キャンセルしたら枠を使うか（cancel_consumes_quota）と無料キャンセルの境目（free_cancel_until）を載せる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/tests/it/bookings.rs#L1-L17, guccyon/rally@e989ed1:apps/backend/crates/interface/tests/it/bookings.rs#L164-L177

## 予約と受講権の応答

- 予約の作成: 2 回目の体験予約は 409 trial_already_used、体験を使った月額契約前の生徒の通常の予約は 403 live_lesson_not_entitled、受付停止中のコーチの枠は 409 coach_not_accepting_bookings。確定: 月額の生徒のビデオ通話の暦月の枠が残っていなければ 409 live_lesson_quota_exceeded。キャンセルが回数を消費するかは応答に含めず、境界間イベント BookingCancelled の consumes_quota で entitlement に渡す
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/src/scheduling_error.rs#L7-L19, guccyon/rally@e989ed1:apps/backend/crates/interface/src/bookings.rs#L127-L162

## 予約の席と二重予約

- 枠には定員（capacity）があり、未確定（pending）と確定（confirmed）の予約が席を使う。同じ生徒が同じ枠に有効な予約を 2 つ持つことはできず、生徒の体験予約の判定のため予約の作成は生徒ごとに直列にする。受付を止めたコーチの枠・満席の枠・自分が予約済みの枠は検索に出ない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/infra/src/pg_booking_repository.rs#L41-L47, guccyon/rally@e989ed1:apps/backend/crates/infra/src/pg_slot_repository.rs#L38-L39

## 予約の流れ

- 予約は作成で確定前（pending）になり、スロットは埋めず受講権も消費しない。確定で上限を確かめて confirmed にし、確定した予約が定員に達するとスロットが booked になる。体験予約は体験を使っていない生徒の初回だけで、体験を使い終えた枠のない生徒（月額前・ワンショット）は通常の予約もできない。受付を止めたコーチの枠には新しい予約を入れられないが、入っている予約の確定・キャンセルは止めない
  - 出どころ: guccyon/rally@b3a9062:apps/backend/crates/application/src/scheduling/create_booking.rs#L39-L61, guccyon/rally@b3a9062:apps/backend/crates/application/src/scheduling/confirm_booking.rs#L33-L39

## 予約の状態

- 生徒は公開中の枠を予約し（未確定）、生徒自身が確定する。確定した予約が定員に達すると枠は予約済みになり、確定済みの予約をキャンセルすると枠は公開中に戻る。本部はコーチのお休みとして期間の予約をまとめてキャンセルできる
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/domain/src/scheduling/booking.rs#L43-L88, guccyon/rally@6c72ea5:apps/backend/crates/domain/src/scheduling/booking.rs#L227-L297

## 受講権・予約

- 月額の生徒はビデオ通話に暦月の枠があり、確定時に残りが無ければ 409 live_lesson_quota_exceeded。体験は通話か動画添削のどちらか 1 回で、使い終えた未契約の生徒は通常予約が 403 live_lesson_not_entitled、動画添削が 403 video_review_not_entitled
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/interface/src/scheduling_error.rs#L7-L19, guccyon/rally@6c72ea5:apps/backend/crates/interface/src/message.rs#L26-L29

## コーチの探し方

- 生徒がコーチを探す一覧は、そのスポーツを提供するコーチを評価の平均の高い順（評価なしは最後）→表示名→ID で並べ、受付を止めているコーチは載せない。student-app はゴルフを扱わない（どのスポーツを見せるかは境界が決める）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/matching/list_coaches_for_student.rs#L1-L30

## コーチを探す一覧

- 生徒のコーチ一覧は受付停止中のコーチを出さず、評価の平均の高い順（評価なしは最後）→表示名のコードポイント順→ID 順に並べる。student-app にゴルフを見せないのは境界（interface）が決める
  - 出どころ: guccyon/rally@4eeac95:apps/backend/crates/application/src/matching/list_coaches_for_student.rs#L33-L40

## 日付の絞り込みの時間帯

- 一覧 API の from・to はスロットの開始の日付を日本時間（JST）で解釈する。保存と応答の時刻は UTC（RFC 3339 の Z）なので、UTC 15 時以降に始まる枠は翌日扱いになる。to だけ指定すると from は日本時間の今日になる
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/interface/tests/it/bookings.rs#L1909-L1990, guccyon/rally@6c72ea5:apps/backend/crates/interface/tests/it/bookings.rs#L2303-L2310

## 予約の確定待ちの警告

- 本部の予約一覧は、確定待ち（pending）のまま開始まで 24 時間を切った予約を目立たせる。24 時間はキャンセル規定の境目と同じ
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/bookingPeriod.ts#L14-L48
