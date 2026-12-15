# 画面の表示と一覧の操作

## 表示の文言

- コーチの名前は「〇〇 コーチ」、名前が分からなければ「担当コーチ」と出す。評価は 1〜5 の整数で、各点に言葉の目安（不満だった〜とてもよかった）を添え、範囲外は受け付けない
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/test/ui/labels_test.dart#L24-L45

## 本部の絞り込みの URL

- 本部の一覧の絞り込み（コーチ・メニュー・スポーツ・キャンセルした人・生徒）は URL のクエリに残して再読み込み・共有で再現する。履歴は積まず replace し、手で書き換えた不正な値は「すべて」で開く（一部の ID は API の 422 理由をそのまま出す）
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/CancelledBookingsHome.tsx#L29-L83, guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/OverdueLiveSessionsHome.tsx#L43-L80

## 予約の確定待ちの警告

- 本部の予約一覧は、確定待ち（pending）のまま開始まで 24 時間を切った予約を目立たせる。24 時間はキャンセル規定の境目と同じ
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/src/components/headquarters/bookingPeriod.ts#L14-L48
