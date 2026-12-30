# ADR 0022: コーチが、よく使う返信の文を「定型文」として残し、返信の欄から呼び出せるようにする（messaging に置く・コーチ専用の 4 操作）

- 状態: 提案（工場）（2026-12-30、Issue #1909、設計書 t-658 版 2）
- 関係: ADR 0003（層）、ADR 0004（expand → 移行 → contract）、ADR 0011（コーチの画面は移るまで admin-web に残す）、ADR 0020（生徒のメモ。同じ作り）、`specs/contracts/api/admin-web/openapi.yaml` の `listMyReplyPhrases`・`createMyReplyPhrase`・`updateMyReplyPhrase`・`deleteMyReplyPhrase`、`specs/glossary.yaml` の `coach_reply_phrase`、`specs/stories/coach-replies-with-saved-phrase.yaml`
- 画面の見本: `docs/adr/0022-coach-reply-phrase-comps.html`（承認済みのカンプ）

## 背景

コーチは、お礼・次のレッスンの案内・持ち物など、同じ文を何度も返信に書く。毎回打ち直すと手間がかかり、書き忘れや打ち間違いも起きる。スマホから返信することも多い。よく使う文を自分用に残し、チャットの返信と評価への返信の欄から呼び出して、生徒に合わせて直してから送れるようにする。

## 決定（設計書 §3・§7・§8）

1. **データは messaging に置く**。表 `messaging.coach_reply_phrases`（expand のみ。既存の表は触らない）。語 `coach_reply_phrase` の context も `messaging`。用途は生徒への返信の文で、主な呼び出し先はチャット（messaging）。定型文は生徒にも予約にも結び付かないので、生徒のメモが matching に置かれた理由（コーチと生徒の組）が当てはまらない。新しい context を作るほどの集約ではない。**戻しにくい決め**（schema 名を後から移すには expand → 移行 → contract と人の承認が要る）なので、ここで決めて残す。
2. **admin-web の契約にコーチ専用の 4 操作**を足す（タグ `messaging`・`x-context: messaging`・`x-analytics-events: []`・`x-deprecated-at` なし）。
   - `GET /coaches/me/reply-phrases`（`listMyReplyPhrases`。新しい順で全部。最大 30。本文は全文）
   - `POST /coaches/me/reply-phrases`（`createMyReplyPhrase`。版 1 で 201）
   - `PUT /coaches/me/reply-phrases/{phrase_id}`（`updateMyReplyPhrase`。`expected_revision` を送る）
   - `DELETE /coaches/me/reply-phrases/{phrase_id}?expected_revision=n`（`deleteMyReplyPhrase`。無い・他人の・UUID でないときは何もせず 200）
   1 件を取る操作は作らない（直す画面は一覧の 1 件から開くため）。
3. **上限は 題 50 文字・本文 200 文字・1 人 30 件**（コードポイントで数える）。本文 200 はどの返信先の空の欄にも収まる値で、上げるのは契約の `maxLength` と domain の定数だけで済む（DB は絞らない）。下げると既存の長い文を壊す。弱い所: チャット向けの 200 文字を超える案内文は 1 つに残せないので、2 つに分けて続けて呼び出す。件数は `max_phrases` で返し、画面の文言はこの値を使う。31 件目は 409 `reply_phrase_limit_reached`（入力の形の誤りでなく「今の持ち数」で断るため）。題・本文の誤りは 422 で、件数・版より先に判定する。
4. **直す・消すは版（`revision`）を送り返す楽観的な排他**。版が違えば上書きせず 409 `reply_phrase_revision_conflict`。ADR 0020 と同じ。直すで無い・他人の・UUID でない `phrase_id` は、どれも同じ 404 `not_found`（在ることを明かさない）。
5. **差し込みは入れない**。本文は文字どおりに入力欄へ写す（生徒の名前などの自動差し込みは作らない。記法は後から足しても既存の文を壊さない）。
6. **行動イベントは足さない**（`x-analytics-events: []`。ADR 0020 と揃える）。測りたくなったら本文を含めないイベントを後から足す。
7. **呼び出しは入力欄に写すだけ**。送る・保存するは今の `sendMessage`・`replyToLessonReview` のまま。生徒アプリ・本部の画面・境界間イベントは変えない。動画の添削のコメント・コーチのひとことからの呼び出しは含めない（同じ部品で後から足せる）。
8. **見せない規則を 3 か所で守る**: (a) 定型文の項目はコーチ専用のスキーマにだけ載せ、student-app の契約・`MessageThread`・`Message`・`LessonReviewReply` には足さない。(b) 役割はコーチだけ（本部・生徒は 403）で、トークンのコーチ ID でしか引かない。(c) ログに本文を出さない。契約の試験（`apps/admin-web/tests/coachReplyPhraseContract.test.ts`）が (a) を固める。
9. **管理（追加・直す・消す）は新しいタブ「定型文」に置き、返信欄の「定型文を管理する」はブラウザーの新しいタブで開く**。今のコーチの画面は選んでいないタブの欄を描かないので、同じ画面の中で移ると書きかけの返信が消える。新しいタブで開けば今の作りのまま書きかけが残る（下書きを画面の外に保つ仕組みは作らない）。ログインがタブ間で共有されない場合は同じタブで開き、離れる前に知らせる形に画面の担当が切り替えてよい。
10. **コーチの退会・削除のときは残す**。今のリポにコーチのアカウントを消す操作は無く、推測で消す規則を作らない。外部キーは `identity.coaches` に張るので、消す変更が来たときに必ず気づく。
11. **戻し方**: 表は足すだけ（expand のみ）。戻すときは画面と操作を前の版に戻すだけでよく、表は残してよい。表を消すのは contract で人の承認。

## 選ばなかった案（設計書 §8）

| 案 | 選ばなかった理由 |
|---|---|
| 定型文を端末のブラウザーの保存領域だけに持つ | PC で整えてスマホで使う流れが壊れる。ログアウトや端末の変更で消える |
| 表を matching に置く（生徒のメモの隣） | 上の決定 1 |
| 作る・直す・消すを PUT 1 つにまとめる | 生徒のメモは組で 1 つだが、定型文は id をサーバーが作り、空にしても消えない。画面の操作と一致させて POST・PUT・DELETE に分ける |
| 1 件を取る操作も作る | 使う画面が無い操作を契約に増やさない |
| 一覧は冒頭だけ（excerpt） | 選ぶたびに 1 往復増える。本文 200 × 30 件は軽い |
| 管理を同じタブで開き、下書きを画面の外に保つ | コーチの画面全体の状態の持ち方を変える大きな変更になる |
| DB に件数・長さの CHECK を付ける | 上限を上げるとき制約の緩和が要る。値は domain が守る |
| 件数を 1 文の `INSERT ... SELECT ... WHERE count < 30` で守る | READ COMMITTED では同時の 2 件が両方通りうる。コーチごとの advisory lock で直列化する（前例 `pg_slot_repository`） |

## 影響

- 今回（契約の PR）: admin-web の openapi と `schema.ts`・`errorMessage.ts`、`coach.ts` の 4 呼び出し（画面からはまだ呼ばない）、`screenshots/fixtures.ts` の一覧の応答（数件・空）、契約の試験、用語集・ストーリー・この ADR。backend・画面は実装していない（続きのチケット）。
- 続き: backend は表の expand → domain・application・infra・interface・server（同時に 2 件作っても 30 件を超えない結合試験）、admin-web はタブ「定型文」・返信欄の「定型文」。画面を足したら `apps/admin-web/screenshots/screens.ts` も同じ PR で直す。
- admin-web のコーチの画面はいずれ coach-app に移る（K-0011）。移すときにこの 4 操作も同じ形で移し、admin-web 側に `x-deprecated-at` を付ける。
