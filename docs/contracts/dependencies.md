# リポ間の依存（どの画面がどの API を使うか）

- admin-web のコーチ向けの通話・チャット・お知らせは student-app と同じ operationId・同じ形を共有する。停止中コーチは student-app の searchSlots/listCoachesForStudent に出ず、createBooking は 409 coach_not_accepting_bookings
  - to: student-app
  - api: startLiveLessonSession,listMessages,listMyNotifications,searchSlots,createBooking
  - from: admin-web
  - 出どころ: guccyon/rally@e989ed1:specs/contracts/api/admin-web/openapi.yaml#L4-L12, guccyon/rally@e989ed1:specs/contracts/api/admin-web/openapi.yaml#L84-L92
