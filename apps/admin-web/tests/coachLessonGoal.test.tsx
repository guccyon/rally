import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { LiveSessionPanel } from "@/components/coach/LiveSessionPanel";

import { fakeLocalMedia } from "./localMediaFake";
import { EMPTY_LESSON_STATS } from "./lessonStatsFixtures";
import { noNotifications } from "./notificationFixtures";

// 「通話への参加」の予約の行の下の「やりたいこと」の段（tk-145 / t-703。設計 t-693 第 2 版の S3）。
// 入力はこのファイルの固定の値だけ（K-0186）。LiveSessionPanel を listMyCoachBookings の作り物で描く。
// はみ出しは jsdom の scrollHeight / clientHeight を差し替えて作る（本文に LONG_MARK を含む要素だけがはみ出す）。
// 確かめていない範囲（K-0190）: phone 幅で表を横に動かしても段が左に留まって読めること（sticky・幅）、
// 2 行での省略（line-clamp）の実際の見た目は jsdom では確かめられない。キャプチャ（screens.ts の段のある「通話への参加」・phone 幅）で見る。
// 入室前チェック・メモを見るの動きそのものは tests/coachPrejoinCheck.test.tsx・coachLiveSessionNotes.test.tsx が引き続き見る。

const { coachApiMock } = vi.hoisted(() => ({ coachApiMock: vi.fn() }));
vi.mock("@/api/coach", () => ({ coachApi: coachApiMock }));

const COACH_ID = "22222222-2222-4222-8222-222222222222";
const HOUR = 60 * 60 * 1000;
const LONG_MARK = "【長文】";
const LONG_GOAL = `${LONG_MARK}サーブの安定が課題です。\nトスの位置を見てほしいです。\n\nバックハンドも時間があれば。`;
const SHORT_GOAL = "フォアハンドの確認";

function booking(
  n: number,
  name: string,
  startsInHours: number,
  opts: { status?: Schemas["BookingStatus"]; goal?: string } = {},
): Schemas["CoachBooking"] {
  const id = `a0000000-0000-4000-8000-00000000000${n}`;
  const starts = new Date(Date.now() + startsInHours * HOUR);
  const ends = new Date(starts.getTime() + 0.5 * HOUR);
  return {
    booking: {
      booking_id: id,
      slot_id: `1${id.slice(1)}`,
      student_id: `33333333-3333-4333-8333-33333333333${n}`,
      coach_id: COACH_ID,
      is_trial: false,
      status: opts.status ?? "confirmed",
      starts_at: starts.toISOString(),
      created_at: "2026-10-01T00:00:00Z",
      confirmed_at: "2026-10-01T01:00:00Z",
      cancelled_at: opts.status === "cancelled" ? "2026-10-02T00:00:00Z" : null,
      lesson_menu: null,
    },
    slot: {
      slot_id: `1${id.slice(1)}`,
      coach_id: COACH_ID,
      sport: "tennis",
      starts_at: starts.toISOString(),
      ends_at: ends.toISOString(),
      status: "booked",
      capacity: 1,
      remaining_seats: 0,
    },
    student_display_name: name,
    ...(opts.goal === undefined ? {} : { lesson_goal: { body: opts.goal, updated_at: "2026-10-20T01:00:00Z" } }),
  };
}

const LONG = booking(1, "鈴木 一郎", 48, { goal: LONG_GOAL });
const SHORT = booking(2, "佐藤 花子", 72, { goal: SHORT_GOAL });
const EMPTY = booking(3, "高橋 次郎", 96);
const CANCELLED_UPCOMING = booking(4, "田中 三郎", 120, { status: "cancelled", goal: "キャンセルの予約の文" });
const PAST_DONE = booking(5, "伊藤 四郎", -48, { goal: "終わった予約の振り返り用の文" });
const PAST_CANCELLED = booking(6, "渡辺 五郎", -72, { status: "cancelled", goal: "終わったキャンセルの文" });
const SOON = booking(7, "山本 六郎", 0.05, { goal: SHORT_GOAL }); // 開始 3 分前 = 入室前チェックが開く

function mockApi(bookings: Schemas["CoachBooking"][]) {
  const api = {
    listMyNotifications: noNotifications(),
    getMyLessonStats: vi.fn<CoachApi["getMyLessonStats"]>(async () => ({ ok: true, data: EMPTY_LESSON_STATS })),
    listMyCoachVideos: vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({ ok: true, data: { videos: [] } })),
    listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({ ok: true, data: { threads: [] } })),
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({ ok: true, data: { bookings } })),
    startLiveLessonSession: vi.fn<CoachApi["startLiveLessonSession"]>(),
    endLiveLessonSession: vi.fn<CoachApi["endLiveLessonSession"]>(),
  } as unknown as CoachApi;
  coachApiMock.mockReturnValue(api);
  return api;
}

const realScroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "scrollHeight");
const realClient = Object.getOwnPropertyDescriptor(HTMLElement.prototype, "clientHeight");
beforeEach(() => {
  Object.defineProperty(HTMLElement.prototype, "scrollHeight", {
    configurable: true,
    get(this: HTMLElement) {
      return (this.textContent ?? "").includes(LONG_MARK) ? 120 : 40;
    },
  });
  Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 40 });
});
afterEach(() => {
  for (const [k, d] of [["scrollHeight", realScroll], ["clientHeight", realClient]] as const) {
    if (d) Object.defineProperty(HTMLElement.prototype, k, d);
    else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[k];
  }
});

async function open(bookings: Schemas["CoachBooking"][], props: { initialBookingId?: string } = {}) {
  const api = mockApi(bookings);
  const user = userEvent.setup();
  render(<LiveSessionPanel api={api} media={fakeLocalMedia().media} {...props} />);
  await screen.findByRole("table", { name: "これからの予約" });
  return { api, user };
}

const table = (name: string) => screen.getByRole("table", { name, hidden: true });
const rowOf = (name: string, student: RegExp) => within(table(name)).getByRole("row", { name: student, hidden: true });
/** 予約の行の直後の行（= やりたいことの段）。 */
const goalRowAfter = (row: HTMLElement) => row.nextElementSibling as HTMLElement | null;
const exact = { normalizer: (s: string) => s };

describe("やりたいことがある行の直後の段", () => {
  test("行の直後に「やりたいこと: 」と本文の段が出て、全部の列にまたがる", async () => {
    await open([LONG, SHORT, EMPTY]);
    const row = rowOf("これからの予約", /佐藤 花子/);
    const goal = goalRowAfter(row)!;
    expect(goal).not.toBeNull();
    expect(goal).toHaveTextContent("やりたいこと:");
    expect(within(goal).getByText(SHORT_GOAL)).toBeInTheDocument();
    const cell = goal.querySelector("td")!;
    const columns = within(table("これからの予約")).getAllByRole("columnheader").length;
    expect(cell).toHaveAttribute("colspan", String(columns));
    // 段は行の数を 1 つずつ増やす（予約 3 件 → 段 3 つ + 見出し）
    expect(within(table("これからの予約")).getAllByRole("row")).toHaveLength(1 + 3 * 2);
  });

  test("はみ出す文は「全文を読む」を押すと全文（改行のまま）と「たたむ」になり、「たたむ」で戻る", async () => {
    const { user } = await open([LONG, SHORT]);
    const goal = goalRowAfter(rowOf("これからの予約", /鈴木 一郎/))!;
    expect(within(goal).queryByRole("button", { name: "たたむ" })).not.toBeInTheDocument();

    await user.click(await within(goal).findByRole("button", { name: "全文を読む" }));
    expect(within(goal).getByText(LONG_GOAL, exact)).toHaveClass("whitespace-pre-wrap"); // 改行のまま
    expect(within(goal).queryByRole("button", { name: "全文を読む" })).not.toBeInTheDocument();

    await user.click(within(goal).getByRole("button", { name: "たたむ" }));
    expect(within(goal).getByRole("button", { name: "全文を読む" })).toBeInTheDocument();
    expect(within(goal).queryByRole("button", { name: "たたむ" })).not.toBeInTheDocument();
  });

  test("広げるのは行ごと: 1 行を広げても、ほかの行はたたんだまま", async () => {
    const second = booking(8, "中村 七郎", 60, { goal: `${LONG_MARK}二つ目の長い文` });
    const { user } = await open([LONG, second]);
    const a = goalRowAfter(rowOf("これからの予約", /鈴木 一郎/))!;
    const b = goalRowAfter(rowOf("これからの予約", /中村 七郎/))!;
    await user.click(await within(a).findByRole("button", { name: "全文を読む" }));
    expect(within(a).getByRole("button", { name: "たたむ" })).toBeInTheDocument();
    expect(within(b).getByRole("button", { name: "全文を読む" })).toBeInTheDocument();
    expect(within(b).queryByRole("button", { name: "たたむ" })).not.toBeInTheDocument();
  });

  test("はみ出さない文には「全文を読む」が出ない（文字数ではなく実際のはみ出しで決める）", async () => {
    await open([SHORT]);
    const goal = goalRowAfter(rowOf("これからの予約", /佐藤 花子/))!;
    expect(within(goal).getByText(SHORT_GOAL)).toBeInTheDocument();
    expect(within(goal).queryByRole("button")).not.toBeInTheDocument();
  });
});

describe("やりたいことが無い行", () => {
  test("「やりたいこと: —」の 1 行で、「全文を読む」も「たたむ」も出ない", async () => {
    await open([EMPTY, SHORT]);
    const goal = goalRowAfter(rowOf("これからの予約", /高橋 次郎/))!;
    expect(goal).toHaveTextContent("やりたいこと:");
    expect(goal).toHaveTextContent("—");
    expect(within(goal).queryByRole("button")).not.toBeInTheDocument();
  });
});

describe("キャンセル済みの予約には段を出さない", () => {
  test("終わった予約の表: キャンセル済みの行の下に段は無く、キャンセルでない行には出る", async () => {
    await open([SHORT, PAST_DONE, PAST_CANCELLED]);
    const done = goalRowAfter(rowOf("終わった予約", /伊藤 四郎/))!;
    expect(done).toHaveTextContent("やりたいこと:");
    expect(done).toHaveTextContent("終わった予約の振り返り用の文");

    const cancelled = rowOf("終わった予約", /渡辺 五郎/);
    // 終わった予約は新しい順（キャンセル済みが先頭）。下に続くのは次の予約の行で、段ではない
    expect(goalRowAfter(cancelled)).toBe(rowOf("終わった予約", /伊藤 四郎/));
    expect(screen.queryByText("終わったキャンセルの文", { ignore: "" })).not.toBeInTheDocument();
  });

  test("キャンセル済みは、lesson_goal が付いて届いても本文を出さず、次の行との間にも段を挟まない", async () => {
    await open([CANCELLED_UPCOMING, SHORT]);
    const t = table("これからの予約");
    expect(within(t).queryByText("キャンセルの予約の文")).not.toBeInTheDocument();
    const cancelled = rowOf("これからの予約", /田中 三郎/);
    expect(cancelled.nextElementSibling).toBe(rowOf("これからの予約", /佐藤 花子/)); // 段を挟まない
    expect(goalRowAfter(rowOf("これからの予約", /佐藤 花子/))).toHaveTextContent("やりたいこと:");
  });
});

describe("お知らせから来た行（highlightId）", () => {
  test("予約の行と段の両方に淡い面（bg-surface）が付き、ほかの行の段には付かない", async () => {
    await open([LONG, SHORT], { initialBookingId: LONG.booking.booking_id });
    const row = rowOf("これからの予約", /鈴木 一郎/);
    expect(row).toHaveAttribute("aria-current", "true");
    expect(row).toHaveClass("bg-surface");
    const goal = goalRowAfter(row)!;
    expect(goal).toHaveTextContent("やりたいこと:");
    const surface = goal.classList.contains("bg-surface") || goal.querySelector("td")!.classList.contains("bg-surface");
    expect(surface, "段にも淡い面").toBe(true);

    const other = goalRowAfter(rowOf("これからの予約", /佐藤 花子/))!;
    expect(other).not.toHaveClass("bg-surface");
    expect(other.querySelector("td")).not.toHaveClass("bg-surface");
    expect(other).not.toHaveAttribute("aria-current");
  });
});

describe("表の列と既存の操作は段を足しても変わらない（守る: coach-prejoin-check・coach-reviews-student-note-before-lesson）", () => {
  test("見出しの列は 日時・生徒・メニュー・状態・操作・メモ のまま、段は見出しを増やさない", async () => {
    await open([LONG, SHORT, EMPTY]);
    const headers = within(table("これからの予約")).getAllByRole("columnheader").map((h) => h.textContent);
    expect(headers).toEqual(["日時", "生徒", "メニュー", "状態", "操作", "メモ"]);
    const past = await open([PAST_DONE]).then(() => within(table("終わった予約")).getAllByRole("columnheader", { hidden: true }));
    expect(past.map((h) => h.textContent)).toEqual(["日時", "生徒", "メニュー", "状態", "メモ"]);
  });

  test("「入室前チェック」は開始 5 分前の行に、「メモを見る」は全行に今までどおり出る。段の中には出ない", async () => {
    await open([SOON, LONG, EMPTY]);
    const t = table("これからの予約");
    const soon = rowOf("これからの予約", /山本 六郎/);
    expect(within(soon).getByRole("button", { name: "入室前チェック" })).toBeInTheDocument();
    expect(within(soon).getAllByRole("cell")).toHaveLength(6);
    for (const name of [/山本 六郎/, /鈴木 一郎/, /高橋 次郎/]) {
      const row = rowOf("これからの予約", name);
      expect(within(row).getByRole("button", { name: "メモを見る" })).toBeInTheDocument();
      expect(within(goalRowAfter(row)!).queryByRole("button", { name: /メモを見る|入室前チェック/ })).not.toBeInTheDocument();
    }
    // 開く前の行には今までの案内の文
    expect(rowOf("これからの予約", /鈴木 一郎/)).toHaveTextContent("開始 5 分前から入室前チェックができます");
    expect(within(t).getAllByRole("button", { name: "入室前チェック" })).toHaveLength(1);
  });

  test("表は今までどおり overflow-x-auto の包みの中にある", async () => {
    await open([LONG]);
    expect(table("これからの予約").closest(".overflow-x-auto")).not.toBeNull();
  });
});
