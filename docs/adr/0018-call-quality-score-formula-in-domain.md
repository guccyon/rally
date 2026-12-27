# ADR 0018: 通話品質スコアの式は kpi.yaml を正本とし、domain の 1 か所に限って写す

- 状態: 提案（工場）（2026-12-27、Issue #1465・#1538）
- 関係: ADR 0002 Q1（式を kpi.yaml の 1 か所に置き、バックエンドに写さないとした部分をこの ADR が置き換える）、ADR 0003（層。写しは domain）、`specs/analytics/kpi.yaml` の `call_quality_score`、`specs/contracts/api/admin-web/openapi.yaml` の `listCallQualitySessions`・`listCoachCallQuality`

## 文脈

ADR 0002 Q1 は、通話品質スコアの式を `specs/analytics/kpi.yaml` の 1 か所に置き、バックエンドに写さないとした。式の入力は行動イベント `call.ended` の 4 属性（`packet_loss_rate`・`jitter_ms`・`round_trip_ms`・`disconnect_count`）で、集計は分析基盤の仕事とされていた。

だが本部が低品質の通話を見つけるには（#1465）、admin-web の API が通話ごとのスコアと低品質の判定を返す必要がある。出荷イメージは `apps/backend` だけで作られ、`specs/` の `kpi.yaml` はイメージに入らない。分析基盤の `call.ended` を読む口も、バックエンドにはない。つまり「バックエンドは式を持たない」のままでは、本部の API はスコアを返せない。

## 決定

1. **正本は `kpi.yaml` の `call_quality_score`**。式の意味は今までどおりここだけで決める
2. **写しは `domain/live_lesson` の 1 か所に限る**。API・DB・admin-web・ほかの層に式を持たない。admin-web は計算せず、API が返す `score`・`is_low_quality`・`low_quality_threshold` をそのまま出す
3. **テストが `kpi.yaml` の式を計算して domain と突き合わせ、ずれたら落とす**。式か重みを変えるときは `kpi.yaml` と domain を同じ変更で直す
4. **低品質のしきい値 80（`score < 80` を低品質とする）は、重みと一緒に見直す**。重みは仮の初期値（`kpi.yaml` の note）で、変えるとスコアの分布が動くため、しきい値だけを単独で変えない。しきい値・並べ方・期間の正本は 2 操作の契約の説明
5. スコアは通話ごとに計算し、0〜100 の整数（四捨五入）で返す。コーチ別の平均は通話ごとのスコアの平均で、`kpi.yaml` の `avg` と同じ

## 結果

- 本部の API（`GET /headquarters/call-quality/sessions`・`/coaches`）がスコアを返せる。後続の backend と画面は同じ決まりに従う
- 式を変えるときは `kpi.yaml` と domain の両方を直す必要があるが、テストがずれを検知する
- ADR 0002 Q1 の「バックエンドに写さない」の部分は置き換わる。式の内容・初期値の重み・「合成シードで見直す」は ADR 0002 のまま
- `kpi.yaml` の冒頭の注意書き・`specs/product-context.md`・用語集 `call_quality_score` の定義を、この ADR を指す形に直した
- DB・行動イベント・分析基盤の集計は変えない

## とらなかった案

- **`kpi.yaml` を実行時・ビルド時に読み込む**: 出荷イメージは `apps/backend` だけで作られ、`specs/` が含まれない。含めると、イメージの作りとデプロイの前提を変えることになる
- **分析基盤の `call.ended` を読む**: バックエンドから分析基盤を読む口がなく、足すと層の依存（ADR 0003）と運用の範囲が大きく広がる
- **式の結果を DB に保存する**: 式や重みを見直すたびに過去の値が古くなり、再計算の移行が要る。DB の変更は今回の範囲外でもある
