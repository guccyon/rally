import { describe, expect, test, vi } from "vitest";

import { createApiClient } from "@/api/client";
import { headquartersApi } from "@/api/headquarters";

// Node の Request は相対 URL を解決しないので、テストではオリジンを付ける（ブラウザでは既定の "/api"）。
const BASE_URL = "http://localhost/api";

const REPORT = {
  window_start: "2026-09-27T00:00:00Z",
  window_end: "2026-10-27T00:00:00Z",
  sports: [
    { sport: "tennis", status: "insufficient", published_slots: 10, booking_students: 8 },
    { sport: "golf", status: "not_applicable", published_slots: 0, booking_students: 0 },
  ],
};

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function setup(response: Response) {
  const fetchMock = vi.fn<(request: Request) => Promise<Response>>(async () => response);
  const client = createApiClient("mock.headquarters.abc", {
    baseUrl: BASE_URL,
    fetch: (input) => fetchMock(input as Request),
  });
  return { api: headquartersApi(client), fetchMock };
}

describe("headquartersApi", () => {
  test("getSlotSupply はトークンを付けて GET /api/slot-supply を呼び、需給を返す", async () => {
    const { api, fetchMock } = setup(json(200, REPORT));
    const result = await api.getSlotSupply();
    expect(result).toEqual({ ok: true, data: REPORT });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe("/api/slot-supply");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("getSlotSupply は期間・コーチ・スポーツ・レッスンメニューをクエリにして GET /api/slot-supply を呼び、省けばクエリを付けない", async () => {
    const { api, fetchMock } = setup(json(200, REPORT));
    await api.getSlotSupply({ from: "2026-11-02", to: "2026-11-08" });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/slot-supply");
    expect(url.searchParams.get("from")).toBe("2026-11-02");
    expect(url.searchParams.get("to")).toBe("2026-11-08");

    const byCoach = setup(json(200, REPORT));
    await byCoach.api.getSlotSupply({ from: "2026-11-02", to: "2026-11-08", coach_id: "22222222-2222-4222-8222-222222222222" });
    const byCoachUrl = new URL(byCoach.fetchMock.mock.calls[0]![0].url);
    expect(byCoachUrl.searchParams.get("coach_id")).toBe("22222222-2222-4222-8222-222222222222");
    expect(byCoachUrl.searchParams.get("from")).toBe("2026-11-02");

    const byLessonMenu = setup(json(200, REPORT));
    await byLessonMenu.api.getSlotSupply({
      from: "2026-11-02",
      to: "2026-11-08",
      sport: "tennis",
      lesson_menu_id: "aaaaaaaa-aaaa-4aaa-8aaa-000000000001",
    });
    const byLessonMenuUrl = new URL(byLessonMenu.fetchMock.mock.calls[0]![0].url);
    expect(byLessonMenuUrl.searchParams.get("lesson_menu_id")).toBe("aaaaaaaa-aaaa-4aaa-8aaa-000000000001");
    expect(byLessonMenuUrl.searchParams.get("sport")).toBe("tennis");
    expect(byLessonMenuUrl.searchParams.get("from")).toBe("2026-11-02");

    const omitted = setup(json(200, REPORT));
    await omitted.api.getSlotSupply({});
    expect(new URL(omitted.fetchMock.mock.calls[0]![0].url).search).toBe("");
  });

  test("本部以外のトークン（403）はロールの文言にする", async () => {
    const { api } = setup(json(403, { code: "forbidden", message: "forbidden" }));
    const result = await api.getSlotSupply();
    expect(result).toEqual({ ok: false, code: "forbidden", message: "権限がないためアクセスできません。" });
  });

  test("getCoachReviewSummary は指定したコーチの件数と平均を返す（評価が 0 件なら平均は null）", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const summary = { coach_id: coachId, review_count: 0, average_rating: null };
    const { api, fetchMock } = setup(json(200, summary));
    const result = await api.getCoachReviewSummary(coachId);
    expect(result).toEqual({ ok: true, data: summary });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe(`/api/coaches/${coachId}/review-summary`);
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("UUID でないコーチ ID（404）は ID を確かめる文言にする", async () => {
    const { api } = setup(json(404, { code: "not_found", message: "not found" }));
    const result = await api.getCoachReviewSummary("not-a-uuid");
    expect(result).toEqual({ ok: false, code: "not_found", message: "対象が見つかりません（ID を確かめてください）。" });
  });

  test("listCoaches は GET /api/coaches を呼び、コーチの一覧を返す", async () => {
    const list = {
      coaches: [
        {
          coach_id: "22222222-2222-4222-8222-222222222222",
          display_name: "山田コーチ",
          acceptance_status: "accepting",
        },
      ],
    };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listCoaches();
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe("/api/coaches");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listCoaches は絞り込みをクエリにして GET /api/coaches を呼ぶ", async () => {
    const { api, fetchMock } = setup(json(200, { coaches: [] }));
    await api.listCoaches({ acceptance_status: "suspended", sport: "golf" });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/coaches");
    expect(url.searchParams.get("acceptance_status")).toBe("suspended");
    expect(url.searchParams.get("sport")).toBe("golf");
  });

  test("listCoaches は条件がなければクエリを付けない", async () => {
    const { api, fetchMock } = setup(json(200, { coaches: [] }));
    await api.listCoaches();
    expect(new URL(fetchMock.mock.calls[0]![0].url).search).toBe("");
  });

  test("listCoaches の 403 は権限の文言にする", async () => {
    const { api } = setup(json(403, { code: "forbidden", message: "forbidden" }));
    const result = await api.listCoaches();
    expect(result).toEqual({ ok: false, code: "forbidden", message: "権限がないためアクセスできません。" });
  });

  test("getCoachOverview は GET /api/coaches/{coach_id}/overview を呼び、コーチの様子を返す", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const month = { live_lesson_count: 1, async_lesson_count: 0, review_count: 0, average_rating: null };
    const overview = {
      coach_id: coachId,
      display_name: "山田コーチ",
      acceptance_status: "accepting",
      review_count: 0,
      average_rating: null,
      low_rated_review_count: 0,
      unhandled_low_rated_review_count: 0,
      current_month: { month: "2026-11", ...month },
      previous_month: { month: "2026-10", ...month },
      published_lesson_menu_count: 2,
      returned_video_review_count: 0,
      median_video_review_lead_time_hours: null,
      pending_video_review_count: 1,
      overdue_pending_video_review_count: 0,
      recent_cancelled_booking_count: 0,
      unanswered_message_thread_count: 0,
    };
    const { api, fetchMock } = setup(json(200, overview));
    const result = await api.getCoachOverview(coachId);
    expect(result).toEqual({ ok: true, data: overview });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe(`/api/coaches/${coachId}/overview`);
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("getCoachOverview の 404 は code を not_found で返す", async () => {
    const { api } = setup(json(404, { code: "not_found", message: "not found" }));
    const result = await api.getCoachOverview("22222222-2222-4222-8222-222222222222");
    expect(result).toEqual({ ok: false, code: "not_found", message: "対象が見つかりません（ID を確かめてください）。" });
  });

  test("listCoachAcceptanceChanges は GET /api/coaches/{coach_id}/acceptance-changes を呼び、受付の記録を返す", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const list = {
      coach_id: coachId,
      changes: [
        {
          acceptance_status: "suspended",
          reason: "休業の申し出",
          changed_by: "33333333-3333-4333-8333-333333333333",
          changed_at: "2026-10-26T03:00:00Z",
        },
      ],
    };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listCoachAcceptanceChanges(coachId);
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe(`/api/coaches/${coachId}/acceptance-changes`);
    expect(new URL(request.url).search).toBe("");
  });

  test("listCoachAcceptanceChanges は期間を from・to のクエリで渡す", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const { api, fetchMock } = setup(json(200, { coach_id: coachId, changes: [] }));
    await api.listCoachAcceptanceChanges(coachId, { from: "2026-10-01", to: "2026-10-31" });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe(`/api/coaches/${coachId}/acceptance-changes`);
    expect(url.searchParams.get("from")).toBe("2026-10-01");
    expect(url.searchParams.get("to")).toBe("2026-10-31");
  });

  test("listLessonMenuPublicationChanges は GET /api/lesson-menus/{lesson_menu_id}/publication-changes を呼び、公開の記録を返す", async () => {
    const lessonMenuId = "aaaaaaaa-0000-4000-8000-000000000001";
    const list = {
      lesson_menu_id: lessonMenuId,
      changes: [
        {
          action: "unpublished",
          reason: "料金の表記が誤っている",
          changed_by: "33333333-3333-4333-8333-333333333333",
          changed_at: "2026-10-26T03:00:00Z",
        },
      ],
    };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listLessonMenuPublicationChanges(lessonMenuId);
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe(`/api/lesson-menus/${lessonMenuId}/publication-changes`);
  });

  test("listCoachReviews は指定したコーチの評価の一覧を返す", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const list = { coach_id: coachId, reviews: [] };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listCoachReviews(coachId);
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe(`/api/coaches/${coachId}/reviews`);
    expect(new URL(request.url).search).toBe("");
  });

  test("listCoachReviews は点の絞り込みを max_rating のクエリにして呼ぶ", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const list = { coach_id: coachId, reviews: [] };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listCoachReviews(coachId, { max_rating: 2 });
    expect(result).toEqual({ ok: true, data: list });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe(`/api/coaches/${coachId}/reviews`);
    expect(url.searchParams.get("max_rating")).toBe("2");
  });

  test("listLessonMenus は絞り込みをクエリにして GET /api/lesson-menus を呼ぶ", async () => {
    const list = { lesson_menus: [] };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listLessonMenus({ q: "フォア", sport: "tennis", published: true });
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    const url = new URL(request.url);
    expect(url.pathname).toBe("/api/lesson-menus");
    expect(url.searchParams.get("sport")).toBe("tennis");
    expect(url.searchParams.get("published")).toBe("true");
    expect(url.searchParams.get("q")).toBe("フォア");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listLessonMenus は条件がなければクエリを付けない", async () => {
    const { api, fetchMock } = setup(json(200, { lesson_menus: [] }));
    await api.listLessonMenus({});
    expect(new URL(fetchMock.mock.calls[0]![0].url).search).toBe("");
  });

  test("unpublishLessonMenu は理由を本文にして POST /api/lesson-menus/{id}/unpublish を呼ぶ", async () => {
    const lessonMenuId = "aaaaaaaa-0000-4000-8000-000000000001";
    const menu = {
      lesson_menu_id: lessonMenuId,
      coach_id: "22222222-2222-4222-8222-222222222222",
      sport: "tennis",
      lesson_type: "live_lesson",
      name: "フォアハンドの基礎",
      description: "",
      duration_minutes: 60,
      is_published: false,
      created_at: "2026-10-01T00:00:00Z",
      headquarters_unpublish: { unpublished_at: "2026-10-26T03:00:00Z", reason: "誤った内容" },
    };
    const { api, fetchMock } = setup(json(200, menu));
    const result = await api.unpublishLessonMenu(lessonMenuId, { reason: "誤った内容" });
    expect(result).toEqual({ ok: true, data: menu });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("POST");
    expect(new URL(request.url).pathname).toBe(`/api/lesson-menus/${lessonMenuId}/unpublish`);
    expect(await request.json()).toEqual({ reason: "誤った内容" });
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("unpublishLessonMenu の 409 は ErrorCode の文言と code にする", async () => {
    const { api } = setup(
      json(409, { code: "lesson_menu_already_unpublished_by_headquarters", message: "conflict" }),
    );
    const result = await api.unpublishLessonMenu("aaaaaaaa-0000-4000-8000-000000000001", {});
    expect(result).toEqual({
      ok: false,
      code: "lesson_menu_already_unpublished_by_headquarters",
      message: "このメニューはすでに本部が非公開にしています。",
    });
  });

  test("republishLessonMenu は本文なしで POST /api/lesson-menus/{id}/republish を呼ぶ", async () => {
    const lessonMenuId = "aaaaaaaa-0000-4000-8000-000000000001";
    const { api, fetchMock } = setup(
      json(409, { code: "lesson_menu_not_unpublished_by_headquarters", message: "conflict" }),
    );
    const result = await api.republishLessonMenu(lessonMenuId);
    expect(result).toEqual({
      ok: false,
      code: "lesson_menu_not_unpublished_by_headquarters",
      message: "このメニューは本部が非公開にしたものではありません。",
    });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("POST");
    expect(new URL(request.url).pathname).toBe(`/api/lesson-menus/${lessonMenuId}/republish`);
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listStudents は GET /api/students を呼び、生徒の一覧を返す", async () => {
    const list = {
      students: [
        {
          student_id: "11111111-1111-4111-8111-111111111111",
          display_name: "山田 花子",
          sport: "tennis",
          contract_type: null,
          plan: null,
          last_booked_at: null,
          registered_at: "2026-10-20T00:00:00Z",
        },
      ],
    };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listStudents();
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe("/api/students");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listStudents は絞り込みをクエリにして GET /api/students を呼ぶ", async () => {
    const { api, fetchMock } = setup(json(200, { students: [] }));
    await api.listStudents({
      sport: "golf",
      not_booked_since: "2026-10-01",
      coach_id: "22222222-2222-4222-8222-222222222222",
    });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/students");
    expect(url.searchParams.get("sport")).toBe("golf");
    expect(url.searchParams.get("not_booked_since")).toBe("2026-10-01");
    expect(url.searchParams.get("coach_id")).toBe("22222222-2222-4222-8222-222222222222");
  });

  test("listStudents は条件がなければクエリを付けない", async () => {
    const { api, fetchMock } = setup(json(200, { students: [] }));
    await api.listStudents({});
    expect(new URL(fetchMock.mock.calls[0]![0].url).search).toBe("");
  });

  test("getStudentActivity は GET /api/students/{student_id}/activity を呼び、生徒 1 人の利用の様子を返す", async () => {
    const studentId = "11111111-1111-4111-8111-111111111111";
    const activity = {
      student_id: studentId,
      display_name: "山田 花子",
      upcoming_bookings: [],
      recent_lessons: [],
      cancelled_booking_count: 0,
      submitted_video_count: 0,
      pending_video_review_count: 0,
      unanswered_message_thread_count: 0,
      low_rated_review_count: 0,
      unhandled_low_rated_review_count: 0,
    };
    const { api, fetchMock } = setup(json(200, activity));
    const result = await api.getStudentActivity(studentId);
    expect(result).toEqual({ ok: true, data: activity });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe(`/api/students/${studentId}/activity`);
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("getStudentActivity の 404 は code を not_found にして返す", async () => {
    const { api } = setup(json(404, { code: "not_found", message: "not found" }));
    const result = await api.getStudentActivity("11111111-1111-4111-8111-999999999999");
    expect(result).toEqual({
      ok: false,
      code: "not_found",
      message: "対象が見つかりません（ID を確かめてください）。",
    });
  });

  test("listLowRatedLessonReviews は GET /api/lesson-reviews/low を呼び、低い評価の一覧を返す", async () => {
    const list = {
      max_rating: 2,
      period_days: 30,
      reviews: [
        {
          review_id: "33333333-3333-4333-8333-333333333333",
          lesson_id: "44444444-4444-4444-8444-444444444444",
          coach_id: "22222222-2222-4222-8222-222222222222",
          coach_display_name: "鈴木 コーチ",
          student_id: "11111111-1111-4111-8111-111111111111",
          rating: 1,
          comment: "通話が途中で切れました",
          submitted_at: "2026-10-20T03:00:00Z",
          lesson_menu: null,
        },
      ],
    };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listLowRatedLessonReviews();
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe("/api/lesson-reviews/low");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listLowRatedLessonReviews は handled をクエリにする", async () => {
    const { api, fetchMock } = setup(json(200, { max_rating: 2, period_days: 30, reviews: [] }));
    await api.listLowRatedLessonReviews({ handled: false });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/lesson-reviews/low");
    expect(url.searchParams.get("handled")).toBe("false");
  });

  test("listLowRatedLessonReviews は from・to を handled と合わせてクエリにする", async () => {
    const { api, fetchMock } = setup(json(200, { max_rating: 2, period_days: 30, reviews: [] }));
    await api.listLowRatedLessonReviews({ handled: false, from: "2026-10-26", to: "2026-11-01" });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/lesson-reviews/low");
    expect(url.searchParams.get("handled")).toBe("false");
    expect(url.searchParams.get("from")).toBe("2026-10-26");
    expect(url.searchParams.get("to")).toBe("2026-11-01");
  });

  test("listStudentAnnouncements は GET /api/students/{id}/announcements を呼び、unread_only をクエリにする", async () => {
    const studentId = "11111111-1111-4111-8111-111111111111";
    const { api, fetchMock } = setup(json(200, { announcements: [] }));
    await api.listStudentAnnouncements(studentId, { unread_only: true });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe(`/api/students/${studentId}/announcements`);
    expect(url.searchParams.get("unread_only")).toBe("true");
  });

  test("markLowRatedLessonReviewHandled は本文なしで PUT /api/lesson-reviews/{id}/handling を呼び、印を返す", async () => {
    const reviewId = "33333333-3333-4333-8333-333333333333";
    const handling = { handled_by: "55555555-5555-4555-8555-555555555555", handled_at: "2026-10-31T03:00:00Z" };
    const { api, fetchMock } = setup(json(200, handling));
    const result = await api.markLowRatedLessonReviewHandled(reviewId);
    expect(result).toEqual({ ok: true, data: handling });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("PUT");
    expect(new URL(request.url).pathname).toBe(`/api/lesson-reviews/${reviewId}/handling`);
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("markLowRatedLessonReviewHandled の 409 は ErrorCode の文言と code にする", async () => {
    const { api } = setup(json(409, { code: "lesson_review_not_low_rated", message: "conflict" }));
    const result = await api.markLowRatedLessonReviewHandled("33333333-3333-4333-8333-333333333333");
    expect(result).toEqual({
      ok: false,
      code: "lesson_review_not_low_rated",
      message: "低い評価ではないため、対応済みにできません。",
    });
  });

  test("listIncompleteCoachProfiles は GET /api/coaches/incomplete-profiles を呼ぶ", async () => {
    const list = {
      coaches: [
        {
          coach_id: "22222222-2222-4222-8222-222222222222",
          display_name: "鈴木 コーチ",
          missing_fields: ["bio"],
          updated_at: null,
          registered_at: "2026-10-01T00:00:00Z",
        },
      ],
    };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listIncompleteCoachProfiles();
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    const url = new URL(request.url);
    expect(url.pathname).toBe("/api/coaches/incomplete-profiles");
    expect(url.search).toBe("");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listIncompleteCoachProfiles はスポーツを渡せばクエリ sport に載せる", async () => {
    const { api, fetchMock } = setup(json(200, { coaches: [] }));
    await api.listIncompleteCoachProfiles({ sport: "golf" });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/coaches/incomplete-profiles");
    expect(url.search).toBe("?sport=golf");
  });

  test("listIncompleteCoachProfiles は検索語を渡せばクエリ q に載せ、ほかの条件と並べる", async () => {
    const { api, fetchMock } = setup(json(200, { coaches: [] }));
    await api.listIncompleteCoachProfiles({ sport: "golf", acceptance_status: "accepting", q: "高橋" });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/coaches/incomplete-profiles");
    expect(url.searchParams.get("q")).toBe("高橋");
    expect(url.searchParams.get("sport")).toBe("golf");
    expect(url.searchParams.get("acceptance_status")).toBe("accepting");
  });

  test("listOverdueLiveLessonSessions は経過時間の下限をクエリにして GET /api/live-lesson-sessions/overdue を呼ぶ", async () => {
    const list = {
      older_than_hours: 24,
      sessions: [
        {
          session_id: "55555555-5555-4555-8555-555555555555",
          booking_id: "66666666-6666-4666-8666-666666666666",
          coach_id: "22222222-2222-4222-8222-222222222222",
          coach_display_name: "鈴木 コーチ",
          student_id: "11111111-1111-4111-8111-111111111111",
          student_display_name: "山田 花子",
          started_at: "2026-10-20T03:00:00Z",
          elapsed_sec: 90000,
        },
      ],
    };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listOverdueLiveLessonSessions({ older_than_hours: 24 });
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    const url = new URL(request.url);
    expect(url.pathname).toBe("/api/live-lesson-sessions/overdue");
    expect(url.searchParams.get("older_than_hours")).toBe("24");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listOverdueLiveLessonSessions は下限がなければクエリを付けない", async () => {
    const { api, fetchMock } = setup(json(200, { older_than_hours: 3, sessions: [] }));
    await api.listOverdueLiveLessonSessions();
    expect(new URL(fetchMock.mock.calls[0]![0].url).search).toBe("");
  });

  test("listOverdueLiveLessonSessions は下限とコーチをクエリにして GET /api/live-lesson-sessions/overdue を呼ぶ", async () => {
    const { api, fetchMock } = setup(json(200, { older_than_hours: 6, sessions: [] }));
    await api.listOverdueLiveLessonSessions({ older_than_hours: 6, coach_id: "22222222-2222-4222-8222-222222222222" });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/live-lesson-sessions/overdue");
    expect(url.searchParams.get("older_than_hours")).toBe("6");
    expect(url.searchParams.get("coach_id")).toBe("22222222-2222-4222-8222-222222222222");
  });

  test("listLiveLessonSessions は期間とコーチ・生徒をクエリにして GET /api/live-lesson-sessions を呼ぶ", async () => {
    const list = {
      from: "2026-10-20",
      to: "2026-10-26",
      sessions: [
        {
          session_id: "55555555-5555-4555-8555-555555555555",
          booking_id: "66666666-6666-4666-8666-666666666666",
          coach_id: "22222222-2222-4222-8222-222222222222",
          coach_display_name: "鈴木 コーチ",
          student_id: "11111111-1111-4111-8111-111111111111",
          student_display_name: "山田 花子",
          started_at: "2026-10-20T03:00:00Z",
          ended_at: "2026-10-20T04:00:30Z",
          duration_minutes: 60,
        },
      ],
    };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listLiveLessonSessions({
      from: "2026-10-20",
      to: "2026-10-26",
      coach_id: "22222222-2222-4222-8222-222222222222",
      student_id: "11111111-1111-4111-8111-111111111111",
    });
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    const url = new URL(request.url);
    expect(url.pathname).toBe("/api/live-lesson-sessions");
    expect(url.searchParams.get("from")).toBe("2026-10-20");
    expect(url.searchParams.get("to")).toBe("2026-10-26");
    expect(url.searchParams.get("coach_id")).toBe("22222222-2222-4222-8222-222222222222");
    expect(url.searchParams.get("student_id")).toBe("11111111-1111-4111-8111-111111111111");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listLiveLessonSessions はコーチがなければ coach_id を付けず、422 は code を添えて返す", async () => {
    const { api, fetchMock } = setup(json(422, { code: "validation_failed", message: "period too long" }));
    const result = await api.listLiveLessonSessions({ from: "2026-09-01", to: "2026-10-26" });
    expect(result).toEqual({ ok: false, message: "入力の内容が正しくありません。", code: "validation_failed" });
    expect(new URL(fetchMock.mock.calls[0]![0].url).searchParams.has("coach_id")).toBe(false);
  });

  test("listPendingVideoReviews は絞り込みをクエリにして GET /api/video-reviews/pending を呼ぶ", async () => {
    const list = { as_of: "2026-10-26T03:00:00Z", videos: [] };
    const { api, fetchMock } = setup(json(200, list));
    const coachId = "cccccccc-cccc-4ccc-8ccc-000000000001";
    const result = await api.listPendingVideoReviews({
      sport: "golf",
      min_elapsed_hours: 48,
      coach_id: coachId,
    });
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    const url = new URL(request.url);
    expect(url.pathname).toBe("/api/video-reviews/pending");
    expect(url.searchParams.get("sport")).toBe("golf");
    expect(url.searchParams.get("min_elapsed_hours")).toBe("48");
    expect(url.searchParams.get("coach_id")).toBe(coachId);
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listPendingVideoReviews は条件がなければクエリを付けない", async () => {
    const { api, fetchMock } = setup(json(200, { as_of: "2026-10-26T03:00:00Z", videos: [] }));
    await api.listPendingVideoReviews({});
    expect(new URL(fetchMock.mock.calls[0]![0].url).search).toBe("");
  });

  test("listUnansweredMessageThreads は絞り込みをクエリにして GET /api/message-threads/unanswered を呼ぶ", async () => {
    const list = { older_than_hours: 48, threads: [] };
    const { api, fetchMock } = setup(json(200, list));
    const coachId = "cccccccc-cccc-4ccc-8ccc-000000000001";
    const studentId = "11111111-1111-4111-8111-000000000001";
    const result = await api.listUnansweredMessageThreads({
      older_than_hours: 48,
      coach_id: coachId,
      student_id: studentId,
    });
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    const url = new URL(request.url);
    expect(url.pathname).toBe("/api/message-threads/unanswered");
    expect(url.searchParams.get("older_than_hours")).toBe("48");
    expect(url.searchParams.get("coach_id")).toBe(coachId);
    expect(url.searchParams.get("student_id")).toBe(studentId);
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listUnansweredMessageThreads は条件がなければクエリを付けない", async () => {
    const { api, fetchMock } = setup(json(200, { older_than_hours: 24, threads: [] }));
    await api.listUnansweredMessageThreads();
    expect(new URL(fetchMock.mock.calls[0]![0].url).search).toBe("");
  });

  test("listBookings は期間をクエリにして GET /api/bookings を呼ぶ", async () => {
    const list = { from: "2026-10-26", to: "2026-11-01", bookings: [] };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listBookings({ from: "2026-10-26", to: "2026-11-01" });
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    const url = new URL(request.url);
    expect(url.pathname).toBe("/api/bookings");
    expect(url.searchParams.get("from")).toBe("2026-10-26");
    expect(url.searchParams.get("to")).toBe("2026-11-01");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listBookings は体験予約だけの絞り込みを trial=true のクエリにする", async () => {
    const { api, fetchMock } = setup(json(200, { from: "2026-10-26", to: "2026-11-01", bookings: [] }));
    await api.listBookings({ from: "2026-10-26", to: "2026-11-01", trial: true });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/bookings");
    expect(url.searchParams.get("trial")).toBe("true");
  });

  test("listBookings は trial を渡さなければクエリに付けない", async () => {
    const { api, fetchMock } = setup(json(200, { from: "2026-10-26", to: "2026-11-01", bookings: [] }));
    await api.listBookings({ from: "2026-10-26", to: "2026-11-01" });
    expect(new URL(fetchMock.mock.calls[0]![0].url).searchParams.has("trial")).toBe(false);
  });

  test("listBookings は coach_id を付ければクエリに入れる", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const { api, fetchMock } = setup(json(200, { from: "2026-10-26", to: "2026-11-01", bookings: [] }));
    await api.listBookings({ from: "2026-10-26", to: "2026-11-01", coach_id: coachId });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.searchParams.get("coach_id")).toBe(coachId);
    expect(url.searchParams.get("from")).toBe("2026-10-26");
  });

  test("listBookings は student_id を付ければクエリに入れる", async () => {
    const studentId = "11111111-1111-4111-8111-111111111111";
    const { api, fetchMock } = setup(json(200, { from: "2026-10-26", to: "2026-11-01", bookings: [] }));
    await api.listBookings({ from: "2026-10-26", to: "2026-11-01", student_id: studentId });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.searchParams.get("student_id")).toBe(studentId);
    expect(url.searchParams.has("coach_id")).toBe(false);
  });

  test("getBooking は GET /api/bookings/{booking_id} を呼び、予約 1 件の詳細を返す", async () => {
    const bookingId = "bbbbbbbb-bbbb-4bbb-8bbb-000000000001";
    const slotId = "55555555-5555-4555-8555-000000000001";
    const coachId = "22222222-2222-4222-8222-000000000001";
    const detail = {
      booking: {
        booking_id: bookingId,
        slot_id: slotId,
        student_id: "11111111-1111-4111-8111-000000000001",
        coach_id: coachId,
        is_trial: false,
        status: "pending",
        starts_at: "2026-10-27T01:00:00Z",
        created_at: "2026-10-20T00:00:00Z",
        confirmed_at: null,
        cancelled_at: null,
        lesson_menu: null,
      },
      slot: {
        slot_id: slotId,
        coach_id: coachId,
        sport: "tennis",
        starts_at: "2026-10-27T01:00:00Z",
        ends_at: "2026-10-27T02:00:00Z",
        status: "booked",
        capacity: 1,
        remaining_seats: 0,
      },
      status_changes: [],
    };
    const { api, fetchMock } = setup(json(200, detail));
    const result = await api.getBooking(bookingId);
    expect(result).toEqual({ ok: true, data: detail });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    expect(new URL(request.url).pathname).toBe(`/api/bookings/${bookingId}`);
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("getBooking の 404 は code を not_found にして返す", async () => {
    const { api } = setup(json(404, { code: "not_found", message: "not found" }));
    const result = await api.getBooking("bbbbbbbb-bbbb-4bbb-8bbb-999999999999");
    expect(result).toEqual({
      ok: false,
      code: "not_found",
      message: "対象が見つかりません（ID を確かめてください）。",
    });
  });

  test("listBookings の 422 は入力の誤りの文言にする", async () => {
    const { api } = setup(json(422, { code: "validation_failed", message: "to is before from" }));
    const result = await api.listBookings({ from: "2026-10-26", to: "2026-10-25" });
    expect(result).toEqual({
      ok: false,
      message: "入力の内容が正しくありません。",
      code: "validation_failed",
    });
  });

  test("listCancelledBookings は期間をクエリにして GET /api/bookings/cancelled を呼ぶ", async () => {
    const list = { from: "2026-10-20", to: "2026-10-26", bookings: [] };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listCancelledBookings({ from: "2026-10-20", to: "2026-10-26" });
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    const url = new URL(request.url);
    expect(url.pathname).toBe("/api/bookings/cancelled");
    expect(url.searchParams.get("from")).toBe("2026-10-20");
    expect(url.searchParams.get("to")).toBe("2026-10-26");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listCancelledBookings はコーチ・レッスンメニューを期間と合わせてクエリの coach_id / lesson_menu_id にする", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const lessonMenuId = "aaaaaaaa-aaaa-4aaa-8aaa-000000000001";
    const { api, fetchMock } = setup(json(200, { from: "2026-10-20", to: "2026-10-26", bookings: [] }));
    await api.listCancelledBookings({ from: "2026-10-20", to: "2026-10-26", coach_id: coachId, lesson_menu_id: lessonMenuId });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/bookings/cancelled");
    expect(url.searchParams.get("from")).toBe("2026-10-20");
    expect(url.searchParams.get("to")).toBe("2026-10-26");
    expect(url.searchParams.get("coach_id")).toBe(coachId);
    expect(url.searchParams.get("lesson_menu_id")).toBe(lessonMenuId);
  });

  test("listCancelledBookings はキャンセルした人をクエリの cancelled_by にする", async () => {
    const { api, fetchMock } = setup(json(200, { from: "2026-10-20", to: "2026-10-26", bookings: [] }));
    await api.listCancelledBookings({ from: "2026-10-20", to: "2026-10-26", cancelled_by: "headquarters" });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/bookings/cancelled");
    expect(url.searchParams.get("cancelled_by")).toBe("headquarters");
  });

  test("listCancelledBookings は期間を省けばクエリを付けない", async () => {
    const { api, fetchMock } = setup(json(200, { from: "2026-10-20", to: "2026-10-26", bookings: [] }));
    await api.listCancelledBookings({});
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/bookings/cancelled");
    expect(url.search).toBe("");
  });

  test("suspendCoach は理由を本文にして POST /api/coaches/{coach_id}/suspend を呼び、停止中にした受付を返す", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const acceptance = { coach_id: coachId, acceptance_status: "suspended" };
    const { api, fetchMock } = setup(json(200, acceptance));
    const result = await api.suspendCoach(coachId, { reason: "連絡がつかない" });
    expect(result).toEqual({ ok: true, data: acceptance });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("POST");
    expect(new URL(request.url).pathname).toBe(`/api/coaches/${coachId}/suspend`);
    expect(await request.json()).toEqual({ reason: "連絡がつかない" });
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("resumeCoach は POST /api/coaches/{coach_id}/resume を呼び、409 は ErrorCode の文言にする", async () => {
    const coachId = "22222222-2222-4222-8222-222222222222";
    const { api, fetchMock } = setup(json(409, { code: "coach_not_suspended", message: "not suspended" }));
    const result = await api.resumeCoach(coachId);
    expect(result).toEqual({
      ok: false,
      code: "coach_not_suspended",
      message: "このコーチの受付は停止していません。",
    });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("POST");
    expect(new URL(request.url).pathname).toBe(`/api/coaches/${coachId}/resume`);
  });

  test("sendAnnouncement は題・本文・スポーツを本文にして POST /api/announcements を呼び、送った記録を返す", async () => {
    const announcement = {
      announcement_id: "dddddddd-0000-4000-8000-000000000001",
      sender_id: "99999999-9999-4999-8999-999999999999",
      title: "メンテナンスのお知らせ",
      body: "11月3日 2:00〜4:00 は使えません。",
      sport: "tennis",
      recipient_count: 12,
      sent_at: "2026-10-26T03:00:00Z",
    };
    const { api, fetchMock } = setup(json(201, announcement));
    const result = await api.sendAnnouncement({
      title: announcement.title,
      body: announcement.body,
      sport: "tennis",
    });
    expect(result).toEqual({ ok: true, data: announcement });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("POST");
    expect(new URL(request.url).pathname).toBe("/api/announcements");
    expect(await request.json()).toEqual({
      title: announcement.title,
      body: announcement.body,
      sport: "tennis",
    });
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("sendAnnouncement の 404（対象の生徒がいない）は code を付けて返す", async () => {
    const { api } = setup(json(404, { code: "not_found", message: "no students" }));
    const result = await api.sendAnnouncement({ title: "題", body: "本文", sport: null });
    expect(result).toEqual({ ok: false, code: "not_found", message: "対象が見つかりません（ID を確かめてください）。" });
  });

  test("listAnnouncements は期間をクエリにして GET /api/announcements を呼び、送ったお知らせの一覧を返す", async () => {
    const list = { announcements: [] };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listAnnouncements({ from: "2026-10-20", to: "2026-10-26" });
    expect(result).toEqual({ ok: true, data: list });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("GET");
    const url = new URL(request.url);
    expect(url.pathname).toBe("/api/announcements");
    expect(url.searchParams.get("from")).toBe("2026-10-20");
    expect(url.searchParams.get("to")).toBe("2026-10-26");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("listAnnouncements は取り下げたかを withdrawn のクエリにして渡す", async () => {
    const { api, fetchMock } = setup(json(200, { announcements: [] }));
    await api.listAnnouncements({ from: "2026-10-20", to: "2026-10-26", withdrawn: false });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/announcements");
    expect(url.searchParams.get("withdrawn")).toBe("false");
  });

  test("listAnnouncements は期間を省けばクエリを付けない", async () => {
    const { api, fetchMock } = setup(json(200, { announcements: [] }));
    await api.listAnnouncements({});
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/announcements");
    expect(url.search).toBe("");
  });

  test("withdrawAnnouncement は本文なしで POST /api/announcements/{id}/withdraw を呼び、409 は code を付けて返す", async () => {
    const announcementId = "dddddddd-0000-4000-8000-000000000001";
    const { api, fetchMock } = setup(
      json(409, { code: "announcement_already_withdrawn", message: "conflict" }),
    );
    const result = await api.withdrawAnnouncement(announcementId);
    expect(result).toEqual({
      ok: false,
      code: "announcement_already_withdrawn",
      message: "このお知らせはすでに取り下げられています。",
    });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("POST");
    expect(new URL(request.url).pathname).toBe(`/api/announcements/${announcementId}/withdraw`);
    expect(request.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
  });

  test("お知らせの下書きの作成・一覧・書き直し・削除・送信は契約のパスとメソッドを呼ぶ", async () => {
    const draftId = "eeeeeeee-0000-4000-8000-000000000001";
    const draft = {
      announcement_draft_id: draftId,
      created_by: "99999999-9999-4999-8999-999999999999",
      title: "",
      body: "書きかけ",
      sport: null,
      created_at: "2026-10-30T01:00:00Z",
      updated_at: "2026-10-30T01:00:00Z",
    };
    const request = { title: "", body: "書きかけ", sport: null };
    type Api = ReturnType<typeof setup>["api"];
    const cases: { run: (api: Api) => Promise<unknown>; method: string; path: string; body?: unknown }[] = [
      { run: (api) => api.createAnnouncementDraft(request), method: "POST", path: "/api/announcement-drafts", body: request },
      { run: (api) => api.listAnnouncementDrafts(), method: "GET", path: "/api/announcement-drafts" },
      {
        run: (api) => api.updateAnnouncementDraft(draftId, request),
        method: "PUT",
        path: `/api/announcement-drafts/${draftId}`,
        body: request,
      },
      { run: (api) => api.deleteAnnouncementDraft(draftId), method: "DELETE", path: `/api/announcement-drafts/${draftId}` },
      {
        run: (api) => api.sendAnnouncementDraft(draftId),
        method: "POST",
        path: `/api/announcement-drafts/${draftId}/send`,
      },
    ];
    for (const { run, method, path, body } of cases) {
      const { api, fetchMock } = setup(json(200, draft));
      const result = await run(api);
      expect(result).toEqual({ ok: true, data: draft });
      const sent = fetchMock.mock.calls[0]![0];
      expect(sent.method).toBe(method);
      expect(new URL(sent.url).pathname).toBe(path);
      expect(sent.headers.get("Authorization")).toBe("Bearer mock.headquarters.abc");
      if (body) expect(await sent.json()).toEqual(body);
    }
  });

  test("listAnnouncementDrafts は題の検索語を q にして GET /api/announcement-drafts を呼ぶ", async () => {
    const list = { announcement_drafts: [] };
    const { api, fetchMock } = setup(json(200, list));
    const result = await api.listAnnouncementDrafts({ q: "年末" });
    expect(result).toEqual({ ok: true, data: list });
    const url = new URL(fetchMock.mock.calls[0]![0].url);
    expect(url.pathname).toBe("/api/announcement-drafts");
    expect(url.searchParams.get("q")).toBe("年末");
  });

  test("sendAnnouncementDraft の 404 は code を付けて返す", async () => {
    const { api } = setup(json(404, { code: "not_found", message: "no draft" }));
    const result = await api.sendAnnouncementDraft("eeeeeeee-0000-4000-8000-000000000001");
    expect(result).toEqual({ ok: false, code: "not_found", message: "対象が見つかりません（ID を確かめてください）。" });
  });

  describe("registerCoach", () => {
    const REGISTER_BODY = { email: "new.coach@example.com", display_name: "新田 コーチ", sports: ["tennis", "golf"] as ("tennis" | "golf")[] };

    test("POST /api/coaches に {email, display_name, sports} を送り、201 は ok: true で登録したコーチを返す", async () => {
      const created = { coach_id: "22222222-2222-4222-8222-000000000009", display_name: "新田 コーチ" };
      const { api, fetchMock } = setup(json(201, created));
      const result = await api.registerCoach(REGISTER_BODY);
      expect(result.ok).toBe(true);
      expect(fetchMock).toHaveBeenCalledTimes(1);
      const request = fetchMock.mock.calls[0]![0];
      expect(request.method).toBe("POST");
      expect(new URL(request.url).pathname).toBe("/api/coaches");
      expect(await request.json()).toEqual(REGISTER_BODY);
    });

    test("409 email_already_registered は ok: false と code と ErrorCode の文言で返す", async () => {
      const { api } = setup(json(409, { code: "email_already_registered", message: "email exists" }));
      const result = await api.registerCoach(REGISTER_BODY);
      expect(result).toEqual({
        ok: false,
        code: "email_already_registered",
        message: "このメールアドレスはすでに登録されています。別のメールアドレスを入れてください。",
      });
    });

    test("422 validation_failed は ok: false と code で返し、409 とは code で見分けられる", async () => {
      const { api } = setup(json(422, { code: "validation_failed", message: "invalid" }));
      const result = await api.registerCoach({ ...REGISTER_BODY, sports: [] });
      expect(result).toMatchObject({ ok: false, code: "validation_failed", message: "入力の内容が正しくありません。" });

      const conflict = await setup(json(409, { code: "email_already_registered", message: "x" })).api.registerCoach(REGISTER_BODY);
      const created = await setup(json(201, { coach_id: "22222222-2222-4222-8222-000000000009" })).api.registerCoach(REGISTER_BODY);
      const keys = [result, conflict, created].map((r) => (r.ok ? "ok" : r.code));
      expect(new Set(keys).size).toBe(3);
    });
  });
});
