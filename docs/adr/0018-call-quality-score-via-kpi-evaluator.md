# ADR 0018: 通話品質スコアの式は kpi.yaml を正本とし、ADR 0017 の評価器で評価する（写さない）

- 状態: 提案（工場）（2026-12-27、Issue #1465・#1538）
- 関係: ADR 0002 Q1（式の中身・初期の重みはそのまま）、docs/adr/0017-kpi-semantic-layer-evaluator.md（評価器と kpi.yaml の出荷）、ADR 0003（層）、`specs/analytics/kpi.yaml` の `call_quality_score`、`specs/contracts/api/admin-web/openapi.yaml` の `listCallQualitySessions`・`listCoachCallQuality`

## 文脈

ADR 0002 Q1 は、通話品質スコアの式を `specs/analytics/kpi.yaml` の 1 か所に置き、バックエンドに写さないとした。式の入力は行動イベント `call.ended` の 4 属性（`packet_loss_rate`・`jitter_ms`・`round_trip_ms`・`disconnect_count`）。

本部が低品質の通話を見つけるには（#1465）、admin-web の API が通話ごとのスコアと低品質の判定を返す必要がある。式を domain や SQL に手で写すと正本が 2 つになる。ADR 0017 は、式を backend の 1 か所の評価器で評価し、Rust・SQL に写さないと決めた。`kpi.yaml` の同一バイトの写しを `apps/backend/crates/infra/kpi/kpi.yaml` に置いて `include_str!` で埋め込む出荷の形（0017 §3）も決めていて、出荷イメージに `specs/` が無いことは問題でなくなった。

## 決定

1. **式の正本は `specs/analytics/kpi.yaml` の `call_quality_score`**。domain・Rust・SQL に式を写さない
2. **行ごとのスコアも `application::analytics::kpi` の評価器で出す**（docs/adr/0017-kpi-semantic-layer-evaluator.md）。API・DB・ほかの層に式を持たない
3. **評価器の拡張は後続（#1539）の設計課題**。今の評価器は行動イベントを集計する用途で、DB の指標（`live_lesson_session` の通話の 4 つの値）から通話ごとにスコアを出す形は無い。入力の取り方と行ごとの評価の口は、後続の実装で設計し、この ADR か 0017 の追記で残す。この PR は契約と文書だけで、実装は足さない
4. **低品質のしきい値 80（`score < 80` を低品質とする）は、重みと一緒に見直す**。重みは仮の初期値（`kpi.yaml` の note）で、変えるとスコアの分布が動くため、しきい値だけを単独で変えない。しきい値・並べ方・期間の正本は 2 操作の契約の説明
5. **admin-web は計算しない**。API が返す `score`・`is_low_quality`・`low_quality_threshold` をそのまま出す
6. スコアは通話ごとに 0〜100 の整数（四捨五入）で返す。コーチ別の平均は通話ごとの整数のスコアの平均（丸めない）。`kpi.yaml` の値とは丸めの分ずれることがある

## 結果

- 式の変更は `kpi.yaml` の 1 か所で済み、backend は写しを持たない（infra の同一バイトの写しは 0017 のテストが一致を確かめる）
- 本部の API を作る実装は、評価器の拡張（決定 3）を先に設計する必要がある。それまで契約は先行して置く
- ADR 0002 Q1 の式の内容・初期値の重み・「合成シードで見直す」はそのまま
- DB・行動イベント・分析基盤の集計は変えない

## とらなかった案

- **式を domain に手で写し、テストで突き合わせる**: 正本が 2 つになる。0017 が式を Rust・SQL に写さないと決めたことと食い違い、文字列表現を domain に置かない決まり（ADR 0003）にも当たる
- **分析基盤の `call.ended` を読む**: バックエンドから分析基盤を読む口がなく、足すと層の依存（ADR 0003）と運用の範囲が大きく広がる
- **式の結果を DB に保存する**: 式や重みを見直すたびに過去の値が古くなり、再計算の移行が要る。DB の変更は今回の範囲外でもある

## 追記（2026-12-29）

- 決定 6 の「コーチ別の平均」を、通話ごとの整数のスコアの平均（丸めない）に直した。`kpi.yaml` の値とは丸めの分ずれることがある（t-132）
