# 0017. KPI の式を backend の 1 か所で評価する方式（セマンティック層の評価器）

- 状態: 採用
- 日付: 2026-12-27
- 関連: t-259（スパイク tk-57）、t-320（c1）、#1462 t2（t-233）、docs/adr/0003-backend-layers.md、docs/adr/0002-gen1-open-questions.md、docs/adr/0004-schema-expand-contract.md

## 承認

事業主は 2026-12-26 に、この方針（オブジェクトストアの JSONL を読み戻し、汎用の評価器を backend の 1 か所に置く）を承認した（「設計書の方針で進めてください」）。この承認は、下の「未決（事業主への問い）」の coach_retention_variance の件への答えではない。

## 背景

`specs/analytics/kpi.yaml` は 1 行目で「KPI の式はここ 1 か所にだけ置き、バックエンド・モック・ダッシュボードに写さない」と定める。契約 `specs/contracts/api/admin-web/openapi.yaml` の `/business-kpis`（#1462 t2 = t-233）は、6 つの KPI の今の期間と前の期間の値か、値が出ない理由（`reason`）を 1 回で返す。1 指標が失敗しても 200 で `unavailable` を返し、期間（window）は必須。母集団が空なら `no_population`。

backend にはこの式を評価する仕組みが無い。方式が決まっていないために t-233 の計画が止まったので、方式を決める。

## 決定

6 つの観点を、それぞれ 1 つに決める。

### 1. データの元（承認済）

オブジェクトストアに書かれた行動イベントの JSONL（`events/<name>/dt=<日付>/<UUID v4>.jsonl`。1 回の発火で 1 オブジェクト）を読み戻し、DB には貯めない。

- application に読み出しのポート `BehaviorEventLog` を置く。infra に実装を 2 つ（`ObjectStoreBehaviorEventLog`・`RecordedBehaviorEventLog`）置き、`ANALYTICS_SINK`（memory / object_store）で選ぶ
- オブジェクトストアの実装は、照会のたびに `events/<name>/` を一覧し、まだ読んでいないキーだけを GET して貯める。一覧から消えたキーはキャッシュから落とし、二重に数えない。読み出しに失敗したら、キャッシュは前のままにする
- 読み出しの失敗は `BehaviorEventLogError`。呼ぶ側（`EvaluateKpis::run`）は要求ごとに期間と `Failed`（契約の `unavailable`）を返す

### 2. 評価器と置き場所（承認済）

手書きの汎用の解釈器（字句・構文・評価）を application の `analytics::kpi` に置く。KPI の id ごとの分岐は書かず、式を Rust・SQL に写さない。domain に置かないのは、式の文字列が正本の表現であり、文字列表現を domain に置かない決まり（docs/adr/0003-backend-layers.md）に当たるため。variance は母集団を key で群に分け、下限を満たす群ごとに、参照先の KPI を同じ群の行で計算する。

### 3. kpi.yaml の読み込みと出荷

`specs/analytics/kpi.yaml` と 1 バイトも違わない写しを `apps/backend/crates/infra/kpi/kpi.yaml` に置き、一致をテストで確かめてから `include_str!` で埋め込む。Dockerfile・shipper・出荷のイメージは変えない（ビルドの文脈が apps/backend なので `specs/` が見えない）。写しは式を書き写すのではなく、同じバイトのファイルをテストで一致させる形（正本と写しの一致をテストで確かめる、既存の形）にする。

### 4. reason の順と 60 日の window

契約を正とする。期間のずらしは、その KPI 自身の式にある `別名.属性 + days(n)`（`window_on` の式）の n の最大から決める。60 日前に終わる期間で数えるのは `first_lesson_retention_1m` だけ（式に `+ days(30)` と `+ days(60)` がある）。`coach_retention_variance` の式は `variance(first_lesson_retention_1m by f.coach_id having count >= 5)` だけで自身に `+ days(n)` が無いので、ずらしは 0（契約の 3883〜3886 行と一致する）。

判定は次の順に行う。

1. unavailable（行動イベントが読めない）
2. 母集団が 0 行なら `no_population`（期間のずらしがあり、期間の後に観測待ちの行があれば `not_observable_yet`）
3. 観測が済んでいない行があれば `not_observable_yet`
4. 下限を満たす群が無ければ `below_group_minimum`
5. 母集団はあるが集計の対象が 0 件なら `not_observable_yet`
6. 値

この規則の帰結として、母集団があれば `coach_retention_variance` は `not_observable_yet` になる（下の「未決」）。

### 5. 公開の口

口は 3 つ。`KpiCatalog::window`（純粋）・`KpiCatalog::evaluate`（純粋で、評価の 1 か所になる）・`EvaluateKpis::run`。`KpiRequest` は `{kpi, period, scope}` で、scope で母集団の属性を絞る。#1503・#1539 は、c5（t-233）の後にこの 3 つの口へ揃える（載せ替える）。2 つの本文は読めなかったので、この口で足りるかは載せ替えるときに確かめる。

型・シグネチャ（application::analytics::kpi。c1 = t-320 で定義済み）:

- `BehaviorEventLog`（trait）: `fn events(&self, names: &[String], until: SystemTime) -> impl Future<Output = Result<Vec<BehaviorEventRecord>, BehaviorEventLogError>> + Send`
- `BehaviorEventRecord { name: String, attributes: BTreeMap<String, AttributeValue> }`、`AttributeValue = Text | Number(f64) | Bool | Time(SystemTime)`
- `KpiCatalog::parse(Vec<KpiDefinition>) -> Result<KpiCatalog, KpiDefinitionError>`（c1 で型、c2 で本体）
- `KpiCatalog::window(&self, &KpiRequest, computed_at: SystemTime) -> Result<KpiWindow, UnknownKpi>`（c2）
- `KpiCatalog::evaluate(&self, &BehaviorEventSnapshot, &KpiRequest, computed_at) -> KpiResult`（c3）
- `KpiRequest { kpi: KpiId, period: Current | Previous, scope: All | Equals { attribute, value } }`
- `KpiResult { window: KpiWindow { start, end }, outcome: Value(f64) | NoValue(NoPopulation | BelowGroupMinimum | NotObservableYet) | Failed }`
- `EvaluateKpis<L, C>::run(&self, Vec<KpiRequest>) -> KpiEvaluation { computed_at, results }`（c3）

### 6. 大きさと切り方

全体は約 2,900 行で、1 PR には収まらない。5 つの子に分ける。

- c1（t-320、約 450 行）: ADR と型・ポートのスケルトン
- c2（約 650 行）: 構文と期間。c1 の後
- c3（約 700 行）: 評価と reason。c2 の後
- c4（約 600 行）: infra の読み込み口。c1 の後に、c2・c3 と並べて作れる
- c5（t-233、約 550 行）: `GET /business-kpis`。c3 と c4 の後

c1・c2・c3 を blocked by でつなぐ。#1503・#1539 の載せ替えは c5 の後にし、2 つが同じファイルを触るなら互いも直列にする。契約（openapi.yaml）は、形も説明文も変えない。

## 未決（事業主への問い）

方針の承認とは別で、まだ答えが無い。

契約どおりに作ると、6 つの KPI のうち `coach_retention_variance` だけは API で値が出ない状態が続く。母集団があれば、今の期間も前の期間も `not_observable_yet` になる（30 日の期間では、どの行も 60 日目の観測に届かないため）。契約が例に挙げる `below_group_minimum`（openapi.yaml 6622〜6623 行。「初回レッスンが 5 件以上のコーチがいない」）も返らない。c5（t-233）をこのまま出してよいか、契約を直す別件を先に起こすか。c1〜c4 はどちらの答えでも要るので、答えを待たずに進める。

そのほかに確かめること: staging のサーバーの `ANALYTICS_SINK` とバケットが seed と同じか（設定がリポジトリの外にある。memory なら 6 つとも `no_population` になる。c5 の動作確認の前に確かめる）。

## ストーリーとの関係

`headquarters-checks-business-kpis`（本部が事業の KPI の今の期間と前の期間の値か値が出ない理由を確かめる流れ）を増やす。画面の流れの形のストーリーなので、ファイルは画面の子（#1462 t3）の実装の PR で `specs/stories/` に足し、c1〜c5 では足さない。c5 の QA は、契約と評価器・API のテストを照らして確かめる。

## 選ばなかった案

- DB に行動イベントを貯める（expand・二重書き。docs/adr/0004-schema-expand-contract.md）: staging の合成シードは JSONL にしか無く、写し込みが要る。データの形も戻しにくい
- 業務の表から行動イベントの形を組み立てる: events.yaml を 2 つ目の対応表に写すことになる
- 照会のたびにオブジェクトストアを全部読む: 1 回の照会が数万回の GET になる
- DuckDB で JSONL に SQL を投げる・KPI ごとに Rust を書く: 式を写すことになり、決まりに反する。新しい基盤を選ぶことにもなる
- 評価器を domain に置く: 文字列表現を domain に置かない決まり（docs/adr/0003-backend-layers.md）に当たる
- 期間のずらしを、参照先の式まで含めて求める: 契約の 3883〜3886 行と食い違う
- `below_group_minimum` を観測済みの判定より先にする: 観測が済んでいない群を数えて「下限未満」と言うことになり、事実と違う
- ストーリーのファイルを c5 で足す: 本部の流れは画面と一緒に確かめるのが自然
- 母集団があり集計の対象が 0 件のときを `no_population` にする: 契約の定義（母集団が 1 行もない）と食い違う

## 危ういところ

- 「観測済み」の判定と期間のずらしは、式の「別名.属性 + days(n)」から決める約束ごとに頼っている。この形を使わずに観測の遅れのある KPI を足すと効かない
- kpi.yaml の写しは「写さない」の決まりの字面に近い。同じバイトのファイルをテストで一致させる形で、式の写しは持たない
- 初回の読み込みにかかる時間を測れていない。c4 で件数と所要時間を測る
- 帯 M の定義がリポジトリに無いので、差分 700 行前後・20 ファイル以内と仮に置いて見積もった
- #1503・#1539 の本文は読めていない。scope で足りるかは載せ替えるときに確かめる

## 影響

c1〜c4 だけでは、利用者から見える変化は無い（どこからも呼ばない）。c5 が入ると、本部のトークンで呼ぶ `GET /business-kpis` が応答し始める。行動イベントが読めないときは、200 で 12 個の値がすべて期間つきの `unavailable` になる。
