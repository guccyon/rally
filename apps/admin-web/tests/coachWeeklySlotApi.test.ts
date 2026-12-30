// コーチの API の 2 つの呼び出し（previewWeeklySlots・publishWeeklySlots。契約は ADR 0021）。
import { describe, expect, test, vi } from "vitest";

import { createApiClient } from "@/api/client";
import { coachApi } from "@/api/coach";

// Node の Request は相対 URL を解決しないので、テストではオリジンを付ける（ブラウザでは既定の "/api"）。
const BASE_URL = "http://localhost/api";

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function setup(response: Response | Error) {
  const fetchMock = vi.fn<(request: Request) => Promise<Response>>(async () => {
    if (response instanceof Error) throw response;
    return response;
  });
  const client = createApiClient("mock.coach.abc", {
    baseUrl: BASE_URL,
    fetch: (input) => fetchMock(input as Request),
  });
  return { api: coachApi(client), fetchMock };
}

const CONDITIONS = {
  sport: "tennis",
  first_starts_at: "2026-10-28T10:00:00+09:00",
  first_ends_at: "2026-10-28T11:00:00+09:00",
  weeks: 4,
  capacity: 1,
} as const;

const PREVIEW = {
  occurrences: [
    { starts_at: "2026-10-28T01:00:00Z", ends_at: "2026-10-28T02:00:00Z", outcome: "publishable" },
    { starts_at: "2026-11-04T01:00:00Z", ends_at: "2026-11-04T02:00:00Z", outcome: "overlaps", overlapping_slot_id: "11111111-1111-4111-8111-111111111111" },
  ],
  publishable_count: 1,
};

const PUBLISHED = {
  occurrences: [
    { starts_at: "2026-10-28T01:00:00Z", ends_at: "2026-10-28T02:00:00Z", outcome: "published", slot_id: "22222222-2222-4222-8222-222222222222" },
  ],
  published_count: 1,
};

describe("coachApi の毎週のまとめ公開", () => {
  test("previewWeeklySlots はトークンを付けて POST /api/slots/weekly-preview を呼び、本文をそのまま送る", async () => {
    const { api, fetchMock } = setup(json(200, PREVIEW));
    const result = await api.previewWeeklySlots(CONDITIONS);
    expect(result).toEqual({ ok: true, data: PREVIEW });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("POST");
    expect(new URL(request.url).pathname).toBe("/api/slots/weekly-preview");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.coach.abc");
    expect(await request.json()).toEqual(CONDITIONS);
  });

  test("publishWeeklySlots は POST /api/slots/weekly を呼び、外した週（excluded_starts_at）を本文に載せる", async () => {
    const { api, fetchMock } = setup(json(200, PUBLISHED));
    const body = { ...CONDITIONS, excluded_starts_at: ["2026-11-04T10:00:00+09:00"] };
    const result = await api.publishWeeklySlots(body);
    expect(result).toEqual({ ok: true, data: PUBLISHED });
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe("POST");
    expect(new URL(request.url).pathname).toBe("/api/slots/weekly");
    expect(request.headers.get("Authorization")).toBe("Bearer mock.coach.abc");
    expect(await request.json()).toEqual(body);
  });

  test("200 で published_count が 0 でも成功（ok: true）として返す（失敗にしない）", async () => {
    const zero = {
      occurrences: [
        { starts_at: "2026-10-28T01:00:00Z", ends_at: "2026-10-28T02:00:00Z", outcome: "overlaps", overlapping_slot_id: "11111111-1111-4111-8111-111111111111" },
      ],
      published_count: 0,
    };
    const { api } = setup(json(200, zero));
    expect(await api.publishWeeklySlots(CONDITIONS)).toEqual({ ok: true, data: zero });
  });

  test.each(["previewWeeklySlots", "publishWeeklySlots"] as const)(
    "%s の 422 は code: validation_failed で返す",
    async (name) => {
      const { api } = setup(json(422, { code: "validation_failed", message: "weeks must be 2..12" }));
      const result = await api[name](CONDITIONS);
      expect(result).toMatchObject({ ok: false, code: "validation_failed" });
    },
  );

  test.each(["previewWeeklySlots", "publishWeeklySlots"] as const)(
    "%s の 5xx と通信の失敗は code を持たない失敗で返す（画面が 422 と見分けられる）",
    async (name) => {
      const serverError = await setup(json(500, { message: "boom" })).api[name](CONDITIONS);
      expect(serverError.ok).toBe(false);
      expect(serverError).not.toHaveProperty("code");

      const offline = await setup(new TypeError("fetch failed")).api[name](CONDITIONS);
      expect(offline.ok).toBe(false);
      expect(offline).not.toHaveProperty("code");
    },
  );
});
