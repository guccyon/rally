# デザインシステムの変更履歴

形は `governance.yaml` の `changelog.format`（版・日付・変えたもの・理由・効く画面・承認）。

## 0.1.0（2026-11-01）

- 変えたもの: デザインシステムの最初の正本。コンセプト `rally-court`（人が選んだ）から principles・concept_tone・tokens・components・patterns・content・accessibility・governance を置いた。student-app のテーマ（`lib/ui/theme/`）と基本の部品（`lib/ui/components/`）、admin-web の `@theme`（`src/app/globals.css`）と基本の部品（`src/components/ui/`）を tokens.yaml に合わせた
- 理由: rally にはデザインシステムがなかった（student-app は `colorSchemeSeed: Colors.teal`、admin-web は Tailwind の既定の色だけ）。壊す名前はない
- 効く画面: student-app と admin-web の全画面（`screens.ts` と `capture_test.dart` のすべての id。色・書体・角丸・余白が変わる）。画面の作り替え（部品への置き換え）は別のタスク
- 承認: 人（コンセプトの選択）、工場（基準）

## 0.1.1（2026-11-02）

- 変えたもの: `tokens.yaml` の `typography.families` に `bundling_status` を書き足した（student-app の書体の同梱はまだ。今は名前で指定し、端末に Noto Sans CJK JP がなければ端末の既定のゴシックで出る）。admin-web の `@theme`（`src/app/globals.css`）に書体の段の字間（caption 0.02em・small と body 0.01em・title と headline -0.01em）を写した
- 理由: 正本の「student-app はアプリに同梱」と実際（pubspec に fonts がない）がずれていた。admin-web は大きさと行間だけを写していて字間が抜けていた。同梱は別のタスク
- 効く画面: admin-web の全画面（`screens.ts` のすべての id。字間が少し変わる）。student-app は変わらない
- 承認: 工場（文の直しとトークンの写し）

## 0.2.0（2026-11-02）

- 変えたもの: `tokens.yaml` の青の値（primary・focus_ring・info.fg #1E3FD0→#3A54B0、primary_pressed #1A2FA8→#2E4590、primary_container・info.container #E6EBFF→#E9EDF8、on_primary_container・info.on_container #14246E→#1E2A5C。scale.blue も同じ段）と contrast_checked の比。`concept_tone.yaml` に `copy`（コピー「コートの熱。次の練習へ、前のめりに。」の 3 語とデザインの結びつき）と `calm_primary`。`components.yaml` の empty_state に variants（screen・section）と基準を足し、文を text_muted から text にした。全部の部品に `preview`（状態ごとの見本）と `preview_css`、`typography.scale` に日本語の `sample` を足した。正本からカタログ（`catalog/catalog.html`・`catalog/catalog.png`）を組み立てる `tools/design-catalog/` を足した。アプリは student-app の `RallyColors`、admin-web の `@theme` を新しい値にし、両アプリの `EmptyState` が variant を受けてボタンの種類を決めるようにした
- 理由: 人が見本のカタログを見て「青が強い」「空の表示のボタンが読みにくい」と指摘し、彩度を下げた値と empty_state の形を決めた（2026-11-02）。名前は変えず値だけ。新しい値も WCAG 2.2 AA を満たす（primary は background で 6.83、surface で 6.15、primary_container で 5.83）
- 効く画面: student-app と admin-web の全画面（`screens.ts` と `capture_test.dart` のすべての id。青が落ち着く）。empty_state は今は両アプリのカタログ（`design-catalog`）だけが使う
- 承認: 人（色の役割の値の変更・concept_tone の変更、2026-11-02）、工場（部品の基準と見本）

## 0.3.0（2026-11-05）

- 変えたもの: `tokens.yaml` の `spacing.grid.pc` を書き換えた（「admin-web は 1 段で最大 48rem、一覧の表は 1 段の幅に収める」をやめ、読む画面は `reading` の最大 768px、本部の一覧の画面は `wide` の最大 1280px。どちらも左右 lg 24px で中央寄せ）。`spacing.grid.admin_web_narrow`（600〜1023px は幅いっぱいで左右 24px、600px 未満は左右 16px。表が収まらないときは表の包みだけを横に動かす）・`spacing.content_width_px`・`spacing.wide_rules` を足し、`typography.max_line_length` の注を合わせた。`components.yaml` に `data_table`（表）を足した（セルは単語の途中で折り返さない、見出し・日時・数字・名前・状態・種類は 1 行、列のあいだは spacing の段でセルの左右 sm 8px・列のあいだ md 16px、横スクロールは表の包みだけでページ全体は動かさない）。`patterns.yaml` の `common_layout.admin_web` と `list` に幅と表の基準、`accessibility.yaml` の `text-resize` に表の包みの例外（WCAG 1.4.10）、`governance.yaml` の lint に `table-no-page-scroll` を足した。admin-web に表の部品 `DataTable`（`src/components/ui/DataTable.tsx`）を足し、カタログ（`/design`）に見本を置いた。student-app のカタログには置かない（`not_for` に student-app とある）
- 理由: 本部の一覧の表が 48rem の枠（RoleGate の `max-w-3xl` と Section の padding で表は 550〜690px ほど）に押し込まれ、見出しや値が単語の途中で折り返し、列が `py-1` の余白だけでくっついていた（#896・#919）。既存の名前は消さず、`grid.pc` の値（文）だけを変えた。`reading` の 768px は今の 48rem と同じなので、読む画面の幅は変わらない
- 効く画面: 正本の上では admin-web の本部の一覧の画面（`screens.ts` の `hq-bookings*`・`hq-cancelled-bookings*`・`hq-students*`・`hq-coaches*`・`hq-lesson-menus*`・`hq-slot-supply*`・`hq-incomplete-coach-profiles*`・`hq-pending-video-reviews*`・`hq-returned-video-reviews*`・`hq-live-sessions*`・`hq-overdue-live-sessions*`・`hq-unanswered-messages*`）。表のセルの決まりは coach-* の表と本部の詳細の表にも効く（幅は reading のまま）。この版で画面が変わるのはカタログ（`design-catalog`）だけで、各一覧の RoleGate の幅と表の `DataTable` への置き換えは #896 の実装役のタスク
- 承認: 工場（新しい部品と should の基準、レイアウトの値の文の直し。must の追加と色の値の変更はない）

## 0.4.0（2026-11-05）

- 変えたもの: `components.yaml` に `date_field`（日付の欄。種類は `date`・`date_range`、状態は通常・押下・フォーカス・無効・読み込み中・誤り、誤りの文言の型は空の欄・終わりが始まりより前・31 日を超える）を足し、`text_field` の `not_for` に書き足した。`tokens.yaml` に `color.slot_state`（open は info、booked は success、closed は neutral）・`state_rules`・info の比を足した。`status_tag` にスロットの状態の見本、`governance.yaml` の lint に `date-field-only`・`state-color-map`、`requests` に `checkbox`（保留）を足した。admin-web に `DateField`・`DateRangeField`（`src/components/ui/DateField.tsx`）と誤りの型 `dateRangeError`（`src/components/ui/dateRange.ts`）、状態の色の対応 `SLOT_STATE_STATUS` を足し、コーチの予約枠の一覧の状態を `StatusTag` にした。student-app に `RallySlotState` を足した。両アプリの neutral の状態のタグに border の 1px の輪郭を付けた（`state_rules`）。両アプリのカタログに見本を足した（student-app は `date_field` を `not_for` により置かない）
- 理由: #455 の画面の設計で部品が足りなかった（admin-web は 11 の部品が `input type=date` を直に書き、スロットの状態に色の対応がなかった）。`date_field` は 2 つの欄にまたがる誤りと既定の期間を読む loading があるので、`text_field` の種類にせず別の部品にした。既存の名前と値は消していない
- 効く画面: 正本の上では admin-web の期間の欄のある画面（`hq-bookings*`・`hq-cancelled-bookings*`・`hq-live-sessions*`・`hq-returned-video-reviews*`・`hq-slot-supply*`・`hq-coach-reviews*`・`hq-low-reviews*`・`hq-students*`・`hq-announcements*`・`hq-coach-overview`・`coach-slots*`）と `design-catalog`。この版で画面が変わるのは両アプリの `design-catalog`、`coach-slots*`（状態がタグになる）。11 の部品の `input type=date` の `DateRangeField` への置き換えと `periodError` の文言の置き換えは別のタスク
- 承認: 工場（新しい部品・should の基準・対応の追加）

## 0.5.0（2026-11-06）

- 変えたもの: 「スコアボード」の方向に見直した（#981）。`tokens.yaml` の色の役割の値（primary・on_primary_container・text・on_secondary・inverse_surface #3A54B0／#10131A→インク #0E1013、primary_pressed #2E4590→#33372F、primary_container #E9EDF8→#E4E6E0、surface #F1F3F8→#F2F3EE、border #DDE1EA→#E4E6E0、border_strong #7D8599→#7A7F74、text_muted #4A5163→#5B6058、on_inverse_surface_muted #B8BFCC→#B9BDB3、focus_ring #3A54B0→#667F00、scrim の色、info を青からインクと surface に）と `contrast_checked`・`not_allowed_pairs`。`primary_container_pressed`（#D6D9D0）・`scale.ink` の 200 と 800・`scale.lime` の 700 を足し、`scale.blue` を deprecated にした（1.0.0 で消す）。数字の書体 `typography.families.numeric`（Barlow Condensed、SIL OFL 1.1）と `weights.extrabold`、書体の段 `figure`・`figure_sm` を足し、display（44px 900→numeric 64px 800）・headline（28px→32px・-0.03em）・title（20px 700→17px 900）の値と admin-web の headline（24px→28px・-0.02em）を変えた。`shape.usage` でボタンを pill から md に、elevation のカードを surface から background と border の線にした。`components.yaml` の button（角丸 md・高さ 56px・太さ 900、secondary を塗りに、text に下線、focus の状態）・card（variants の plain と booking の日付のコマ）・status_tag（点と字、urgent）・notice（inline を白地と左の線に、success の濃い面と完了の印）・list_row（selected）・data_table（包みの面をやめ、見出しの下線を primary の 2px に）・confirm_dialog（cancel を secondary に）と `preview_css`。`concept_tone.yaml` の `direction`・`calm_primary`・`copy`・`difference`、`principles.yaml` の one-hot-spot（ライムの用途を 3 つに）と not_doing、`patterns.yaml` の common_layout（Section を面で囲わない）、`accessibility.yaml` の例、`governance.yaml` の lint（font-family の allow、deprecated-token・button-shape・status-tag-shape を足した）。0.4.0 の `slot_state`・`state_rules`（neutral を点と字に合わせた）・`date_field`・lint・`requests` は残した。両アプリのテーマと基本の部品を新しい値と形にし、Barlow Condensed を両アプリに同梱した（student-app は `assets/fonts/` と pubspec の fonts と `LicenseRegistry`、admin-web は `public/fonts/` と `@font-face`、どちらも `OFL.txt`）。カタログ（`catalog/catalog.html`・`catalog.png`）を組み立て直した
- 理由: 人がカタログ 0.3.0 を見て「往年の Bootstrap 感があって垢抜けない」と指摘し、3 つの方向を同じ画面で比べて案 A「スコアボード」を選んだ（2026-11-05）。出どころは青のピル型の主ボタンと線の副ボタン、淡い色の札と知らせ、青みの灰、全部を同じ灰の面で囲うこと、字の大小差の小ささ、数字らしさのなさ。名前は消さず値と形だけを変えた。新しい値も WCAG 2.2 AA を満たす（primary は background で 19.05、text_muted は surface で 5.78、focus_ring は白で 4.56・インクの上で 4.17）。0.x の間は 0.2.0 と同じく、名前を保った値の変更と追加を minor とした。デザイナー役の正本は 0.4.0 として書かれていたが、0.4.0 は date_field（#455）で使っていたので 0.5.0 にした
- 効く画面: student-app と admin-web の全画面（`screens.ts` と `capture_test.dart` のすべての id。主なボタン・リンク・選択中・フォーカスがインクに、灰が中立に、ボタンが角丸 md に、カードと admin-web の Section が白地と線に、状態のタグが点と字に、知らせが白地と左の線（成功は濃い面）に変わる）。予約のカードの日付のコマ（`RallyBookingCard`）は部品とカタログ（`design-catalog`）だけで、ホームなどの画面への置き換えは別のタスク
- 承認: 人（色の役割の値・concept_tone と principles の変更・書体の追加、2026-11-05）、工場（部品の基準・lint・見本）

## 0.6.0（2026-11-07）

- 変えたもの: `components.yaml` に `select`（選択欄。状態は通常・押下・フォーカス・無効・読み込み中・失敗・誤り、文言の型は `load_failed`（「{名前}の一覧を読めませんでした。画面を更新すると、もう一度読み込めます。」）と `not_selected`（「{名前}が選ばれていません。一覧から 1 つ選んでください。」））と `preview_css` を足し、`text_field` の `not_for` に版を書き足した。`patterns.yaml` の `search_filter` に `admin_web_filter_row`（絞り込みの欄を gap md 16px で横に並べ、高さ 48px とボタンの下端をそろえる）と should の基準（決まった選択肢は select、先頭の行は「すべて」）を足し、`structure` を直した。`governance.yaml` の lint に `select-only` を足した（#997）。admin-web に `Select`（`src/components/ui/Select.tsx`。`TextField` の `FIELD` と `FieldFrame` の形に、右の余白 `pr-10` と `expand_more` のアイコン）と文言の型 `selectLoadFailed`・`selectNotSelected` を足し、`expand_more.svg` を同梱した。admin-web のカタログ（`/design`）に見本を置いた。student-app のカタログには置かない（`not_for`）。`catalog/catalog.html` を組み立て直した
- 理由: #992 の画面の設計で部品が足りなかった（プロダクトデザイナー役、ADR 0025）。`text_field` と `date_field` の `not_for` が select を指すのに定義がなく、admin-web の 18 の部品（本部 16・コーチ 2）の 46 の素の select が高さ・余白を画面ごとに変えていた。field は text_field と同じ形にし、トークンは足していない。既存の名前と値は消していない。must の追加はない
- 効く画面: 正本の上では admin-web の select のある画面（`hq-bookings*`・`hq-cancelled-bookings*`・`hq-lesson-menus*`・`hq-slot-supply*`・`hq-live-sessions*`・`hq-overdue-live-sessions*`・`hq-pending-video-reviews*`・`hq-returned-video-reviews*`・`hq-unanswered-messages*`・`hq-students*`・`hq-coaches*`・`hq-incomplete-coach-profiles*`・`hq-coach-reviews*`・`hq-low-reviews*`・`hq-announcements*`・`hq-announcement-*`・`coach-slots*`・`coach-lesson-menus`）と `design-catalog`。この版で画面が変わるのは admin-web の `design-catalog` だけ。素の select の `Select` への置き換えは別のタスク。student-app は変わらない
- 承認: 工場（新しい部品・should の基準・lint の追加）

## 0.7.0（2026-11-08）

- 変えたもの: `components.yaml` に入室前チェックの部品 `media_toggle`（入・切の切り替えボタン。種類は `mic`・`camera`・`speaker_test`）・`camera_preview`（カメラの映りの枠。状態は通常・押下・読み込み中（許可待ち）・無効（切）・失敗（使えない・ない）、文言の型は `denied`・`none`、must「映像と音を端末の外に送らず、残さない」）・`level_meter`（音の大きさの表示。10 段）・`join_bar`（入室の帯）と `preview_css` を足し、`button` の `not_for` に `media_toggle` を書き足した。見本を `select` 7→5・`date_field` 4→3 に絞った。`content.yaml` に `notation.datetime.countdown`（「あと 2:48」、読み上げは 1 分ごとと 0 のとき）・`actions.verbs`（`join`・`mic_off`・`mic_on`・`camera_off`・`camera_on`・`test_speaker`・`stop_test_sound`）・`errors.prejoin`・`glossary_mapping` の `prejoin_check` を足した。`governance.yaml` の lint に `media-no-record` を足し、`changelog.entries` を直近の版だけにした（0.1.0 からの全文はこのファイル）。admin-web に `MediaToggle`・`CameraPreview`・`LevelMeter`・`JoinBar`（`src/components/ui/`）と残り時間の表記 `countdown.ts`、アイコン `mic`・`mic_off`・`videocam`・`videocam_off`・`volume_up`・`stop_circle` を足し、`tests/designShapeLint.test.ts` に `media-no-record` の検査を足した。student-app に `MediaToggle`・`RallyCameraPreview`・`LevelMeter`・`JoinBar`（`lib/ui/components/`）と `lib/ui/countdown.dart` を足した。両アプリのカタログに見本を置き、`catalog/catalog.html` を組み立て直した
- 理由: #1040 の画面の設計で部品が足りなかった（プロダクトデザイナー役、ADR 0025）。トークンは足していない（`camera_preview` の icon は段にない 40px をやめ 24px）。既存の名前と値は消していない
- 効く画面: 入室前チェックの画面（student-app・admin-web のコーチの画面。id は #1040 で足す）と両アプリの `design-catalog`。この版で画面が変わるのは両アプリの `design-catalog` だけ
- 承認: 人（`camera_preview` の must の追加。マージの前に要る）、工場（部品・should・lint・文言）

## 0.8.0（2026-11-09）

- 変えたもの: `components.yaml` に `description_list`（ラベルと値の並び。種類は `inline`（term 10em・value の残り、あいだ md 16px）と `stacked`（画面の幅 600px 未満と値に複数行の文がある並び）。状態は通常・押下（value の中のリンクだけ）・無効（使わない。値がなければ「—」）・読み込み中（全体は section_text、項目ごとは「読み込み中…」）・失敗（全体は notice の inline、項目ごとは error_text））と `timeline`（経緯の並び。rail 16px・点 8px・border の 2px の線、点の色は booking_state・slot_state の対応だけで対応のない出来事は border_strong、状態は通常・押下・無効（使わない）・読み込み中・失敗・空）と `preview_css` を足した。字数の上限のため既存の見本を 10 個絞った（部品の定めは同じ）。`governance.yaml` の lint に `description-list-only` を足し、`state-color-map` を timeline に広げ、`requests` に `patterns-detail-items`（patterns の detail の structure に 2 つの部品を書き足す。次の版）を足した。admin-web に `DescriptionList`・`Timeline`（`src/components/ui/`）、student-app に `DescriptionList`・`Timeline`（`lib/ui/components/`）を足し、両アプリのカタログに見本を置き、`catalog/catalog.html` を組み立て直した
- 理由: #1030 の画面の設計で部品が足りなかった（プロダクトデザイナー役、ADR 0025）。admin-web の 7 か所の dl に、ラベルの幅と狭い幅の形がなかった。経緯はお知らせの取り下げなどでも要る。トークンと既存の名前・値は変えていない。must の追加はない
- 効く画面: 正本の上では admin-web の dl のある画面（`hq-booking-detail`・`hq-coach-overview`・`hq-coach-reviews*`・`hq-student-activity`・`hq-coach-leave*`・`hq-announcement-confirm`・`coach-live`）と `design-catalog`。この版で画面が変わるのは両アプリの `design-catalog` だけ。7 か所の dl の `DescriptionList` への置き換えと、予約の詳細の「状態が変わった記録」の `Timeline` への置き換えは別のタスク
- 承認: 工場（部品・should・lint の追加。must はない）

## 0.9.0（2026-11-14）

- 変えたもの: `components.yaml` に `kpi_figure`（指標の値の組。種類は `hero`（card の plain に今月を figure、右に前月を small text_muted、見方を small text_muted。北極星だけ）と `cell`（data_table の numeric のセル。前月の列は text_muted）。状態は通常・押下（押せない）・無効（使わない）・読み込み中（hero は label を残し「読み込み中…」、cell は data_table の loading）・失敗（hero は error_text、cell は data_table の error）・出せない（`unavailable`。「—」と理由。hero は 1 文、cell は 10 字までの語））と `preview_css` を足し、`card` の `not_for` と `data_table` の `numeric` の注に `kpi_figure` を書き足した。字数の上限のため既存の見本を 19 個絞り、使わなくなった `preview_css` を消した（部品の定めは同じ）。`governance.yaml` の lint に `one-kpi-hero`、`requests` に `tokens-figure-use`（tokens.yaml の figure の用途に北極星を足す。次の版）と `trend_indicator`（前月からの向き。API が向きを返すと決まるまで保留）を足した。admin-web に `KpiFigure`・`KpiCell`（`src/components/ui/KpiFigure.tsx`）を足してカタログに見本を置き、student-app のカタログからは理由付きで除いた。`catalog/catalog.html` を組み立て直した
- 理由: #1462 の画面の設計で部品が足りなかった（プロダクトデザイナー役、ADR 0025）。figure の数字はホームのまとめの数だけで、指標の前月の弱め方と、値を出せないときの「—」と理由の出し方（表のセルと card の 2 か所）がなかった。トークンと既存の名前・値は変えていない。must の追加はない
- 効く画面: 正本の上では本部の指標の画面（id は #1462 で足す）と `design-catalog`。この版で画面が変わるのは admin-web の `design-catalog` だけ。student-app は変わらない
- 承認: 工場（部品・should・lint の追加。must はない）

## 0.10.0（2026-11-14）

- 変えたもの: `components.yaml` に `app_bar`（アプリバー。種類は `top`（戻るなし）・`back`（戻るあり）、入口は ホーム・自分の予約・自分の動画・チャット・お知らせ・通知の設定・プロフィールの順、しるしはチャットが count・お知らせが dot。状態は通常・押下・フォーカス・無効（送信中。戻ると入口と端末の戻るを止める）・読み込み中（下に 4px の bar）・失敗（バーは変えない））と `chip`（チップ（選択）。種類は `choice`・`filter`、状態は通常・押下・フォーカス・無効（送信中）・読み込み中・失敗（select の `load_failed` の文言）・誤り（「{label}が選ばれていません。1 つ選んでください。」））と `preview_css` を足し、`button` と `select` の `not_for` を `chip` に向けた。字数の上限で既存の見本を絞り、文の経緯の注を削った（部品の定めは同じ）。`governance.yaml` の lint の `button-shape` から chip を除き、`a11y-labels` に label のない chip の group を足した。student-app に `RallyAppBar`（`lib/ui/components/rally_app_bar.dart`）と `RallyChoiceChips`（`lib/ui/components/rally_choice_chips.dart`）を足し、カタログに見本を置いた。admin-web のカタログには置かない（両部品とも `not_for` に admin-web）。`catalog/catalog.html` を組み立て直した
- 理由: #1404 の画面の設計で部品が足りなかった（プロダクトデザイナー役、ADR 0025。#1454）。今の `FlowScaffold`（Material の AppBar と `rally_theme.dart` の `appBarTheme`）と `SportSelector`（ピルの選択）を写して正本にした。トークンと既存の名前・値は変えていない。must の追加はない
- 効く画面: 正本の上では student-app の全画面のアプリバー（`FlowScaffold`）、登録とスロットを探す画面のスポーツ（`SportSelector`）、#1404 の studentLaunch・studentLogin・studentLoginCode と `design-catalog`。この版で画面が変わるのは student-app の `design-catalog` だけ。`FlowScaffold` と `SportSelector` の部品への置き換えは別のタスク
- 承認: 工場（部品・should・lint の追加。must はない）

## 0.11.0（2026-11-16）

- 変えたもの: `components.yaml` に `table_sort`（表の並べ替え。見出しの button と印（今の並びは `arrow_downward`・`arrow_upward`、ほかの押せる列は `unfold_more`）、表の上の order_text「12 件・開始の新しい順」。状態は通常・押下・無効（読み直すあいだ）・読み込み中・失敗（文言の型 `sort_failed`）。日時は新しい順・古い順、数は多い順・少ない順で、並べない 3 つ目の状態は作らない）と `value_note`（値の注記。「（参考）」の語を small text_muted で値に添え、数の列は値の左、語の意味は表の下に 1 文（table_note）。状態は通常・押下（押せない）・無効（使わない）・読み込み中（表のまま）・失敗（印を読めない行は注記なし））と `preview_css` を足し、`data_table` の parts・behavior・wording から両方を指した。`governance.yaml` の lint に `table-sort-aria` を足し、`requests` の `patterns-detail-items` に patterns の list へ書き足すことを足した。admin-web の `DataTable` に `sort`（列の `sort` の key と kind、今の並び・件数・読み込み中・失敗）と `notes`（表の下の説明と aria-describedby）、部品 `ValueNote`（`src/components/ui/ValueNote.tsx`）、アイコン `arrow_downward`・`arrow_upward`・`unfold_more` を足し、`tests/designShapeLint.test.ts` に `table-sort-aria` の検査を足した。admin-web のカタログ（`/design`）に見本を置き、student-app のカタログからは理由付きで除いた。`catalog/catalog.html` を組み立て直した
- 理由: #1466 の画面の設計で部品が足りなかった（プロダクトデザイナー役、ADR 0025。#1493）。並べ替えは patterns の list の「画面の中で並べ替えない」を守るため API で読み直す形にした。デザイナー役の正本は 0.9.0 として書かれていたが、0.9.0 は kpi_figure（#1462）、0.10.0 は app_bar と chip（#1404）で使っていたので、2 つの部品と data_table の書き足しだけを今の正本に足して 0.11.0 にした（正本の他の部品の見本の絞り込みは、今の正本と食い違うので写していない）。トークンと既存の名前・値は変えていない。must の追加はない
- 効く画面: 正本の上では admin-web の #1466 の画面と、API に並べ方の引数がある本部の一覧と `design-catalog`。この版で画面が変わるのは admin-web の `design-catalog` だけ。student-app は変わらない
- 承認: 工場（部品・should・lint の追加。must はない）

## 0.12.0（2026-11-16）

- 変えたもの: `components.yaml` に `navigation_bar`（下のタブ。行き先は ホーム home・予約 event_note・チャット chat_bubble・お知らせ notifications・マイページ person の 5 つ、高さ 72px・上に border 1px・影なし、item は 5 等分で全体が押せる範囲、選択中は indicator（primary_container）・塗りのアイコン・900 の text、しるしはチャットが count（100 以上は「99+」・background の 2px のふち）・お知らせが dot。状態は通常・選択中・押下・フォーカス・無効（使わない）・読み込み中・失敗（未読の数を読めないときはしるしを出さない）。読み上げは「チャット、未読 3 件、タブ、5 個中 3 個目、選択中」）と `preview_css` を足し、`button` の `not_for`・`badge` の `max_label`・`notice` の toast・`join_bar` の behavior から指した。`patterns.yaml` の `navigation` の student_app を proposed から決めた形（出す画面・隠す画面・未読）にし、基準を 2 つ足した。`common_layout.student_app` と `detail` の structure（description_list と timeline）を書き足した。`governance.yaml` の lint に `nav-bar-only`、`requests` に `a11y-nav-label` を足し、`patterns-detail-items` を list の分だけにした。student-app のテーマに `navigationBarTheme` を、部品 `RallyNavigationBar`（`lib/ui/components/rally_navigation_bar.dart`）を足し、カタログに見本を置いた。`catalog/catalog.html` を組み立て直した
- 理由: アプリバーの右の入口が 7 つのラベルのないアイコンで、どれが予約か分からず親指も届かない（#1441・#1541）。5 つ目は 360px の 72px に収まる「マイページ」。デザイナー役の正本は 0.9.0 として書かれていたが、main はすでに 0.11.0（kpi_figure・app_bar・chip・table_sort・value_note）なので、navigation_bar と patterns・lint・requests の書き足しだけを今の正本に足して 0.12.0 にした（正本の他の部品の見本の絞り込みと文の詰めは、今の正本と食い違うので写していない）。トークンと既存の名前・値は変えていない。must の追加はない
- 効く画面: 正本の上では student-app の登録後の画面（`home*`・`my-*`・`message-threads`・`messages`・`notifications`・`notification-settings`・`profile`・`coach-*`・`booking-*`・`lesson-completion`）と `design-catalog`。この版で画面が変わるのは student-app の `design-catalog` だけ。`FlowScaffold` の入口のアイコンの `RallyNavigationBar` への置き換えと、`app_bar` の `actions` の見直しは #1441 のプロダクトデザイナー役と実装役のタスク
- 承認: 工場（部品・should・lint の追加。must と色の値の変更はない）

## 0.13.0（2026-11-16）

- 変えたもの: `components.yaml` の `status_tag` に通話品質の色の対応 `call_quality_state`（low は danger、fair は warning、ok と no_data は neutral。キーと境の点は仮）・`call_quality_rule`（danger は low だけ。値を足すときは warning か neutral）・`call_quality`（低品質も default で urgent にしない）・状態（通常・押下（押せない）・無効（使わない）・読み込み中（置き場に任せる）・失敗（「—」））と見本を足した。`data_table` に `selectable`（行を 1 つ選び詳細を表の横か下に出す表。名前の列を select_cell（button の text）にし、先頭のセルの左を sm 8px）・`selected`（primary_container の面と先頭の primary の 4px の線、row_highlight より優先）・`selected_contrast` と、状態の default・pressed・disabled・selected、loading と error の詳細の欄の書き足し、should 2 つ（row_highlight は急ぎの予約の行だけ、選んだ行は線と aria-selected でも示す）と見本と `preview_css` を足した。`row_highlight` は確定待ちのまま 24 時間以内の予約の専用のまま。`governance.yaml` の lint に `row-highlight-only` を足して `state-color-map` を `call_quality_state` に広げ、`requests` に `glossary-call-quality`・`tokens-call-quality-state`・`data-table-selected-use` を足した。`specs/glossary.yaml` に `call_quality_score`（通話品質スコア。states は 低品質・やや低い・問題なし・指標なし）を、`content.yaml` の `glossary_mapping` に同じ語（表の見出しは「品質スコア」）を足した。admin-web に `CALL_QUALITY_STATE_STATUS`（`src/components/ui/status.ts`）と `DataTable` の `selection` を足し、`tests/designShapeLint.test.ts` に `row-highlight-only` の検査を足した。admin-web のカタログ（`/design`）に見本を置いた。`catalog/catalog.html` を組み立て直した
- 理由: #1465 の画面の設計で部品が足りなかった（プロダクトデザイナー役、ADR 0025。#1527）。row_highlight を低品質に広げると急ぎの予約の印が薄まる（one-hot-spot）。低品質は時間で急がないので、並び順（API）・品質の列・status_tag の danger の点で示す。デザイナー役の正本は 0.9.0 として書かれていたが、0.9.0〜0.11.0 は kpi_figure（#1462）・app_bar と chip（#1404）・table_sort と value_note（#1466）で、0.12.0 は navigation_bar（#1541）で使っていたので、status_tag と data_table の書き足しだけを今の正本に足して 0.13.0 にした（正本の他の部品の見本の絞り込みは、今の正本と食い違うので写していない）。トークンと既存の名前・値は変えていない。must の追加はない
- 効く画面: 正本の上では #1465 の本部の通話品質の画面（id は #1465 で足す）と、status_tag と data_table のある admin-web の画面と `design-catalog`。この版で画面が変わるのは admin-web の `design-catalog` だけ。student-app は変わらない（data_table は `not_for` に student-app、通話品質は本部だけが見る）
- 承認: 工場（対応・部品の状態・should・lint の追加。must はない）

## 未公開（2026-12-29）

- 変えたもの: 独自の形の `tokens.yaml` を `tokens.source.yaml` に改名した（中身は同じ）。開発部の共通の形の `README.md`・`tokens.yaml`・`system.yaml`・`components/<部品の id>.yaml`（44 個）を追加した。アプリの試験・`tools/design-catalog`・文書とコメントの参照は `tokens.source.yaml` を指す
- 理由: 共通の形のトークンと名前がぶつかるため（#1864）。値・部品・画面は変えていない
- 効く画面: なし（コメントと試験の読み先だけ）
- 承認: 工場（名前の変更と追加。値の変更はない）

## 0.14.0（2026-12-30）

- 変えたもの: `patterns.yaml` の `list` に、コーチを探す（student-app）が上の「お気に入りのコーチ」欄と下の「すべてのコーチ」欄に分ける例外の should を足した（どちらも API の順のまま。お気に入りが 0 人なら分けない。ホームのお気に入りの欄とは並びが違う）
- 理由: #1878。お気に入りのコーチが人数の中に混ざって探しにくい。部品・トークン・既存の名前と値は変えていない
- 効く画面: student-app の `coach-search`・`coach-search-w360`・`coach-search-w402`
- 承認: 工場（文の追加。must はない）

## 0.15.0（2026-12-30）

- 変えたもの: `patterns.yaml` の `list` の should「並べ方は API が返した順のままにし、画面の中で並べ替えない」に例外を書き足した。生徒アプリの「これからの予約」（ホームの欄と、自分の予約の画面 `MyBookingsScreen` の上の欄）は、キャンセル済みでなく始まっていない予約だけを開始の近い順に並べる。分け方と並べ方は `StudentFlowNotifier.myBookingSections` の 1 か所で決め、「これまでの予約」は API の順のまま。level は should のまま。部品・トークンは変えていない
- 理由: 自分の予約で、API の並び（開始の新しい順）のままだと次のレッスンが「これから」の群の末尾に埋もれる（t-489）。ホームはすでに近い順に並べていて、この規則に書かれていない例外だった。API の契約（並び）は他のクライアントと文書が前提にしているので変えず、アプリの 1 か所に寄せて明示した
- 効く画面: student-app の `home`（見た目は変わらない）と `my-bookings`（「これからの予約」「これまでの予約」の 2 つの欄に分かれる）
- 承認: 工場（should の書き足し。must・値の変更はない）

## 0.16.0（2026-12-30）

- 変えたもの: `patterns.yaml` の `list` に、受けたレッスン（まだ評価していないものを上）と自分の動画（添削が返ってきた動画を上）が、それぞれそのほかを下の欄に分ける例外の should を足した（どちらも API の順のまま。欄が 0 件ならその欄に空の表示）。部品・トークンは変えていない
- 理由: #1885。評価していないレッスンが評価済みの間に混ざり、評価を忘れやすい。自分の動画（t-544）は同じ型なのに例外の文が無かったので一緒に書いた
- 効く画面: student-app の受けたレッスン（キャプチャの一覧には無い）と自分の動画
- 承認: 工場（文の追加。must はない）

## 0.17.0（2027-01-02）

- 変えたもの: `components.yaml` の `date_field` の `use` に「入力フォームにも使う（コーチの「休みの予告」の始まり・終わり。誤りの印と文の出し方は絞り込みと同じ）」の 1 文を足した。`content.yaml` の `glossary_mapping` に `coach_time_off_notice`（休みの予告。生徒の欄の見出しは「お休みの予定」）を足した。部品・トークン・variants・誤りの文は変えていない
- 理由: t-836（tk-159）。コーチが休む期間を前もって残す入力フォームに日付の期間の欄が要り、新しい部品を作らず `date_field` を使う。絞り込み用とだけ書いてあると、入力に使うのが部品の範囲外に読める
- 効く画面: admin-web のコーチの「予約枠」タブの「休みの予告」（画面は別のタスクで足す。今はキャプチャの一覧（`screens.ts`）に無い）
- 承認: 工場（部品の `use` の 1 文と用語の写し。must はない）
