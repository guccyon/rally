import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { HeadquartersApi } from "@/api/headquarters";
import { RoleGate } from "@/components/RoleGate";
import { BookingList } from "@/components/headquarters/BookingList";
import { BookingLessonMenuFilter } from "@/components/headquarters/BookingLessonMenuFilter";
import {
  BookingListHome,
  bookingListPath,
  lessonMenuBookingListPath,
  studentBookingListPath,
} from "@/components/headquarters/BookingListHome";
import { BookingStudentFilter } from "@/components/headquarters/BookingStudentFilter";
import { HeadquartersHome } from "@/components/headquarters/HeadquartersHome";
import { saveSession } from "@/session/session";

const replace = vi.fn();
vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn(), replace }) }));

// 今は 2026-10-26 12:00（日本時間）。Date だけを止め、待ち合わせのタイマーは本物のまま。
const NOW = new Date("2026-10-26T03:00:00Z");
const HOUR = 3_600_000;
const at = (offsetHours: number) => new Date(NOW.getTime() + offsetHours * HOUR).toISOString();

beforeEach(() => {
  replace.mockReset();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(NOW);
});

afterEach(() => {
  vi.useRealTimers();
});

function booking(
  n: number,
  overrides: Partial<Schemas["Booking"]>,
  names: { coach?: string; student?: string } = { coach: "鈴木 コーチ", student: "山田 花子" },
): Schemas["HeadquartersBooking"] {
  return {
    booking: {
      booking_id: `bbbbbbbb-bbbb-4bbb-8bbb-00000000000${n}`,
      slot_id: `55555555-5555-4555-8555-00000000000${n}`,
      student_id: "11111111-1111-4111-8111-000000000001",
      coach_id: "22222222-2222-4222-8222-000000000001",
      is_trial: false,
      status: "confirmed",
      starts_at: at(2),
      created_at: at(-48),
      confirmed_at: null,
      cancelled_at: null,
      lesson_menu: null,
      ...overrides,
    },
    ...(names.coach === undefined ? {} : { coach_display_name: names.coach }),
    ...(names.student === undefined ? {} : { student_display_name: names.student }),
  };
}

const BOOKINGS: Schemas["HeadquartersBooking"][] = [
  // 今日 14:00 開始の確定待ち（開始まで 2 時間）
  booking(1, {
    status: "pending",
    is_trial: true,
    starts_at: at(2),
    lesson_menu: { lesson_menu_id: "aaaaaaaa-aaaa-4aaa-8aaa-000000000001", name: "フォアハンドの基礎", duration_minutes: 60 },
  }),
  // 今日 18:00 開始の確定済み
  booking(2, { status: "confirmed", starts_at: at(6) }, { coach: "高橋 コーチ", student: "佐藤 一郎" }),
  // 明後日 12:00 開始の確定待ち（24 時間より先）
  booking(3, { status: "pending", starts_at: at(48) }, {}),
  // 明後日 15:00 開始のキャンセル済み
  booking(4, { status: "cancelled", starts_at: at(51) }),
];

const noStudents = vi.fn<HeadquartersApi["listStudents"]>(async () => ({ ok: true, data: { students: [] } }));

function listOf(bookings: Schemas["HeadquartersBooking"][], period = { from: "2026-10-26", to: "2026-11-01" }) {
  return vi.fn<HeadquartersApi["listBookings"]>(async () => ({
    ok: true,
    data: { ...period, bookings },
  }));
}

function cellsOf(row: HTMLElement) {
  return within(row).getAllByRole("cell").map((cell) => cell.textContent);
}

function bodyRows(name: string) {
  return within(screen.getByRole("table", { name })).getAllByRole("row").slice(1);
}

describe("本部の予約", () => {
  test("生徒の名前の一部から候補を選ぶと、その生徒で絞って読み直し、ほかの絞り込みは残り、外すと全員に戻る", async () => {
    const student = (id: string, name: string, registered: string) =>
      ({ student_id: id, display_name: name, registered_at: registered }) as unknown as Schemas["Student"];
    const listStudents = vi.fn<HeadquartersApi["listStudents"]>(async () => ({
      ok: true,
      data: {
        students: [
          student("11111111-1111-4111-8111-000000000001", "夜テスト", "2026-10-01T00:00:00Z"),
          student("11111111-1111-4111-8111-000000000002", "夜テスト", "2026-10-20T00:00:00Z"),
          student("11111111-1111-4111-8111-000000000003", "山田 花子", "2026-10-02T00:00:00Z"),
        ],
      },
    }));
    const listBookings = listOf(BOOKINGS);
    render(<BookingList api={{ listBookings, listStudents }} />);
    await screen.findByText(/4 件/);
    const user = userEvent.setup();
    await user.click(screen.getByLabelText("体験予約だけ"));

    await user.type(screen.getByLabelText("生徒の名前"), "夜テ");
    const candidates = within(await screen.findByRole("list", { name: "生徒の候補" })).getAllByRole("button");
    expect(candidates).toHaveLength(2);
    expect(candidates[0]).toHaveTextContent("夜テスト（登録日 2026/10/1）");
    expect(candidates[1]).not.toHaveTextContent("2026/10/1）");

    await user.click(candidates[1]!);
    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      trial: true,
      student_id: "11111111-1111-4111-8111-000000000002",
    });
    expect(await screen.findByText(/生徒を選んでいます:/)).toHaveTextContent("夜テスト");

    await user.click(screen.getByRole("button", { name: "生徒の絞り込みを外す" }));
    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01", trial: true });
  });

  test("名前に一致する生徒がいなければ、その旨を出す", async () => {
    const listStudents = vi.fn<HeadquartersApi["listStudents"]>(async () => ({ ok: true, data: { students: [] } }));
    render(<BookingList api={{ listBookings: listOf([]), listStudents }} />);
    await userEvent.setup().type(screen.getByLabelText("生徒の名前"), "存在しない");
    expect(await screen.findByText("「存在しない」に一致する生徒はいません")).toBeInTheDocument();
    expect(listStudents).toHaveBeenCalledTimes(1);
  });

  test("既定は今日から 7 日（日本時間）で読み、期間の欄にも出す", async () => {
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);

    expect(screen.getByText("読み込み中…")).toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledWith({ from: "2026-10-26", to: "2026-11-01" });
    expect(screen.getByLabelText("開始日")).toHaveValue("2026-10-26");
    expect(screen.getByLabelText("終了日")).toHaveValue("2026-11-01");
    expect(await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・0 件")).toBeInTheDocument();
  });

  test("日本時間の日付が変わる前後でも今日は日本時間で決める", async () => {
    // UTC では 10/25 だが日本時間では 10/26 0:30
    vi.setSystemTime(new Date("2026-10-25T15:30:00Z"));
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);

    expect(listBookings).toHaveBeenCalledWith({ from: "2026-10-26", to: "2026-11-01" });
    await screen.findByText("この期間の予約はありません");
  });

  test("開始する日付ごとに分け、各行に開始・状態・コーチ・生徒・メニュー・種類を API の順で出す", async () => {
    render(<BookingList api={{ listStudents: noStudents, listBookings: listOf(BOOKINGS) }} />);

    await screen.findByRole("table", { name: "2026年10月26日（月） の予約" });
    expect(screen.queryByText("読み込み中…")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "2026年10月26日（月）（2 件）" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "2026年10月28日（水）（2 件）" })).toBeInTheDocument();
    expect(bodyRows("2026年10月26日（月） の予約").map(cellsOf)).toEqual([
      ["14:00", "確定待ち開始まで 24 時間以内", "鈴木 コーチ", "山田 花子", "フォアハンドの基礎（60 分）", "体験予約"],
      ["18:00", "確定済み", "高橋 コーチ", "佐藤 一郎", "—", "—"],
    ]);
    expect(bodyRows("2026年10月28日（水） の予約").map(cellsOf)).toEqual([
      // 表示名が引けないときは「（名前を表示できません）」
      ["12:00", "確定待ち", "（名前を表示できません）", "（名前を表示できません）", "—", "—"],
      ["15:00", "キャンセル済み", "鈴木 コーチ", "山田 花子", "—", "—"],
    ]);
    expect(screen.getByText("2026年10月26日（月） 〜 2026年11月1日（日）・4 件")).toBeInTheDocument();
  });

  test("状態で色分けし、確定待ちのまま 24 時間以内に始まる予約だけを目立たせて件数を出す", async () => {
    render(<BookingList api={{ listStudents: noStudents, listBookings: listOf(BOOKINGS) }} />);
    await screen.findByRole("table", { name: "2026年10月26日（月） の予約" });

    expect(screen.getByText("確定待ちのまま 24 時間以内に始まる予約が 1 件あります。")).toBeInTheDocument();
    // 注意の知らせ（Notice の warning）として出す
    expect(screen.getByRole("status")).toHaveTextContent("確定待ちのまま 24 時間以内に始まる予約が 1 件あります。");
    const [soon, confirmed] = bodyRows("2026年10月26日（月） の予約") as [HTMLElement, HTMLElement];
    const [laterPending, cancelled] = bodyRows("2026年10月28日（水） の予約") as [HTMLElement, HTMLElement];
    expect(soon).toHaveClass("bg-danger-container");
    for (const row of [confirmed, laterPending, cancelled]) {
      expect(row).not.toHaveClass("bg-danger-container");
      expect(within(row).queryByText("開始まで 24 時間以内")).not.toBeInTheDocument();
    }
    expect(within(within(soon).getByText("確定待ち")).getByTestId("status-dot")).toHaveClass("bg-warning");
    expect(within(within(laterPending).getByText("確定待ち")).getByTestId("status-dot")).toHaveClass("bg-warning");
    expect(within(within(confirmed).getByText("確定済み")).getByTestId("status-dot")).toHaveClass("bg-success");
    expect(within(within(cancelled).getByText("キャンセル済み")).getByTestId("status-dot")).toHaveClass("bg-border-strong");
  });

  test("始まってしまった確定待ちと、確定済みで近いものは目立たせない", async () => {
    const bookings = [
      booking(1, { status: "pending", starts_at: at(-1) }),
      booking(2, { status: "confirmed", starts_at: at(1) }),
      booking(3, { status: "pending", starts_at: at(24) }),
    ];
    render(<BookingList api={{ listStudents: noStudents, listBookings: listOf(bookings) }} />);
    await screen.findAllByRole("table");

    // ちょうど 24 時間後は含める
    expect(screen.getAllByText("開始まで 24 時間以内")).toHaveLength(1);
    expect(screen.getByText("確定待ちのまま 24 時間以内に始まる予約が 1 件あります。")).toBeInTheDocument();
  });

  test("0 件なら「この期間の予約はありません」と出し、表と注意は出さない", async () => {
    render(<BookingList api={{ listStudents: noStudents, listBookings: listOf([]) }} />);

    expect(await screen.findByText("この期間の予約はありません")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.queryByText(/24 時間以内に始まる予約/)).not.toBeInTheDocument();
  });

  test("期間を選び直して「この期間で見る」で読み直し、応答の期間を出す", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    listBookings.mockResolvedValueOnce({
      ok: true,
      data: { from: "2026-11-02", to: "2026-11-30", bookings: [booking(5, { starts_at: "2026-11-03T01:00:00Z" })] },
    });
    await user.clear(screen.getByLabelText("開始日"));
    await user.type(screen.getByLabelText("開始日"), "2026-11-02");
    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-11-30");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));

    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-11-02", to: "2026-11-30" });
    expect(await screen.findByText("2026年11月2日（月） 〜 2026年11月30日（月）・1 件")).toBeInTheDocument();
    expect(bodyRows("2026年11月3日（火） の予約").map((row) => cellsOf(row)[0])).toEqual(["10:00"]);
  });

  test("終了日が開始日より前・31 日を超える期間は送らずに理由を出す", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-25");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "終了日は開始日と同じか、それより後の日付にしてください。",
    );

    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-11-26");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));
    expect(screen.getByRole("alert")).toHaveTextContent("期間は 31 日までにしてください。");

    // 31 日ちょうど（10/26〜11/25）は送る
    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-11-25");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledTimes(2);
    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-25" });
  });

  test("期間を続けて変えたときは最後の期間の結果だけを出す", async () => {
    let resolveFirst: (value: Awaited<ReturnType<HeadquartersApi["listBookings"]>>) => void = () => {};
    const listBookings = vi
      .fn<HeadquartersApi["listBookings"]>()
      .mockResolvedValueOnce({ ok: true, data: { from: "2026-10-26", to: "2026-11-01", bookings: [] } })
      .mockImplementationOnce(() => new Promise((resolve) => (resolveFirst = resolve)))
      .mockResolvedValueOnce({ ok: true, data: { from: "2026-10-27", to: "2026-10-27", bookings: [] } });
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    await user.click(screen.getByRole("button", { name: "この期間で見る" }));
    await user.clear(screen.getByLabelText("開始日"));
    await user.type(screen.getByLabelText("開始日"), "2026-10-27");
    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-27");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));
    await screen.findByText("2026年10月27日（火） 〜 2026年10月27日（火）・0 件");

    resolveFirst({ ok: true, data: { from: "2026-10-26", to: "2026-11-01", bookings: BOOKINGS } });
    await waitFor(() => expect(screen.queryByRole("table")).not.toBeInTheDocument());
    expect(screen.getByText("2026年10月27日（火） 〜 2026年10月27日（火）・0 件")).toBeInTheDocument();
  });

  test("「体験予約だけ」を入れると選んでいる期間で trial=true を付けて読み直し、絞った件数を出す", async () => {
    const listBookings = listOf(BOOKINGS);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・4 件");
    expect(screen.getByRole("checkbox", { name: "体験予約だけ" })).not.toBeChecked();

    listBookings.mockResolvedValueOnce({
      ok: true,
      data: { from: "2026-10-26", to: "2026-11-01", bookings: [BOOKINGS[0]!] },
    });
    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));

    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01", trial: true });
    expect(await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・体験予約 1 件")).toBeInTheDocument();
    expect(bodyRows("2026年10月26日（月） の予約").map((row) => cellsOf(row)[5])).toEqual(["体験予約"]);

    // 切ると trial を付けずに読み直す
    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01" });
    expect(await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・4 件")).toBeInTheDocument();
  });

  test("「体験予約だけ」のまま期間を変えて「この期間で見る」でも trial=true を付ける", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-27");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));

    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-10-27", trial: true });
  });

  test("「体験予約だけ」で読み込み中は「読み込み中…」、0 件なら「この期間の体験予約はありません」と出す", async () => {
    let resolveTrial: (value: Awaited<ReturnType<HeadquartersApi["listBookings"]>>) => void = () => {};
    const listBookings = vi
      .fn<HeadquartersApi["listBookings"]>()
      .mockResolvedValueOnce({ ok: true, data: { from: "2026-10-26", to: "2026-11-01", bookings: BOOKINGS } })
      .mockImplementationOnce(() => new Promise((resolve) => (resolveTrial = resolve)));
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findAllByRole("table");

    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    expect(screen.getByText("読み込み中…")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();

    resolveTrial({ ok: true, data: { from: "2026-10-26", to: "2026-11-01", bookings: [] } });
    expect(await screen.findByText("この期間の体験予約はありません")).toBeInTheDocument();
    expect(screen.getByText("2026年10月26日（月） 〜 2026年11月1日（日）・体験予約 0 件")).toBeInTheDocument();
    expect(screen.queryByText("この期間の予約はありません")).not.toBeInTheDocument();
  });

  test("「体験予約だけ」で読めなければその文言を出し、期間が正しくなければ送らずに理由を出す", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    listBookings.mockResolvedValueOnce({ ok: false, message: "通信できませんでした。" });
    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("通信できませんでした。");
    expect(screen.queryByText("この期間の体験予約はありません")).not.toBeInTheDocument();

    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-25");
    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    expect(screen.getByText("終了日は開始日と同じか、それより後の日付にしてください。")).toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledTimes(2);
  });

  test("API のエラー（本部以外のトークンの 403 など）の文言を出し、一覧は出さない", async () => {
    const listBookings = vi.fn<HeadquartersApi["listBookings"]>(async () => ({
      ok: false,
      message: "権限がないためアクセスできません。",
    }));
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);

    expect(await screen.findByRole("alert")).toHaveTextContent("権限がないためアクセスできません。");
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.queryByText("この期間の予約はありません")).not.toBeInTheDocument();
    expect(screen.queryByText("読み込み中…")).not.toBeInTheDocument();
  });
});

describe("画面への配置", () => {
  test("本部の画面の「予約」から予約の画面へ移れる", () => {
    render(<HeadquartersHome />);

    const region = screen.getByRole("region", { name: "予約" });
    expect(within(region).getByRole("link", { name: "予約の一覧を見る" })).toHaveAttribute(
      "href",
      "/headquarters/bookings",
    );
  });

  test("本部以外のロールでは画面に入れず、ログインしたまま理由と戻り道を出す", () => {
    saveSession({ role: "coach", token: "mock.coach.x" });
    render(
      <RoleGate role="headquarters">
        {(session) => <BookingListHome token={session.token} />}
      </RoleGate>,
    );

    expect(screen.queryByRole("region", { name: "予約" })).not.toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
    expect(screen.getByRole("link", { name: "コーチの画面へ戻る" })).toHaveAttribute("href", "/coach");
  });
});

describe("本部の予約（コーチで絞る）", () => {
  const COACH_ID = "22222222-2222-4222-8222-000000000001";

  test("coachId があれば listBookings に coach_id を付けて読み、期間を変えても絞り込みは残る", async () => {
    const user = userEvent.setup();
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} coachId={COACH_ID} />);

    expect(screen.getByText(/^このコーチの枠への予約を/)).toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledWith({ from: "2026-10-26", to: "2026-11-01", coach_id: COACH_ID });
    await screen.findByText("この期間の予約はありません");

    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-28");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));

    await waitFor(() =>
      expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-10-28", coach_id: COACH_ID }),
    );
  });

  test("コーチで絞ったまま「体験予約だけ」を入れると coach_id と trial=true の両方を付ける", async () => {
    const user = userEvent.setup();
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} coachId={COACH_ID} />);
    await screen.findByText("この期間の予約はありません");

    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));

    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      trial: true,
    });
    expect(await screen.findByText("この期間の体験予約はありません")).toBeInTheDocument();
  });

  test("coachId がなければ coach_id を付けない", () => {
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);

    expect(screen.getByText(/^すべてのコーチの枠への予約を/)).toBeInTheDocument();
    expect(listBookings.mock.calls[0]![0]).not.toHaveProperty("coach_id");
  });

  test("絞ったときの失敗はその文言を出す", async () => {
    const listBookings = vi.fn<HeadquartersApi["listBookings"]>(async () => ({
      ok: false,
      code: "validation_failed",
      message: "入力の内容が正しくありません。",
    }));
    render(<BookingList api={{ listStudents: noStudents, listBookings }} coachId="not-a-uuid" />);

    expect(await screen.findByRole("alert")).toHaveTextContent("入力の内容が正しくありません。");
  });

  test("絞った画面には「すべてのコーチの予約を見る」があり、絞らない画面にはない", () => {
    const { unmount } = render(<BookingListHome token="mock.headquarters.abc" coachId={COACH_ID} />);
    expect(screen.getByRole("link", { name: "すべてのコーチの予約を見る" })).toHaveAttribute(
      "href",
      "/headquarters/bookings",
    );
    unmount();

    render(<BookingListHome token="mock.headquarters.abc" />);
    expect(screen.queryByRole("link", { name: "すべてのコーチの予約を見る" })).not.toBeInTheDocument();
  });

  test("bookingListPath はコーチの ID をクエリに入れる", () => {
    expect(bookingListPath(COACH_ID)).toBe(`/headquarters/bookings?coach_id=${COACH_ID}`);
  });
});

describe("本部の予約（生徒で絞る）", () => {
  const STUDENT_ID = "11111111-1111-4111-8111-000000000001";
  const COACH_ID = "22222222-2222-4222-8222-000000000001";

  function activityOf(displayName: string) {
    return vi.fn<HeadquartersApi["getStudentActivity"]>(async () => ({
      ok: true,
      data: {
        student_id: STUDENT_ID,
        display_name: displayName,
        upcoming_bookings: [],
        recent_lessons: [],
        cancelled_booking_count: 0,
        submitted_video_count: 0,
        pending_video_review_count: 0,
        unanswered_message_thread_count: 0,
        low_rated_review_count: 0,
        unhandled_low_rated_review_count: 0,
      },
    }));
  }

  test("studentId があれば listBookings に student_id を付けて読み、期間を変えても絞り込みは残る", async () => {
    const user = userEvent.setup();
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} studentId={STUDENT_ID} />);

    expect(screen.getByText(/^この生徒の予約を/)).toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledWith({ from: "2026-10-26", to: "2026-11-01", student_id: STUDENT_ID });
    expect(listBookings.mock.calls[0]![0]).not.toHaveProperty("coach_id");
    await screen.findByText("この期間の予約はありません");

    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-28");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));

    await waitFor(() =>
      expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-10-28", student_id: STUDENT_ID }),
    );
  });

  test("コーチと生徒の両方があれば両方で絞る", () => {
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} coachId={COACH_ID} studentId={STUDENT_ID} />);

    expect(screen.getByText(/^このコーチの枠への、この生徒の予約を/)).toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      student_id: STUDENT_ID,
    });
  });

  test("生徒で絞ったまま「体験予約だけ」を入れると student_id と trial=true を両方付ける", async () => {
    const user = userEvent.setup();
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} studentId={STUDENT_ID} />);
    await screen.findByText("この期間の予約はありません");

    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));

    await waitFor(() =>
      expect(listBookings).toHaveBeenLastCalledWith({
        from: "2026-10-26",
        to: "2026-11-01",
        student_id: STUDENT_ID,
        trial: true,
      }),
    );
  });

  test("絞っている生徒の名前を getStudentActivity で読んで出す", async () => {
    const getStudentActivity = activityOf("山田 花子");
    render(<BookingStudentFilter api={{ getStudentActivity }} studentId={STUDENT_ID} />);

    expect(screen.getByText("読み込み中…")).toBeInTheDocument();
    expect(getStudentActivity).toHaveBeenCalledWith(STUDENT_ID);
    expect(await screen.findByText("山田 花子")).toBeInTheDocument();
    expect(screen.getByText(/^生徒で絞っています:/)).toBeInTheDocument();
  });

  test("生徒が読めなければ名前の代わりに「名前を表示できません」を出す", async () => {
    const getStudentActivity = vi.fn<HeadquartersApi["getStudentActivity"]>(async () => ({
      ok: false,
      code: "not_found",
      message: "見つかりません。",
    }));
    render(<BookingStudentFilter api={{ getStudentActivity }} studentId={STUDENT_ID} />);

    expect(await screen.findByText("（名前を表示できません）")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  test("生徒で絞った画面には「すべての生徒の予約を見る」があり、コーチの絞り込みは残す", () => {
    const { unmount } = render(<BookingListHome token="mock.headquarters.abc" studentId={STUDENT_ID} />);
    expect(screen.getByRole("link", { name: "すべての生徒の予約を見る" })).toHaveAttribute(
      "href",
      "/headquarters/bookings",
    );
    expect(screen.getByText(/^生徒で絞っています:/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "すべてのコーチの予約を見る" })).not.toBeInTheDocument();
    unmount();

    render(<BookingListHome token="mock.headquarters.abc" coachId={COACH_ID} studentId={STUDENT_ID} />);
    expect(screen.getByRole("link", { name: "すべての生徒の予約を見る" })).toHaveAttribute(
      "href",
      `/headquarters/bookings?coach_id=${COACH_ID}`,
    );
    expect(screen.getByRole("link", { name: "すべてのコーチの予約を見る" })).toHaveAttribute(
      "href",
      `/headquarters/bookings?student_id=${STUDENT_ID}`,
    );
  });

  test("生徒で絞らない画面には生徒の絞り込みの表示がない", () => {
    render(<BookingListHome token="mock.headquarters.abc" />);
    expect(screen.queryByRole("link", { name: "すべての生徒の予約を見る" })).not.toBeInTheDocument();
    expect(screen.queryByText(/^生徒で絞っています:/)).not.toBeInTheDocument();
  });

  test("studentBookingListPath は生徒の ID をクエリに入れる", () => {
    expect(studentBookingListPath(STUDENT_ID)).toBe(`/headquarters/bookings?student_id=${STUDENT_ID}`);
  });
});

describe("本部の予約（レッスンメニューで絞る）", () => {
  const MENU_ID = "aaaaaaaa-aaaa-4aaa-8aaa-000000000001";
  const STUDENT_ID = "11111111-1111-4111-8111-000000000001";
  const COACH_ID = "22222222-2222-4222-8222-000000000001";

  function menu(lessonMenuId: string, name: string): Schemas["CoachLessonMenu"] {
    return {
      lesson_menu_id: lessonMenuId,
      name,
      sport: "tennis",
      lesson_type: "live_lesson",
      duration_minutes: 60,
      is_published: true,
      coach_id: COACH_ID,
      coach_display_name: "鈴木 コーチ",
      created_at: "2026-10-01T00:00:00Z",
      recent_booking_count: 1,
    };
  }

  test("lessonMenuId があれば listBookings に lesson_menu_id を付けて読み、期間を変えても絞り込みは残る", async () => {
    const user = userEvent.setup();
    const listBookings = listOf([BOOKINGS[0]!]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} lessonMenuId={MENU_ID} />);

    expect(screen.getByText(/^このレッスンメニューの予約を/)).toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledWith({ from: "2026-10-26", to: "2026-11-01", lesson_menu_id: MENU_ID });
    expect(await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・1 件")).toBeInTheDocument();
    expect(bodyRows("2026年10月26日（月） の予約").map((row) => cellsOf(row)[4])).toEqual(["フォアハンドの基礎（60 分）"]);

    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-28");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));

    await waitFor(() =>
      expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-10-28", lesson_menu_id: MENU_ID }),
    );
  });

  test("コーチ・生徒・「体験予約だけ」と組み合わせると、すべてを付けて読む", async () => {
    const user = userEvent.setup();
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} coachId={COACH_ID} studentId={STUDENT_ID} lessonMenuId={MENU_ID} />);

    expect(screen.getByText(/^このコーチの枠への、この生徒の、このレッスンメニューの予約を/)).toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      student_id: STUDENT_ID,
      lesson_menu_id: MENU_ID,
    });
    await screen.findByText("この期間に、このレッスンメニューの予約はありません");

    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      student_id: STUDENT_ID,
      trial: true,
      lesson_menu_id: MENU_ID,
    });
    expect(await screen.findByText("この期間に、このレッスンメニューの体験予約はありません")).toBeInTheDocument();
  });

  test("0 件なら「この期間に、このレッスンメニューの予約はありません」と出し、表は出さない", async () => {
    render(<BookingList api={{ listStudents: noStudents, listBookings: listOf([]) }} lessonMenuId={MENU_ID} />);

    expect(await screen.findByText("この期間に、このレッスンメニューの予約はありません")).toBeInTheDocument();
    expect(screen.getByText("2026年10月26日（月） 〜 2026年11月1日（日）・0 件")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.queryByText("この期間の予約はありません")).not.toBeInTheDocument();
  });

  test("lessonMenuId がなければ lesson_menu_id を付けない", () => {
    const listBookings = listOf([]);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} coachId={COACH_ID} />);

    expect(listBookings.mock.calls[0]![0]).not.toHaveProperty("lesson_menu_id");
  });

  test("422 validation_failed なら開き直す場所を出し、一覧は出さない", async () => {
    const listBookings = vi.fn<HeadquartersApi["listBookings"]>(async () => ({
      ok: false,
      code: "validation_failed",
      message: "入力の内容が正しくありません。",
    }));
    render(<BookingList api={{ listStudents: noStudents, listBookings }} lessonMenuId="not-a-uuid" />);

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "絞り込みの指定が正しくありません。レッスンメニューの一覧の「直近 30 日の予約」から開き直してください。",
    );
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.queryByText(/予約はありません$/)).not.toBeInTheDocument();
  });

  test("422 以外の失敗はその文言を出す", async () => {
    const listBookings = vi.fn<HeadquartersApi["listBookings"]>(async () => ({
      ok: false,
      code: "forbidden",
      message: "権限がないためアクセスできません。",
    }));
    render(<BookingList api={{ listStudents: noStudents, listBookings }} lessonMenuId={MENU_ID} />);

    expect(await screen.findByRole("alert")).toHaveTextContent("権限がないためアクセスできません。");
  });

  test("絞っているメニューの名前を listLessonMenus で読んで出す", async () => {
    const listLessonMenus = vi.fn<HeadquartersApi["listLessonMenus"]>(async () => ({
      ok: true,
      data: { lesson_menus: [menu("aaaaaaaa-aaaa-4aaa-8aaa-000000000009", "サーブの添削"), menu(MENU_ID, "フォアハンドの基礎")] },
    }));
    render(<BookingLessonMenuFilter api={{ listLessonMenus }} lessonMenuId={MENU_ID} />);

    expect(screen.getByText("読み込み中…")).toBeInTheDocument();
    expect(listLessonMenus).toHaveBeenCalledWith({});
    expect(await screen.findByText("フォアハンドの基礎")).toBeInTheDocument();
    expect(screen.getByText(/^レッスンメニューで絞っています:/)).toBeInTheDocument();
  });

  test("メニューが一覧にない・読めなければ名前の代わりに「名前を表示できません」を出す", async () => {
    const missing = vi.fn<HeadquartersApi["listLessonMenus"]>(async () => ({
      ok: true,
      data: { lesson_menus: [menu("aaaaaaaa-aaaa-4aaa-8aaa-000000000009", "サーブの添削")] },
    }));
    const { unmount } = render(<BookingLessonMenuFilter api={{ listLessonMenus: missing }} lessonMenuId={MENU_ID} />);
    expect(await screen.findByText("（名前を表示できません）")).toBeInTheDocument();
    unmount();

    const failed = vi.fn<HeadquartersApi["listLessonMenus"]>(async () => ({
      ok: false,
      message: "サーバーに接続できません。",
    }));
    render(<BookingLessonMenuFilter api={{ listLessonMenus: failed }} lessonMenuId={MENU_ID} />);
    expect(await screen.findByText("（名前を表示できません）")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  test("メニューで絞った画面には「すべてのレッスンメニューの予約を見る」があり、ほかの絞り込みは残す", () => {
    const { unmount } = render(<BookingListHome token="mock.headquarters.abc" lessonMenuId={MENU_ID} />);
    expect(screen.getByRole("link", { name: "すべてのレッスンメニューの予約を見る" })).toHaveAttribute(
      "href",
      "/headquarters/bookings",
    );
    expect(screen.getByText(/^レッスンメニューで絞っています:/)).toBeInTheDocument();
    unmount();

    render(
      <BookingListHome token="mock.headquarters.abc" coachId={COACH_ID} studentId={STUDENT_ID} lessonMenuId={MENU_ID} />,
    );
    expect(screen.getByRole("link", { name: "すべてのレッスンメニューの予約を見る" })).toHaveAttribute(
      "href",
      `/headquarters/bookings?coach_id=${COACH_ID}&student_id=${STUDENT_ID}`,
    );
    expect(screen.getByRole("link", { name: "すべてのコーチの予約を見る" })).toHaveAttribute(
      "href",
      `/headquarters/bookings?student_id=${STUDENT_ID}&lesson_menu_id=${MENU_ID}`,
    );
    expect(screen.getByRole("link", { name: "すべての生徒の予約を見る" })).toHaveAttribute(
      "href",
      `/headquarters/bookings?coach_id=${COACH_ID}&lesson_menu_id=${MENU_ID}`,
    );
  });

  test("メニューで絞らない画面にはメニューの絞り込みの表示がない", () => {
    render(<BookingListHome token="mock.headquarters.abc" />);
    expect(screen.queryByRole("link", { name: "すべてのレッスンメニューの予約を見る" })).not.toBeInTheDocument();
    expect(screen.queryByText(/^レッスンメニューで絞っています:/)).not.toBeInTheDocument();
  });

  test("lessonMenuBookingListPath はメニューの ID をクエリに入れる", () => {
    expect(lessonMenuBookingListPath(MENU_ID)).toBe(`/headquarters/bookings?lesson_menu_id=${MENU_ID}`);
  });
});

describe("本部の予約（スポーツで絞る）", () => {
  const MENU_ID = "aaaaaaaa-aaaa-4aaa-8aaa-000000000001";
  const STUDENT_ID = "11111111-1111-4111-8111-000000000001";
  const COACH_ID = "22222222-2222-4222-8222-000000000001";

  test("選択肢は「すべて」と各スポーツで、既定は「すべて」（sport を付けない）", async () => {
    const listBookings = listOf(BOOKINGS);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findAllByRole("table");

    const select = screen.getByRole("combobox", { name: "スポーツ" });
    expect(select).toHaveValue("");
    expect(within(select).getAllByRole("option").map((option) => option.textContent)).toEqual([
      "すべて",
      "テニス",
      "ゴルフ",
      "野球",
      "サッカー",
      "バスケットボール",
      "水泳",
    ]);
    expect(listBookings.mock.calls[0]![0]).not.toHaveProperty("sport");
  });

  test("スポーツを選ぶと選んでいる期間で sport を付けて読み直し、「すべて」に戻すと外す", async () => {
    const listBookings = listOf(BOOKINGS);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・4 件");

    listBookings.mockResolvedValueOnce({
      ok: true,
      data: { from: "2026-10-26", to: "2026-11-01", bookings: [BOOKINGS[1]!] },
    });
    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "テニス");

    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01", sport: "tennis" });
    expect(await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・テニス 1 件")).toBeInTheDocument();

    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "すべて");
    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01" });
    expect(await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・4 件")).toBeInTheDocument();
  });

  test("スポーツを選んだまま期間を変えて「この期間で見る」でも sport を付ける", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "ゴルフ");
    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-27");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));

    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-10-27", sport: "golf" });
  });

  test("0 件なら「この期間に、そのスポーツの予約はありません」と出す", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "水泳");
    expect(await screen.findByText("この期間に、水泳の予約はありません")).toBeInTheDocument();
    expect(screen.getByText("2026年10月26日（月） 〜 2026年11月1日（日）・水泳 0 件")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  test("コーチ・生徒・レッスンメニュー・「体験予約だけ」と組み合わせると、すべてを付けて読む", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} coachId={COACH_ID} studentId={STUDENT_ID} lessonMenuId={MENU_ID} />);
    await screen.findByText("この期間に、このレッスンメニューの予約はありません");

    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "テニス");
    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      student_id: STUDENT_ID,
      trial: true,
      lesson_menu_id: MENU_ID,
      sport: "tennis",
    });
    expect(
      await screen.findByText("この期間に、このレッスンメニューの、テニスの体験予約はありません"),
    ).toBeInTheDocument();
    expect(screen.getByText("2026年10月26日（月） 〜 2026年11月1日（日）・テニス 体験予約 0 件")).toBeInTheDocument();

    // 「体験予約だけ」を切ってもスポーツの絞り込みは残る
    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      student_id: STUDENT_ID,
      lesson_menu_id: MENU_ID,
      sport: "tennis",
    });
  });

  test("スポーツを選んで読めなければその文言を出し、期間が正しくなければ送らずに理由を出す", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    listBookings.mockResolvedValueOnce({ ok: false, message: "通信できませんでした。" });
    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "野球");
    expect(await screen.findByRole("alert")).toHaveTextContent("通信できませんでした。");

    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-25");
    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "サッカー");
    expect(screen.getByText("終了日は開始日と同じか、それより後の日付にしてください。")).toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledTimes(2);
  });
});

describe("本部の予約（状態で絞る）", () => {
  const MENU_ID = "aaaaaaaa-aaaa-4aaa-8aaa-000000000001";
  const STUDENT_ID = "11111111-1111-4111-8111-000000000001";
  const COACH_ID = "22222222-2222-4222-8222-000000000001";
  const PENDING = BOOKINGS.filter((item) => item.booking.status === "pending");
  const status = () => screen.getByRole("combobox", { name: "状態" });

  test("選択肢は「すべて」「確定待ち」「確定済み」「キャンセル済み」で、既定は「すべて」（status を付けない）", async () => {
    const listBookings = listOf(BOOKINGS);
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findAllByRole("table");

    expect(within(status()).getAllByRole("option").map((option) => option.textContent)).toEqual([
      "すべて",
      "確定待ち",
      "確定済み",
      "キャンセル済み",
    ]);
    expect(screen.getByRole("option", { name: "すべて", selected: true })).toBeInTheDocument();
    expect(listBookings.mock.calls[0]![0]).not.toHaveProperty("status");
  });

  test("「確定待ち」を選ぶと選んでいる期間で status=[pending] を付けて読み直し、絞った件数を出す", async () => {
    const listBookings = listOf(BOOKINGS);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・4 件");

    listBookings.mockResolvedValueOnce({
      ok: true,
      data: { from: "2026-10-26", to: "2026-11-01", bookings: PENDING },
    });
    await user.selectOptions(status(), "確定待ち");

    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01", status: ["pending"] });
    expect(await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・確定待ち 2 件")).toBeInTheDocument();
    expect(bodyRows("2026年10月26日（月） の予約").map((row) => cellsOf(row)[1])).toEqual([
      "確定待ち開始まで 24 時間以内",
    ]);
  });

  test("「確定済み」「キャンセル済み」を選ぶと、それぞれ status=[confirmed]・[cancelled] を付ける", async () => {
    const listBookings = listOf(BOOKINGS);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findAllByRole("table");

    await user.selectOptions(status(), "確定済み");
    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01", status: ["confirmed"] });
    await screen.findAllByRole("table");

    await user.selectOptions(status(), "キャンセル済み");
    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01", status: ["cancelled"] });
  });

  test("「すべて」に戻すと status を付けずに読み直す", async () => {
    const listBookings = listOf(BOOKINGS);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findAllByRole("table");

    await user.selectOptions(status(), "確定待ち");
    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01", status: ["pending"] });
    await screen.findAllByRole("table");

    await user.selectOptions(status(), "すべて");
    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01" });
    expect(listBookings.mock.lastCall![0]).not.toHaveProperty("status");
    expect(await screen.findByText("2026年10月26日（月） 〜 2026年11月1日（日）・4 件")).toBeInTheDocument();
  });

  test("状態を選んだまま期間を変えて「この期間で見る」でも status を付ける", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    await user.selectOptions(status(), "確定待ち");
    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-27");
    await user.click(screen.getByRole("button", { name: "この期間で見る" }));

    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-10-27", status: ["pending"] });
    expect(status()).toHaveValue("pending");
  });

  test("0 件なら「この期間に、確定待ちの予約はありません」と出し、件数の行にも状態を入れる", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findByText("この期間の予約はありません");

    await user.selectOptions(status(), "確定待ち");
    expect(await screen.findByText("この期間に、確定待ちの予約はありません")).toBeInTheDocument();
    expect(screen.getByText("2026年10月26日（月） 〜 2026年11月1日（日）・確定待ち 0 件")).toBeInTheDocument();
    expect(screen.queryByText("この期間の予約はありません")).not.toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  test("コーチ・レッスンメニューの絞り込みと重ねると、すべてを付けて読む", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} coachId={COACH_ID} lessonMenuId={MENU_ID} />);
    await screen.findByText("この期間に、このレッスンメニューの予約はありません");

    await user.selectOptions(status(), "確定待ち");
    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      lesson_menu_id: MENU_ID,
      status: ["pending"],
    });
  });

  test("生徒（URL）・「体験予約だけ」・スポーツと重ねると、すべてを付けて読み、1 つ外しても状態は残る", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} coachId={COACH_ID} studentId={STUDENT_ID} />);
    await screen.findByText(/0 件/);

    await user.selectOptions(status(), "確定待ち");
    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "テニス");
    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      student_id: STUDENT_ID,
      trial: true,
      sport: "tennis",
      status: ["pending"],
    });
    expect(screen.getByText("2026年10月26日（月） 〜 2026年11月1日（日）・テニス 体験予約 確定待ち 0 件")).toBeInTheDocument();

    // 体験予約だけ・スポーツを外しても状態は残る
    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "すべて");
    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      student_id: STUDENT_ID,
      status: ["pending"],
    });

    // 状態を「すべて」に戻しても、ほかの絞り込みは残る
    await user.selectOptions(status(), "すべて");
    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      coach_id: COACH_ID,
      student_id: STUDENT_ID,
    });
  });

  test("一覧の「生徒」で選ぶときも状態を付け、生徒の絞り込みを外しても状態は残る", async () => {
    const listStudents = vi.fn<HeadquartersApi["listStudents"]>(async () => ({
      ok: true,
      data: {
        students: [
          { student_id: STUDENT_ID, display_name: "山田 花子", registered_at: "2026-10-02T00:00:00Z" },
        ] as unknown as Schemas["Student"][],
      },
    }));
    const listBookings = listOf(BOOKINGS);
    const user = userEvent.setup();
    render(<BookingList api={{ listBookings, listStudents }} />);
    await screen.findAllByRole("table");

    await user.selectOptions(status(), "確定待ち");
    await user.type(screen.getByLabelText("生徒の名前"), "山田");
    await user.click(within(await screen.findByRole("list", { name: "生徒の候補" })).getAllByRole("button")[0]!);
    expect(listBookings).toHaveBeenLastCalledWith({
      from: "2026-10-26",
      to: "2026-11-01",
      student_id: STUDENT_ID,
      status: ["pending"],
    });

    await user.click(await screen.findByRole("button", { name: "生徒の絞り込みを外す" }));
    expect(listBookings).toHaveBeenLastCalledWith({ from: "2026-10-26", to: "2026-11-01", status: ["pending"] });
    expect(status()).toHaveValue("pending");
  });

  test("レッスンメニュー・スポーツ・体験予約と重なる 0 件の文言にも状態を入れる", async () => {
    const listBookings = listOf([]);
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} lessonMenuId={MENU_ID} />);
    await screen.findByText("この期間に、このレッスンメニューの予約はありません");

    await user.click(screen.getByRole("checkbox", { name: "体験予約だけ" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "スポーツ" }), "テニス");
    await user.selectOptions(status(), "確定待ち");
    expect(
      await screen.findByText("この期間に、このレッスンメニューの、テニスの、確定待ちの体験予約はありません"),
    ).toBeInTheDocument();
  });

  test("読み込み中は「読み込み中…」を出し、読めなければその文言を出し、期間が正しくなければ送らずに理由を出す", async () => {
    let resolvePending: (value: Awaited<ReturnType<HeadquartersApi["listBookings"]>>) => void = () => {};
    const listBookings = vi
      .fn<HeadquartersApi["listBookings"]>()
      .mockResolvedValueOnce({ ok: true, data: { from: "2026-10-26", to: "2026-11-01", bookings: BOOKINGS } })
      .mockImplementationOnce(() => new Promise((resolve) => (resolvePending = resolve)));
    const user = userEvent.setup();
    render(<BookingList api={{ listStudents: noStudents, listBookings }} />);
    await screen.findAllByRole("table");

    await user.selectOptions(status(), "確定待ち");
    expect(screen.getByText("読み込み中…")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    resolvePending({ ok: true, data: { from: "2026-10-26", to: "2026-11-01", bookings: PENDING } });
    await screen.findAllByRole("table");

    listBookings.mockResolvedValueOnce({ ok: false, message: "通信できませんでした。" });
    await user.selectOptions(status(), "確定済み");
    expect(await screen.findByRole("alert")).toHaveTextContent("通信できませんでした。");

    await user.clear(screen.getByLabelText("終了日"));
    await user.type(screen.getByLabelText("終了日"), "2026-10-25");
    await user.selectOptions(status(), "キャンセル済み");
    expect(screen.getByText("終了日は開始日と同じか、それより後の日付にしてください。")).toBeInTheDocument();
    expect(listBookings).toHaveBeenCalledTimes(3);
  });
});
