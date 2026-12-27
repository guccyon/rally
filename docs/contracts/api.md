# API・イベントの契約

- admin-web の API は 53 パス（約 6700 行）で、本部の照会・運用（コーチ登録と受付の停止、お知らせの送信と下書き、低い評価の対応、KPI、予約・通話・動画添削の横断一覧、コーチの休業）と、移行中のコーチの操作（枠・添削・通話・チャット・お知らせ・レッスンメニュー）を同居させる
  - app: admin-web
  - paths: 53
  - definition: specs/contracts/api/admin-web/openapi.yaml
  - 出どころ: guccyon/rally@6c72ea5:specs/contracts/api/admin-web/openapi.yaml#L5-L95
- coach-app の API は入口の 4 操作だけ（requestCoachLoginCode POST /login-codes・verifyCoachLoginCode POST /sessions・revokeCoachSession DELETE /sessions/current・getMyAccount GET /me）。認証は bearerAuth の不透明なモックトークン（ログインの 2 つは security: []）
  - app: coach-app
  - auth: bearerAuth（login-codes・sessions の POST は不要）
  - definition: specs/contracts/api/coach-app/openapi.yaml
  - operations: requestCoachLoginCode, verifyCoachLoginCode, revokeCoachSession, getMyAccount
  - 出どころ: guccyon/rally@6c72ea5:specs/contracts/api/coach-app/openapi.yaml#L46-L160
- student-app の API は約 36 パス。ログイン（login-codes・sessions・accounts）、予約（slots・bookings・confirm・cancel）、受講権（subscriptions・subscription-plans・entitlements/me）、通話（live-lesson-sessions）、動画添削（videos・review）、完了記録・評価、コーチ検索・お気に入り、チャット、プロフィール、通知、me/next-actions
  - app: student-app
  - paths: 36
  - definition: specs/contracts/api/student-app/openapi.yaml
  - 出どころ: guccyon/rally@6c72ea5:specs/contracts/api/student-app/openapi.yaml#L57-L1416
