# ADR 0026: 生徒が、レッスンに遅れそうなときにコーチへ知らせられるようにする（予約に付く別の集約・規則は domain の 1 か所）

- 状態: 提案（工場）（2027-01-01、Issue #1937、設計書 t-781 版 3・ドメインモデル版 1。番号は 0025 が使用済みなので 0026）
- 関係: ADR 0003（層）、ADR 0004（expand → 移行 → contract）、ADR 0010（次にやることはサーバーの状態から出す）、ADR 0011（コーチの画面は移るまで admin-web に残す）、ADR 0023（やりたいこと。予約に付く任意の記録の先例）、ADR 0024（次までの練習。同じ形で倣う）、`specs/contracts/api/student-app/openapi.yaml` の `notifyMyBookingLateness`・`withdrawMyBookingLateness`・`BookingLateness`・`NotifyBookingLatenessRequest`・`MyBooking.lateness` / `lateness_notifiable_from` / `lateness_notifiable_until`・`ErrorCode.lateness_not_yet_notifiable`、`specs/contracts/api/admin-web/openapi.yaml` の `CoachBooking.lateness`・`BookingLateness`、`specs/glossary.yaml` の `booking_lateness`、`specs/stories/student-notifies-lateness.yaml`・`specs/stories/coach-notices-student-lateness.yaml`、カンプ `0026-booking-lateness-comps.html`（デザイン t-782 の写し）

## 背景

電車や仕事の都合で、レッスンの開始に少し間に合わない生徒がいる。今は知らせる手段が無く、コーチは生徒が来るのか来ないのか分からないまま待つ。生徒が自分の予約から「少し遅れます」と遅れの見込みを知らせ、コーチが「通話への参加」で気づけるようにする。知らせなくても、今までどおりレッスンは受けられる。

## 決定

1. **予約に付く別の集約にする**。scheduling に `BookingLateness`（キーは `booking_id`。予約 1 件に 0 か 1 つ）と新しい表 `scheduling.booking_latenesses`（expand のみ。遅れの分と知らせた時刻だけを持ち、履歴は持たない）を足し、`Booking` とその表・応答は変えない。用語は `booking_lateness`（ja「遅れの知らせ」）。`booking_lesson_goal`（生徒がレッスンの前に書く）・`booking_practice`（コーチが残す）と向きも中身も別の概念で、型・表・契約のスキーマ・画面の部品を共有しない。
2. **規則は domain の 1 か所に置く**。誰が・いつ・どの値で知らせられるかは domain の `BookingLateness` だけが持つ。アプリは境目を数え直さず、サーバーが返す時刻と比べるだけにする（ADR 0010・0023 の決定 3）。
3. **知らせられる時間は、確定した予約の開始の 2 時間前から開始時刻まで**。確定待ち・キャンセル済み・その外の予約には段を出さない。境目は真偽ではなく時刻 2 つで返す（`MyBooking.lateness_notifiable_from`＝この時刻ちょうど以降、`lateness_notifiable_until`＝この時刻より前）。1 つの時刻にしないのは、一覧が 2 時間より前に読まれることが多く、始まりをアプリが「2 時間」で数え直すことになるため。真偽は、開いたまま境目を越えると古い値が残るので返さない。
4. **遅れの見込みは 5・10・15・20・30 分の 5 つ**。見込みで約束ではないので、枠の長さ以上でも断らない。`notified_at` を持ち、取り消したら行ごと消す（履歴・回数の集計は持たない）。
5. **操作は PUT・DELETE の 2 つ**。パスは `/bookings/{booking_id}/lateness`（`/my/bookings/...` は使わない。既存の `/bookings/{booking_id}/lesson-goal`・`/practice/done` と揃える）。`PUT`（`notifyMyBookingLateness`）は置き換え（後勝ち・冪等）で、すでに知らせていても 409 にせず `minutes` と `notified_at` を置き換える。画面には書き換えを作らず、直すときは取り消して選び直す。`DELETE`（`withdrawMyBookingLateness`）は 204 で、知らせが無くても・確定待ちでも 204（冪等）。
   - `PUT` の断る順: 401/403 → UUID でない 404 → 422（本文・`minutes`）→ 予約が無い・本人のでない 404 → 409 `invalid_booking_state`（キャンセル済み・確定待ち）→ 409 `booking_already_started`（開始時刻ちょうど以降）→ 409 `lateness_not_yet_notifiable`（2 時間前より前。新しい `ErrorCode`）。
   - `DELETE` の断る順: 401/403 → 404 → 409 `invalid_booking_state`（キャンセル済み）→ 409 `booking_already_started`。開始後は取り消せず、知らせは残る。
   - 2 時間前より前を `invalid_booking_state` に寄せないのは、画面の文を分けられないため。新しい code は生徒アプリの `ErrorCode` の写し（`models.dart`・`error_message.dart` の網羅の switch）を同じ PR で直す。
6. **コーチへは通知を送らない**。プッシュ・メール・お知らせ・境界間イベント・行動イベントは出さず（`x-analytics-events: []`）、管理画面「通話への参加」の予約の行の直下の 1 行だけで伝える。開いたままでも 1 分ごとの取り直しで新しい知らせ・取り消しが表に出る（画面は tk の続きで作る）。生徒が取り消してもコーチには知らせず、行が消えるだけ。
7. **予約・時間・料金には効かせない**。確定・キャンセル（規定・`consumes_quota`）・回数の消費・体験の判定・入室・レッスンの時間・料金・キャンセル規定のどれも、知らせの有無で変わらない。
8. **見せるのは生徒本人とその予約のコーチだけ**。`MyBooking`（生徒）と `CoachBooking`（コーチ）にだけ任意で載せ、`Booking`（本部の `listBookings`・`getBooking`、確定・キャンセルの応答も返す）・境界間イベント・行動イベントには載せない。キャンセル済みの予約の分はどの応答にも載せない。足した項目はすべて任意（required にしない。K-0010）で、契約の試験（`apps/admin-web/tests/bookingLatenessContract.test.ts`・`apps/student-app/test/api/contract_test.dart`）が、required でないことと、`Booking`・本部の一覧に `lateness` も真偽の項目も無いことを固める。
9. **coach-app へ移すときに同じ形で写す**（下の申し送り）。

## 選ばなかった案

| 案 | 選ばなかった理由 |
|---|---|
| `Booking` に列・項目を足す | 本部と確定の応答に載り、見せる人の規則（決定 8）が崩れる。キャンセル・回数・体験の壊れやすい経路に触れる（ADR 0023 決定 6 と同じ） |
| 境目を時刻 1 つ（デザインの書き方）で返す | 決定 3。画面の振る舞いは変わらない |
| 知らせられるかを真偽で返す | 開いたまま境目を越えると古い値が残る（ADR 0023 決定 3） |
| 知らせ直しを 409 にする（置き換えを許さない） | 再送・2 台で失敗が出る。後で「時間を変える」を足すとき契約が変わる |
| 2 時間前を `invalid_booking_state` に寄せる | 決定 5。画面の文を分けられない |
| 新しい 1 件取得・コーチ向けの新しい操作・プッシュ（SSE・WebSocket） | 一覧に任意の項目を足せば足り、コーチ向けは移行期間（ADR 0011）で移す量が増える。即時性は 1 分の取り直しで足りる |
| 取り消しを「取り消した」状態の行として残す | 履歴を持たない決め（決定 4）に反し、遅れの記録に育つ |

## coach-app への申し送り

admin-web のコーチ向け画面は移行期間（ADR 0011。消せるのは 2027-02-09 以降）で、coach-app には画面がまだ無い。移すときに `CoachBooking.lateness`・`BookingLateness` を同じ形で写し、「通話への参加」の予約の行の直下の「遅れの知らせ」の 1 行と、開いている間の 1 分ごとの取り直し（入力中の文を消さない・保存直後の値を古い結果で戻さない）も写す。写さないと、移した後のコーチが遅れの知らせを読めなくなる。移すチケットの材料にする。

## 弱い所

- 開いたまま開始時刻を過ぎた生徒には「取り消す」が残り、押すと 409 `booking_already_started` で断られてから消える。間に合った生徒が開始後に取り消せず、コーチの行に「遅れます」が残る（入室すれば分かる）。
- 知らせ直しで `notified_at` が進み、最初に知らせた時刻は見えない（履歴を持たない決めの帰結）。
- リスケの仕組みが入ると、同じ予約のまま日時が変わり古い知らせが残りうる。リスケの件で「日時を変えたら知らせを消す」を足す。
- 保存の直列が外れると、キャンセルと同時の知らせが残りうる（応答には出ないので害は小さい）。

## 移し方・戻し方

- 移し方: 新しい表を足す expand だけ。写すデータは無い。契約 → backend → アプリの順に入れる。足した項目はすべて任意なので、backend より先にアプリが出ても「段を出さない」に倒れる（`lateness_notifiable_from` / `until` が無い・null なら段を出さない）。
- 戻し方: アプリと backend を前の版に戻すだけでよく、表は読まれず残ってよい。表を消すのは contract で人の承認（この件では行わない）。

## 影響

- 今回（契約・文書の PR）: 両 openapi・`apps/admin-web/src/api/schema.ts`・契約の試験、生徒アプリの契約の写し（`ErrorCode`・`BookingLateness`・`MyBooking` の 3 項目・`error_message.dart`）、用語集・ストーリー 2 本・この ADR・カンプの写し。backend・画面は実装していない。
- 続き: backend・生徒アプリの画面・管理画面の 1 行と取り直しを、この契約だけを見て並べて作る。画面を足したら両アプリのキャプチャの一覧（`apps/student-app/screenshots/capture_test.dart`・`apps/admin-web/screenshots/screens.ts`）も同じ PR で直す。
