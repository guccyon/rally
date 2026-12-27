# 通知の受け取り設定とレッスンのリマインド

同じ主題の文書:

- guccyon/rally の docs/adr/0013-lesson-reminder-once-per-booking-timing-recipient.md

ここには、上の文書に書かれていない点だけを書く。

## レッスンのリマインド

- 同期レッスンの確定予約には、開始の前日と 1 時間前に生徒と担当コーチへリマインドを作る（作る時点で確定のままのときだけ、同じ予約・時点・宛先に 1 回、生徒の lesson_reminder 設定が false ならその生徒には作らない）。キャンセルされた予約は対象から外す
  - 出どころ: guccyon/rally@e989ed1:specs/contracts/events/asyncapi.yaml#L14-L22, guccyon/rally@e989ed1:specs/contracts/events/asyncapi.yaml#L36-L38
- 確定したビデオ通話の予約に、開始の前日（24 時間前〜1 時間前）と 1 時間前の 2 回、生徒とコーチにリマインドを作る。生徒は受け取り設定 lesson_reminder が false なら作らない（後で true に戻しても作り直さない）。コーチには常に作る。プッシュに失敗しても送り直さない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0013-lesson-reminder-once-per-booking-timing-recipient.md#L16-L40
- 確定したビデオ通話の予約に、開始 24 時間前〜1 時間前の手前（前日）と開始 1 時間前〜開始（1 時間前）にリマインドを生徒と担当コーチへ送る。生徒は lesson_reminder 設定で止められ、コーチは常に受け取る。過ぎた窓や止めていた間のものは後から作らない
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0013-lesson-reminder-once-per-booking-timing-recipient.md#L8-L21
- 確定したビデオ通話の予約について、開始の前日（24 時間前〜1 時間前の手前）と 1 時間前（1 時間前〜開始の手前）に生徒と担当コーチへリマインドを届ける。窓を過ぎたものは作らない（1 時間前に確定した予約に前日のリマインドは無い）。生徒は受け取り設定 lesson_reminder を切ればお知らせ自体も作られず、後で戻しても作り直さない。コーチには設定がなく常に届く
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0013-lesson-reminder-once-per-booking-timing-recipient.md#L7-L22

## 通知・リマインド

- ビデオ通話の確定した予約には、開始の前日と 1 時間前に生徒と担当コーチへリマインド（lesson_reminder）を作る。作る時点で確定のままのときだけ、同じ予約・時点・宛先に 1 回、生徒の受け取り設定が false ならその生徒には作らない。キャンセルされた予約は対象から外す
  - 出どころ: guccyon/rally@6c72ea5:specs/contracts/events/asyncapi.yaml#L14-L22, guccyon/rally@6c72ea5:specs/contracts/events/asyncapi.yaml#L36-L38

## 通知とリマインド

- 通知の受け取り設定のオフが止めるのはプッシュ通知だけで、お知らせ（一覧の記録）は残す。例外はレッスンのリマインド（前日と開始 1 時間前）で、生徒がオフならお知らせも作らない（#1463）
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L111-L129

## 通知の受け取り設定

- 受け取り設定でオフにした種類はプッシュ通知だけ止まり、お知らせには残る。例外としてレッスンのリマインド（前日と 1 時間前）は生徒がオフならお知らせも作らず、コーチには設定によらず作る
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/domain/src/notification/mod.rs#L3-L20
