//! `headquarters-account --email <メールアドレス>`（本番の空の DB に本部の最初のアカウントを作る運用コマンド。Issue #1579）。
//! `DATABASE_URL` の Postgres に、`RegisterAccount`（`Role::Headquarters`）で本部のアカウントを作って ID を標準出力の 1 行に
//! 書く。同じメールアドレスのアカウントがすでにあれば何もせず、その ID を書く（冪等）。引数がない・`DATABASE_URL` がない・
//! 同じメールアドレスの本部でないアカウントがあるときは、0 以外で終わり、標準出力には何も書かない。
//!
//! Postgres が要るものは既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p seed -- --include-ignored` で走らせる（テストごとに新しい DB を作ってマイグレーションを当てる）。

use std::process::{Command, Output, Stdio};

use application::{
    identity::{RegisterAccount, RegisterAccountCommand, account_id_uuid},
    in_memory::{FixedClock, RecordingAnalyticsSink},
};
use domain::{catalog::Sport, identity::Role};
use infra::{PgAccountRepository, identity_values::role_value};
use sqlx::{ConnectOptions, PgPool};

const EMAIL: &str = "headquarters@example.com";

/// `headquarters-account <args>` を、親の `DATABASE_URL` を引き継がずに `database_url` だけで動かす。
fn run(args: &[&str], database_url: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_headquarters-account"));
    command
        .args(args)
        .env_remove("DATABASE_URL")
        .stdin(Stdio::null());
    if let Some(url) = database_url {
        command.env("DATABASE_URL", url);
    }
    command.output().unwrap()
}

/// テストの DB（`#[sqlx::test]` が作ったもの）の URL。
fn url(pool: &PgPool) -> String {
    pool.connect_options().to_url_lossy().to_string()
}

async fn count_accounts(pool: &PgPool, role: Role) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM identity.accounts WHERE role = $1")
        .bind(role_value(role))
        .fetch_one(pool)
        .await
        .unwrap()
}

/// 標準出力の 1 行（末尾の改行を除く）。
fn stdout_line(output: &Output) -> String {
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    let mut lines = stdout.lines();
    let line = lines.next().unwrap_or_default().to_string();
    assert!(lines.next().is_none(), "標準出力は 1 行: {stdout:?}");
    line
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn running_twice_prints_the_same_account_id_and_creates_one_account(pool: PgPool) {
    let url = url(&pool);

    let first = run(&["--email", EMAIL], Some(&url));
    let second = run(&["--email", EMAIL], Some(&url));

    for output in [&first, &second] {
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let id = stdout_line(&first);
    assert_eq!(stdout_line(&second), id, "2 回目も同じアカウント ID");
    account_id_uuid::parse(&id).unwrap_or_else(|_| panic!("UUID ではない: {id:?}"));
    assert_eq!(count_accounts(&pool, Role::Headquarters).await, 1);
}

#[test]
fn missing_arguments_fail_without_stdout() {
    let output = run(&[], Some("postgres://unused.invalid/rally"));

    assert_ne!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty(), "アカウント ID を出さない");
}

#[test]
fn missing_database_url_fails_without_stdout() {
    let output = run(&["--email", EMAIL], None);

    assert_ne!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty(), "アカウント ID を出さない");
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn fails_when_a_non_headquarters_account_has_the_same_email(pool: PgPool) {
    RegisterAccount::new(
        PgAccountRepository::new(pool.clone()),
        RecordingAnalyticsSink::default(),
        FixedClock(std::time::SystemTime::UNIX_EPOCH),
    )
    .execute(RegisterAccountCommand {
        email: EMAIL.to_string(),
        display_name: "コーチ".to_string(),
        role: Role::Coach,
        sports: vec![Sport::Tennis],
    })
    .await
    .unwrap();

    let output = run(&["--email", EMAIL], Some(&url(&pool)));

    assert_ne!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty(), "アカウント ID を出さない");
    assert_eq!(count_accounts(&pool, Role::Headquarters).await, 0);
    assert_eq!(count_accounts(&pool, Role::Coach).await, 1);
}
