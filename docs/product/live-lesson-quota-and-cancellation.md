# ビデオ通話の月の回数とキャンセル規定

同じ主題の文書:

- guccyon/rally の docs/adr/0005-live-lesson-quota-consumption.md
- guccyon/rally の docs/adr/0002-gen1-open-questions.md

ここには、上の文書に書かれていない点だけを書く。

## ビデオ通話の暦月の上限

- 月額契約の生徒のビデオ通話は暦月ごとに standard 2 回・plus 4 回まで（既定は standard）。月をまたぐと 0 から数え、同じ予約で 2 回は数えない。ワンショット（ゴルフ）には暦月の回数の制約がない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/subscription_plan.rs#L1-L25, guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/live_lesson_quota.rs#L6-L77, guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/entitlement.rs#L74-L82

## ビデオ通話の月の回数

- 月額の生徒のビデオ通話の上限は契約プランで決まる（standard 月 2 回・plus 月 4 回）。開始 24 時間前以降のキャンセルは回数を消費し、それより前のキャンセルは確定で使った回数が戻る。月をまたいだ戻しは行わない。受講権の無い間に取った無料の体験予約のキャンセルはいつでも回数を消費しない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0005-live-lesson-quota-consumption.md#L9-L32, guccyon/rally@e989ed1:apps/backend/crates/application/src/entitlement/live_lesson_quota_subscriber.rs#L11-L20

## ビデオ通話の回数

- 月額の生徒のビデオ通話は暦月の回数に上限がある（standard 2 回・plus 4 回）。上限を超える予約は確定の時点で 409 live_lesson_quota_exceeded。開始 24 時間前以降のキャンセルは回数を消費し、それより前なら戻る。月額契約の前の無料の体験予約のキャンセルはいつでも消費しない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0005-live-lesson-quota-consumption.md#L14-L25

## ビデオ通話の暦月の回数

- 月額の生徒のビデオ通話は暦月に standard 2 回・plus 4 回まで。暦月は日本時間（UTC+9）で区切り、どの月の枠かはレッスンの開始日ではなく確定・キャンセルの出来事の時刻で決まる。上限を超える予約は作成（pending）では止めず確定で 409 live_lesson_quota_exceeded。開始 24 時間前以降のキャンセルは回数を消費し、無料の体験予約のキャンセルはいつでも消費しない
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0005-live-lesson-quota-consumption.md#L14-L25

## ビデオ通話の暦月の枠

- 月額の生徒のビデオ通話は暦月にプランの live_lessons_per_month 回まで（standard 2・plus 4）。暦月は日本時間で区切り、どの月の枠かはレッスン開始時刻ではなく確定・キャンセルの出来事の時刻で決める。開始 24 時間前以降のキャンセルは回数を消費する。受講権のない生徒・ワンショット・体験予約のキャンセルは消費しない。上限超えは予約の作成ではなく確定で 409 live_lesson_quota_exceeded
  - 出どころ: guccyon/rally@b3a9062:docs/adr/0005-live-lesson-quota-consumption.md#L12-L31

## キャンセル規定

- 生徒によるキャンセルは開始 24 時間前ちょうど以降（開始後を含む）なら月の回数を消費する。月額の枠を持たない生徒・体験予約・本部によるキャンセル（コーチのお休み）は、いつでも消費しない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/domain/src/scheduling/cancellation_policy.rs#L5-L58
- 月額の生徒が予約開始の 24 時間前ちょうど以降（開始後を含む）にキャンセルするとビデオ通話の回数を 1 回消費する。本部によるキャンセル（コーチのお休み）と体験予約、受講権のない生徒は消費しない
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/domain/src/scheduling/cancellation_policy.rs#L5-L50

## 予約のキャンセル規定

- 確定した予約を開始の 24 時間前より後にキャンセルすると、ビデオ通話の暦月の枠を 1 回使う。ただし枠を使うのは月額契約の受講権を持つ生徒だけで、未契約の生徒（体験予約など）は遅いキャンセルでも使わない（#1605 の QA で直った）。未確定の予約のキャンセルは枠を開けたまま。使ったかは応答に含めず、境目は予約の一覧に cancel_consumes_quota・free_cancel_until として事前に示す。二重キャンセルは 409、他人・存在しない予約は 404
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/interface/tests/it/bookings.rs#L1139-L1196, guccyon/rally@6c72ea5:apps/backend/crates/interface/tests/it/bookings.rs#L1236-L1330, guccyon/rally@6c72ea5:apps/backend/crates/interface/tests/it/bookings.rs#L1500-L1600, guccyon/rally@338b35e

## キャンセル

- 予約のキャンセルは生徒によるものと本部によるもの（コーチのお休み）がある。回数（暦月のビデオ通話の枠）を消費するかはキャンセル規定で scheduling が判定し、消費は entitlement が行う。本部のキャンセルは予約した生徒に通知する。hours_before_start は時間単位の切り捨てで開始後のキャンセルは負
  - 出どころ: guccyon/rally@a73092b:apps/backend/crates/application/src/domain_event.rs#L23-L48, guccyon/rally@a73092b:apps/backend/crates/application/src/analytics.rs#L228-L238

## キャンセルの記録

- booking.cancelled の hours_before_start は、キャンセルした時刻から開始時刻までを時間単位で切り捨てた値で、開始後のキャンセルは負になる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/analytics.rs#L64-L72
