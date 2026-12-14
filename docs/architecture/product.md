# 製品の構成（どのリポが製品か・役割・依存）

- rally は Rally（オンラインスポーツレッスン、架空）の Product Monorepo。backend・student-app・admin-web・specs・docs/adr・tools を 1 リポに持つ
  - role: product_monorepo
  - description: 生徒アプリ（Flutter）・管理画面（Next.js）・バックエンド（Rust/axum）と SSOT の specs
  - 出どころ: guccyon/rally@e989ed1:README.md#L1-L18
