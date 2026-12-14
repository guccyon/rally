# 利用者のロールと本部の運営操作

同じ主題の文書:

- guccyon/rally の apps/admin-web/README.md
- guccyon/rally の docs/adr/0011-entrance-split-coach-app-admin-web.md

ここには、上の文書に書かれていない点だけを書く。

## 利用者とロール

- admin-web の利用者はコーチと本部の 2 ロール。本部は予約・コーチの受付停止/再開・お休み・お知らせ・低評価の対応・メニューの非公開・枠の需給を見て操作し、コーチは枠の公開・レッスンメニュー・ビデオ通話・動画添削の返却・チャットを行う。ワンショット契約はゴルフだけ
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/session/session.ts#L5-L11, guccyon/rally@e989ed1:apps/admin-web/src/components/labels.ts#L67-L71, guccyon/rally@e989ed1:apps/admin-web/src/api/errorMessage.ts#L4-L31

## コーチの入口

- コーチは coach-app（モバイル、メールアドレスと確認コード）にログインするが、予約枠の登録・添削の返却・通話・チャットなどが coach-app に移るまでは admin-web の /coach/login（PC）を移行中だけ使う（ADR 0011）
  - 出どころ: guccyon/rally@e989ed1:specs/stories/actors.yaml#L11-L16, guccyon/rally@e989ed1:docs/adr/0011-entrance-split-coach-app-admin-web.md#L1-L1

## 本部の運営操作

- 本部の運営操作（コーチの受付の停止・メニューの本部による非公開・お知らせの取り下げ・コーチのお休み）は本部だけが解くか、戻せない。止めた・非公開にした記録は書き換えず残し、理由は任意で 200 文字まで
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L141-L150, guccyon/rally@e989ed1:specs/glossary.yaml#L183-L219, guccyon/rally@e989ed1:specs/glossary.yaml#L276-L287

## コーチのお休み

- コーチのお休みは日本時間の日付で始まりと終わりを含み 31 日まで・明日以降。期間に始まる有効な予約をすべて本部のキャンセルにし（回数を消費しない）、期間の枠を取り下げ、全部か何もしないか。重なるお休みは 409 で断る
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L276-L287

## 予約の確定待ちの警告

- 本部の予約一覧は、確定待ち（pending）のまま開始まで 24 時間を切った予約を目立たせる。24 時間はキャンセル規定の境目と同じ
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/bookingPeriod.ts#L14-L48

## 本部の絞り込みの URL

- 本部の一覧の絞り込み（コーチ・メニュー・スポーツ・キャンセルした人・生徒）は URL のクエリに残して再読み込み・共有で再現する。履歴は積まず replace し、手で書き換えた不正な値は「すべて」で開く（一部の ID は API の 422 理由をそのまま出す）
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/CancelledBookingsHome.tsx#L29-L83, guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/OverdueLiveSessionsHome.tsx#L43-L80

## 表示の文言

- コーチの名前は「〇〇 コーチ」、名前が分からなければ「担当コーチ」と出す。評価は 1〜5 の整数で、各点に言葉の目安（不満だった〜とてもよかった）を添え、範囲外は受け付けない
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/test/ui/labels_test.dart#L24-L45
