# KPI と行動イベント

同じ主題の文書:

- guccyon/rally の docs/adr/0017-kpi-semantic-layer-evaluator.md
- guccyon/rally の docs/adr/0018-call-quality-score-via-kpi-evaluator.md

ここには、上の文書に書かれていない点だけを書く。

## KPI の定義

- north star「初回レッスン後の 1 ヶ月継続率」は、解約の行動イベントが無いため「初回レッスンから 30 日以内に月額契約を始め、31〜60 日目にもレッスンを完了した生徒の割合」で近似している。母集団は 60 日目を観測し終えた生徒だけ
  - 出どころ: guccyon/rally@e989ed1:specs/analytics/kpi.yaml#L27-L46
- コーチの予約枠充足率は、開始時刻を過ぎた公開枠のうちキャンセルされずに確定予約が残った割合。コーチが取り下げた枠（予約なし・未開始の枠だけ取り下げ可）は分母から除く
  - 出どころ: guccyon/rally@e989ed1:specs/analytics/kpi.yaml#L59-L76, guccyon/rally@e989ed1:specs/analytics/events.yaml#L32-L38
- 添削の返却リードタイムは動画ごとの返却までの時間の中央値（時間）で、未返却の動画は集計時点までの経過時間で数え、遅いコーチを隠さない
  - 出どころ: guccyon/rally@e989ed1:specs/analytics/kpi.yaml#L93-L107
- 通話品質スコアは call.ended の 4 指標からの 0〜100 の減点式（パケットロス率%×8、ジッタ 30ms 超、RTT 150ms 超、切断回数×10）の平均で、重みは仮の初期値
  - 出どころ: guccyon/rally@e989ed1:specs/analytics/kpi.yaml#L77-L92

## 行動分析の KPI の入力

- 行動イベントが入力になる KPI: コーチの予約枠充足率（slot.published・slot.withdrawn・booking.confirmed・booking.cancelled）、初回レッスンまでの日数（booking.created・lesson.completed）、添削の返却リードタイム（video_review.returned の occurred_at − submitted_at）、通話品質スコア（call.ended）、north star の初回レッスン後の 1 ヶ月継続率（lesson.completed の is_first_lesson と subscription.started）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/analytics.rs#L31-L133

## KPI と行動イベント

- 行動イベントは KPI の入力として定義されている: 予約枠充足率（slot.published/withdrawn・booking.confirmed/cancelled。取り下げた枠は分母から除く）、初回レッスンまでの日数（booking.created・lesson.completed）、通話品質スコア（call.ended）、添削の返却リードタイム（video.submitted・video_review.returned）、north star の初回レッスン後 1 ヶ月継続率（lesson.completed の is_first_lesson と subscription.started）
  - 出どころ: guccyon/rally@a73092b:apps/backend/crates/application/src/analytics.rs#L197-L299

## KPI

- 事業の KPI は 6 つで、北極星は「初回レッスン後の 1 ヶ月継続率」（初回レッスンから 30 日以内に月額契約を始め、31〜60 日目にもレッスンを完了した割合で近似。解約イベントが無いため）。補助はコーチ別継続率の分散（初回 5 件未満のコーチは除く）・予約枠充足率（取り下げ枠は分母から除く）・通話品質スコア（重みは仮）・添削の返却リードタイム（未返却は経過時間で数える）・初回レッスンまでの日数。窓はすべて 30 日
  - 出どころ: guccyon/rally@6c72ea5:specs/analytics/kpi.yaml#L26-L121

## 合成シードの規模と継続の分布

- 合成シードは本部 1・コーチ 30・生徒 1000・直近 30 日に活動する生徒 100・12 ヶ月の履歴を作り、生徒の離脱は初回レッスン後 30 日以内が最多の分布（NoLesson / 30 日以内 / 31〜90 / 91〜180 / 181 日以降 / Active）。月額の解約は Gen1 の行動イベントに無いので離脱は「以後の出来事が無い」で表す
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/seed/Cargo.toml#L2-L3, guccyon/rally@e989ed1:apps/backend/crates/seed/src/retention.rs#L1-L40

## 外部連携（Gen1）

- Gen1 の通話基盤はモックで実際の通話をせず、閉じたときの接続品質を良好／品質の低い回線の分布から乱数で返す。良好の範囲はジッタ 30 ms・往復 150 ms 以内（ITU-T G.114 / G.1010 の目安、ADR 0002 Q1）で、通話品質スコアは計算しない
  - 出どころ: guccyon/rally@6c72ea5:apps/backend/crates/infra/src/mock_alt_video_call_provider.rs#L1-L53
