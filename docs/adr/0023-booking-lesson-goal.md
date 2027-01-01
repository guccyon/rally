# ADR 0023: 生徒が予約したレッスンの前に「やりたいこと」を書き、コーチが読めるようにする（予約に付く別の集約・書ける境目は時刻 1 つで返す）

- 状態: 提案（工場）（2026-12-31、Issue #1920、設計書 t-692 版 2・ドメインモデル版 2）
- 関係: ADR 0003（層）、ADR 0004（expand → 移行 → contract）、ADR 0010（次にやることはサーバーの状態から出す）、ADR 0011（コーチの画面は移るまで admin-web に残す）、ADR 0019（キャンセルの理由。`booking_cancel_reason_note` と混ぜない）、ADR 0020（生徒のメモ。`coach_student_note` と混ぜない）、`specs/contracts/api/student-app/openapi.yaml` の `saveMyBookingLessonGoal`・`MyBooking.lesson_goal`・`MyBooking.lesson_goal_editable_until`、`specs/contracts/api/admin-web/openapi.yaml` の `CoachBooking.lesson_goal`、`specs/glossary.yaml` の `booking_lesson_goal`、`specs/stories/student-writes-lesson-goal-before-lesson.yaml`・`specs/stories/coach-reads-lesson-goal-before-lesson.yaml`
- 画面の見本: 承認済みのカンプはあるが、この PR（契約・文書の PR）には写さない（画面を作る tk-144・tk-145 が写す）。S3（admin-web の「通話への参加」の表）のカンプは、表の見た目を `data_table` で描いた**近似**で、表の見た目（文字の大きさ・セルの余白・線・「通話中」の太字）は今の `BookingTable` のまま変えない。変えるのは各予約の行の下の段だけ（設計書 §7）

## 背景

レッスンは短い。最初の数分は、生徒が何をやりたいか・何に困っているかをコーチが聞くのに使われ、生徒は言いたいことを忘れることもある。予約したレッスンの前に、生徒が「やりたいこと」を書いておき、コーチが入室の前に読んで準備できるようにする。書かなくても今までどおり予約・レッスンができる。

## 決定

1. **予約に付く別の集約にする**。scheduling に `BookingLessonGoal`（キーは `booking_id`。予約 1 件に 0 か 1 つ）と新しい表 `scheduling.booking_lesson_goals`（expand のみ）を足し、`Booking` は変えない。用語は `booking_lesson_goal`（ja「やりたいこと」・context scheduling）。「メモ」「一言」の語は、`coach_student_note`・`booking_cancel_reason_note`・コーチのひとこと（#1883）と混ざるので、この概念には使わない（画面・コード・契約とも）。
2. **不変条件**（ドメインモデル §3.3）
   - I-1: 予約 1 件に高々 1 つ。2 回目の保存は前の本文を置き換える（履歴を残さない）
   - I-2: 書く・直すのは予約した生徒本人だけ。本人の予約でない・予約が無いときは 404（予約の有無を明かさない）
   - I-3: 本文は前後の空白を除いて 1〜300 文字（Unicode のスカラー値で数える。`cancel_reason_note` と同じ）。改行は持てる。違えば 422
   - I-4: キャンセル済みの予約には書けない（409 `invalid_booking_state`）
   - I-5: 予約の開始時刻以降は書けない。判定の時刻はサーバーの保存の時刻（409 `booking_already_started`）。I-4 と I-5 が両方当たるときは I-4 を返す
   - I-6: 書くかどうかは任意。有無は、予約の作成・確定・キャンセル・規定の判定・回数の消費・体験の判定・入室前チェック・通話の開始のどれにも効かせない
   - I-7: 読めるのは予約した生徒本人とそのスロットのコーチだけ。本部・ほかのコーチ・ほかの生徒（グループの枠の同席者を含む）には見せない。キャンセル済みの予約の分は、記録は残すがどの応答にも載せない
   - I-8: 書いた本文は、予約がキャンセル・開始後になっても消さず書き換えない（読めなくなる・書けなくなるだけ）。保存期間・消す操作は作らない
3. **「書けるか」の判定は domain の 1 か所に置き、契約には時刻 1 つだけを返す**。domain の `BookingLessonGoal::editable_until(&Booking)`（キャンセル済みでなければ予約の開始時刻、そうでなければ無い）と、それから決める `is_writable(&Booking, now)` だけが規則を持つ。student-app の契約には、書ける境目の時刻 `MyBooking.lesson_goal_editable_until`（date-time または null。書けない予約は null）を 1 つだけ返し、生徒アプリは補正済みの今の時刻とそれを比べるだけで、状態や開始時刻から数え直さない。
   - **書けるかを真偽の項目で返さなかった理由**: 一覧を読んだ後に画面を開いたまま開始時刻を過ぎることがあり、真偽だと古い値のまま入口が出続ける。境目の時刻なら、今の `free_cancel_until` と同じ形で、規則はサーバーの 1 か所のまま（期限を変えても返す時刻が変わるだけで、契約の形とアプリは変わらない）。アプリの全版で期限を数え直す形（ADR 0010 に反する）も採らない。真偽の項目は、契約・用語集・この ADR・コードのどこにも作らない。
   - 境目で時計がずれても、決めるのはいつもサーバー。アプリでは前でもサーバーで開始後なら保存は 409 `booking_already_started` で、画面は「書けなくなった（始まった）」に落ちる。
4. **後勝ち**。書くのは生徒本人だけで短い文なので、版（revision）による楽観的な排他は入れない。2 台で書いた分は後の保存が残る。
5. **読む場所は今の 2 つの一覧に任意の項目で足す**。生徒は `listMyBookings` の `MyBooking.lesson_goal`（`BookingLessonGoal`。キャンセル済みは null）、コーチは `listMyCoachBookings` の `CoachBooking.lesson_goal`（キャンセル済みでなければ、開始後でも載る）。1 件を取る操作・コーチが書く操作は作らない。書く操作は生徒の契約に `PUT /bookings/{booking_id}/lesson-goal`（`saveMyBookingLessonGoal`）の 1 つだけ（画面は「保存する」1 つで置き換えるだけなので、POST と PUT に分けない）。足した項目はすべて任意（互換ポリシー・K-0010）。`ErrorCode` に `booking_already_started` を足す。
6. **`Booking` には足さない**。`Booking` は `confirmBooking`・`cancelBooking` も返し、admin-web の `Booking` は本部の `listBookings`・`getBooking` も返す。足すと本部や確定の応答に載り、見せる人の規則（I-7）が崩れる。契約の試験（`apps/admin-web/tests/bookingLessonGoalContract.test.ts`）が、両方の `Booking` に `lesson_goal` が無いことと、真偽の項目が無いことを固める。
7. **coach-app へ移すときに `CoachBooking.lesson_goal` を写す**。admin-web のコーチ向け操作は移行期間（K-0011）で、画面は coach-app に同じ操作・同じ形で移す。移すときに `CoachBooking.lesson_goal` も同じ形で写さないと、移した後のコーチから見えなくなる。移すチケットの材料にする。
8. **事業主が決めたこと（設計書 §3。推す答えで方針のチェックを通った）**

   | 問い | 決めた答え |
   |---|---|
   | 文字数の上限 | 300 文字（上げるのは契約の `maxLength`・domain の定数・表の CHECK・画面の `maxLength` の 1 行ずつ。下げると既存の長い文が残る） |
   | 後から消せるか | 消せない（書き直しはできる。空では保存できない）。後から足せる |
   | コーチへの知らせ | 知らせない（通知の種類・設定・境界間イベントに広がり戻しにくい。リマインドから来た行で抜粋が見える） |
   | 用語 | 用語集に `booking_lesson_goal`「やりたいこと」を足す。「メモ」「一言」の語は使わない |
   | 書ける期限 | 予約の開始時刻まで（変えるのは domain の `editable_until` の中身だけ） |
   | 行動イベント | 足さない（測るなら `events.yaml` と `x-analytics-events` に 1 つ足す） |
   | 本部に見せるか | 見せない（見せる人を広げると取り消せない。別件で決める） |

## 選ばなかった案（設計書 §8・ドメインモデル §3.1）

| 案 | 選ばなかった理由 |
|---|---|
| `Booking` にフィールドと `bookings` の列を足す | `Booking` の生成・restore・保存の全経路に広がり、本部や確定の応答にまで載る（I-7 が崩れる）。予約の保存が行全体の書き戻しなら、キャンセルと書き込みが重なったときに片方が消える |
| 別の context（matching など）に置く（`coach_student_note` と同じ所） | 書ける期限が予約の状態と開始時刻で決まるので、境界をまたいで予約を読むことになる |
| 1 件ずつ取る `GET /bookings/{id}/lesson-goal` を足す | 一覧と一緒に届く前提で、段ごとの読み込み中・失敗を持たない。予約の数だけ呼ぶことになる |
| コーチの読み先を新しい操作にする | コーチ向けは移行期間で、移す量が増える。今ある一覧に任意の項目を足すだけにした |
| 書けるかを真偽の項目で返す（ドメインモデル第 1 版の案） | 上の決定 3 |
| アプリが予約の状態と開始時刻から書けるかを数える | 期限を変えるとアプリの全版を直すことになる。ADR 0010 に反する |
| 版（revision）による楽観的な排他 | 上の決定 4 |
| 「開始」を 409 `invalid_booking_state` 1 つにまとめる | 画面は「始まった」と「キャンセルされた」で違う文を出す。message は表示用でないので code で分ける |
| 保存を POST（作る）と PUT（直す）に分ける | 画面は「保存する」1 つで置き換えるだけ。PUT 1 つで冪等にした |
| coach-app に置く | coach-app はまだログインだけで画面が無い（ADR 0011） |

## 弱い所

- 「キャンセル済み・開始後には書けない」を DB の制約で守れず、保存のときの確かめに頼る。キャンセルと保存がほぼ同時だと、キャンセルの直後に保存が通る隙が理屈の上で残る。保存は予約の行を読むところから upsert までを 1 トランザクションにして予約の更新と直列にする（backend の担当が今の `PgBookingRepository::update` のロックに合わせる）。合わせ損ねても、キャンセル済みの予約の分はどの応答にも出さないので、利用者に見える害は無い。
- 2 台で書いた分は後勝ちで、先の文が黙って消える（本人の文どうしで害が小さい）。
- 一覧の応答が 1 件あたり最大 300 文字だけ大きくなる（ページングしない今の契約。予約が多い人でも数十 KB 程度）。
- 退会・保存期間の規則は読めなかったので作らない（予約が残れば「やりたいこと」も残る）。

## 移し方・戻し方

- 移し方: 新しい表を足す expand だけ。写すデータは無い（今ある予約はすべて「未記入」）。古い版のアプリはそのまま動く。
- 戻し方: アプリと操作を前の版に戻すだけでよく、表は読まれず残ってよい。契約の項目は任意なので、古い backend に新しいアプリが当たっても「未記入・書けない」に倒れる（`lesson_goal_editable_until` が無い・null なら入口を出さない。書けない操作を見せて 404 にしない）。表を消すのは contract で人の承認（この件では要らない）。

## 影響

- 今回（契約・文書の PR）: 両 openapi・`apps/admin-web/src/api/schema.ts`・契約の試験、生徒アプリの `ErrorCode` の写し 2 行（`models.dart` の `bookingAlreadyStarted` と `error_message.dart` の switch。`contract_test.dart` が契約の enum と `ErrorCode.values` の一致を見て、switch が網羅的なので、契約を足すとこの 2 行が要る）、用語集・ストーリー 2 本・この ADR。生徒アプリの `lib/api/models.dart` には、`MyBooking.fromJson` で `lesson_goal`（新しいクラス `BookingLessonGoal`）と `lesson_goal_editable_until` を読む処理を足し、`test/api/contract_test.dart`・`test/api/models_test.dart` の期待もそろえた。理由は、`contract_test.dart` が契約の `MyBooking` の項目とアプリが読む項目の完全一致を確かめるため、契約に項目を足すと同じ PR で読み取りを足す必要があること（K-0069）。画面と `saveMyBookingLessonGoal` の呼び出しは後続の tk-144（t-702）で作る。backend・画面は実装していない。
- 続き: backend は tk-142（生徒の保存と一覧）・tk-143（コーチの一覧）、画面は tk-144（生徒アプリ）・tk-145（admin-web）。画面を足したら両アプリのキャプチャの一覧（`apps/student-app/screenshots/capture_test.dart`・`apps/admin-web/screenshots/screens.ts`）も同じ PR で直す。
