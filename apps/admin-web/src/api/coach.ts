import { call } from "./call";
import type { ApiClient, Schemas } from "./client";

/** コーチの操作（契約の operationId と 1 対 1）。 */
export function coachApi(client: ApiClient) {
  return {
    getMyAccount: () => call(() => client.GET("/me")),
    updateMyCoachProfile: (body: Schemas["UpdateCoachProfileRequest"]) =>
      call(() => client.PUT("/me/profile", { body })),
    publishSlot: (body: Schemas["PublishSlotRequest"]) =>
      call(() => client.POST("/slots", { body })),
    previewWeeklySlots: (body: Schemas["WeeklySlotSeriesConditions"]) =>
      call(() => client.POST("/slots/weekly-preview", { body })),
    publishWeeklySlots: (body: Schemas["WeeklySlotPublicationRequest"]) =>
      call(() => client.POST("/slots/weekly", { body })),
    returnVideoReview: (videoId: string, body: Schemas["ReturnVideoReviewRequest"]) =>
      call(() =>
        client.POST("/videos/{video_id}/review", {
          params: { path: { video_id: videoId } },
          body,
        }),
      ),
    listMyCoachSlots: (period: { from?: string; to?: string } = {}) =>
      call(() => client.GET("/coaches/me/slots", { params: { query: period } })),
    withdrawMySlot: (slotId: string) =>
      call(() =>
        client.POST("/coaches/me/slots/{slot_id}/withdraw", {
          params: { path: { slot_id: slotId } },
        }),
      ),
    listMyCoachVideos: (filter: { pending_only?: boolean } = {}) =>
      call(() => client.GET("/coaches/me/videos", { params: { query: filter } })),
    listMyCoachBookings: () => call(() => client.GET("/coaches/me/bookings")),
    startLiveLessonSession: (body: Schemas["StartLiveLessonSessionRequest"]) =>
      call(() => client.POST("/live-lesson-sessions", { body })),
    endLiveLessonSession: (sessionId: string) =>
      call(() =>
        client.POST("/live-lesson-sessions/{session_id}/end", {
          params: { path: { session_id: sessionId } },
        }),
      ),
    getCoachReviewSummary: (coachId: string) =>
      call(() =>
        client.GET("/coaches/{coach_id}/review-summary", {
          params: { path: { coach_id: coachId } },
        }),
      ),
    listCoachReviews: (coachId: string) =>
      call(() =>
        client.GET("/coaches/{coach_id}/reviews", {
          params: { path: { coach_id: coachId } },
        }),
      ),
    replyToLessonReview: (reviewId: string, body: Schemas["ReplyToLessonReviewRequest"]) =>
      call(() =>
        client.PUT("/lesson-reviews/{review_id}/reply", {
          params: { path: { review_id: reviewId } },
          body,
        }),
      ),
    getMyLessonStats: () => call(() => client.GET("/coaches/me/lesson-stats")),
    listMessageThreads: () => call(() => client.GET("/message-threads")),
    listMessages: (threadId: string) =>
      call(() =>
        client.GET("/message-threads/{thread_id}/messages", {
          params: { path: { thread_id: threadId } },
        }),
      ),
    sendMessage: (threadId: string, body: Schemas["SendMessageRequest"]) =>
      call(() =>
        client.POST("/message-threads/{thread_id}/messages", {
          params: { path: { thread_id: threadId } },
          body,
        }),
      ),
    markMessageThreadRead: (threadId: string) =>
      call(() =>
        client.POST("/message-threads/{thread_id}/read", {
          params: { path: { thread_id: threadId } },
        }),
      ),
    listMyNotifications: () => call(() => client.GET("/notifications/me")),
    markMyNotificationsRead: () => call(() => client.POST("/notifications/me/read")),
    listMyLessonMenus: () => call(() => client.GET("/coaches/me/lesson-menus")),
    createMyLessonMenu: (body: Schemas["CreateLessonMenuRequest"]) =>
      call(() => client.POST("/coaches/me/lesson-menus", { body })),
    updateMyLessonMenu: (lessonMenuId: string, body: Schemas["UpdateLessonMenuRequest"]) =>
      call(() =>
        client.PUT("/coaches/me/lesson-menus/{lesson_menu_id}", {
          params: { path: { lesson_menu_id: lessonMenuId } },
          body,
        }),
      ),
    listMyStudentNotes: (filter: { note?: "with" | "without" } = {}) =>
      call(() => client.GET("/coaches/me/student-notes", { params: { query: filter } })),
    getMyStudentNote: (studentId: string) =>
      call(() =>
        client.GET("/coaches/me/students/{student_id}/note", {
          params: { path: { student_id: studentId } },
        }),
      ),
    saveMyStudentNote: (studentId: string, body: Schemas["SaveCoachStudentNoteRequest"]) =>
      call(() =>
        client.PUT("/coaches/me/students/{student_id}/note", {
          params: { path: { student_id: studentId } },
          body,
        }),
      ),
    saveMyCoachBookingPractice: (bookingId: string, body: Schemas["SaveBookingPracticeRequest"]) =>
      call(() =>
        client.PUT("/coaches/me/bookings/{booking_id}/practice", {
          params: { path: { booking_id: bookingId } },
          body,
        }),
      ),
    deleteMyStudentNote: (studentId: string, expectedRevision: number) =>
      call(() =>
        client.DELETE("/coaches/me/students/{student_id}/note", {
          params: {
            path: { student_id: studentId },
            query: { expected_revision: expectedRevision },
          },
        }),
      ),
    listMyReplyPhrases: () => call(() => client.GET("/coaches/me/reply-phrases")),
    createMyReplyPhrase: (body: Schemas["CreateCoachReplyPhraseRequest"]) =>
      call(() => client.POST("/coaches/me/reply-phrases", { body })),
    updateMyReplyPhrase: (phraseId: string, body: Schemas["UpdateCoachReplyPhraseRequest"]) =>
      call(() =>
        client.PUT("/coaches/me/reply-phrases/{phrase_id}", {
          params: { path: { phrase_id: phraseId } },
          body,
        }),
      ),
    deleteMyReplyPhrase: (phraseId: string, expectedRevision: number) =>
      call(() =>
        client.DELETE("/coaches/me/reply-phrases/{phrase_id}", {
          params: {
            path: { phrase_id: phraseId },
            query: { expected_revision: expectedRevision },
          },
        }),
      ),
    listMyCoachTimeOffNotices: () => call(() => client.GET("/coaches/me/time-off-notices")),
    createMyCoachTimeOffNotice: (body: Schemas["SaveCoachTimeOffNoticeRequest"]) =>
      call(() => client.POST("/coaches/me/time-off-notices", { body })),
    updateMyCoachTimeOffNotice: (noticeId: string, body: Schemas["SaveCoachTimeOffNoticeRequest"]) =>
      call(() =>
        client.PUT("/coaches/me/time-off-notices/{notice_id}", {
          params: { path: { notice_id: noticeId } },
          body,
        }),
      ),
    withdrawMyCoachTimeOffNotice: (noticeId: string) =>
      call(() =>
        client.DELETE("/coaches/me/time-off-notices/{notice_id}", {
          params: { path: { notice_id: noticeId } },
        }),
      ),
  };
}

export type CoachApi = ReturnType<typeof coachApi>;
