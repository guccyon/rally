# 動画添削とチャット

同じ主題の文書:

- guccyon/rally の docs/adr/0007-messaging-minimal.md
- guccyon/rally の docs/adr/0014-trial-usage-single-rule.md

ここには、上の文書に書かれていない点だけを書く。

## 動画添削の受講権

- 月額契約の前の生徒は体験（ビデオ通話か動画添削のどちらか 1 回）を使い終えると動画の添削を依頼できず 403 video_review_not_entitled。月額契約の生徒は送り放題
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/src/message.rs#L26-L29

## 動画添削の受付

- 月額の生徒は動画添削を回数無制限で依頼できる。月額契約の前の生徒は完了したレッスンも送った動画も無いときだけ体験として 1 本送れ、そのとき未受講の体験予約は生徒のキャンセルとして解放される（体験は通話か動画添削のどちらか 1 回）。ゴルフはワンショット決済が確定した動画だけ添削に着手できる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/async_lesson/submit_video.rs#L81-L87, guccyon/rally@e989ed1:apps/backend/crates/application/src/entitlement/entitlement_video_review_gate.rs#L15-L22

## 受講権の規則（組み立ての説明より）

- 月額契約の生徒はチャット・動画の添削依頼が送り放題、月額契約の前は動画の添削は体験として 1 本だけ（使い終えたら 403 video_review_not_entitled）。体験で動画を受け付けると未受講の体験予約は解放される。ゴルフの添削の返却は通さない。ビデオ通話は契約プランの暦月の回数が上限
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/server/src/lib.rs#L90-L104, guccyon/rally@e989ed1:apps/backend/crates/server/tests/it/walking_skeleton.rs#L9-L10

## 非同期レッスン（動画添削）

- 事業主は動画添削をコアで競合との優位性と位置づける。動画はチャットのメッセージでなく添削依頼の形で上げさせ、添削の回数を管理する。結果はチャットにインラインで出し、やり取りの履歴を大事にする
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0009-subdomain-types.md#L20-L30

## チャット

- 生徒と担当コーチのチャットのスレッドは生徒とコーチの組に 1 つで、予約の確定で開く。Gen1 はマッチングが無いので確定した予約のコーチを担当コーチとみなす。月額の生徒の送信は回数を消費しない
  - 出どころ: guccyon/rally@e989ed1:specs/contracts/events/asyncapi.yaml#L15-L18, guccyon/rally@e989ed1:specs/analytics/events.yaml#L110-L117
- チャットは月額の生徒だけが送れる送り放題（月額前・ワンショットの生徒は 403）。コーチは生徒の契約に関わらず送れる。スレッドは予約の確定で生徒と担当コーチに 1 つ開き、キャンセルしても閉じない。本部は返信のないスレッドを件数と時間だけで見て中身は読まない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0007-messaging-minimal.md#L8-L36

## チャットの権利

- 生徒がチャット（本文・スタンプ）を送れるのは月額の受講権がある間だけ（送り放題・回数を消費しない）。受講権のない生徒・ワンショットの生徒は 403 chat_not_entitled。コーチの送信は生徒の契約に左右されない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0007-messaging-minimal.md#L8-L8, guccyon/rally@e989ed1:apps/backend/crates/application/src/messaging/chat_gate.rs#L1-L18

## 本部の返信のないスレッド

- 本部の返信のないスレッドの一覧は、コーチの最後の発言のあとの最初の生徒の発言から経過を数える（生徒が催促しても経過はリセットしない。2026-11-02 の人の判断）。既定 24 時間・1〜168 時間。本部は本文を読まない
  - 出どころ: guccyon/rally@b3a9062:docs/adr/0007-messaging-minimal.md#L44-L50

## チャットのメッセージ

- チャットのメッセージは種類（文・動画の添削の依頼・添削の返却・スタンプ）を持ち、送り手は生徒・コーチ・システムの 3 つ。スタンプは決まった 8 種類（thanks・good・got_it・lets_go・nice_shot・tired・question・ok）で、送るときは本文かスタンプのどちらかが要る（API が 422 で守る）
  - 出どころ: guccyon/rally@154445e:apps/admin-web/tests/messageSchema.test.ts#L14-L35
