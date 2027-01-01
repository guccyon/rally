# 契約の種類（月額・ワンショット）と動画添削

同じ主題の文書:

- guccyon/rally の docs/adr/0014-trial-usage-single-rule.md

ここには、上の文書に書かれていない点だけを書く。

## 契約種別とスポーツ

- 月額契約はゴルフ以外のスポーツ、ワンショット契約はゴルフだけで結べる。月額は動画とチャットが送り放題、ワンショットは残りの動画添削回数を持つ（Gen1 では型だけ）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/entitlement.rs#L8-L66

## 月額契約

- Gen1 の月額契約の開始は決済（billing）を扱わず、決済手段もプランの料金も受け取らない。プランの指定を省くと standard。開始と同時に今の暦月の未使用の通話枠ができる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/entitlement/start_subscription.rs#L19-L30

## 事業の形と課金

- Rally は生徒とコーチをつなぐ C2C のオンラインレッスン。月額（ゴルフ以外）は動画とチャットが送り放題でビデオ通話だけ暦月の上限（standard 2 回・plus 4 回）。ワンショット（動画添削 1 回ごとの都度課金）はゴルフだけで、ゴルフは別アプリ・別ブランドにする想定（2026-10-29 オーナー）
  - 出どころ: guccyon/rally@e989ed1:specs/product-context.md#L5-L18, guccyon/rally@e989ed1:specs/product-context.md#L28-L34

## 契約の種別

- 月額契約はゴルフ以外のスポーツ（standard/plus）、ワンショットはゴルフだけで、ゴルフの添削はワンショット決済が確定した動画だけ返せる
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0004-schema-expand-contract.md#L77-L94

## 課金の種類とスポーツ

- 契約種別は月額（ゴルフ以外。動画とチャットは送り放題、ビデオ通話は契約プランの暦月上限まで：standard 2 回・plus 4 回）とワンショット（ゴルフだけ。動画添削 1 回ごとの都度課金で、決済が確定した動画だけ添削に着手できる）の 2 つ
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/domain/src/entitlement/contract_type.rs#L5-L60, guccyon/rally@6c72ea5:docs/adr/0005-live-lesson-quota-consumption.md#L14-L14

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

## ゴルフ（ワンショット）の動画添削

- Gen1 ではワンショット（ゴルフ）の決済（billing）が未実装なので、EntitlementReviewGate はゴルフの動画の添削の着手（返却が着手を兼ねる）を常に断る。月額（ゴルフ以外）は常に通す
  - 出どころ: guccyon/rally@4eeac95:apps/backend/crates/application/src/entitlement/entitlement_review_gate.rs#L5-L10, guccyon/rally@4eeac95:apps/backend/crates/application/src/async_lesson/review_gate.rs#L7-L12

## 非同期レッスン（動画添削）

- 事業主は動画添削をコアで競合との優位性と位置づける。動画はチャットのメッセージでなく添削依頼の形で上げさせ、添削の回数を管理する。結果はチャットにインラインで出し、やり取りの履歴を大事にする
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0009-subdomain-types.md#L20-L30
