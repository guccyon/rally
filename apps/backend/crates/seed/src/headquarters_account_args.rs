/// `headquarters-account` のコマンドライン引数。`--email <メールアドレス>`（必須）と
/// `--display-name <表示名>`（省いたら [`Self::DEFAULT_DISPLAY_NAME`]）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadquartersAccountArgs {
    pub email: String,
    pub display_name: String,
}

impl HeadquartersAccountArgs {
    pub const DEFAULT_DISPLAY_NAME: &'static str = "本部";

    pub const USAGE: &'static str = "使い方: headquarters-account --email <メールアドレス> [--display-name <表示名>]\n\
        環境変数 DATABASE_URL の Postgres に、本部のアカウントを作ってアカウント ID を標準出力に 1 行で書く\n\
        （同じメールアドレスの本部のアカウントがすでにあれば、何もせずその ID を書く。本部でないアカウントがあれば失敗する）。\n\
        表示名の既定は「本部」。トークンは発行しない";

    /// プログラム名を除いた引数を読む。
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut email = None;
        let mut display_name = None;
        let mut args = args.into_iter();
        while let Some(flag) = args.next() {
            let slot = match flag.as_str() {
                "--email" => &mut email,
                "--display-name" => &mut display_name,
                _ => return Err(format!("知らない引数: {flag:?}")),
            };
            let value = args.next().ok_or_else(|| format!("{flag} に値がない"))?;
            if slot.replace(value).is_some() {
                return Err(format!("{flag} が 2 回ある"));
            }
        }
        Ok(Self {
            email: email.ok_or("--email が必要")?,
            display_name: display_name.unwrap_or_else(|| Self::DEFAULT_DISPLAY_NAME.to_string()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<HeadquartersAccountArgs, String> {
        HeadquartersAccountArgs::parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn reads_email_and_optional_display_name() {
        let args = parse(&["--email", "hq@example.com"]).unwrap();
        assert_eq!(args.email, "hq@example.com");
        assert_eq!(args.display_name, "本部");
        let args = parse(&["--display-name", "運営", "--email", "hq@example.com"]).unwrap();
        assert_eq!(args.display_name, "運営");
    }

    #[test]
    fn rejects_anything_else() {
        for args in [
            &[][..],
            &["--email"],
            &["--display-name", "運営"],
            &["--email", "a@example.com", "--email", "b@example.com"],
            &["--email", "a@example.com", "--role", "coach"],
            &["a@example.com"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }
}
