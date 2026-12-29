//! application の結合テストを 1 つのテストバイナリにまとめる入口（Issue #1634）。
//! tests/ のファイルごとにバイナリを作るとリンクの時間と target の容量がかさむので、各ファイルをここで `mod` として読む。
//! テストのファイルを足したら、ここにも `mod` を足す（名前の順）。

mod analytics_emission;
mod call_quality_score;
mod ci_paths;
mod kpi_evaluation;
mod kpi_semantic_layer;
mod kpi_skeleton;
mod lesson_reminder_resumption;
mod user_stories;
