# 利用者のロールと本部の運営操作

同じ主題の文書:

- guccyon/rally の docs/adr/0011-entrance-split-coach-app-admin-web.md

ここには、上の文書に書かれていない点だけを書く。

## 利用者とロール

- admin-web の利用者はコーチと本部の 2 ロール。本部は予約・コーチの受付停止/再開・お休み・お知らせ・低評価の対応・メニューの非公開・枠の需給を見て操作し、コーチは枠の公開・レッスンメニュー・ビデオ通話・動画添削の返却・チャットを行う。ワンショット契約はゴルフだけ
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/session/session.ts#L5-L11, guccyon/rally@e989ed1:apps/admin-web/src/components/labels.ts#L67-L71, guccyon/rally@e989ed1:apps/admin-web/src/api/errorMessage.ts#L4-L31

## 本部の運営操作

- 本部の運営操作（コーチの受付の停止・メニューの本部による非公開・お知らせの取り下げ・コーチのお休み）は本部だけが解くか、戻せない。止めた・非公開にした記録は書き換えず残し、理由は任意で 200 文字まで
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L141-L150, guccyon/rally@e989ed1:specs/glossary.yaml#L183-L219, guccyon/rally@e989ed1:specs/glossary.yaml#L276-L287

## コーチのお休み

- コーチのお休みは日本時間の日付で始まりと終わりを含み 31 日まで・明日以降。期間に始まる有効な予約をすべて本部のキャンセルにし（回数を消費しない）、期間の枠を取り下げ、全部か何もしないか。重なるお休みは 409 で断る
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L276-L287
