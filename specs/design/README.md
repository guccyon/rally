# デザインシステム

この製品のデザインシステムの正本です。人が読んで直せる形で、開発部（工場）はこのファイルを読んで画面を設計します。
直したら通常どおりプルリクエストで取り込んでください。次に読んだときから、直したものが正本になります。

## ファイル

| ファイル | 中身 |
|---|---|
| `tokens.yaml` | トークン（色・余白・文字など）。W3C Design Tokens の入れ子。葉は `$type`・`$value`・`$description` |
| `system.yaml` | 要約・選んだコンセプト・プラットフォーム（アプリ）ごとの案内（コンセプトの 1 文・原則・使う色・文字の様式・画面の型・文言の決まり。値は `tokens.yaml` の名前で指す）・文字と背景の組（`version` は自由に使ってよい欄） |
| `components/<部品の id>.yaml` | 部品 1 つにファイル 1 つ。名前・用途・プラットフォーム・アプリ・実装との対応・共有の CSS・状態ごとの見本の HTML |

## 決まり

- 部品の id とトークン名は、英小文字で始め、英小文字・数字・`_`・`-` だけにします。トークン名はドットで区切ります（例 `color.on_primary`）
- 部品のファイル名は `<部品の id>.yaml` にし、中の `id` と同じにします
- 部品の CSS は、その部品のクラス（`.c-<id>`）を含めます。見本の HTML にはスクリプト・外の URL・フォームを置きません
- 読めないファイルがあっても工場は止まりません。読めたものだけで読み、読めなかった理由を次のデザインの仕事に渡して直します

## この製品での運用

### 出どころ

- 正本: specs/design/ の tokens.yaml・components.yaml（preview・preview_css）・principles.yaml・concept_tone.yaml・content.yaml・patterns.yaml（guccyon/rally、先頭 68bc9d6）
- student-app のテーマ: apps/student-app/lib/ui/theme/rally_tokens.dart（scrim は 49 行、easing は 173-175 行）・rally_theme.dart
- student-app の部品: apps/student-app/lib/ui/components/*.dart（rally_button・rally_app_bar・rally_navigation_bar・booking_card・confirm_dialog ほか 19 ファイル）
- admin-web のテーマ: apps/admin-web/src/app/globals.css の @theme（--color-scrim は 49 行、--default-transition-timing-function は 109 行）
- admin-web の部品: apps/admin-web/src/components/ui/*.tsx（Button・Notice・Card・ListRow・DataTable・Select・DateField・KpiFigure・ConfirmDialog・Section・ResultMessage ほか）
- 使われている数: オンボーディングのカタログ（platform_catalog.json）と admin-web の数え直し（font-semibold 53・12px の余白 37）
- 前の回の検査の指摘（t-437 の design.inspect 1・2 回目）: scrim と easing が抜けていた。今のファイルを残す扱いを書いていなかった
- 正本: /work/context/system.json（承認済みのトークン・部品・文字と背景の組。案内は空だった。直した 5 部品の css と見本はここから文字どおり写した）
- specs/design/concept_tone.yaml・principles.yaml・patterns.yaml・content.yaml（guccyon/rally、先頭 875a4b3）
- 使われている色と文字の数: student-app の RallyColors・RallyTypography の参照（lib/ 全体）、admin-web の tsx と components/ui/status.ts の Tailwind のクラス、globals.css の @theme

### ばらつきと基準

同じ役目なのに値や実装が複数ある所です。基準にしたものを正本に書き、ほかはここに並べます（コードは直していません）。

- `typography.weights.bold`: 正本に 600 は無い。代表の値は 700 のまま
  - 見つかったもの: admin-web の font-semibold（600）が 53 か所（apps/admin-web/src 全体）
- `spacing.scale_px.sm`: 正本の段に 12px は無い。コードは直さない
  - 見つかったもの: admin-web の p-3・gap-3 など 12px が 37 か所（apps/admin-web/src 全体）
- `button`: components.yaml の button の admin_web_height_px と label の書き分けどおり。プラットフォームで別の id にした
  - 見つかったもの: admin_button（Button.tsx）は高さ 48・700
  - 見つかったもの: RallyButton（rally_button.dart）は高さ 56・900
- `camera_preview`: components.yaml の ratio の書き分けどおり
  - 見つかったもの: admin_camera_preview（CameraPreview.tsx）は 16:9・512px まで
- `typography.scale.headline.size`: typography.scale.headline_admin_web.* として別の名前で持つ
  - 見つかったもの: admin-web の見出しは 28px・-0.02em（globals.css --text-headline）
- `app_bar`: 見本は back と送信中だけにした
  - 見つかったもの: components.yaml の actions（入口のアイコン 7 つ）は今の画面で使われていない（navigation_bar に移った）
- `color.roles.secondary`: コードの見た目を基準にして、管理画面の案内に載せた
  - 見つかったもの: admin-web の Notice.tsx:17 の完了の印が bg-secondary を使っている
  - 見つかったもの: globals.css:37 のコメントは「admin-web では使わない」

### 確かめたいこと

- 管理画面の成功の知らせ（apps/admin-web/src/components/ui/Notice.tsx:13-17）は濃い面とライムの完了の印を使うが、globals.css:37 のコメントは「admin-web では使わない」とある。コードの見た目を基準に管理画面の案内にも載せた。コメントとコードのどちらを正とするか
- 部品の説明の文の英語の内部の名前は、この下書きでは 5 つ（スコアの面・空の表示・読み込み中と、その管理画面の 2 つ）だけ直した（見た目は変えず文だけ）。ほかの 39 個の説明（入室の帯・表の並べ替え・ボタン（管理画面）など）にも内部の名前が残る。同じように文だけ直す件を別に立てるか
- 部品の呼び名の「（admin-web）」は、直した 2 つだけ「（管理画面）」にした。ほかの部品の呼び名もそろえるか
- 生徒アプリのボタンの文字（本文の大きさ・太さ 900・行の高さ 1.25）は、行の高さ 1.25 のトークンが無い。文字の様式では大きさと太さだけを指した
- 今の正本の未決（管理画面の太さ 600 と余白 12px・使われていない色の段・幕の色を 8 桁で持つこと）は、この下書きでは扱っていない。そのまま残る

### 変え方

- このフォルダのファイルを直してプルリクエストで取り込みます。次に工場が読んだときから、直したものが正本になります
- ばらつきを基準に寄せるのは、その画面を触る変更のときに少しずつ行います。まとめて寄せる変更は、この欄を見た人が頼みます
