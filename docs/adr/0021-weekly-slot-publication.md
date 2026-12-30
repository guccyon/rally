# ADR 0021: コーチが毎週のスロットを何週か先までまとめて公開できるようにする（確かめる・公開する 2 操作、判定は domain の 1 か所）

- 状態: 提案（工場）（2026-12-30、Issue #1904、設計書 t-633 版 2）
- 関係: ADR 0003（層）、ADR 0004（expand → 移行 → contract）、ADR 0011（コーチの画面は移るまで admin-web に残す）、`specs/contracts/api/admin-web/openapi.yaml` の `previewWeeklySlots`・`publishWeeklySlots`、`specs/glossary.yaml` の `weekly_slot_publication`、`specs/stories/coach-publishes-weekly-slots.yaml`
- 画面の見本: `docs/adr/0021-weekly-slot-publication-comps.html`（承認済みのカンプ。画面は続きのチケット）

## 背景

コーチは毎週ほぼ同じ曜日・時間にレッスンを受け付けているが、今の `publishSlot` は 1 件ずつしか公開できない。手間がかかり、公開を忘れるとその週の予約が入らない。同じ曜日・同じ時刻・同じ長さのスロットを、何週か先まで 1 回の操作で公開できるようにする。公開の前に、どの日に何が出るか・出ない日はなぜ出ないかを日ごとに確かめ、休む週は外せるようにする。外出先のスマホ（phone 幅）でも使う。

## 決定（設計書 §0・§2）

1. **admin-web の契約にコーチ専用の 2 操作を足す**（タグ `scheduling`・`x-context: scheduling`。コーチ以外は 403）。
   - `POST /slots/weekly-preview`（`previewWeeklySlots`。何も保存しない。`x-analytics-events: []`。本文は `WeeklySlotSeriesConditions`）
   - `POST /slots/weekly`（`publishWeeklySlots`。本文は `WeeklySlotPublicationRequest`。公開した回ごとに `slot.published` を 1 回ずつ、保存した後に発火する。外した回・公開できなかった回では発火しない）
2. **本文のスキーマは 2 つに分ける**。`WeeklySlotSeriesConditions`（`sport`・`first_starts_at`・`first_ends_at`・`weeks`〔2〜12〕・`capacity`・`lesson_menu_id`。公開しない週を持たない）をプレビューの本文にし、`WeeklySlotPublicationRequest` は `allOf` でそれに `excluded_starts_at`（公開しない週。回の開始時刻で指す）を足したものにする。`allOf` はこの openapi の初使用で、生成型では交わりの型になり、`WeeklySlotSeriesConditions` に項目が無く `WeeklySlotPublicationRequest` にだけ有る。プレビューに項目が来ても、契約全体の扱いどおり読み捨てて結果に影響させない（画面の誤りは生成型で止める）。
3. **どの回が公開できるかの判定は、backend の domain の 1 つの関数（`WeeklySlotSeries::plan`）だけが行う**。確かめる段と公開する段で同じ関数を使い、画面は重なりを自分で判定しない。型は `SeriesWeeks`・`WeeklySlotSeries`・`SeriesOccurrence`・`SeriesOccurrenceOutcome`。過去・1 年より先・重なりは既存の `Slot` と `CoachCalendar` の規則を呼ぶ（書き直さない）。
4. **回ごとの結果は 1 回に 1 つ**。判定の順は 外した → 過去 → 遠すぎ → 重なり。契約の文字列は `publishable`（確かめるだけ）・`published`・`excluded`（公開の結果だけ）・`starts_in_the_past`・`starts_too_far_ahead`・`overlaps`。
5. **部分成功**: 重なる回などは公開せず、残りを公開する（1 回でも重なれば全体を断る形にはしない）。最大 12 件を同じコーチの排他の中の 1 つのトランザクションで保存し、保存に失敗したら 1 件も残さない（5xx。画面の「全件失敗」）。
6. **0 件の規則は 1 つ**: 422 `validation_failed` で断るのは、入力の上で外した残りが 0 件（重複を 1 つにまとめた後の外した週の数が `weeks` と同じ）のときだけ。判定の結果（重なり・過去・遠すぎ）で 0 件になったときは 200 で回ごとの結果を返し、`published_count` が 0 になる。確かめる段は外す週を持たないので、この 422 は起きない。ほかの 422（`weeks` の範囲・長さ 7 日以上・並びに無い公開しない週・メニューが合わないなど）は依頼ごと断り、何も公開しない。新しい `ErrorCode` は足さず `message` で理由を出す。
7. **DB・境界間イベント・行動イベントの定義・生徒アプリは変えない**。作られるのは今と同じふつうのスロットで、毎週の規則は保存しない。移行ファイルは足さず、`scheduling.slots` への複数行の INSERT を 1 トランザクションで行うだけ（表・列・制約は変えない）。
8. **契約の互換**: 既存の操作・スキーマ・`ErrorCode` は変えない。応答の任意項目（`slot_id`・`overlapping_slot_id`）は required にしない（K-0010）。student-app・coach-app の契約、asyncapi、`events.yaml` は変えない。

## 選ばなかった案（§4）

| 案 | 選ばなかった理由 |
|---|---|
| 画面が `listMyCoachSlots` と突き合わせて確かめ、`publishSlot` を n 回呼ぶ（契約を変えない） | 重なり・過去・1 年先の判定が画面と backend の 2 か所に割れる（K-0025 と同じ形）。読めなかったときに「公開できます」と出る誤りが起きる。途中で通信が切れると何件公開されたか分からない |
| 確かめる段を持たず、公開の操作に `dry_run` を付ける | 1 つの操作の中で「保存する・しない」と発火するイベントが分かれ、`x-analytics-events` が読みにくい。権限やログでも区別しにくい |
| 毎週の規則を保存し、先の週を自動で足す | 表が増え戻しにくい。チケットの求めは「まとめて公開」 |
| 全部か何もしないか（1 回でも重なれば全体を断る） | 12 週に 1 回の重なりで毎回条件を直させる |

## 危ういところ（§5）

- **確かめた後に枠が増える**: 確かめる段と公開する段は別の時点。公開の段で重なった回は結果に `overlaps` で出る。仕様で、全体を断らない。
- **同じ依頼の二重送信**: 2 回目は 1 回目の枠と全部重なり、200・`published_count` 0 で返る（外した週の数は `weeks` より少ないので 422 にならない）。重なりの規則が冪等の役をし、重複の枠は作られない。
- **最大 12 件を 1 つの排他で書く**: 今の 1 件より排他が少し延びるが、待つのは同じコーチの並行の公開だけ（測っていない）。
- **POST のプレビュー**: 保存しない操作に POST を使う。本文の項目が多いため（前例 `getCoachLeavePreview` は日付 2 つの GET）。
- **お休みの期間にも公開できる**: 今の 1 件の公開と同じで、お休みの期間を判定に入れない。変えるなら別の件。
- **まとめて作った枠どうしのつながりが残らない**: まとめての取り下げは今回できない。要るときは `series_id` の列を expand で足す。
- **公開し忘れは防ぎきれない**: 知らせる仕組みは範囲外。

## 結果

- 今回（契約の PR）: admin-web の openapi と `schema.ts`、契約の試験、用語集・ストーリー・この ADR。backend・画面は実装していない（続きのチケット）。
- 続き: backend は domain（型 4 つ）→ application（`PreviewWeeklySlots`・`PublishWeeklySlots`・`SlotRepository::add_series_to_calendar`）→ infra・interface・server、admin-web は予約枠タブの入口と画面 `coach-slots-bulk`（URL は `/coach?tab=slots&view=bulk`）。画面を足したら `apps/admin-web/screenshots/screens.ts`・`fixtures.ts` も同じ PR で直す。
- 事業主に確かめる仮決め: 週数の上限 2〜12 週（domain の定数 1 つで後から変えられる）、休む週を外す機能を初回に入れる（外し方は文字のボタン）、まとめ公開にだけ確認のダイアログを挟む、公開し忘れの知らせ・複数曜日の一度の指定は範囲外。**事業主の決定として書き換えない**。
- 戻し方: DB を変えないので、アプリを前の版に戻すだけでよい。作られた枠はふつうのスロットで、前の版でも読める・予約できる・取り下げられる。契約は足すだけなので古い画面と新しいサーバーの組み合わせでも既存の流れは壊れない。
- admin-web のコーチの画面はいずれ coach-app に移る（K-0011・ADR 0011）。移すときにこの 2 操作も同じ形で移す。
