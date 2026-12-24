//! 本部の最初のアカウントを作る: `headquarters-account --email <メールアドレス> [--display-name <表示名>]`
//! （`apps/backend/README.md` の運用。Issue #1579）。
//!
//! 環境変数 `DATABASE_URL` の Postgres にマイグレーションを当て、同じメールアドレスのアカウントを探す。本部のアカウントが
//! あればその ID を、なければ `RegisterAccount`（`Role::Headquarters`）で作ってその ID を、標準出力に 1 行だけ書く（冪等）。
//! 説明は標準エラーに書く。同じメールアドレスの本部でないアカウントがあれば、0 以外で終わる。トークンは発行しない。

use std::process::ExitCode;

use application::{
    clock::SystemClock,
    identity::{
        AccountRepository, RegisterAccount, RegisterAccountCommand, RegisterAccountError,
        account_id_uuid,
    },
};
use domain::identity::{Account, Email, Role};
use infra::{AnalyticsDestination, PgAccountRepository};
use seed::HeadquartersAccountArgs;
use sqlx::PgPool;

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(id) => {
            println!("{id}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<String, String> {
    let args = HeadquartersAccountArgs::parse(std::env::args().skip(1))
        .map_err(|e| format!("{e}\n{}", HeadquartersAccountArgs::USAGE))?;
    let url = std::env::var("DATABASE_URL").map_err(|_| {
        format!(
            "DATABASE_URL が設定されていない\n{}",
            HeadquartersAccountArgs::USAGE
        )
    })?;
    // 本部の登録は行動イベントを発火しないが、ユースケースの組み立てに要る（seed と同じ選び方）
    let analytics = AnalyticsDestination::from_env()?;
    let pool = PgPool::connect(&url)
        .await
        .map_err(|e| format!("DATABASE_URL に接続できない: {e}"))?;
    infra::MIGRATOR
        .run(&pool)
        .await
        .map_err(|e| format!("マイグレーションを当てられない: {e}"))?;

    let accounts = PgAccountRepository::new(pool);
    let email = Email::new(args.email.clone()).map_err(|e| format!("--email が不正: {e}"))?;
    if let Some(account) = find_headquarters(&accounts, &email).await? {
        eprintln!("本部のアカウントがすでにある。何もしない");
        return Ok(account_id_uuid::format(account.id()));
    }

    let registered = RegisterAccount::new(
        accounts.clone(),
        analytics,
        SystemClock,
    )
    .execute(RegisterAccountCommand {
        email: args.email,
        display_name: args.display_name,
        role: Role::Headquarters,
        sports: vec![],
    })
    .await;
    match registered {
        Ok(account) => {
            eprintln!("本部のアカウントを作った");
            Ok(account_id_uuid::format(account.id()))
        }
        // 同時に別のコマンドが先に作った。引き直す
        Err(RegisterAccountError::EmailAlreadyRegistered) => {
            find_headquarters(&accounts, &email)
                .await?
                .map(|account| account_id_uuid::format(account.id()))
                .ok_or_else(|| "同じメールアドレスのアカウントがあるが、読み直せない".to_string())
        }
        Err(RegisterAccountError::Invalid(e)) => Err(format!("入力が不正: {e}")),
        Err(RegisterAccountError::Unavailable(e)) => Err(format!("アカウントを保存できない: {e}")),
    }
}

/// 同じメールアドレスのアカウントを探す。本部でなければ（作らず）エラー。
async fn find_headquarters(
    accounts: &PgAccountRepository,
    email: &Email,
) -> Result<Option<Account>, String> {
    let found = accounts
        .find_by_email(email)
        .await
        .map_err(|e| format!("アカウントを読めない: {e}"))?;
    match found {
        Some(account) if account.role() == Role::Headquarters => Ok(Some(account)),
        Some(account) => Err(format!(
            "同じメールアドレスのアカウントが本部でない役割（{:?}）で登録されている。別のメールアドレスを使う",
            account.role()
        )),
        None => Ok(None),
    }
}
