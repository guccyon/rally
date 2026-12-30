import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { HeadquartersApi } from "@/api/headquarters";
import { CancelledBookingList } from "@/components/headquarters/CancelledBookingList";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn(), replace: vi.fn() }) }));

beforeEach(() => vi.clearAllMocks());

type Reason = Schemas["BookingCancelReason"];
const NOTE_20 = "0123456789ABCDEFGHIJ";

function booking(n: number, extra: Partial<Schemas["CancelledBooking"]> = {}): Schemas["CancelledBooking"] {
  return {
    booking_id: `44444444-4444-4444-8444-0000000000${String(n).padStart(2, "0")}`,
    student_id: "11111111-1111-4111-8111-000000000001",
    student_display_name: `生徒 ${n}`,
    coach_id: "22222222-2222-4222-8222-000000000001",
    coach_display_name: "鈴木 コーチ",
    starts_at: "2026-10-28T01:00:00Z",
    cancelled_at: "2026-10-25T20:10:00Z",
    cancelled_by: "student",
    ...extra,
  };
}

function listOf(bookings: Schemas["CancelledBooking"][]) {
  return vi.fn<HeadquartersApi["listCancelledBookings"]>(async () => ({
    ok: true,
    data: { from: "2026-10-20", to: "2026-10-26", bookings },
  }));
}

const choices = {
  listCoaches: vi.fn<HeadquartersApi["listCoaches"]>(async () => ({ ok: true, data: { coaches: [] } })),
  listLessonMenus: vi.fn<HeadquartersApi["listLessonMenus"]>(async () => ({ ok: true, data: { lesson_menus: [] } })),
};

function lastCellOf(row: HTMLElement) {
  return within(row).getAllByRole("cell").at(-1)!.textContent ?? "";
}

describe("本部のキャンセルされた予約の「理由」", () => {
  test("理由の列は「キャンセルした人」の右にあり、6 つの理由・null・未知の値ごとに正しい語か「—」を出す", async () => {
    const cases: [Partial<Schemas["CancelledBooking"]>, string][] = [
      [{ cancel_reason: "schedule_conflict" }, "予定が合わなくなった"],
      [{ cancel_reason: "illness_or_injury" }, "体調やけが"],
      [{ cancel_reason: "coach_mismatch" }, "コーチと合わなかった"],
      [{ cancel_reason: "app_trouble" }, "アプリが使いにくい・うまく動かない"],
      [{ cancel_reason: "other" }, "そのほか"],
      [{ cancel_reason: "coach_leave", cancelled_by: "headquarters" }, "コーチのお休み"],
      [{ cancel_reason: null }, "—"],
      [{}, "—"],
      [{ cancel_reason: "future_reason" as unknown as Reason }, "—"],
    ];
    render(<CancelledBookingList api={{ listCancelledBookings: listOf(cases.map(([extra], i) => booking(i + 1, extra))), ...choices }} />);

    const table = await screen.findByRole("table", { name: "キャンセルされた予約の一覧" });
    const headers = within(table).getAllByRole("columnheader").map((h) => h.textContent);
    expect(headers.at(-1)).toBe("理由");
    expect(headers.at(-2)).toBe("キャンセルした人");
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows.map(lastCellOf)).toEqual(cases.map(([, word]) => word));
  });

  test("other の一言が 21 字以上なら先頭 20 字 + …、20 字以下なら切らない", async () => {
    const rows = [
      booking(1, { cancel_reason: "other", cancel_reason_note: `${NOTE_20}KLM` }),
      booking(2, { cancel_reason: "other", cancel_reason_note: NOTE_20 }),
      booking(3, { cancel_reason: "other", cancel_reason_note: "引っ越し" }),
    ];
    render(<CancelledBookingList api={{ listCancelledBookings: listOf(rows), ...choices }} />);

    const table = await screen.findByRole("table", { name: "キャンセルされた予約の一覧" });
    const [long, exact, short] = within(table).getAllByRole("row").slice(1).map(lastCellOf);
    expect(long).toContain(`${NOTE_20}…`);
    expect(long).not.toContain("K");
    expect(exact).toContain(NOTE_20);
    expect(exact).not.toContain("…");
    expect(short).toContain("引っ越し");
    expect(short).not.toContain("…");
  });

  test("絞り込み「理由」の選択肢は、すべて → 5 つ → 理由なし → コーチのお休みの順で、期間などの絞り込みの並びの最後にある", async () => {
    render(<CancelledBookingList api={{ listCancelledBookings: listOf([booking(1)]), ...choices }} />);
    await screen.findByRole("table");

    const select = screen.getByRole("combobox", { name: "理由" });
    expect(select).toHaveValue("");
    expect(within(select).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "すべて",
      "予定が合わなくなった",
      "体調やけが",
      "コーチと合わなかった",
      "アプリが使いにくい・うまく動かない",
      "そのほか",
      "理由なし",
      "コーチのお休み",
    ]);
    expect(screen.getAllByRole("combobox").at(-1)).toBe(select);
  });

  test.each([
    ["予定が合わなくなった", "schedule_conflict"],
    ["体調やけが", "illness_or_injury"],
    ["コーチと合わなかった", "coach_mismatch"],
    ["アプリが使いにくい・うまく動かない", "app_trouble"],
    ["そのほか", "other"],
    ["理由なし", "none"],
    ["コーチのお休み", "coach_leave"],
  ])("「%s」を選んで「この条件で見る」と、クエリ cancel_reason=%s で読み直す。「すべて」に戻すと送らない", async (label, value) => {
    const listCancelledBookings = listOf([booking(1)]);
    const user = userEvent.setup();
    render(<CancelledBookingList api={{ listCancelledBookings, ...choices }} />);
    await screen.findByRole("table");
    expect(listCancelledBookings).toHaveBeenLastCalledWith({});

    await user.selectOptions(screen.getByRole("combobox", { name: "理由" }), label);
    expect(listCancelledBookings).toHaveBeenCalledTimes(1); // 選んだだけでは読み直さない
    await user.click(screen.getByRole("button", { name: "この条件で見る" }));
    expect(listCancelledBookings).toHaveBeenLastCalledWith({
      from: "2026-10-20",
      to: "2026-10-26",
      cancel_reason: value,
    });

    await user.selectOptions(screen.getByRole("combobox", { name: "理由" }), "すべて");
    await user.click(screen.getByRole("button", { name: "この条件で見る" }));
    const last = listCancelledBookings.mock.calls.at(-1)![0]!;
    expect(last).not.toHaveProperty("cancel_reason");
  });

  test("表の下に「—」の説明を出す。ログアウトの前のまとめてのキャンセルは書き足さない", async () => {
    render(<CancelledBookingList api={{ listCancelledBookings: listOf([booking(1)]), ...choices }} />);
    const table = await screen.findByRole("table", { name: "キャンセルされた予約の一覧" });

    const note = screen.getByText("「—」は、生徒が理由を答えなかったか、理由を残し始める前のキャンセルです。");
    expect(table.compareDocumentPosition(note) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(document.body).not.toHaveTextContent("ログアウト");
  });

  test("理由で絞って 0 件のときの空の文に「理由が「○○」」が入る", async () => {
    const user = userEvent.setup();
    render(<CancelledBookingList api={{ listCancelledBookings: listOf([]), ...choices }} />);
    await screen.findByText(/キャンセルされた予約はありません/);

    await user.selectOptions(screen.getByRole("combobox", { name: "理由" }), "体調やけが");
    await user.click(screen.getByRole("button", { name: "この条件で見る" }));
    expect(await screen.findByText(/理由が「体調やけが」/)).toBeInTheDocument();

    await user.selectOptions(screen.getByRole("combobox", { name: "理由" }), "理由なし");
    await user.click(screen.getByRole("button", { name: "この条件で見る" }));
    expect(await screen.findByText(/理由が「理由なし」/)).toBeInTheDocument();
  });
});
