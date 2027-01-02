import { render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, test, vi } from "vitest";

import type { CoachApi } from "@/api/coach";
import type { Schemas } from "@/api/client";
import { LiveSessionPanel } from "@/components/coach/LiveSessionPanel";

import { booking, lateness } from "./latenessFixtures";
import { fakeLocalMedia } from "./localMediaFake";

// 「通話への参加」の予約の行の直下の「遅れの知らせ」の 1 行（tk-156 / t-824。設計 t-782 第 3 版 S2。D3）。
// 行: <tr aria-label="遅れの知らせ">（全部の列にまたがる 1 セル）。中身は「遅れの知らせ: 」・タグ「遅れます」・「{minutes} 分ほど遅れます」・
// 「（HH:mm に知らせがありました）」。並びは 予約の行 → 遅れ → やりたいこと → 次までの練習。
// 時刻は端末のローカル時刻の HH:mm（24 時間・分 2 桁）。知らせた時刻はローカル時刻で作るので、どのタイムゾーンでも同じ値になる。
// 確かめていない範囲（K-0190）: phone 幅（390px）での折り返し・sticky の見た目・タグの色は jsdom では確かめられない。キャプチャ（screens.ts）で見る。
// 実装が入るまでは、遅れの行が無いために落ちる（書き誤りではない）。

const LATE_LABEL = "遅れの知らせ";

function mockApi(bookings: Schemas["CoachBooking"][]) {
  return {
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({ ok: true, data: { bookings } })),
    startLiveLessonSession: vi.fn<CoachApi["startLiveLessonSession"]>(),
    endLiveLessonSession: vi.fn<CoachApi["endLiveLessonSession"]>(),
    saveMyCoachBookingPractice: vi.fn<CoachApi["saveMyCoachBookingPractice"]>(),
  };
}

async function open(bookings: Schemas["CoachBooking"][]) {
  render(<LiveSessionPanel api={mockApi(bookings)} media={fakeLocalMedia().media} />);
  await screen.findByRole("table", { name: "これからの予約" });
}

const table = (name: string) => screen.getByRole("table", { name, hidden: true });
const rowOf = (name: string, student: RegExp) => within(table(name)).getByRole("row", { name: student, hidden: true });
const lateRows = (root: HTMLElement) => within(root).queryAllByRole("row", { name: LATE_LABEL, hidden: true });

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-11-08T03:00:00Z"));
  return () => vi.useRealTimers();
});

describe("D3 知らせのある行の直下に遅れの知らせの 1 行が出る", () => {
  test("予約の行の直下に aria-label「遅れの知らせ」の行が出て、4 つの部品と全部の列にまたがる 1 セルがある", async () => {
    await open([booking(1, "鈴木 一郎", -0.1, { lateness: lateness(10, { hour: 9, minute: 5 }) })]);

    const row = rowOf("これからの予約", /鈴木 一郎/);
    const late = row.nextElementSibling as HTMLElement;
    expect(late).toHaveAttribute("aria-label", LATE_LABEL);
    expect(late.tagName).toBe("TR");
    expect(late).toHaveTextContent("遅れの知らせ:");
    expect(late).toHaveTextContent("遅れます");
    expect(late).toHaveTextContent("10 分ほど遅れます");
    expect(late).toHaveTextContent("（09:05 に知らせがありました）");
    // タグの「遅れます」は、文の「10 分ほど遅れます」とは別の部品
    expect(within(late).getByText("遅れます")).toBeInTheDocument();
    // 並び: 「遅れの知らせ: 」→ タグ → 「{minutes} 分ほど遅れます」→ 「（HH:mm に…）」
    const text = late.textContent ?? "";
    const order = ["遅れの知らせ:", "遅れます", "10 分ほど遅れます", "（09:05 に知らせがありました）"].map((s) => text.indexOf(s));
    expect(order.every((i) => i >= 0)).toBe(true);
    expect(order).toEqual([...order].sort((a, b) => a - b));
    const columns = within(table("これからの予約")).getAllByRole("columnheader").length;
    const cells = late.querySelectorAll("td");
    expect(cells).toHaveLength(1);
    expect(cells[0]).toHaveAttribute("colspan", String(columns));
    // 読むだけ。操作は出ない
    expect(within(late).queryByRole("button")).not.toBeInTheDocument();
  });

  test("並びは 予約の行 → 遅れの知らせ → やりたいこと → 次までの練習", async () => {
    await open([booking(1, "鈴木 一郎", -0.1, { lateness: lateness(15) })]);

    const row = rowOf("これからの予約", /鈴木 一郎/);
    const late = row.nextElementSibling as HTMLElement;
    const goal = late.nextElementSibling as HTMLElement;
    const practice = goal.nextElementSibling as HTMLElement;
    expect(late).toHaveAttribute("aria-label", LATE_LABEL);
    expect(goal).toHaveTextContent("やりたいこと:");
    expect(practice).toHaveTextContent("次までの練習:");
  });

  test.each([5, 10, 15, 20, 30] as const)("遅れの見込み %i 分は「{minutes} 分ほど遅れます」と出る", async (minutes) => {
    await open([booking(1, "鈴木 一郎", 24, { lateness: lateness(minutes) })]);

    const late = rowOf("これからの予約", /鈴木 一郎/).nextElementSibling as HTMLElement;
    expect(late).toHaveAttribute("aria-label", LATE_LABEL);
    expect(late).toHaveTextContent(`${minutes} 分ほど遅れます`);
  });

  test("知らせた時刻は端末のローカル時刻の HH:mm（24 時間・分 2 桁）。朝の 09:05 は「9:05」にならず、夜の 21:07 は「午後」にならない", async () => {
    await open([
      booking(1, "鈴木 一郎", 24, { lateness: lateness(10, { hour: 9, minute: 5 }) }),
      booking(2, "佐藤 花子", 48, { lateness: lateness(20, { hour: 21, minute: 7 }) }),
      booking(3, "高橋 次郎", 72, { lateness: lateness(30, { hour: 0, minute: 0 }) }),
    ]);

    const textOf = (name: RegExp) => (rowOf("これからの予約", name).nextElementSibling as HTMLElement).textContent ?? "";
    expect(textOf(/鈴木 一郎/)).toContain("（09:05 に知らせがありました）");
    expect(textOf(/佐藤 花子/)).toContain("（21:07 に知らせがありました）");
    expect(textOf(/佐藤 花子/)).not.toMatch(/午後|PM|pm/);
    expect(textOf(/高橋 次郎/)).toContain("（00:00 に知らせがありました）");
  });

  test("知らせのある行が複数あれば、それぞれの行の直下に出る（ほかの行の下には出ない）", async () => {
    await open([
      booking(1, "鈴木 一郎", 24, { lateness: lateness(10) }),
      booking(2, "佐藤 花子", 48),
      booking(3, "高橋 次郎", 72, { lateness: lateness(30) }),
    ]);

    expect(lateRows(table("これからの予約"))).toHaveLength(2);
    expect(rowOf("これからの予約", /鈴木 一郎/).nextElementSibling).toHaveAttribute("aria-label", LATE_LABEL);
    expect(rowOf("これからの予約", /佐藤 花子/).nextElementSibling).not.toHaveAttribute("aria-label", LATE_LABEL);
    expect(rowOf("これからの予約", /佐藤 花子/).nextElementSibling).toHaveTextContent("やりたいこと:");
    expect(rowOf("これからの予約", /高橋 次郎/).nextElementSibling).toHaveAttribute("aria-label", LATE_LABEL);
  });
});

describe("D3 遅れの行が出ない場合（「—」も出さない）", () => {
  test("lateness の項目が無い行と null の行には出ない。やりたいこと・練習の段は今までどおり予約の行の直後から続く", async () => {
    await open([
      booking(1, "鈴木 一郎", -0.1, { latenessField: "absent" }),
      booking(2, "佐藤 花子", -0.2, { lateness: null }),
    ]);

    expect(lateRows(table("これからの予約"))).toHaveLength(0);
    expect(screen.queryByText(/遅れの知らせ|遅れます|分ほど遅れ/)).not.toBeInTheDocument();
    for (const name of [/鈴木 一郎/, /佐藤 花子/]) {
      const goal = rowOf("これからの予約", name).nextElementSibling as HTMLElement;
      expect(goal).toHaveTextContent("やりたいこと:");
      expect(goal.nextElementSibling).toHaveTextContent("次までの練習:");
    }
    expect(screen.queryByText("—", { selector: "[aria-label='遅れの知らせ'] *" })).not.toBeInTheDocument();
  });

  test("キャンセル済みの行には、lateness が付いて届いても出ない", async () => {
    await open([
      booking(1, "鈴木 一郎", 24, { status: "cancelled", lateness: lateness(10) }),
      booking(2, "佐藤 花子", 48),
    ]);

    expect(lateRows(table("これからの予約"))).toHaveLength(0);
    expect(screen.queryByText(/遅れの知らせ|分ほど遅れ/)).not.toBeInTheDocument();
  });

  test("「終わった予約」の区分には、lateness が付いて届いても出ない。これからの予約の遅れの行は出る", async () => {
    await open([
      booking(1, "伊藤 四郎", -48, { lateness: lateness(10) }),
      booking(2, "山本 六郎", -72, { lateness: lateness(15) }),
      booking(3, "鈴木 一郎", 24, { lateness: lateness(20) }),
    ]);

    expect(lateRows(table("終わった予約"))).toHaveLength(0);
    expect(table("終わった予約")).not.toHaveTextContent(/遅れの知らせ|分ほど遅れ/);
    expect(lateRows(table("これからの予約"))).toHaveLength(1);
    expect(rowOf("これからの予約", /鈴木 一郎/).nextElementSibling).toHaveAttribute("aria-label", LATE_LABEL);
  });
});
