import { describe, expect, test } from "vitest";

import type { Schemas } from "@/api/client";
import { applySavedPractice } from "@/components/coach/applySavedPractice";

// 練習を残した（直した）あと、一覧を読み直さずに画面の持っている予約の並びへ反映する純粋関数（tk-150 / t-758・D9）。
// 公開の形: applySavedPractice(bookings, bookingId, practice) => 新しい並び（元の配列・要素は書き換えない）。
// 入力はこのファイルの固定の値だけ（K-0186）。

type CoachBooking = Schemas["CoachBooking"];
type Practice = Schemas["BookingPractice"];

const COACH = "22222222-2222-4222-8222-222222222222";
const STUDENT_A = "33333333-3333-4333-8333-333333333331";
const STUDENT_B = "33333333-3333-4333-8333-333333333332";
const ID_A1 = "a0000000-0000-4000-8000-000000000001"; // 生徒 A の前回の回（通話後）
const ID_A2 = "a0000000-0000-4000-8000-000000000002"; // 生徒 A の次の回
const ID_A0 = "a0000000-0000-4000-8000-000000000000"; // 生徒 A のさらに前の回
const ID_B1 = "a0000000-0000-4000-8000-000000000011"; // 生徒 B の前回の回
const ID_B2 = "a0000000-0000-4000-8000-000000000012"; // 生徒 B の次の回

const OLD: Practice = { body: "古い練習", updated_at: "2026-10-28T13:00:00Z", done_at: "2026-10-30T12:00:00Z" };
const NEW: Practice = { body: "新しい練習\n2 行目", updated_at: "2026-11-01T01:00:00Z", done_at: "2026-10-30T12:00:00Z" };
const OTHER: Practice = { body: "生徒 B の練習", updated_at: "2026-10-28T13:00:00Z", done_at: null };

function booking(
  id: string,
  student: string,
  startsAt: string,
  extra: Partial<Pick<CoachBooking, "practice" | "previous_practice" | "practice_editable_from">> = {},
): CoachBooking {
  return {
    booking: {
      booking_id: id,
      slot_id: `1${id.slice(1)}`,
      student_id: student,
      coach_id: COACH,
      is_trial: false,
      status: "confirmed",
      starts_at: startsAt,
      created_at: "2026-10-01T00:00:00Z",
      confirmed_at: "2026-10-01T01:00:00Z",
      cancelled_at: null,
      lesson_menu: null,
    },
    slot: {
      slot_id: `1${id.slice(1)}`,
      coach_id: COACH,
      sport: "tennis",
      starts_at: startsAt,
      ends_at: startsAt.replace("12:00:00", "12:30:00"),
      status: "booked",
      capacity: 1,
      remaining_seats: 0,
    },
    student_display_name: student === STUDENT_A ? "鈴木 一郎" : "佐藤 花子",
    ...extra,
  };
}

const A0 = booking(ID_A0, STUDENT_A, "2026-10-21T12:00:00Z", { practice_editable_from: "2026-10-21T12:00:00Z" });
const A1 = booking(ID_A1, STUDENT_A, "2026-10-28T12:00:00Z", {
  practice: OLD,
  practice_editable_from: "2026-10-28T12:00:00Z",
});
const A2 = booking(ID_A2, STUDENT_A, "2026-11-04T12:00:00Z", {
  practice_editable_from: "2026-11-04T12:00:00Z",
  previous_practice: { booking_id: ID_A1, starts_at: "2026-10-28T12:00:00Z", practice: OLD },
});
const B1 = booking(ID_B1, STUDENT_B, "2026-10-28T12:00:00Z", { practice: OTHER, practice_editable_from: "2026-10-28T12:00:00Z" });
const B2 = booking(ID_B2, STUDENT_B, "2026-11-04T12:00:00Z", {
  practice_editable_from: "2026-11-04T12:00:00Z",
  previous_practice: { booking_id: ID_B1, starts_at: "2026-10-28T12:00:00Z", practice: OTHER },
});
const ALL = [A0, A1, A2, B1, B2];

const byId = (list: CoachBooking[], id: string) => list.find((b) => b.booking.booking_id === id)!;

describe("applySavedPractice", () => {
  test("残した回の行の practice と、その回を前回に持つ次の回の previous_practice.practice が、同じ本文・同じ done_at になる", () => {
    const next = applySavedPractice(ALL, ID_A1, NEW);
    expect(byId(next, ID_A1).practice).toEqual(NEW);
    const prev = byId(next, ID_A2).previous_practice!;
    expect(prev.practice).toEqual(NEW);
    expect(prev.practice.body).toBe(byId(next, ID_A1).practice!.body);
    expect(prev.practice.done_at).toBe(byId(next, ID_A1).practice!.done_at);
    // 元の予約を指す項目と前回の開始時刻は変えない
    expect(prev.booking_id).toBe(ID_A1);
    expect(prev.starts_at).toBe("2026-10-28T12:00:00Z");
  });

  test("まだ練習の無かった回に初めて残したとき、その行に practice が付く（次の回に previous_practice が無ければ足さない）", () => {
    const next = applySavedPractice(ALL, ID_A0, NEW);
    expect(byId(next, ID_A0).practice).toEqual(NEW);
    // A0 を前回に持つ行は無い。A2 の前回は A1 のまま
    expect(byId(next, ID_A2).previous_practice!.booking_id).toBe(ID_A1);
    expect(byId(next, ID_A2).previous_practice!.practice).toEqual(OLD);
    expect(byId(next, ID_A2).practice).toBeUndefined();
  });

  test("done_at の有無は、渡した practice のとおりに両方へ入る（null は「まだ」のまま）", () => {
    const notDone = { ...NEW, done_at: null };
    const next = applySavedPractice(ALL, ID_A1, notDone);
    expect(byId(next, ID_A1).practice!.done_at).toBeNull();
    expect(byId(next, ID_A2).previous_practice!.practice.done_at).toBeNull();
  });

  test("ほかの生徒・ほかの回の行は変わらない（中身が等しい）", () => {
    const next = applySavedPractice(ALL, ID_A1, NEW);
    for (const id of [ID_A0, ID_B1, ID_B2]) expect(byId(next, id)).toEqual(byId(ALL, id));
    // 次の回の行でも、練習以外の項目は変わらない
    const { previous_practice: _p1, ...restNew } = byId(next, ID_A2);
    const { previous_practice: _p0, ...restOld } = byId(ALL, ID_A2);
    expect(restNew).toEqual(restOld);
  });

  test("並びと件数は変わらない", () => {
    const next = applySavedPractice(ALL, ID_A1, NEW);
    expect(next.map((b) => b.booking.booking_id)).toEqual(ALL.map((b) => b.booking.booking_id));
  });

  test("元の配列と要素を書き換えない", () => {
    const snapshot = structuredClone(ALL);
    const next = applySavedPractice(ALL, ID_A1, NEW);
    expect(ALL).toEqual(snapshot);
    expect(next).not.toBe(ALL);
    expect(byId(ALL, ID_A1).practice).toEqual(OLD);
    expect(byId(ALL, ID_A2).previous_practice!.practice).toEqual(OLD);
  });

  test("知らない booking_id を渡しても、並びはそのまま（落ちない）", () => {
    const next = applySavedPractice(ALL, "a0000000-0000-4000-8000-0000000000ff", NEW);
    expect(next).toEqual(ALL);
  });

  test("空の並びでも落ちない", () => {
    expect(applySavedPractice([], ID_A1, NEW)).toEqual([]);
  });

  test("practice の 3 項目が無い古い応答の行が混ざっていても、落ちずにほかの行は変わらない", () => {
    const legacy = booking("a0000000-0000-4000-8000-0000000000a1", STUDENT_B, "2026-11-11T12:00:00Z");
    const next = applySavedPractice([...ALL, legacy], ID_A1, NEW);
    expect(byId(next, legacy.booking.booking_id)).toEqual(legacy);
    expect(byId(next, legacy.booking.booking_id)).not.toHaveProperty("practice");
    expect(byId(next, legacy.booking.booking_id)).not.toHaveProperty("previous_practice");
  });

  test("直したあとにもう一度直しても、最後の本文が両方に残る", () => {
    const once = applySavedPractice(ALL, ID_A1, NEW);
    const second: Practice = { ...NEW, body: "さらに直した", updated_at: "2026-11-02T01:00:00Z" };
    const twice = applySavedPractice(once, ID_A1, second);
    expect(byId(twice, ID_A1).practice).toEqual(second);
    expect(byId(twice, ID_A2).previous_practice!.practice).toEqual(second);
  });
});
