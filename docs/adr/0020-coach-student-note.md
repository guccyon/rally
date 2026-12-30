# ADR 0020: コーチが生徒ごとに自分だけのメモを残せるようにする（コーチ専用の 4 操作・版でぶつかりを検出）

- 状態: 提案（工場）（2026-12-30、Issue #1897、設計書 t-602 版 2）
- 関係: ADR 0003（層）、ADR 0004（expand → 移行 → contract）、ADR 0011（コーチの画面は移るまで admin-web に残す）、`specs/contracts/api/admin-web/openapi.yaml` の `listMyStudentNotes`・`getMyStudentNote`・`saveMyStudentNote`・`deleteMyStudentNote`、`specs/glossary.yaml` の `coach_student_note`、`specs/stories/coach-reviews-student-note-before-lesson.yaml`
- 画面の見本: `docs/adr/0020-coach-student-note-comps.html`（承認済みのカンプ。画面は t-604）

## 背景

コーチは、次のレッスンの前に、生徒が前回どこでつまずいたかを思い出したい。紙のノートだと忘れたり探したりする。生徒・本部には見せない、コーチ本人だけの覚え書きを、生徒ごとに残せるようにする。

## 決定（§1・§3・§4.2）

1. **admin-web のコーチの画面に「生徒のメモ」を足す**。データは backend の matching に、コーチと生徒の組に 1 行の表 `matching.coach_student_notes` を足して持つ。生徒アプリ・本部の画面・イベントには何も足さない。
2. **admin-web の契約にコーチ専用の 4 操作**を足す（タグ `matching`・`x-context: matching`・`x-analytics-events: []`）。
   - `GET /coaches/me/student-notes`（`listMyStudentNotes`。query `note` は `with` / `without`。並びは直近の接点の新しい順。一覧には本文でなく冒頭 100 文字の `excerpt`）
   - `GET /coaches/me/students/{student_id}/note`（`getMyStudentNote`。次・前回のレッスンの日時を添える）
   - `PUT /coaches/me/students/{student_id}/note`（`saveMyStudentNote`。書く・直す・空で消すを 1 つにまとめる）
   - `DELETE /coaches/me/students/{student_id}/note?expected_revision=n`（`deleteMyStudentNote`。メモが無くても 200）
3. **保存・削除は版（`revision`）を送り返す楽観的な排他**。版が違えば上書きせず 409 `note_revision_conflict`（`ErrorCode` に足す）。リポで初めての形。判定は domain の 1 か所、DB は前の版を条件にした UPDATE / DELETE と `ON CONFLICT DO NOTHING` の INSERT が 0 行なら衝突。
4. **本文を前後の空白を除いて空にして保存すると、メモが無くなる**（「メモなし」は行が無いこと。空の行は持たない）。論理削除・履歴は持たない。
5. **新しく書けるのは「自分の生徒」だけ**: そのコーチのスロットへの予約（状態を問わない）があるか、そのコーチに動画を送った生徒。自分の生徒でない・存在しない・UUID でない生徒は、どれも同じ 404 `not_found`（生徒の存在を明かさない）。生徒・本部は 403。
6. **見せない規則を 3 か所で守る（§4.2）**: (a) メモの項目はコーチ専用のスキーマにだけ載せ、`Booking`・`CoachBooking`・`listStudents`・`getStudentActivity`・student-app の契約には足さない。(b) 役割はコーチだけで、対象のメモはトークンのコーチ ID でしか引かない（パスにコーチ ID を取らない）。(c) ログに本文を出さない。契約の試験（`apps/admin-web/tests/coachStudentNoteContract.test.ts`）が (a) を固める。
7. **契約の互換**: 足した項目は後から足す形でも required にしない（K-0010）。student-app・coach-app の契約、asyncapi、`events.yaml` は変えない。
8. **戻し方**: 表は足すだけ（expand のみ）。前の版のアプリは表を知らないまま動くので、戻すときはアプリを前の版に戻すだけでよく、表は残してよい。表を消すのは contract で人の承認。

## 選ばなかった案（§5）

| 案 | 選ばなかった理由 |
|---|---|
| メモを coach-app の契約に置く | coach-app はログインの 4 操作だけで画面が無い。ADR 0011 はコーチの画面を移るまで admin-web に残す。移すときに既存のコーチの操作と一緒に同じ形で移す |
| 新しい操作を最初から `deprecated` で足す | 移す先の契約がまだ無い。付けると 90 日の数え始めが早まるだけ。移すチケットで `x-deprecated-at` を付ける |
| 後勝ち（版を持たない） | PC とスマホで開くと、古い画面の保存で新しい内容が黙って消える |
| 保存を POST と PUT に分ける | 画面は「保存する」1 つで、空にすると消える。判定を domain の 1 か所に置くほうが入口ごとの食い違いを作らない |
| 一覧に本文の全文を返す | 一覧は冒頭 1 行しか使わない。全文は生徒数 × 2000 文字になる |
| 「自分の生徒」を確定した予約だけにする | 「通話への参加」はキャンセル済み・確定待ちの行にも「メモを見る」が出る。狭めると押して 404 になる行が出る |
| レッスンごとに積む・スレッドの中に置く・profile に置く・本部も読める | ドメインモデル §5 のとおり（積むのは後から広げられるが逆は難しい。スレッドは当事者の両方に見える規則に例外を作る。profile は相手に見せる情報。本部に読ませたものは取り消せない） |

## 事業主の確かめ待ちの仮決め（§6・§6.1）

事業主の答えはまだ材料に無い。次は推す答えで組んだ仮決めで、**事業主の決定として書き換えない**。

| 仮決め | 推す答え | 答えが違ったときに変わる所 | 待つ時点 |
|---|---|---|---|
| Q1 表の置き場所 | `matching.coach_student_notes` | 移行ファイルの schema 名・infra の SQL・用語集の `context`・モジュールの置き場所。契約・画面・domain の型は変わらない | 表を作る移行（expand）をマージする前に了承を取る。schema 名は後から移すと expand → 移行 → contract の 3 段と人の承認が要るため |
| Q5 長さの上限 | 2000 文字（お知らせの本文と同じ） | domain の定数・契約の `maxLength`・画面の定数。DB は絞らない | 契約をマージする前。答えが違えばその値で `maxLength` を書き直す（下げるのは長いメモがあると戻しにくい） |
| コーチ交代時 | 前のコーチのメモは次のコーチに見せない（コーチごとに別のメモ。持ち主を移す・渡す操作は作らない） | 見せるなら「担当の引き継ぎ」の規則と画面を足す別のチケット。表・契約は壊さずに足せる | ビルドを待たせない |
| 退会時・保存期間（Q3） | 今は残す（消すのは持ち主のコーチの削除だけ）。退会時の消去・保存期間は作らない | 消すなら退会の機能のチケットで消す処理を足す | ビルドを待たせない |
| 行動イベント（Q4） | 足さない（`x-analytics-events: []`） | 足すなら本文を含めない `coach_student_note.saved` 1 つを `events.yaml` と契約に足す | ビルドを待たせない |

「決定」として確かめ直さないもの: 本部が読めない（Q2。依頼の「コーチ本人だけ」）、置き場所は admin-web（ADR 0011）。

## 影響

- 今回（契約の PR）: admin-web の openapi と `schema.ts`、契約の試験、用語集・ストーリー・この ADR。backend・画面は実装していない（続きのチケット）。
- 続き: backend は表の移行（Q1 の了承後）→ domain・application・infra・interface、admin-web はタブ「生徒のメモ」・メモの画面・「通話への参加」の列「メモを見る」。画面を足したら `apps/admin-web/screenshots/screens.ts`・`fixtures.ts` も同じ PR で直す。
- admin-web のコーチの画面はいずれ coach-app に移る（K-0011）。移すときにこの 4 操作も同じ形で移し、admin-web 側に `x-deprecated-at` を付ける。
