# 技術スタックと外部サービスの地図

## 構成図

```mermaid
flowchart LR
  n_usr(["利用者<br/><small>コーチ・本部・生徒</small>"])
  subgraph n_dc["Compose環境"]
    n_adm["管理画面<br/><small>コーチと本部が使う画面</small>"]
    n_stu["生徒アプリ Web版<br/><small>生徒アプリの Web 版を配信</small>"]
    n_api["業務 API<br/><small>予約・レッスン・契約。起動時にDB移行</small>"]
    n_db[("業務データ<br/><small>全業務データの保存</small>")]
  end
  n_usr -- "管理画面を使う" --> n_adm
  n_usr -- "Web版を使う" --> n_stu
  n_adm -- "API 呼び出し" --> n_api
  n_stu -- "API 呼び出し" --> n_api
  n_api -- "読み書き" --> n_db
```

- 囲みは Docker Compose で環境ごとに起動する単位です。
- Flutter 製の生徒アプリ（iOS）は、材料につながりの記載が無いため線を引いていません。
- 外部サービスは材料に無く、図にも含めていません。

## 要素技術

### Web

| 名前 | 版 | 区分 | この製品での用途 | それは何か | 出どころ |
|---|---|---|---|---|---|
| Vitest | 5.0.5 | ビルドの道具 | 管理画面の単体・画面テスト | Vite ベースのテストランナー | guccyon/rally@e989ed1:apps/admin-web/package.json#L13-L14 |
| openapi-typescript | 7.13.0 | ビルドの道具 | specs の OpenAPI から schema.ts を生成して契約とずれないようにする | OpenAPI 定義から TypeScript の型を作る道具 | guccyon/rally@e989ed1:apps/admin-web/package.json#L10-L10 |
| Next.js | 16.4.3 | フレームワーク | コーチと本部が使う管理画面を作る | React ベースの Web フレームワーク | guccyon/rally@e989ed1:apps/admin-web/package.json#L6-L20 |

### iOS

| 名前 | 版 | 区分 | この製品での用途 | それは何か | 出どころ |
|---|---|---|---|---|---|
| Flutter |  | フレームワーク | 生徒が予約・通話・動画送付・チャットする画面を作る | Google の多プラットフォーム UI フレームワーク | guccyon/rally@e989ed1:apps/student-app/pubspec.yaml#L1-L40 |

### サーバ

| 名前 | 版 | 区分 | この製品での用途 | それは何か | 出どころ |
|---|---|---|---|---|---|
| PostgreSQL | 16 | データストア | アカウント・予約・レッスン・メッセージなど全業務データの保存 | オープンソースのリレーショナルデータベース | guccyon/rally@e989ed1:deploy/compose.yaml#L12-L16 |
| axum | 0.8 | フレームワーク | 生徒アプリと管理画面向けの HTTP API を提供する | Rust の非同期 Web フレームワーク | guccyon/rally@e989ed1:apps/backend/Cargo.toml#L28-L30 |
| Rust | edition 2024 | 言語 | 予約・レッスン・契約などの業務 API を作る | 安全性と速さを両立する汎用プログラミング言語 | guccyon/rally@e989ed1:apps/backend/Cargo.toml#L1-L16 |
| sqlx | 0.9 | ライブラリ | Postgres への読み書きとスキーマのマイグレーション適用 | Rust 用の非同期 SQL ライブラリ | guccyon/rally@e989ed1:apps/backend/Cargo.toml#L37-L37, guccyon/rally@e989ed1:docs/adr/0004-schema-expand-contract.md#L9-L9 |

### 基盤

| 名前 | 版 | 区分 | この製品での用途 | それは何か | 出どころ |
|---|---|---|---|---|---|
| GitHub Actions |  | CI/CD | PR ごとに fmt・lint・test・画面キャプチャを走らせる | GitHub の CI/CD サービス | guccyon/rally@e989ed1:.github/workflows/backend.yml#L1-L53 |
| Docker Compose |  | インフラの道具 | 環境ごとに別プロジェクトとして全構成要素を起動する | 複数コンテナをまとめて起動する道具 | guccyon/rally@e989ed1:deploy/compose.yaml#L1-L40 |

## 構成要素

| 名前 | 種類 | 役割 | 動く所 | つながる先 |
|---|---|---|---|---|
| admin-web | web | コーチと本部の管理画面 | Docker コンテナ（Next.js） | backend |
| backend | api | 業務 API と起動時の DB マイグレーション | Docker コンテナ（debian slim、0.0.0.0:8080） | postgres |
| postgres | database | 業務データの保存 | postgres:16 コンテナ |  |
| student-web | web | 生徒アプリの Web 版の配信 | Docker コンテナ（node、serve.mjs） | backend |
