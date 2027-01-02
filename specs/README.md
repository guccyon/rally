# specs/

プロダクト共通の SSOT。P1 入口のブートストラップで Blueprint から骨格を生成する。

**最初に `product-context.md` を読む**（Blueprint の要点。事業の形・Gen1 の範囲・不変条件・用語の注意）。

- `glossary.yaml`: ドメイン用語（Blueprint の domain_glossary）
  - 骨格を配置済み（中核の 12 語）。構造は `terms:` の配列で、各項目は `id`（英小文字スネークケース）・`ja`・`definition`（1 文）・`context`（context-map.yaml の id）を持つ
- `context-map.yaml`: 境界づけられたコンテキスト（初期案を配置済み。Gen1 のコアは identity / scheduling / entitlement。glossary の context はこの id を使う）
- `contracts/`: OpenAPI / AsyncAPI。5 アプリ分の境界を最初から引き、実装するのは Gen1 のクライアントのみ
  - 枝を配置済み（`api/` に student-app / admin-web / coach-app / coach-web / golf-app、`events/`）。`api/student-app/openapi.yaml` に Gen1 一周シナリオの最小 API を置いた。規約と互換ポリシーは `contracts/README.md`
- `analytics/`: 行動イベントの定義とセマンティック層
  - `events.yaml` を配置済み（Gen1 一周シナリオの行動イベント 11 件と、チャットの `message.sent`、発火が後続の `followup_notification.opened`）。構造は `events:` の配列で、各項目は `name`（`<対象>.<出来事>`）・`ja`・`context`（context-map.yaml の id）・`actor`（student | coach | system）・`required`（必須属性。`occurred_at` と `student_id` / `coach_id` のどちらかを必ず含む）・`kpi`（KPI 名 or null）を持ち、任意で `planned_by` を持つ。`planned_by` は、発火するユースケースが後続のチケットにあるイベントの印で、値はチケット（`<owner>/<repo>#<番号>` の文字列。例: `guccyon/rally#1464`）。付いている間は backend の発火・見本の網羅の試験から外れ、発火の表（`EMITTERS`）に載ると落ちる。発火を作ったら外す。すべてのイベントに付けられる共通の任意属性はトップレベルの `common_optional:`（各項目は `name`・`ja`・`description`・`example`）に置き、今は `release_id`（版（Release）の ID。例: `guccyon/rally@0.1.0`）と `app_version`（アプリの版。例: `0.1.0`）。利用者の声や不具合の報告を版に結ぶ入口で、発火する側は値が分かるときだけ付け、分からなければ付けない（欠けていても発火は止めない）。`required` には入れない
  - `kpi.yaml` を配置済み（セマンティック層。KPI 6 件、うち north star 1 件）。構造は `kpis:` の配列で、各項目は `id`・`ja`（events.yaml の `kpi` が指す名前）・`north_star`・`formula`（events.yaml のイベント名と属性だけで書く擬似 SQL。書き方と語彙 `vocabulary:` はファイル冒頭）・`inputs`（式が読むイベント名）・`window`（`<日数>d`）・`window_on`・`direction`（up_is_good | down_is_good）・`note` を持つ。通話品質スコアの式（docs/adr/0002 Q1）もここだけに置く
  - 検査は `apps/backend/crates/application/tests/it/` の `kpi_semantic_layer.rs`（式が events.yaml にある名前だけを参照し、`inputs` と一致すること）と `analytics_emission.rs`（events.yaml の planned_by の付いたイベントを除く全イベントに発火するユースケースがあること。イベント名と発火箇所の対応表）。実際の集計ジョブとダッシュボードは P5
- `stories/`: ユーザーストーリー（利用者の流れ）。1 本 1 ファイルで、型は factory-engine の `definitions/user_story.yaml`。QA 役がシナリオに落として流す入力。利用者の種類は `stories/actors.yaml`、書き方と一覧は `stories/README.md`、検査は `apps/backend/crates/application/tests/it/user_stories.rs`
- `change-scenarios.yaml`: L3 の固定変更シナリオ
  - 初版を配置済み（Blueprint のシナリオの種から 7 件、すべて `status: candidate`）。構造は `scenarios:` の配列で、各項目は `id`・`title`・`description`・`expected_contexts`（context-map.yaml の id）・`rationale`・`status` を持つ
- `design/`: デザインシステムの正本（コンセプト `rally-court`）
  - `principles.yaml`（原則）・`concept_tone.yaml`（コンセプトとトーン＆マナー）・`tokens.source.yaml`（色・書体・余白・角丸・アイコン・動き）・`components.yaml`（基本の部品）・`patterns.yaml`（画面の型）・`content.yaml`（文言と表記）・`accessibility.yaml`（WCAG 2.2 AA）・`governance.yaml`（育て方・lint の基準）。変更の記録は `design/CHANGELOG.md`
  - アプリへの写しは student-app の `lib/ui/theme/`（`RallyColors` など）と `lib/ui/components/`、admin-web の `src/app/globals.css`（`@theme`）と `src/components/ui/`。トークンの値が正本と同じことを student-app の `test/ui/theme/rally_tokens_test.dart` と admin-web の `tests/designTokens.test.ts` が確かめる
  - 部品の種類と状態の見本を並べたカタログ（admin-web の `/design`、student-app の `DesignCatalogScreen`。画面のキャプチャの `design-catalog`）。カタログが components.yaml の部品と種類をすべて持つこと（アプリで使わないものは理由付きで除く）を admin-web の `tests/designSystem.test.tsx` と student-app の `test/ui/design_catalog_test.dart` が確かめる
  - 正本だけから組み立てた見本のカタログ `design/catalog/catalog.html` と `catalog.png`（`tools/design-catalog/` が `tokens.source.yaml`・`components.yaml` の `preview` と `preview_css`・`concept_tone.yaml` の `copy` から作る。手で直さない）
