# 同梱のアイコン

`specs/design/tokens.source.yaml` の `iconography.set` に従い、admin-web は Material Symbols Rounded の SVG を同梱する（外から読み込まない）。使う分だけを置く。

- 出どころ: [google/material-design-icons](https://github.com/google/material-design-icons) の `symbols/web/<名前>/materialsymbolsrounded/<名前>_24px.svg`（取得 2026-11-01）。中身は変えていない
- ライセンス: Apache License 2.0（同じフォルダの `LICENSE`）
- 部品からは `paths.ts`（SVG の path の写し）を `Icon` で描く。SVG を足す・差し替えるときは `paths.ts` も直す（`tests/designIcons.test.ts` が一致を確かめる）

| ファイル | 使うところ |
|---|---|
| `check.svg` | 完了の印（成功の Notice のライムの丸の中。取得 2026-11-06） |
| `info.svg` | 状態 info（StatusTag・Notice） |
| `check_circle.svg` | 状態 success |
| `schedule.svg` | 状態 warning（確定待ちなど） |
| `error.svg` | 状態 danger と、入力欄の誤り（TextField） |
| `do_not_disturb_on.svg` | 状態 neutral（キャンセル済みなど） |
| `chevron_right.svg` | 一覧の行の詳細へ（ListRow） |
| `arrow_downward.svg`・`arrow_upward.svg`・`unfold_more.svg` | 表の並べ替えの印（DataTable の table_sort。今の並びの列は矢印、ほかの押せる列は unfold_more。取得 2026-11-16） |
| `expand_more.svg` | 選択欄の chevron（Select。取得 2026-11-07） |
| `mic.svg`・`mic_off.svg` | マイクの入・切の切り替え（MediaToggle。取得 2026-11-08） |
| `videocam.svg`・`videocam_off.svg` | カメラの入・切の切り替えと、カメラの映りの枠の切・使えない・ない（MediaToggle・CameraPreview。取得 2026-11-08） |
| `volume_up.svg`・`stop_circle.svg` | 試し音の「スピーカーを試す」「試し音を止める」（MediaToggle。取得 2026-11-08） |
