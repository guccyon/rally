# ログインとアクセストークン

同じ主題の文書:

- guccyon/rally の docs/adr/0012-student-login-one-time-code.md
- guccyon/rally の docs/adr/0013-signed-access-tokens.md
- guccyon/rally の docs/adr/0016-require-access-token-signing-key.md
- guccyon/rally の docs/adr/0011-entrance-split-coach-app-admin-web.md

ここには、上の文書に書かれていない点だけを書く。

## 生徒のログインコード

- 生徒のログインコードは 6 桁の数字で 10 分有効、再送は 60 秒あけ（429 と Retry-After）、5 回まちがえると 429。登録の有無やコーチのアドレスでも同じ 202 を返し、送るのは生徒のアドレスにだけ（アカウントの有無を漏らさない）。メールアドレスの大文字小文字は区別しない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/tests/it/student_login.rs#L140-L299

## 生徒のログイン

- 生徒は 6 桁のワンタイムコードでログインする。送り直しは 60 秒待ち。登録の無いメールアドレスやコーチ・本部のメールにも同じくコードを保存して応答を変えず、登録の有無と役割を応答から推測させない（ADR 0012）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/identity/request_login_code.rs#L33-L39
- 生徒はパスワードを持たず、メールに送る 6 桁のコードでログインする（有効 10 分・再送は 60 秒あける・5 回間違えると 429）。登録の有無と役割は明かさない（未登録でも 202）。コーチのログインと同じ形
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0012-student-login-one-time-code.md#L14-L18

## ログイン

- 生徒とコーチはパスワードを持たず、メールに送る 6 桁のワンタイムコードでログインする。コードの有効期限 10 分、送り直しは 60 秒あける、1 つのコードで 5 回間違えると 429、送り直すと前のコードは無効。登録のないメールでも同じ 202 を返し登録の有無を明かさない。トークンに期限・失効は無く、署名鍵を替えると全トークンが無効になる
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0012-student-login-one-time-code.md#L14-L18, guccyon/rally@0005c3a:docs/adr/0013-signed-access-tokens.md#L14-L20

## アクセストークン

- 本部・コーチ・生徒のアクセストークンは 1 つの実装が発行・検証する。署名鍵（32 バイト以上）があれば署名付き、無ければ明示の opt-in があるときだけ署名なしのモック（mock.<役割>.<アカウント ID>）で、どちらも無ければサーバーは起動しない
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/infra/src/access_token_backend.rs#L7-L47

## コーチの入口

- コーチは coach-app（モバイル、メールアドレスと確認コード）にログインするが、予約枠の登録・添削の返却・通話・チャットなどが coach-app に移るまでは admin-web の /coach/login（PC）を移行中だけ使う（ADR 0011）
  - 出どころ: guccyon/rally@e989ed1:specs/stories/actors.yaml#L11-L16, guccyon/rally@e989ed1:docs/adr/0011-entrance-split-coach-app-admin-web.md#L1-L1
