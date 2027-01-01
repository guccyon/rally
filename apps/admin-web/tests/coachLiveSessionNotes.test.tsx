import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { CoachHome } from "@/components/coach/CoachHome";
import { LiveSessionPanel } from "@/components/coach/LiveSessionPanel";

import { fakeLocalMedia } from "./localMediaFake";
import { EMPTY_LESSON_STATS } from "./lessonStatsFixtures";
import { noNotifications } from "./notificationFixtures";

// 「通話への参加」の列「メモ」と「メモを見る」（tk-118 / t-621。設計 t-604 の screens.md の変更: coach-live-session）。
// 入力はこのファイルの固定の値だけ（K-0186）。確かめるのは単体の範囲で、スマホ幅での実際の横スクロールの見た目は確かめていない（K-0190。jsdom は幅を持たないので、包みの class だけ見る）。
// 入室前チェック・通話に戻る・終わった予約のたたみが変わらないことは tests/coachPrejoinCheck.test.tsx・coachStaleInCall.test.tsx が引き続き見る。

const { coachApiMock } = vi.hoisted(() => ({ coachApiMock: vi.fn() }));
vi.mock("@/api/coach", () => ({ coachApi: coachApiMock }));

const COACH_ID = "22222222-2222-4222-8222-222222222222";
const STUDENT_A = "33333333-3333-4333-8333-333333333331"; // 名前あり・これからの予約
const STUDENT_B = "33333333-3333-4333-8333-333333333332"; // 名前を出せない・終わった予約
const STUDENT_C = "33333333-3333-4333-8333-333333333333"; // 確定でない予約
const HOUR = 60 * 60 * 1000;
const NO_NAME = "（名前を表示できません）";

function booking(
  id: string,
  studentId: string,
  name: string | undefined,
  startsInHours: number,
  status: Schemas["BookingStatus"] = "confirmed",
): Schemas["CoachBooking"] {
  const starts = new Date(Date.now() + startsInHours * HOUR);
  const ends = new Date(starts.getTime() + 0.5 * HOUR);
  return {
    booking: {
      booking_id: id,
      slot_id: `1${id.slice(1)}`,
      student_id: studentId,
      coach_id: COACH_ID,
      is_trial: false,
      status,
      starts_at: starts.toISOString(),
      created_at: "2026-10-01T00:00:00Z",
      confirmed_at: "2026-10-01T01:00:00Z",
      cancelled_at: null,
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
    ...(name === undefined ? {} : { student_display_name: name }),
  };
}

const UPCOMING = booking("a0000000-0000-4000-8000-000000000001", STUDENT_A, "鈴木 一郎", 48);
const UPCOMING_PENDING = booking("a0000000-0000-4000-8000-000000000003", STUDENT_C, "高橋 次郎", 72, "pending");
const PAST = booking("a0000000-0000-4000-8000-000000000002", STUDENT_B, undefined, -48);

const noteOf = (body: string, revision: number): Schemas["CoachStudentNote"] => ({
  body,
  revision,
  created_at: "2026-10-20T01:00:00Z",
  updated_at: "2026-10-21T04:05:00Z",
});

function mockApi(overrides: Partial<CoachApi> = {}) {
  const api = {
    listMyNotifications: noNotifications(),
    getMyLessonStats: vi.fn<CoachApi["getMyLessonStats"]>(async () => ({ ok: true, data: EMPTY_LESSON_STATS })),
    listMyCoachVideos: vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({ ok: true, data: { videos: [] } })),
    listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({ ok: true, data: { threads: [] } })),
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({
      ok: true,
      data: { bookings: [UPCOMING, UPCOMING_PENDING, PAST] },
    })),
    startLiveLessonSession: vi.fn<CoachApi["startLiveLessonSession"]>(),
    endLiveLessonSession: vi.fn<CoachApi["endLiveLessonSession"]>(),
    listMyStudentNotes: vi.fn<CoachApi["listMyStudentNotes"]>(async () => ({ ok: true, data: { students: [] } })),
    getMyStudentNote: vi.fn<CoachApi["getMyStudentNote"]>(async (id) => ({
      ok: true,
      data: {
        student_id: id,
        ...(id === STUDENT_A ? { student_display_name: "鈴木 一郎" } : {}),
        note: id === STUDENT_A ? noteOf("サーブのトスが低い", 2) : null,
      },
    })),
    saveMyStudentNote: vi.fn<CoachApi["saveMyStudentNote"]>(async (id, body) => ({
      ok: true,
      data: {
        student_id: id,
        student_display_name: "鈴木 一郎",
        note: body.body.trim() === "" ? null : noteOf(body.body, (body.expected_revision ?? 0) + 1),
      },
    })),
    deleteMyStudentNote: vi.fn<CoachApi["deleteMyStudentNote"]>(async (id) => ({
      ok: true,
      data: { student_id: id, student_display_name: "鈴木 一郎", note: null },
    })),
    ...overrides,
  };
  coachApiMock.mockReturnValue(api);
  return api;
}

const rowOf = (table: HTMLElement, name: RegExp) => within(table).getByRole("row", { name });

describe("列「メモ」と表の包み（LiveSessionPanel 単体）", () => {
  async function panel() {
    const api = mockApi();
    render(<LiveSessionPanel api={api} media={fakeLocalMedia().media} />);
    await screen.findByRole("table", { name: "これからの予約" });
    return api;
  }

  test("これからの予約の表は右端に列「メモ」を持ち、確定でない行も含めて全行に「メモを見る」を出す", async () => {
    await panel();
    const table = screen.getByRole("table", { name: "これからの予約" });
    const headers = within(table).getAllByRole("columnheader").map((h) => h.textContent);
    expect(headers.at(-1)).toBe("メモ");
    expect(headers).toEqual(expect.arrayContaining(["日時", "生徒", "メニュー", "状態", "操作"]));
    const bodyRows = within(table).getAllByRole("row").slice(1).filter((row) => !row.querySelector("td[colspan]")); // 「やりたいこと」の段は除く
    expect(bodyRows).toHaveLength(2);
    for (const row of bodyRows) {
      expect(within(row).getByRole("button", { name: "メモを見る" })).toBeInTheDocument();
    }
  });

  test("終わった予約の表（ふだんは操作の列が無い）にも列「メモ」だけが右端に出て、名前を出せない行にも「メモを見る」がある", async () => {
    await panel();
    const past = screen.getByRole("table", { name: "終わった予約", hidden: true });
    const headers = within(past).getAllByRole("columnheader", { hidden: true }).map((h) => h.textContent);
    expect(headers).toEqual(["日時", "生徒", "メニュー", "状態", "メモ"]);
    const row = within(past).getAllByRole("row", { hidden: true })[1]!;
    expect(row).toHaveTextContent(NO_NAME);
    expect(within(row).getByRole("button", { name: "メモを見る", hidden: true })).toBeInTheDocument();
  });

  test("2 つの表はそれぞれ overflow-x: auto の包み（overflow-x-auto）の中にあり、画面全体を横に動かさない", async () => {
    await panel();
    for (const name of ["これからの予約", "終わった予約"]) {
      const table = screen.getByRole("table", { name, hidden: true });
      const wrapper = table.closest(".overflow-x-auto");
      expect(wrapper, `${name} の包み`).not.toBeNull();
      expect(wrapper).toContainElement(table);
      expect(wrapper!.querySelectorAll("table")).toHaveLength(1);
    }
  });

  test("「メモを見る」は secondary で、入室前チェック・通話に戻るなど既存の操作の列のボタンを置き換えない", async () => {
    await panel();
    const table = screen.getByRole("table", { name: "これからの予約" });
    const row = rowOf(table, /鈴木 一郎/);
    const button = within(row).getAllByRole("button", { name: "メモを見る" })[0]!;
    expect(button.closest("td")).not.toBe(within(row).getAllByRole("cell")[4]); // 「操作」の列とは別の列
    // 開始 48 時間前の確定の行は、操作の列には開ける時刻の字だけ（今のまま）
    expect(row).toHaveTextContent("開始 5 分前から入室前チェックができます");
  });
});

describe("「メモを見る」から同じ生徒のメモを開く（CoachHome）", () => {
  async function openLive() {
    const api = mockApi();
    const user = userEvent.setup();
    render(<CoachHome token="mock.coach.x" initialView="live" />);
    const upcoming = await screen.findByRole("table", { name: "これからの予約" });
    return { api, user, upcoming };
  }

  test("booking.student_id でメモを開き、戻るは「通話への参加に戻る」で、押すと予約の表に戻る", async () => {
    const { api, user, upcoming } = await openLive();
    await user.click(within(rowOf(upcoming, /鈴木 一郎/)).getByRole("button", { name: "メモを見る" }));

    const field = await screen.findByRole("textbox", { name: "メモ" });
    expect(api.getMyStudentNote).toHaveBeenCalledWith(STUDENT_A);
    expect(field).toHaveValue("サーブのトスが低い");
    expect(screen.getByRole("heading", { name: "鈴木 一郎" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "生徒のメモ" })).toHaveAttribute("aria-selected", "true");

    expect(screen.queryByRole("button", { name: "一覧に戻る" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "通話への参加に戻る" }));
    expect(await screen.findByRole("table", { name: "これからの予約" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "通話への参加" })).toHaveAttribute("aria-selected", "true");
  });

  test("タブ「生徒のメモ」の一覧から開いたときと同じ生徒・同じ API で、保存と削除ができる", async () => {
    const { api, user, upcoming } = await openLive();
    await user.click(within(rowOf(upcoming, /鈴木 一郎/)).getByRole("button", { name: "メモを見る" }));
    const field = await screen.findByRole("textbox", { name: "メモ" });

    await user.type(field, "。膝を曲げる");
    await user.click(screen.getByRole("button", { name: "保存する" }));
    await waitFor(() =>
      expect(api.saveMyStudentNote).toHaveBeenCalledWith(STUDENT_A, { body: "サーブのトスが低い。膝を曲げる", expected_revision: 2 }),
    );
    expect(await screen.findByText("保存しました")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "メモを削除する" }));
    await user.click(await screen.findByRole("button", { name: "削除する" }));
    await waitFor(() => expect(api.deleteMyStudentNote).toHaveBeenCalledWith(STUDENT_A, 3));
    await waitFor(() => expect(screen.queryByRole("button", { name: "メモを削除する" })).not.toBeInTheDocument());
  });

  test("名前を出せない予約の行（終わった予約）でも、student_id でメモを開き、見出しは「（名前を表示できません）」", async () => {
    const { api, user } = await openLive();
    await user.click(screen.getByText(/終わった予約（1 件）/));
    const past = screen.getByRole("table", { name: "終わった予約" });
    await user.click(within(past).getByRole("button", { name: "メモを見る" }));

    expect(await screen.findByRole("textbox", { name: "メモ" })).toHaveValue("");
    expect(api.getMyStudentNote).toHaveBeenCalledWith(STUDENT_B);
    expect(screen.getByRole("heading", { name: NO_NAME })).toBeInTheDocument();
  });

  test("404 なら「この生徒のメモは開けません。」を出し、「通話への参加に戻る」で戻れる", async () => {
    const api = mockApi({
      getMyStudentNote: vi.fn<CoachApi["getMyStudentNote"]>(async () => ({ ok: false, message: "x", code: "not_found" })),
    });
    const user = userEvent.setup();
    render(<CoachHome token="mock.coach.x" initialView="live" />);
    const upcoming = await screen.findByRole("table", { name: "これからの予約" });
    await user.click(within(rowOf(upcoming, /鈴木 一郎/)).getAllByRole("button", { name: "メモを見る" })[0]!);

    expect(await screen.findByText("この生徒のメモは開けません。")).toBeInTheDocument();
    expect(api.saveMyStudentNote).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "通話への参加に戻る" }));
    expect(await screen.findByRole("table", { name: "これからの予約" })).toBeInTheDocument();
  });

  test("未保存のまま「通話への参加に戻る」を押すと確認が出て、「このまま編集する」で留まる", async () => {
    const { api, user, upcoming } = await openLive();
    await user.click(within(rowOf(upcoming, /鈴木 一郎/)).getAllByRole("button", { name: "メモを見る" })[0]!);
    const field = await screen.findByRole("textbox", { name: "メモ" });
    await user.type(field, "追記");
    await user.click(screen.getByRole("button", { name: "通話への参加に戻る" }));

    expect(await screen.findByText("保存せずに移りますか")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "このまま編集する" }));
    expect(field).toHaveValue("サーブのトスが低い追記");
    expect(api.saveMyStudentNote).not.toHaveBeenCalled();
  });
});

describe("「メモを見る」は 1 行で出す", () => {
  test("両方の表で「メモを見る」のセルに whitespace-nowrap が付く", async () => {
    const api = mockApi();
    render(<LiveSessionPanel api={api} media={fakeLocalMedia().media} />);
    await screen.findByRole("table", { name: "これからの予約" });
    const buttons = screen.getAllByRole("button", { name: "メモを見る", hidden: true });
    expect(buttons.length).toBeGreaterThanOrEqual(3);
    for (const b of buttons) expect(b.closest("td")).toHaveClass("whitespace-nowrap");
  });
});
