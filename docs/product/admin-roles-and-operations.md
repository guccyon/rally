# 管理画面のコーチと本部の役割・本部の運営操作

同じ主題の文書:

- guccyon/rally の apps/admin-web/README.md

ここには、上の文書に書かれていない点だけを書く。

## 利用者とロール

- admin-web の利用者はコーチと本部の 2 ロール。本部は予約・コーチの受付停止/再開・お休み・お知らせ・低評価の対応・メニューの非公開・枠の需給を見て操作し、コーチは枠の公開・レッスンメニュー・ビデオ通話・動画添削の返却・チャットを行う。ワンショット契約はゴルフだけ
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/session/session.ts#L5-L11, guccyon/rally@e989ed1:apps/admin-web/src/components/labels.ts#L67-L71, guccyon/rally@e989ed1:apps/admin-web/src/api/errorMessage.ts#L4-L31

## 管理画面の利用者と画面

- 管理画面（admin-web）の利用者はコーチと本部の 2 ロール。コーチは枠の公開・レッスンメニュー・動画の添削・チャット・通話への参加・自分の評価・自己紹介を 1 画面のタブで扱い、本部は予約・コーチの受付と休み・レッスンメニューの公開・お知らせ・生徒の様子・低評価・未返信などを一覧の画面で見回る
  - 出どころ: guccyon/rally@154445e:apps/admin-web/src/components/coach/CoachHome.tsx#L32-L41, guccyon/rally@154445e:apps/admin-web/src/session/session.ts#L5-L11

## 本部の運営操作

- 本部の運営操作（コーチの受付の停止・メニューの本部による非公開・お知らせの取り下げ・コーチのお休み）は本部だけが解くか、戻せない。止めた・非公開にした記録は書き換えず残し、理由は任意で 200 文字まで
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L141-L150, guccyon/rally@e989ed1:specs/glossary.yaml#L183-L219, guccyon/rally@e989ed1:specs/glossary.yaml#L276-L287

## コーチのお休み

- コーチのお休みは日本時間の日付で始まりと終わりを含み 31 日まで・明日以降。期間に始まる有効な予約をすべて本部のキャンセルにし（回数を消費しない）、期間の枠を取り下げ、全部か何もしないか。重なるお休みは 409 で断る
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L276-L287

## コーチの対応待ち

- コーチの「対応待ち」は、添削中（review_status=in_progress）の動画・確定待ち（pending）で終了時刻がまだ来ていない予約・未読のあるスレッドの合計。終わった予約は対応できないので数えず、読めなかった一覧は 0 件として数えて残りは出す
  - 出どころ: guccyon/rally@154445e:apps/admin-web/src/components/coach/pendingTasks.ts#L14-L66

## 本部の絞り込みの URL

- 本部の一覧の絞り込み（コーチ・メニュー・スポーツ・キャンセルした人・生徒）は URL のクエリに残して再読み込み・共有で再現する。履歴は積まず replace し、手で書き換えた不正な値は「すべて」で開く（一部の ID は API の 422 理由をそのまま出す）
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/CancelledBookingsHome.tsx#L29-L83, guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/OverdueLiveSessionsHome.tsx#L43-L80

## 表示の文言

- コーチの名前は「〇〇 コーチ」、名前が分からなければ「担当コーチ」と出す。評価は 1〜5 の整数で、各点に言葉の目安（不満だった〜とてもよかった）を添え、範囲外は受け付けない
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/test/ui/labels_test.dart#L24-L45
