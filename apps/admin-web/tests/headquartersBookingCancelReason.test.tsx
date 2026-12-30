import { render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { HeadquartersApi } from "@/api/headquarters";
import { BookingDetail } from "@/components/headquarters/BookingDetail";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn(), replace: vi.fn() }) }));

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-11-08T03:00:00Z"));
});
afterEach(() => vi.useRealTimers());

type Reason = Schemas["BookingCancelReason"];

const BOOKING: Schemas["Booking"] = {
  booking_id: "bbbbbbbb-bbbb-4bbb-8bbb-000000000001",
  slot_id: "55555555-5555-4555-8555-000000000001",
  student_id: "11111111-1111-4111-8111-000000000001",
  coach_id: "22222222-2222-4222-8222-000000000001",
  is_trial: false,
  status: "cancelled",
  starts_at: "2026-10-27T01:00:00Z",
  created_at: "2026-10-20T00:00:00Z",
  confirmed_at: "2026-10-20T01:00:00Z",
  cancelled_at: "2026-10-26T08:00:00Z",
};
const SLOT: Schemas["Slot"] = {
  slot_id: BOOKING.slot_id,
  coach_id: BOOKING.coach_id,
  sport: "tennis",
  starts_at: BOOKING.starts_at,
  ends_at: "2026-10-27T02:00:00Z",
  status: "open",
  capacity: 1,
  remaining_seats: 1,
};
const CONFIRMED: Schemas["BookingStatusChange"] = { status: "confirmed", changed_at: "2026-10-20T01:00:00Z" };

function cancel(extra: Partial<Schemas["BookingStatusChange"]>): Schemas["BookingStatusChange"] {
  return {
    status: "cancelled",
    changed_at: "2026-10-26T08:00:00Z",
    cancelled_by: "student",
    consumes_quota: false,
    hours_before_start: 17,
    ...extra,
  };
}

async function open(booking: Schemas["Booking"], changes: Schemas["BookingStatusChange"][]) {
  const getBooking = vi.fn<HeadquartersApi["getBooking"]>(async () => ({
    ok: true,
    data: { booking, slot: SLOT, status_changes: changes, coach_display_name: "鈴木 コーチ", student_display_name: "山田 花子" },
  }));
  render(<BookingDetail api={{ getBooking }} bookingId={booking.booking_id} />);
  await screen.findAllByRole("article");
}

function reasonRowOf(card: HTMLElement): string | undefined {
  const dl = card.querySelector('dl[aria-label="キャンセルの経緯"]');
  const term = Array.from(dl?.querySelectorAll("dt") ?? []).find((t) => t.textContent === "キャンセルの理由");
  return term?.nextElementSibling?.textContent ?? undefined;
}

const cancelledCard = () => screen.getByRole("article", { name: /キャンセル済み/ });

describe("本部の予約の詳細の「キャンセルの理由」", () => {
  test.each([
    ["schedule_conflict", "予定が合わなくなった"],
    ["illness_or_injury", "体調やけが"],
    ["coach_mismatch", "コーチと合わなかった"],
    ["app_trouble", "アプリが使いにくい・うまく動かない"],
  ] as [Reason, string][])("生徒の理由 %s は「キャンセルの理由」の行に「%s」と出る", async (reason, word) => {
    await open(BOOKING, [CONFIRMED, cancel({ cancel_reason: reason })]);
    expect(reasonRowOf(cancelledCard())).toBe(word);
  });

  test("other の一言は語の下に全文で出す（切らない）", async () => {
    const note = "引っ越しで通えなくなりました。新しい住まいの近くにジムが無く、オンラインだけでは続けにくいと感じています。";
    await open(BOOKING, [CONFIRMED, cancel({ cancel_reason: "other", cancel_reason_note: note })]);
    const value = reasonRowOf(cancelledCard())!;
    expect(value).toContain("そのほか");
    expect(value).toContain(note);
    expect(value).not.toContain("…");
  });

  test("一言が無い other は語だけ出す", async () => {
    await open(BOOKING, [CONFIRMED, cancel({ cancel_reason: "other" })]);
    expect(reasonRowOf(cancelledCard())).toBe("そのほか");
  });

  test("理由が null・載っていない・契約に無い値のときは、行を出して値は「—」（落ちない）", async () => {
    await open(BOOKING, [
      CONFIRMED,
      cancel({ cancel_reason: null }),
      cancel({ changed_at: "2026-10-26T09:00:00Z", cancel_reason: "future_reason" as unknown as Reason }),
      cancel({ changed_at: "2026-10-26T10:00:00Z" }),
    ]);
    const cards = screen.getAllByRole("article", { name: /キャンセル済み/ });
    expect(cards).toHaveLength(3);
    expect(cards.map(reasonRowOf)).toEqual(["—", "—", "—"]);
  });

  test("コーチのお休みのキャンセルは「コーチのお休み」で、同じ記録に「理由」の行が二重に並ばない", async () => {
    await open(BOOKING, [
      CONFIRMED,
      cancel({ cancelled_by: "headquarters", cancel_reason: "coach_leave", hours_before_start: 175 }),
    ]);
    const card = cancelledCard();
    expect(reasonRowOf(card)).toBe("コーチのお休み");
    const terms = within(card).getAllByRole("term").map((t) => t.textContent);
    expect(terms).not.toContain("理由");
    expect(terms.filter((t) => t === "キャンセルの理由")).toHaveLength(1);
  });

  test("確定の記録と、キャンセル済みでない予約には「キャンセルの理由」の行を出さない", async () => {
    await open({ ...BOOKING, status: "confirmed", cancelled_at: undefined }, [CONFIRMED]);
    expect(screen.queryByText("キャンセルの理由")).not.toBeInTheDocument();
    expect(screen.queryByRole("term", { name: "キャンセルの理由" })).not.toBeInTheDocument();
  });

  test("確定の記録のカードには、同じ予約にキャンセルの記録があっても理由の行が出ない", async () => {
    await open(BOOKING, [CONFIRMED, cancel({ cancel_reason: "app_trouble" })]);
    const confirmed = screen.getByRole("article", { name: /確定済み/ });
    expect(within(confirmed).queryByText("キャンセルの理由")).not.toBeInTheDocument();
  });
});
