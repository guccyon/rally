# ADR 0028: コーチが、休む期間を前もって生徒に知らせられるようにする（休みの予告は本部の「コーチのお休み」とは別の集約・お休み中に直せる範囲は事業主が選んだ案 A）

- 状態: 提案（工場）（2027-01-02、Issue #1947、設計書 t-836 版 2・ドメインモデル版 2。0027 は tk-127（0027-student-chat-draft-on-device.md）が使ったので 0028）
- 関係: ADR 0003（層）、ADR 0004（expand → 移行 → contract）、ADR 0010（次にやることはサーバーの状態から出す）、ADR 0011（コーチの画面は移るまで admin-web に残す）、ADR 0022（コーチごとの保存の直列。定型文の前例）、ADR 0026（遅れの知らせ。真偽を返さない・取り消しの冪等・コーチ向けは admin-web に足す、の前例）、`specs/contracts/api/admin-web/openapi.yaml` の `listMyCoachTimeOffNotices`・`createMyCoachTimeOffNotice`・`updateMyCoachTimeOffNotice`・`withdrawMyCoachTimeOffNotice`・`SaveCoachTimeOffNoticeRequest`・`CoachTimeOffNotice`・`CoachTimeOffNoticeList`・`ErrorCode` の `time_off_notice_overlaps`・`time_off_notice_started`・`time_off_notice_ended`、`specs/contracts/api/student-app/openapi.yaml` の `listCoachTimeOffNotices`・`CoachTimeOffNotice`・`CoachTimeOffNoticeList`、`specs/glossary.yaml` の `coach_time_off_notice`（と `coach_leave` の note）、`specs/design/content.yaml` の `glossary_mapping`、`specs/design/components.yaml` の `date_field`、`specs/stories/coach-announces-time-off.yaml`・`specs/stories/student-sees-coach-time-off.yaml`、カンプ `0028-coach-time-off-notice-comps.html`（デザイン t-837 の写し）

## 背景

コーチが大会の引率や家の用事で 1〜2 週間レッスンを休むとき、今は生徒に前もって知らせる手段が無い。枠が出ていないのを見た生徒が、コーチはやめたのかと心配したり、ほかのコーチに移ったりする。コーチが休む期間と短いひとことを前もって残し、生徒がコーチの紹介でいつからいつまで休みで、いつ戻るかを読めるようにする。知らせるかどうかはコーチの自由で、知らせなくても今までどおり。予約と公開済みの枠には何も効かせない。

本部には「コーチのお休み」（`coach_leave`）がすでにあるが、あれは本部が期間の予約をまとめてキャンセルし枠を取り下げる記録で、コーチ自身が申し出る操作は無い。名前も中身も別の概念として足す。

## 決定

1. **別の集約「休みの予告」（`coach_time_off_notice`。ja「休みの予告」）を scheduling に足す**。新しい表 `scheduling.coach_time_off_notices`（expand のみ。今の表は変えない）。`coach_leave` の型・表・契約のスキーマ・エラーコード・画面の部品を共有しない（`coach_leave_overlaps` も使い回さない）。共有するのは期間の値の型 `BookingPeriod` と日付の変換 `calendar_day` だけ。`CoachLeaveNotice`（notification の本部のお休みの知らせ）と混ざらないよう、型の名前に Leave を入れない。用語集の `coach_leave` の note に別の概念である 1 文を足す。
2. **規則は domain の 1 か所**。期間は日本時間の日付で始まりと終わりを含み 1〜31 日（`BookingPeriod` の上限を使う）、始まりの日は今日から 1 年先まで、同じコーチの終わっていない予告とは 1 日でも重ならない（隣り合う日付はよい）、ひとことは任意で 100 字まで（前後の空白を除いて空なら「なし」）。状態（これから・お休み中・終わった）は今から導いて保存しない。取り消すと行が消える。
3. **「お休み中か」は真偽で返さない**。`starts_at`（始まりの日の日本時間 0 時。この時刻ちょうど以降がお休み中）と `ends_at`（戻る日の 0 時。この時刻より前まで見える）を返し、画面がサーバーの時計に合わせた今と比べる（ADR 0026 決定 3・ADR 0023 決定 3 と同じ。開いたまま日付をまたいでも古い値が残らない）。戻る日 `returns_on` もサーバーが出す。入力の「今日」「1 年先」「31 日」「100 字」もコーチ向けの一覧が `earliest_starts_on`・`latest_starts_on`・`max_days`・`max_message_length` で返し、画面は日本時間の計算も数も自前で持たない。
4. **コーチの操作は admin-web の契約に足す**（`GET`・`POST /coaches/me/time-off-notices`、`PUT`・`DELETE /coaches/me/time-off-notices/{notice_id}`）。コーチの画面が coach-app に移るまでの移行期間（ADR 0011。消せるのは 2027-02-09 以降）なので、どの操作にも `x-deprecated-roles`（role: coach、2026-11-11）を付ける。coach-app は入口（ログイン）だけで画面が無く、そこに置くとコーチが使える場所が無くなる。
5. **生徒は別の読み込みで読む**（student-app の `GET /coaches/{coach_id}/time-off-notices`、`listCoachTimeOffNotices`）。コーチの紹介はもう欄ごとに API を分けて読み、欄ごとに失敗を出す作りなので、その欄の 1 つにする。`getCoachProfile` の応答は変えない（紹介が読めたのに予告の読み込みが失敗しても、ほかの欄は出る。逆に予告の失敗で紹介が出なくなることも無い）。生徒側の `CoachTimeOffNotice` には `created_at`・`updated_at` を載せない。404 の規則は `getCoachProfile` と同じ（コーチでない・無い ID・UUID でない・ゴルフだけを提供するコーチ）。受付の停止中のコーチでも予告があれば返す。
6. **判定の順と応答**（PUT・POST）: 401/403 →（PUT）UUID でない 404 → 422 `validation_failed`（本文の形・日付の形・ひとこと 100 字）→（PUT）無い・ほかのコーチの 404 →（PUT）終わった予告は 409 `time_off_notice_ended` → お休み中に直せる範囲の外を変えたら 409 `time_off_notice_started` → 日付の規則（終わり < 始まり・31 日超え・始まりが今日より前・始まりが 1 年より先・お休み中に終わりの日が今日より前）は 422 `validation_failed`（`message` に理由）→ 重なりは 409 `time_off_notice_overlaps`。日付の規則を 422 にするのは `publishSlot` の 1 年先・`startCoachLeave` の日付の誤りと同じ扱い。画面は一覧の値で送る前に確かめて欄ごとの誤りを出し、422 はその後ろの守り（時計のずれ・日付をまたいだ画面）にする。重なりを 409 にするのは入力の形でなく「今ある予告」で断るため（定型文の `reply_phrase_limit_reached` と同じ考え）。
7. **取り消し（DELETE）は冪等**。`notice_id` が無い・ほかのコーチの・UUID でないときは何も消さず 204（画面の 2 回押し・2 つの画面で失敗を出さない。ADR 0026 の DELETE と同じ）。終わった予告は消さず 409 `time_off_notice_ended`。これから・お休み中なら行を消して 204。確認のダイアログは挟まない（取り消しても入れ直せる）。ドメインモデルの「2 回目の取り消しは見つからない扱い」は、domain の判定は変えず interface で「無い」を 204 にして契約に寄せる。
8. **同時に 2 つ保存しても重ならない**。保存先でコーチごとの advisory lock（`scheduling.coach_time_off_notices:<コーチの ID>`。枠の `scheduling.slots:<コーチの ID>` とは名前空間を分ける）の中で、今の予告を読んで確かめてから書く（定型文の前例）。DB の排他制約（`EXCLUDE USING gist`）と CHECK は使わない。版（`revision`）は持たず後勝ち（失うのは本人が書いた期間だけ）。
9. **予約・枠・検索・本部・通知には効かせない**。予約・公開済みの枠・空き枠の検索・コーチを探す一覧・コーチの受付・本部の「コーチのお休み」は、予告の有無で変わらない（予告の期間とお休みが重なってもよく、互いに確かめない）。コーチを探す一覧の行に印は付けず、休み中のコーチの空き枠が無いときの文言も変えない。生徒・コーチへの通知、メール、行動イベント（どの操作も `x-analytics-events: []`）、境界間イベントは足さない（`events.yaml`・`asyncapi.yaml` は変えない）。本部の画面と API には出さない。
10. **お休み中に直せる範囲は、事業主が承認した案 A（終わりの日とひとこと）**。これからの予告は期間・ひとことを全部直せる。お休みが始まった後は、終わりの日（今日以降。早く戻る・延ばす）とひとことだけ直せ、始まりの日は変えられない。取り消しは終わる前ならいつでもできる。事業主が答えを出す前に画面を作る人が迷わないよう、案ごとの画面と判定を次のとおり書き分けておく（案 B・C は選ばれていない。将来範囲を変えるときの材料。契約・エラーコード・型は案によらず同じで、変わるのは domain の `revise` の中の 1 か所と画面の文だけ）。

| 案 | お休み中の行の「期間を直す」 | フォームの題 | 押せなくする欄 | 始まりの日の下に出す説明の文 | 409 `time_off_notice_started` にする PUT |
|---|---|---|---|---|---|
| **A（承認・推す）終わりの日とひとこと** | 出す | 休みの予告を直す（お休み中） | 始まりの日（値は見せたまま） | お休みが始まっているので、直せるのは終わりの日とひとことだけです。 | `starts_on` を今と違う日にした |
| B 終わりの日だけ | 出す | 休みの予告を直す（お休み中） | 始まりの日とひとこと（どちらも値は見せたまま） | お休みが始まっているので、直せるのは終わりの日だけです。 | `starts_on` か `message` を今と違うものにした |
| C 直せない | 出さない（「取り消す」だけ） | —（フォームは開かない） | — | — | お休み中の予告への PUT すべて |

   - どの案でも、お休み中の予告の「取り消す」はそのまま出し、これからの予告の直し方（全部直せる）・生徒の欄・コーチの一覧の「お休み中」の出し方は変わらない。
   - 画面を開いたままお休みが始まり、直せる範囲の外を送って 409 `time_off_notice_started` が返ったとき（どの案でも同じ扱い）: フォームの `admin_notice` に、案 A・B は「お休みが始まったので、始まりの日は変えられません。」（案 B で送ったのがひとことなら「お休みが始まったので、ひとことは変えられません。」）、案 C は「お休みが始まったので、この予告はもう直せません。取り消すことはできます。」を出し、一覧を読み直す。入れた値は消さない。`errorMessage.ts` に入れる `time_off_notice_started` の文は案 A のもの。
   - カンプ（デザイン t-837）01-06 の説明の文は、デザインの元では「…直せるのは終わりの日だけです。」（案 B の文）だった。写し（`0028-coach-time-off-notice-comps.html`）では、承認された案 A の文「…直せるのは終わりの日とひとことだけです。」に直してある。
11. **デザインの検査の指摘への答え**（作るときの振る舞い。カンプを正にする）: 予告が 1 件以上あるとき、一覧の下に「休みを予告する」（2 件目以降の入口）を出す。取り消しの失敗はその行の下に「予告を取り消せませんでした。もう一度「取り消す」を押してください。」。お休み中の印は、カードの頭の太字の 1 行「お休み中」。空の表示も予告の行・フォームと同じ最大の幅（768px）に収める。「休みの予告」の見出しは「予約枠」の 1 段下（h3 の段・1 段小さい字）で、上の「毎週まとめて公開する」との間を xl（40px）空ける。`date_field` は「絞り込み」用の部品として書かれていたので、`components.yaml` の説明に「入力フォームにも使う」の 1 文を足した（部品は増やさない。デザインシステムの版 0.17.0）。
12. **coach-app へ移すときに同じ形で写す**（下の申し送り）。

## 選ばなかった案

| 案 | 選ばなかった理由 |
|---|---|
| 本部の `coach_leave` を広げてコーチ自身が作れるようにする | 予約のキャンセル・枠の取り下げ・お知らせが結び付いた集約で、「予約と枠を変えない」「本部の動きを変えない」に反する。エラーコード・表を共有すると検索でも混ざる |
| `getCoachProfile` の応答に `time_off_notices` を足す | 紹介は欄ごとに別の API で読み、欄ごとに失敗を出す作り。紹介の応答が profile の文脈なのに scheduling の記録を載せることになり、紹介の読み込み失敗で予告も出なくなる |
| コーチの操作を coach-app の契約に置く | coach-app は入口だけで画面が無く、コーチが使える場所が無くなる。移行期間の間は admin-web に置く（ADR 0011、ADR 0026・0022 と同じ） |
| DB の排他制約（`EXCLUDE USING gist`）で重なりを守る | `btree_gist` の拡張を足す基盤の変更になり、今の移行の決まり（制約は contract 寄りの扱い）と合わない。コーチごとの advisory lock の前例で足りる |
| 「お休み中か」を真偽の項目で返す | 開いたまま日付をまたぐと古い値が残る（ADR 0026 決定 3） |
| 版（`revision`）で同時の直しを断る（定型文の形） | 失うのは本人が書いた期間だけで、後勝ちで困らない。重なりは lock で守る |
| 取り消しを 404 で断る | 2 回押し・2 つの画面で失敗の知らせが出る。前例（ADR 0026・0022）はどちらも冪等 |
| 終わった予告を消す処理を作る | 新しい仕組み（定期の処理）が要り、残しても害が無い（読まないだけ） |
| 予約のある生徒・お気に入りの生徒へ通知する（体験の案 C） | 通知の量と「知らせるかは自由」の重さが増え、通知の仕様（契約・用語）も要る。コーチの紹介を開いたときだけ読めれば、困りごと（枠が出ていない理由が分からない）には足りる |
| コーチを探す一覧の行に「○/○ まで休み」の印を足す（体験の案 B） | 探している最中に気づけるが、一覧の行の形を変える。案 A が使われてから足せる |
| 期間内の予約の件数を見せる | 新しい API が要る。「すでに入っている予約と公開済みの枠は変わりません」とだけ書く |

## coach-app への申し送り

admin-web のコーチ向け画面は移行期間（ADR 0011。消せるのは 2027-02-09 以降）で、coach-app には画面がまだ無い。移すときに、次を同じ形で写す。写さないと、移した後のコーチが予告を残せなくなる。

- 契約: 4 操作（`listMyCoachTimeOffNotices`・`createMyCoachTimeOffNotice`・`updateMyCoachTimeOffNotice`・`withdrawMyCoachTimeOffNotice`）・3 スキーマ（`SaveCoachTimeOffNoticeRequest`・`CoachTimeOffNotice`・`CoachTimeOffNoticeList`）・3 つの `ErrorCode`（`time_off_notice_overlaps`・`time_off_notice_started`・`time_off_notice_ended`）と、その判定の順・DELETE の冪等の説明。生徒の読む操作（student-app）は移さない（変わらない）。
- 画面: 予約枠にあたる画面の「休みの予告」の欄（一覧・お休み中の印・新規と直すフォーム・取り消し・空・読み込み中・読み込みの失敗・保存と取り消しの失敗・日付と字数の誤り）。2 件目を足す入口、お休み中の直し方（承認された案 A の範囲と説明の文）、確認のダイアログを挟まない取り消し、送る前の確かめを一覧が返す `earliest_starts_on`・`latest_starts_on`・`max_days`・`max_message_length` で行うこと（日本時間の計算を自前で持たない）、日付の欄は `date_field` を入力にも使うこと。`errorMessage` の 3 つの文も写す。
- 順序: coach-app の画面を出す前に、サーバー側の入口（コーチの役割の認可）が coach-app からも同じ操作を受けることを確かめる。admin-web のコーチの役割を消す（2027-02-09 以降）のは、写し終わってから。

## 弱い所

- コーチの画面の移行の荷物が 1 つ増える（上の申し送り）。
- 画面の確かめと backend の規則の 2 か所: 始まりの日の下限・上限・31 日は画面も送る前に確かめる。値はサーバーが一覧の応答で返すので数はずれないが、規則そのもの（含む・含まない）は 2 か所にある。食い違ってもサーバーが 422 / 409 で断るので、間違った予告は保存されない。
- 日付をまたいで開いたままの画面: 昨日開いたフォームで今日保存すると `earliest_starts_on` が古い。サーバーが断り、画面は一覧を読み直す。
- 受付の停止中のコーチ・本部のお休みと重なる予告でも、予告はそのまま出る（互いに確かめない）。「お休み中」と出ている間に、本部のお休みで予約がキャンセルされることはありうる。
- 生徒の紹介の API 呼び出しが 1 つ増える（5 本目）。1 コーチの予告は多くて数件で、重さは小さい。
- 古い backend（操作が無い）に生徒アプリが当たると、生徒の欄が「読み込めませんでした」を出し続ける。生徒の欄を載せた生徒アプリの版は、backend（`listCoachTimeOffNotices`）が本番に入ってから出す。コーチの欄（admin-web）は、生徒の欄を載せた生徒アプリの版が出るのと同じか後に出す。admin-web の欄も、backend が無い間に出すと「読み込めませんでした」が予約枠タブに出続けるので、backend より先に出さない。

## 移し方・戻し方

- 移し方: 新しい表を足す expand だけ。写すデータは無い。契約 → backend → 画面の順に入れる。
- 戻し方: アプリと backend を前の版に戻すだけでよく、表は読まれず残ってよい。表を消すのは contract で人の承認（この件では行わない）。

## 影響

- 今回（契約・文書の PR）: 両 openapi・`apps/admin-web/src/api/schema.ts`（`npm run gen:api` で作り直し）・`apps/admin-web/src/api/errorMessage.ts` の 3 つの文（生成した型に合わせる契約の写し）・契約の試験（`apps/admin-web/tests/coachTimeOffNoticeContract.test.ts`・`apps/student-app/test/api/contract_test.dart`）、用語集・`content.yaml`・`components.yaml` の `date_field` の 1 文（デザインシステム 0.17.0）・ストーリー 2 本・この ADR・カンプの写し。`models.dart`・画面・backend は実装していない。
- 続き: backend（domain・application・表・Pg の保存先・interface）、生徒アプリ（`models.dart`・`StudentApi`・コーチの紹介の欄）、管理画面（予約枠タブの欄）を、この契約だけを見て並べて作る。画面を足したら両アプリのキャプチャの一覧（`apps/student-app/screenshots/capture_test.dart`・`apps/admin-web/screenshots/screens.ts`・`fixtures.ts`）も同じ PR で直す。
