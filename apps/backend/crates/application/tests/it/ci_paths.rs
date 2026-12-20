//! backend の CI（.github/workflows/backend.yml）の変更検出が、契約の一致テストが読む specs も見ていることの検査（rally/t-55）。
//! 変更検出の `git diff` の行に対象のパスが無いと、specs だけを変えた PR で契約一致テストが飛ばされ、main への push で初めて落ちる。
//! YAML は解釈せず、`git diff` を含む行の文字列で照合する。

use std::path::PathBuf;

const REQUIRED_PATHS: [&str; 5] = [
    "specs/contracts/api",
    "specs/contracts/events",
    "specs/analytics",
    "specs/stories",
    "specs/glossary.yaml",
];

fn workflow_text() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../.github/workflows/backend.yml");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn backend_yml_の変更検出が契約と_specs_のパスを全部見ている() {
    let text = workflow_text();
    let diff_lines: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("git diff") && !l.trim_start().starts_with('#'))
        .collect();
    assert!(
        !diff_lines.is_empty(),
        "backend.yml に変更検出の git diff の行が無い"
    );
    let missing: Vec<&str> = REQUIRED_PATHS
        .iter()
        .copied()
        .filter(|p| !diff_lines.iter().any(|l| l.contains(p)))
        .collect();
    assert!(
        missing.is_empty(),
        "backend.yml の変更検出（git diff の行）に足りないパス: {missing:?}\n見た行: {diff_lines:#?}"
    );
}

#[test]
fn backend_yml_の変更検出は_backend_と自分のワークフローも見ている() {
    let text = workflow_text();
    let line = text
        .lines()
        .find(|l| l.contains("git diff"))
        .expect("git diff の行が無い");
    for p in ["apps/backend", ".github/workflows/backend.yml"] {
        assert!(
            line.contains(p),
            "git diff の行から {p} が消えている: {line}"
        );
    }
}
