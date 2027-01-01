# ADR 0024: コーチがレッスンのあとに「次までの練習」を残し、生徒が「やった」を記録できるようにする（予約に付く別の集約・規則は domain の 1 か所）

- 状態: 提案（工場）（2027-01-01、Issue #1931、設計書 t-746 版 2・ドメインモデル版 2）
- 関係: ADR 0003（層）、ADR 0004（expand → 移行 → contract）、ADR 0010（次にやることはサーバーの状態から出す）、ADR 0011（コーチの画面は移るまで admin-web に残す）、ADR 0020（生徒のメモ。`coach_student_note` と混ぜない）、ADR 0023（やりたいこと。向きを逆にして倣う）、`specs/contracts/api/admin-web/openapi.yaml` の `saveMyCoachBookingPractice`・`CoachBooking.practice` / `practice_editable_from` / `previous_practice`・`BookingPractice`・`PreviousBookingPractice`、`specs/contracts/api/student-app/openapi.yaml` の `markMyBookingPracticeDone`・`unmarkMyBookingPracticeDone`・`MyBooking.practice` / `previous_practice`、`specs/glossary.yaml` の `booking_practice`、`specs/stories/coach-leaves-practice-after-lesson.yaml`・`specs/stories/student-marks-practice-done.yaml`

## 背景

レッスンは短く、次のレッスンまでの間に生徒が何をやるかは、口で伝えただけだと忘れられやすい。コーチも次の回で「前に何を頼んだか」を思い出すところから始めることになる。コーチがレッスンのあとに練習を残し、生徒が読んでやったら印を付け、コーチが次の回の前に前回の練習とやったかを読めるようにする。残さなくても記録しなくても、予約・入室・レッスンは今までどおり進む。

## 決定

1. **予約に付く別の集約にする**。scheduling に `BookingPractice`（キーは `booking_id`。予約 1 件に 0 か 1 つ）と新しい表 `scheduling.booking_practices`（expand のみ。本文・作った時刻・直した時刻・`done_at` を同じ行に 1 つ持ち、履歴は持たない）を足し、`Booking` は変えない。用語は `booking_practice`（ja「次までの練習」）。「メモ」「一言」の語は使わない。`booking_lesson_goal`（生徒が前に書く）・`coach_student_note`（生徒単位でコーチだけが読む）・#1883 のコーチのひとことと別の概念で、型・表・契約のスキーマ・画面の部品を共有しない（#1883 をどうするかはこの件の範囲の外で、どちらの案になっても壊れない）。
2. **規則は domain の 1 か所に置く**。「練習を残せる予約」は `BookingPractice::editable_from` / `is_writable`（キャンセル済みでなく開始時刻ちょうど以降）、「前回の回」「前回の練習を出す次の回」は `PreviousPracticeLessons::pick` だけが決める。生徒の `listMyBookings` とコーチの `listMyCoachBookings` は同じ `pick` を通り、アプリは数え直さない（ADR 0010。体験の判定で入口ごとに数え直して食い違い続けた経緯と同じ理由）。
3. **前回の回の決め方**。次の回 = 同じ生徒・同じコーチの、キャンセル済みでなく開始前の予約のうち開始の一番早い 1 件。前回の回 = 同じ生徒・同じコーチの、キャンセル済みでなく開始時刻を過ぎた予約のうち、次の回より前で一番遅い 1 件。
   - **キャンセル済みの回は、開始の前後を問わず前回の回の候補に入れない**。開始後にキャンセルされた回を挟んでも、その前のキャンセル済みでない回が前回の回になる（その回に練習が無ければ何も出さない。キャンセルされた回に残っていた練習は代わりにも出さない）。
   - 前回の回に練習が無ければ何も出さず、それより前の回の練習にはさかのぼらない（古い練習を今の練習と読み違えさせないため）。間にほかのコーチの回を挟んでも同じコーチの直前の回だけを見て、ほかのコーチの練習は見えない。
   - コーチの一覧は期間（`from`・`to`）で絞っても、前回の回が期間の外にあれば返す（`previous_practice` は絞る前の全予約から決める）。
4. **残せるかは真偽でなく時刻 1 つで返す**。`CoachBooking.practice_editable_from`（date-time または null。キャンセル済みは null）を返し、クライアントは補正済みの時計と比べるだけで数え直さない。真偽の項目は、一覧を読んだ後に画面を開いたまま開始時刻を過ぎると古い値が残るので作らない（ADR 0023 決定 3 と同じ）。生徒の「やった」の記録には時刻の条件が無いので、生徒側には境目の項目を返さない。
5. **保存・記録の操作**。コーチは `PUT /coaches/me/bookings/{booking_id}/practice`（`saveMyCoachBookingPractice`）の 1 つで、無ければ作り、あれば本文と `updated_at` だけを置き換える（`done_at` は保つ。後勝ちで版による排他は入れない）。生徒は `PUT`・`DELETE /bookings/{booking_id}/practice/done`（`markMyBookingPracticeDone`・`unmarkMyBookingPracticeDone`）で、どちらも冪等（すでに記録済みの PUT は `done_at` を変えず、すでに「まだ」の DELETE は何も変えず、200）。トグル 1 操作にしないのは、2 か所・2 台から押して打ち消し合わないため。記録の宛先は、次の回のカードからでも `previous_practice.booking_id`（練習が付いた予約）。断る順は 401/403 → UUID でない 404 → 422（保存のみ）→ 予約の 404 → 409（`invalid_booking_state`、保存は続けて `slot_not_started`、記録は最後に練習が無い 404）。新しい `ErrorCode` は足さない。
6. **消せない・直せる・記録は残る**。残した練習は消せず（直すだけ）、生徒が記録したあとにコーチが直しても `done_at` は残る。残す・記録するかは任意で、有無は予約・確定・キャンセル規定・回数の消費・体験の判定・入室・通話・レッスンの完了のどれにも効かせない。知らせ（通知・メール）と行動イベント・境界間イベントは足さない（`x-analytics-events: []`）。
7. **本部には見せない**。`CoachBooking`（コーチ）と `MyBooking`（生徒）にだけ任意の項目で足し、`Booking`（本部の `listBookings`・`getBooking`、確定・キャンセルの応答も返す）には足さない。読めるのは予約した生徒本人とそのスロットのコーチだけ。キャンセル済みの予約の分は記録は残すが、どの応答にも載せない。契約の試験（admin-web・student-app）が、新しい項目が required でないことと、本部の `Booking` に載らないことを固める。
8. **coach-app へ移すときに同じ形で写す**。admin-web のコーチ向け操作・画面は移行期間（ADR 0011。消せるのは 2027-02-09 以降）で、coach-app には画面がまだ無い。移すときに `saveMyCoachBookingPractice`・`CoachBooking.practice` / `practice_editable_from` / `previous_practice` を同じ操作・同じ形で写し、「練習を残す」「練習を直す」と前回の練習の段も写さないと、移した後のコーチが練習を残せず、読めなくなる。移すチケットの材料にする。

## 選ばなかった案

| 案 | 選ばなかった理由 |
|---|---|
| `Booking` に列を足す | 本部や確定・キャンセルの応答にも載り、見せる人の規則（決定 7）が崩れる。予約の更新とコーチの書き込みが競合する |
| 完了したレッスン（`lesson_completion`）に付ける | 通話の不具合・本部が終わらせた通話では完了が無く、開始時刻を過ぎてから残せる規則を満たせない |
| 生徒単位（`coach_student_note` と同じ置き場） | 回ごとの練習と「やった」が区別できない |
| 一覧で真偽 `can_write_practice` を返す | 決定 4 |
| 前回の練習をアプリで計算する | 2 アプリ・2 一覧で規則が散り、食い違いが起きる（決定 2） |
| 生徒の記録を次の回の ID で受け、サーバーが前回を引き直す | 一覧を読んだ後に回がずれると別の練習に印が付く（決定 5） |
| トグル 1 操作 | 決定 5 |
| 練習用の 1 件取得の API | 段だけの読み込み中・失敗が生まれ、一覧と一緒に読む画面の決めと合わない |
| 「やりたいこと」の部品・スキーマを共有して向きの引数を足す | 書く人・時間帯・印の有無が違い、片方を直すともう片方が変わる |

## 弱い所

- 確定待ちのまま開始時刻を過ぎた予約も「前回の回」に数える（確定待ちを自動で片付ける規則が domain に無い）。確定しないまま放置した回の直後だけ、その前の本当の回の練習が出ないことがある。変えるなら `BookingPractice::editable_from` の中身 1 か所で済む。
- 開始後にキャンセルされた回を飛ばすと、前回の練習が 2 回前の回のものになることがある（画面は「（10/28（水）のレッスンから）」と回の日付を出す）。
- 2 台で直すと先の文が黙って消える（後勝ち）。直したあとも「やった」は残るので、生徒が直った文を読まずに「やった」のままになりうる（`updated_at` を持つので、後で「直しました」を出しても保存の形は変わらない）。
- コーチの一覧は期間で絞るときも全予約を読む。困ったら「各生徒の期間の頭より前の直近 1 件」を引く読みに替える（規則の関数は変えない）。

## 移し方・戻し方

- 移し方: 新しい表を足す expand だけ。写すデータは無い。契約 → backend → アプリの順に入れる。足した項目はすべて任意なので、backend より先にアプリが出ても「練習なし・書けない」に倒れる（`practice_editable_from` が無い・null なら「練習を残す」を出さず、`practice` が無ければ段を出さない）。
- 戻し方: アプリと backend を前の版に戻すだけでよく、表は読まれず残ってよい。表を消すのは contract で人の承認（この件では行わない）。戻しにくいのは表の形（`done_at` を同じ行に 1 つ）と、`PreviousBookingPractice` に前回の回の `booking_id` を含めること（記録の宛先を固定するため）。

## 影響

- 今回（契約・文書の PR）: 両 openapi・`apps/admin-web/src/api/schema.ts`・契約の試験、用語集・ストーリー 2 本・この ADR。backend・画面は実装していない。
- 続き: backend は tk-148（domain・保存・表）・tk-149（API と一覧）、画面は tk-150（admin-web）・tk-151（student-app）。画面を足したら両アプリのキャプチャの一覧（`apps/student-app/screenshots/capture_test.dart`・`apps/admin-web/screenshots/screens.ts`）も同じ PR で直す。
