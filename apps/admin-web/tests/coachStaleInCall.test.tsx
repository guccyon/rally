import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import { type CoachApi } from "@/api/coach";
import type { Schemas } from "@/api/client";
import { LiveSessionPanel } from "@/components/coach/LiveSessionPanel";

import { fakeLocalMedia } from "./localMediaFake";

// #1737: 何日も前に終わった通話中の予約が「これからの予約」の先頭に「通話中」で並ぶ不具合。
// 決め（ui_design）: 通話中の予約は live_lesson_session.started_at から 3 時間のあいだだけこれからの予約の先頭に残し、
// 3 時間ちょうどから「終わった予約」の先頭に「終わっていない通話」と「通話に戻る」で出す。

const COACH_ID = "22222222-2222-4222-8222-222222222222";
const OLD_BOOKING_ID = "44444444-4444-4444-8444-444444444444";
const NEW_BOOKING_ID = "66666666-6666-4666-8666-666666666666";
const SESSION_ID = "55555555-5555-4555-8555-555555555555";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

// 古い予約: 2026-11-08 12:00〜12:30（日本時間）。入室もこの時刻。
const OLD_STARTS = "2026-11-08T03:00:00Z";
const OLD_ENDS = "2026-11-08T03:30:00Z";
const OLD_START_MS = new Date(OLD_STARTS).getTime();

function booking(
  id: string,
  name: string,
  startsAt: Date,
  durationMin: number,
  status: "confirmed" | "completed" = "confirmed",
): Schemas["CoachBooking"] {
  const endsAt = new Date(startsAt.getTime() + durationMin * MINUTE);
  return {
    booking: {
      booking_id: id,
      slot_id: `11111111-1111-4111-8111-${id.slice(-12)}`,
      student_id: `33333333-3333-4333-8333-${id.slice(-12)}`,
      coach_id: COACH_ID,
      is_trial: false,
      status,
      starts_at: startsAt.toISOString(),
      created_at: "2026-11-01T00:00:00Z",
      confirmed_at: "2026-11-01T01:00:00Z",
      cancelled_at: null,
      lesson_menu: {
        lesson_menu_id: "a0000000-0000-4000-8000-000000000001",
        name: "フォアハンドの基礎",
        duration_minutes: durationMin,
      },
    },
    slot: {
      slot_id: `11111111-1111-4111-8111-${id.slice(-12)}`,
      coach_id: COACH_ID,
      sport: "tennis",
      starts_at: startsAt.toISOString(),
      ends_at: endsAt.toISOString(),
      status: "booked",
      capacity: 1,
      remaining_seats: 0,
    },
    student_display_name: name,
  } as Schemas["CoachBooking"];
}

const OLD_IN_CALL: Schemas["CoachBooking"] = {
  ...booking(OLD_BOOKING_ID, "古川 太郎", new Date(OLD_STARTS), 30),
  live_lesson_session: { session_id: SESSION_ID, status: "in_progress", started_at: OLD_STARTS },
};

/** now の 1 日後に始まる、これからの確定済みの予約 */
function futureBooking(now: number) {
  return booking(NEW_BOOKING_ID, "新井 次郎", new Date(now + DAY), 30);
}

const STARTED: Schemas["LiveLessonSession"] = {
  session_id: SESSION_ID,
  booking_id: OLD_BOOKING_ID,
  student_id: `33333333-3333-4333-8333-${OLD_BOOKING_ID.slice(-12)}`,
  coach_id: COACH_ID,
  status: "in_progress",
  started_at: OLD_STARTS,
  ended_at: null,
  duration_sec: null,
  room_token: "mock-room",
};

async function open(now: number, bookings: Schemas["CoachBooking"][]) {
  vi.setSystemTime(now);
  const coachApi = {
    // API の順は開始の古い順
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({ ok: true, data: { bookings } })),
    startLiveLessonSession: vi.fn<CoachApi["startLiveLessonSession"]>(async () => ({ ok: true, data: STARTED })),
    endLiveLessonSession: vi.fn<CoachApi["endLiveLessonSession"]>(async () => ({
      ok: true,
      data: { ...STARTED, status: "ended", ended_at: new Date(now).toISOString(), duration_sec: 60 },
    })),
  };
  const user = userEvent.setup();
  render(<LiveSessionPanel api={coachApi} media={fakeLocalMedia().media} />);
  await screen.findByRole("heading", { name: "これからの予約" });
  return { coachApi, user };
}

function bodyRows(table: HTMLElement) {
  // 「やりたいこと」の段（colspan のセル 1 つだけの行）は、予約の行に数えない
  return within(table).getAllByRole("row").slice(1).filter((row) => !row.querySelector("td[colspan]"));
}

function rowAt(rows: HTMLElement[], index: number): HTMLElement {
  const row = rows[index];
  if (!row) throw new Error(`行 ${index} が無い（全 ${rows.length} 行）`);
  return row;
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("#1737 何日も前の通話中の予約は、これからの予約に並ばない", () => {
  test("11 日後の画面: これからの予約の先頭は、これから始まる予約で、古い予約は「通話中」のまま並ばない", async () => {
    const now = OLD_START_MS + 8 * DAY;
    await open(now, [OLD_IN_CALL, futureBooking(now)]);

    const upcoming = screen.getByRole("table", { name: "これからの予約" });
    const rows = bodyRows(upcoming);
    expect(rows).toHaveLength(1);
    expect(rows[0]).toHaveTextContent("新井 次郎");
    expect(within(upcoming).queryByText("古川 太郎")).not.toBeInTheDocument();
    expect(within(upcoming).queryByText("通話中")).not.toBeInTheDocument();
    expect(within(upcoming).queryByRole("button", { name: "通話に戻る" })).not.toBeInTheDocument();
  });

  test("古い予約は「終わった予約」の先頭に「終わっていない通話」で出て、折りたたみは開いている", async () => {
    const now = OLD_START_MS + 8 * DAY;
    const olderDone = booking("77777777-7777-4777-8777-777777777777", "井上 三郎", new Date(OLD_START_MS - DAY), 30, "completed");
    await open(now, [olderDone, OLD_IN_CALL, futureBooking(now)]);

    const summary = screen.getByText(/終わった予約（2 件）/);
    expect(summary.closest("details")).toHaveAttribute("open");
    const past = screen.getByRole("table", { name: "終わった予約" });
    const rows = bodyRows(past);
    expect(rows[0]).toHaveTextContent("古川 太郎");
    expect(rows[0]).toHaveTextContent("終わっていない通話");
    expect(rows[0]).toHaveTextContent("通話中");
    expect(within(rowAt(rows, 0)).getByRole("button", { name: "通話に戻る" })).toBeEnabled();
    expect(rows[1]).toHaveTextContent("井上 三郎");
    expect(within(rowAt(rows, 1)).queryByRole("button", { name: /^(?!メモを見る$)/ })).not.toBeInTheDocument();
  });
});

describe("期限（開始から 3 時間）の境目", () => {
  test("3 時間の 1 ミリ秒前: これからの予約の先頭に「通話中」「通話に戻る」で出る（終わった予約には出ない）", async () => {
    const now = OLD_START_MS + 3 * HOUR - 1;
    await open(now, [OLD_IN_CALL, futureBooking(now)]);

    const upcoming = screen.getByRole("table", { name: "これからの予約" });
    const rows = bodyRows(upcoming);
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent("古川 太郎");
    expect(rows[0]).toHaveTextContent("通話中");
    expect(within(rowAt(rows, 0)).getByRole("button", { name: "通話に戻る" })).toBeInTheDocument();
    expect(rows[1]).toHaveTextContent("新井 次郎");
    expect(screen.queryByText(/終わった予約（/)).not.toBeInTheDocument();
    expect(screen.queryByText("終わっていない通話")).not.toBeInTheDocument();
  });

  test("3 時間ちょうど: これからの予約から外れ、終わった予約の側に出る", async () => {
    const now = OLD_START_MS + 3 * HOUR;
    await open(now, [OLD_IN_CALL, futureBooking(now)]);

    const upcoming = screen.getByRole("table", { name: "これからの予約" });
    expect(bodyRows(upcoming)).toHaveLength(1);
    expect(upcoming).not.toHaveTextContent("古川 太郎");
    const past = screen.getByRole("table", { name: "終わった予約" });
    expect(bodyRows(past)[0]).toHaveTextContent("古川 太郎");
    expect(bodyRows(past)[0]).toHaveTextContent("終わっていない通話");
  });

  test("3 時間の 1 ミリ秒後: 終わった予約の側に出る", async () => {
    const now = OLD_START_MS + 3 * HOUR + 1;
    await open(now, [OLD_IN_CALL, futureBooking(now)]);

    expect(screen.getByRole("table", { name: "これからの予約" })).not.toHaveTextContent("古川 太郎");
    expect(screen.getByRole("table", { name: "終わった予約" })).toHaveTextContent("古川 太郎");
  });

  test("期限の起点は入室時刻（live_lesson_session.started_at）。枠の終了から 3 時間過ぎていても、入室から 3 時間内なら残る", async () => {
    // 枠は 12:00〜12:30、入室は 14:00。13:30（枠の終了の 1 時間後）ではなく 16:59:59.999 まで残る
    const lateEntry = {
      ...OLD_IN_CALL,
      live_lesson_session: { session_id: SESSION_ID, status: "in_progress" as const, started_at: new Date(OLD_START_MS + 2 * HOUR).toISOString() },
    };
    const now = OLD_START_MS + 2 * HOUR + 3 * HOUR - 1;
    await open(now, [lateEntry, futureBooking(now)]);

    expect(bodyRows(screen.getByRole("table", { name: "これからの予約" }))[0]).toHaveTextContent("古川 太郎");
  });

  test("通話中でない終わった予約（終了時刻を過ぎた確定済み）は、これからの予約に出ない", async () => {
    const now = OLD_START_MS + 2 * HOUR;
    await open(now, [booking(OLD_BOOKING_ID, "古川 太郎", new Date(OLD_STARTS), 30), futureBooking(now)]);

    expect(screen.getByRole("table", { name: "これからの予約" })).not.toHaveTextContent("古川 太郎");
    expect(screen.queryByText("終わっていない通話")).not.toBeInTheDocument();
  });
});

describe("期限の内の通話中の行は先頭に出て、戻れる", () => {
  test("開始の早い予約より先に、通話中の行が先頭に出る。押すと通話中の画面に戻る", async () => {
    // 通話中の予約は 1 時間前に始まった（枠は終了済み）。API の順では先に来る別の予約より先頭に出す
    const now = OLD_START_MS + HOUR;
    const sooner = booking("88888888-8888-4888-8888-888888888888", "早川 四郎", new Date(now + 10 * MINUTE), 30);
    const { coachApi, user } = await open(now, [OLD_IN_CALL, sooner]);

    const upcoming = screen.getByRole("table", { name: "これからの予約" });
    const rows = bodyRows(upcoming);
    expect(rows[0]).toHaveTextContent("古川 太郎");
    expect(rows[1]).toHaveTextContent("早川 四郎");
    await user.click(within(rowAt(rows, 0)).getByRole("button", { name: "通話に戻る" }));

    expect(coachApi.startLiveLessonSession).toHaveBeenCalledWith({ booking_id: OLD_BOOKING_ID });
    expect(await screen.findByRole("heading", { name: "ビデオ通話中" })).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });
});

describe("期限を過ぎた通話中の予約から通話に戻って終了できる", () => {
  test("終わった予約の「通話に戻る」で同じ予約の通話に入り、終了すると一覧に戻る", async () => {
    const now = OLD_START_MS + 8 * DAY;
    const { coachApi, user } = await open(now, [OLD_IN_CALL, futureBooking(now)]);

    const past = screen.getByRole("table", { name: "終わった予約" });
    await user.click(within(rowAt(bodyRows(past), 0)).getByRole("button", { name: "通話に戻る" }));

    expect(coachApi.startLiveLessonSession).toHaveBeenCalledWith({ booking_id: OLD_BOOKING_ID });
    expect(await screen.findByRole("heading", { name: "ビデオ通話中" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("通話に戻りました。");
    expect(screen.queryByRole("table")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "通話を終了" }));

    expect(coachApi.endLiveLessonSession).toHaveBeenCalledWith(SESSION_ID);
    expect(await screen.findByRole("table", { name: "これからの予約" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("通話を終了しました。");
  });

  test("戻れなければ（その間に終わっていた）サーバーの文言を出し、一覧のまま押し直せる", async () => {
    const now = OLD_START_MS + 8 * DAY;
    const { coachApi, user } = await open(now, [OLD_IN_CALL, futureBooking(now)]);
    coachApi.startLiveLessonSession.mockResolvedValueOnce({
      ok: false,
      code: "invalid_session_state",
      message: "通話の状態が変わっています。",
    });

    const past = screen.getByRole("table", { name: "終わった予約" });
    await user.click(within(rowAt(bodyRows(past), 0)).getByRole("button", { name: "通話に戻る" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("通話の状態が変わっています。");
    expect(screen.queryByRole("heading", { name: "ビデオ通話中" })).not.toBeInTheDocument();
    expect(
      within(rowAt(bodyRows(screen.getByRole("table", { name: "終わった予約" })), 0)).getByRole("button", { name: "通話に戻る" }),
    ).toBeEnabled();
  });
});
