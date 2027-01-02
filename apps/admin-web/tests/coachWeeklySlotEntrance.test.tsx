// 予約枠タブの「毎週まとめて公開する」への入口（ADR 0021・tk-125）。1 件の公開（PublishSlotForm）は変えない。
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test, vi } from "vitest";

import type { CoachApi } from "@/api/coach";
import { CoachHome } from "@/components/coach/CoachHome";

import { EMPTY_LESSON_STATS } from "./lessonStatsFixtures";
import { noNotifications } from "./notificationFixtures";

// CoachHome が作る API を差し替える（Node の Request は相対 URL の "/api" を解決しない）。
const { coachApiMock } = vi.hoisted(() => ({ coachApiMock: vi.fn() }));
vi.mock("@/api/coach", () => ({ coachApi: coachApiMock }));

/** 入口は押せる「リンク」か「ボタン」のどちらでもよい（名前は「毎週まとめて公開する」）。 */
const entrance = (scope: { queryByRole: typeof screen.queryByRole }) =>
  scope.queryByRole("link", { name: "毎週まとめて公開する" }) ??
  scope.queryByRole("button", { name: "毎週まとめて公開する" });

const COACH_ID = "22222222-2222-4222-8222-222222222222";

beforeEach(() => {
  coachApiMock.mockReturnValue({
    listMyNotifications: noNotifications(),
    getMyLessonStats: vi.fn<CoachApi["getMyLessonStats"]>(async () => ({ ok: true, data: EMPTY_LESSON_STATS })),
    listMyCoachVideos: vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({ ok: true, data: { videos: [] } })),
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({ ok: true, data: { bookings: [] } })),
    listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({ ok: true, data: { threads: [] } })),
    listMyCoachSlots: vi.fn<CoachApi["listMyCoachSlots"]>(async () => ({ ok: true, data: { slots: [] } })),
    listMyCoachTimeOffNotices: vi.fn<CoachApi["listMyCoachTimeOffNotices"]>(async () => ({ ok: true, data: { notices: [], earliest_starts_on: "2026-11-01", latest_starts_on: "2027-11-01", max_days: 31, max_message_length: 100 } })),
    listMyLessonMenus: vi.fn<CoachApi["listMyLessonMenus"]>(async () => ({
      ok: true,
      data: { coach_id: COACH_ID, lesson_menus: [] },
    })),
    publishSlot: vi.fn<CoachApi["publishSlot"]>(),
    withdrawMySlot: vi.fn<CoachApi["withdrawMySlot"]>(),
    previewWeeklySlots: vi.fn<CoachApi["previewWeeklySlots"]>(),
    publishWeeklySlots: vi.fn<CoachApi["publishWeeklySlots"]>(),
  });
});

describe("予約枠タブの入口", () => {
  test("予約枠タブに「毎週まとめて公開する」の入口があり、1 件の公開の画面（枠を公開）はそのまま残る", async () => {
    const user = userEvent.setup();
    render(<CoachHome token="mock.coach.x" />);
    await user.click(screen.getByRole("tab", { name: "予約枠" }));
    const region = screen.getByRole("region", { name: "予約枠" });

    expect(within(region).getByRole("button", { name: "枠を公開" })).toBeInTheDocument();
    expect(entrance(within(region))).toBeInTheDocument();
    // 1 件の公開には確認のダイアログを足さない
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  test("入口から画面を開き、「予約枠に戻る」で予約枠のタブ（枠を公開）に戻る。ほかのタブには入口が出ない", async () => {
    const user = userEvent.setup();
    const onViewChange = vi.fn();
    render(<CoachHome token="mock.coach.x" onViewChange={onViewChange} />);
    expect(entrance(screen)).not.toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "予約枠" }));
    await user.click(entrance(screen)!);

    expect(await screen.findByRole("heading", { name: "毎週まとめて公開する" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "枠を公開" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "予約枠に戻る" }));
    expect(await screen.findByRole("button", { name: "枠を公開" })).toBeInTheDocument();
  });

  test("URL の ?tab=slots&view=bulk で開いたときは、予約枠のタブの中のまとめ公開の画面を開く", async () => {
    // 契約: /coach?tab=slots&view=bulk（ADR 0021）。coachPath が組み、再読み込みで同じ画面を開く。
    const { coachPath, initialViewFrom } = await import("@/components/coach/CoachHome");
    const view = initialViewFrom(new URLSearchParams("tab=slots&view=bulk"));
    expect(coachPath(view)).toBe("/coach?tab=slots&view=bulk");
    // 条件は画面の状態に持ち、URL には載せない（再読み込みでは残さない）
    expect(coachPath(view)).not.toMatch(/weeks|first|sport/);
    // ふつうの予約枠（view なし）は今までの URL のまま
    expect(coachPath(initialViewFrom(new URLSearchParams("tab=slots")))).toBe("/coach?tab=slots");
  });
});
