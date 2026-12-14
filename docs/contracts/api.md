# API・イベントの契約

- admin-web: 本部の管理 API（予約・コーチ登録/停止/休業・評価・動画添削・チャット・お知らせ・KPI など）と、移行中のコーチ向け操作（/coaches/me/*）
  - auth: bearerAuth（役割で出し分け）
  - definition: specs/contracts/api/admin-web/openapi.yaml
  - 出どころ: guccyon/rally@e989ed1:specs/contracts/api/admin-web/openapi.yaml#L134-L3900
- coach-app: POST /login-codes・POST /sessions・DELETE /sessions/current・GET /me（前 2 つは認証不要、後 2 つは bearer）
  - auth: bearerAuth（不透明なモックトークン）
  - definition: specs/contracts/api/coach-app/openapi.yaml
  - operations: requestCoachLoginCode,verifyCoachLoginCode,revokeCoachSession,getMyAccount
  - 出どころ: guccyon/rally@e989ed1:specs/contracts/api/coach-app/openapi.yaml#L46-L160
- student-app: 登録・ログイン・枠検索・予約（作成/一覧/確定/キャンセル）・月額契約・受講権・通話・動画・チャット・通知など。全操作に x-context と x-analytics-events を付ける
  - auth: bearerAuth。登録/ログインのみ security: []
  - definition: specs/contracts/api/student-app/openapi.yaml
  - 出どころ: guccyon/rally@e989ed1:specs/contracts/api/student-app/openapi.yaml#L57-L500
