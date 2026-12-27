# ビデオ通話の入室とプライバシー

同じ主題の文書:

- guccyon/rally の docs/adr/0002-gen1-open-questions.md
- guccyon/rally の docs/adr/0015-live-lesson-awaiting-coach-refetch.md

ここには、上の文書に書かれていない点だけを書く。

## コーチの入室前チェック

- コーチは予約の開始 5 分前から入室前チェック（カメラ・マイク・スピーカーの確認）を開け、入室は開始時刻になってから（前だと 409 slot_not_started）
  - 出どころ: guccyon/rally@e989ed1:apps/admin-web/screenshots/fixtures.ts#L115-L116, guccyon/rally@e989ed1:apps/admin-web/screenshots/screens.ts#L94-L110, guccyon/rally@e989ed1:apps/admin-web/screenshots/screens.ts#L188-L201

## 同期レッスンの入室

- 通話セッションは予約したスロットの開始時刻ちょうどから開始でき（環境ごとの例外なし）、入室前チェックは開始 5 分前から開ける。本部が終わったことにした通話は品質の指標を持たず、完了したレッスンとして数えない
  - 出どころ: guccyon/rally@e989ed1:specs/glossary.yaml#L227-L251

## 外部連携（Gen1）

- Gen1 の通話基盤はモックで実際の通話をせず、閉じたときの接続品質を良好／品質の低い回線の分布から乱数で返す。良好の範囲はジッタ 30 ms・往復 150 ms 以内（ITU-T G.114 / G.1010 の目安、ADR 0002 Q1）で、通話品質スコアは計算しない
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/infra/src/mock_alt_video_call_provider.rs#L1-L53

## 端末の権限とプライバシー

- 生徒アプリは入室前チェックのためだけにカメラ・マイクを使い、映像・音は端末の中で映す・大きさを計るだけで録画・録音・送信しないと iOS の利用目的に書いている。入室前チェックで録る・送る機能を足すと利用目的の文と食い違う
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/ios/Runner/Info.plist#L29-L32

## プライバシー（入室前チェック）

- 生徒アプリの入室前チェックはカメラ・マイクを端末の中で映す・音量を計るだけに使い、録画・録音・送信はしないと利用者に約束している（iOS の許可を求める文）。入室前チェックで映像・音を送る機能を足すと、この約束の文と食い違う
  - 出どころ: guccyon/rally@0a83752:apps/student-app/ios/Runner/Info.plist#L29-L32
- 入室前チェックでは端末のカメラは映すだけ、マイクは音の大きさを計るだけで、映像と音を録らない・残さない・端末の外に出さない
  - 出どころ: guccyon/rally@6c72ea5:apps/student-app/pubspec.yaml#L19-L23, guccyon/rally@6c72ea5:apps/student-app/README.md#L37-L37
