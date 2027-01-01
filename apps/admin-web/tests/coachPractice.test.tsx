import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { LiveSessionPanel } from "@/components/coach/LiveSessionPanel";

import { fakeLocalMedia } from "./localMediaFake";
import { EMPTY_LESSON_STATS } from "./lessonStatsFixtures";
import { noNotifications } from "./notificationFixtures";

// 「通話への参加」の予約の行の下の「次までの練習」の段と入力（tk-150 / t-758。設計 t-746 第 2 版の S1・S2）。
// 入力はこのファイルの固定の値だけ（K-0186）。LiveSessionPanel を listMyCoachBookings / saveMyCoachBookingPractice の作り物で描く。
// 日付は正午 UTC の固定の値にして、どのタイムゾーンでも同じ「M/D（曜）」になるようにする。
// 確かめていない範囲（K-0190）: phone 幅で表を横に動かしても段・入力が左に留まって見えている幅に収まること（sticky・幅）、
// 2 行での省略（line-clamp）の見た目、焦点の戻りの体感は jsdom では確かめられない。キャプチャ（screens.ts）で見る。
// 期待する API クライアント: saveMyCoachBookingPractice(bookingId, { body }) => Result<BookingPractice>。

const { coachApiMock } = vi.hoisted(() => ({ coachApiMock: vi.fn() }));
vi.mock("@/api/coach", () => ({ coachApi: coachApiMock }));

type Practice = Schemas["BookingPractice"];
type Saved = Awaited<ReturnType<CoachApi["saveMyCoachBookingPractice"]>>;

const COACH_ID = "22222222-2222-4222-8222-222222222222";
const HOUR = 60 * 60 * 1000;
const PREV_START = "2026-10-28T12:00:00Z"; // 10/28（水）
const DONE_AT = "2026-10-30T12:00:00Z"; // 10/30（金）
const PRACTICE_BODY = "壁打ちでフォアを 50 球";

function practice(body: string, doneAt: string | null = null): Practice {
  return { body, updated_at: "2026-10-28T13:00:00Z", done_at: doneAt };
}

type Opts = {
  status?: Schemas["BookingStatus"];
  /** 開始時刻からの時間差（時間）。負なら開始後 */
  editable?: "at-start" | "none" | "null";
  practice?: Practice;
  previous?: { bookingId: string; practice: Practice };
};

/** 生徒 student の n 番目の予約。startsInHours が負なら開始後（終了は開始の 30 分後）。 */
function booking(n: number, student: number, name: string, startsInHours: number, opts: Opts = {}): Schemas["CoachBooking"] {
  const id = `a0000000-0000-4000-8000-0000000000${String(n).padStart(2, "0")}`;
  const starts = new Date(Date.now() + startsInHours * HOUR);
  const ends = new Date(starts.getTime() + 0.5 * HOUR);
  const editable = opts.editable ?? (opts.status === "cancelled" ? "null" : "at-start");
  return {
    booking: {
      booking_id: id,
      slot_id: `1${id.slice(1)}`,
      student_id: `33333333-3333-4333-8333-3333333333${String(student).padStart(2, "0")}`,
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
    ...(opts.practice ? { practice: opts.practice } : {}),
    ...(editable === "at-start" ? { practice_editable_from: starts.toISOString() } : editable === "null" ? { practice_editable_from: null } : {}),
    ...(opts.previous
      ? { previous_practice: { booking_id: opts.previous.bookingId, starts_at: PREV_START, practice: opts.previous.practice } }
      : {}),
  };
}

const idOf = (b: Schemas["CoachBooking"]) => b.booking.booking_id;

// 生徒 1: 通話後の行（-0.1h = 6 分前に開始・まだ「これから」に残る）と、その次の回（開始前）
const AFTER_CALL = booking(1, 1, "鈴木 一郎", -0.1, { practice: practice("前の本文", DONE_AT) });
const NEXT_OF_1 = booking(2, 1, "鈴木 一郎", 72, { previous: { bookingId: idOf(AFTER_CALL), practice: practice("前の本文", DONE_AT) } });
// 生徒 2: 練習が無い通話後の行
const AFTER_CALL_EMPTY = booking(3, 2, "佐藤 花子", -0.1);
// 生徒 3: 開始前・前回あり（まだ）
const UPCOMING_NOT_DONE = booking(4, 3, "高橋 次郎", 96, { previous: { bookingId: "a0000000-0000-4000-8000-0000000000f4", practice: practice(PRACTICE_BODY) } });
// 生徒 4: 開始前・前回なし
const UPCOMING_PLAIN = booking(5, 4, "田中 三郎", 120);
const CANCELLED_UPCOMING = booking(6, 5, "渡辺 五郎", 144, { status: "cancelled" });
const PAST_DONE = booking(7, 6, "伊藤 四郎", -48, { practice: practice("終わった回の練習") });
const PAST_EMPTY = booking(8, 7, "山本 六郎", -72);
const PAST_CANCELLED = booking(9, 8, "中村 七郎", -96, { status: "cancelled", editable: "null" });

function mockApi(
  bookings: Schemas["CoachBooking"][],
  save?: (bookingId: string, body: { body: string }) => Promise<Saved> | Saved,
) {
  const api = {
    listMyNotifications: noNotifications(),
    getMyLessonStats: vi.fn<CoachApi["getMyLessonStats"]>(async () => ({ ok: true, data: EMPTY_LESSON_STATS })),
    listMyCoachVideos: vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({ ok: true, data: { videos: [] } })),
    listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({ ok: true, data: { threads: [] } })),
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({ ok: true, data: { bookings } })),
    startLiveLessonSession: vi.fn<CoachApi["startLiveLessonSession"]>(),
    endLiveLessonSession: vi.fn<CoachApi["endLiveLessonSession"]>(),
    saveMyCoachBookingPractice: vi.fn<CoachApi["saveMyCoachBookingPractice"]>(
      async (bookingId: string, body: { body: string }) =>
        save
          ? await save(bookingId, body)
          : { ok: true, data: { body: body.body.trim(), updated_at: "2026-11-01T01:00:00Z", done_at: null } },
    ),
  } as unknown as CoachApi;
  coachApiMock.mockReturnValue(api);
  return api;
}

beforeEach(() => coachApiMock.mockReset());

async function open(bookings: Schemas["CoachBooking"][], save?: Parameters<typeof mockApi>[1]) {
  const api = mockApi(bookings, save);
  const user = userEvent.setup();
  render(<LiveSessionPanel api={api} media={fakeLocalMedia().media} />);
  await screen.findByRole("table", { name: "これからの予約" });
  return { api, user };
}

const table = (name: string) => screen.getByRole("table", { name, hidden: true });
const rowOf = (name: string, student: RegExp) => within(table(name)).getByRole("row", { name: student, hidden: true });
/** 予約の行 → やりたいことの段 → 練習の段。練習の段が無い（次が別の行・段）なら null */
function practiceRowAfter(row: HTMLElement | undefined): HTMLElement | null {
  const goal = row?.nextElementSibling as HTMLElement | null;
  const next = goal?.nextElementSibling as HTMLElement | null;
  return next && next.textContent?.includes("次までの練習") ? next : null;
}
const practiceOf = (name: string, student: RegExp) => practiceRowAfter(rowOf(name, student))!;

describe("書ける行（開始後・キャンセル済みでない）の練習の段", () => {
  test("通話後の行の下に「次までの練習: 」と本文・「練習を直す」・やったのタグが、全部の列にまたがる 1 行で出る", async () => {
    await open([AFTER_CALL, NEXT_OF_1]);
    // 同じ生徒の通話後の行と次の回の行が並ぶので、先頭の行（見出しの次 = 開始後）を取る
    const first = practiceRowAfter(within(table("これからの予約")).getAllByRole("row", { hidden: true })[1])!;
    expect(first).not.toBeNull();
    expect(first).toHaveTextContent("次までの練習:");
    expect(first).toHaveTextContent("前の本文");
    expect(within(first).getByRole("button", { name: "練習を直す" })).toBeInTheDocument();
    expect(first).toHaveTextContent("やった 10/30（金）");
    const columns = within(table("これからの予約")).getAllByRole("columnheader").length;
    expect(first.querySelector("td")).toHaveAttribute("colspan", String(columns));
  });

  test("練習が無い書ける行は「次までの練習: 」「—」「練習を残す」だけで、促し・警告・タグは出ない", async () => {
    await open([AFTER_CALL_EMPTY]);
    const p = practiceOf("これからの予約", /佐藤 花子/);
    expect(p).toHaveTextContent("次までの練習:");
    expect(p).toHaveTextContent("—");
    expect(within(p).getByRole("button", { name: "練習を残す" })).toBeInTheDocument();
    expect(within(p.closest("table")!).queryByRole("alert")).not.toBeInTheDocument();
    expect(p).not.toHaveTextContent(/まだ|やった|してください|忘れ|未記入|必要|おすすめ/);
    expect(within(p).getAllByRole("button")).toHaveLength(1);
  });

  test("終わった予約の表でも、キャンセル済みでない行には段が出て、操作が出る", async () => {
    await open([AFTER_CALL_EMPTY, PAST_DONE, PAST_EMPTY]);
    const done = practiceOf("終わった予約", /伊藤 四郎/);
    expect(done).toHaveTextContent("終わった回の練習");
    expect(within(done).getByRole("button", { name: "練習を直す" })).toBeInTheDocument();
    const empty = practiceOf("終わった予約", /山本 六郎/);
    expect(empty).toHaveTextContent("—");
    expect(within(empty).getByRole("button", { name: "練習を残す" })).toBeInTheDocument();
  });

  test("段は「やりたいこと」の段の直後に置く（予約の行 → やりたいこと → 次までの練習の順）", async () => {
    await open([AFTER_CALL_EMPTY]);
    const row = rowOf("これからの予約", /佐藤 花子/);
    expect(row.nextElementSibling).toHaveTextContent("やりたいこと:");
    expect(row.nextElementSibling!.nextElementSibling).toHaveTextContent("次までの練習:");
  });
});

describe("書けない行には「練習を残す」「練習を直す」が出ない（D5）", () => {
  test("開始前の行（practice_editable_from が開始時刻のまま・今より先）には、操作が出ない", async () => {
    await open([UPCOMING_PLAIN, UPCOMING_NOT_DONE]);
    expect(screen.queryByRole("button", { name: /練習を残す|練習を直す/, hidden: true })).not.toBeInTheDocument();
  });

  test("キャンセル済みの行（practice_editable_from が null）には、段も操作も出ない", async () => {
    await open([CANCELLED_UPCOMING, UPCOMING_PLAIN, PAST_CANCELLED]);
    expect(practiceRowAfter(rowOf("これからの予約", /渡辺 五郎/))).toBeNull();
    expect(practiceRowAfter(rowOf("終わった予約", /中村 七郎/))).toBeNull();
    expect(screen.queryByRole("button", { name: /練習を残す|練習を直す/, hidden: true })).not.toBeInTheDocument();
  });

  test("キャンセル済みは、練習や前回の練習が付いて届いても本文を出さない", async () => {
    const odd = booking(10, 9, "小林 八郎", 48, {
      status: "cancelled",
      practice: practice("出てはいけない文"),
      previous: { bookingId: "a0000000-0000-4000-8000-0000000000f9", practice: practice("出てはいけない前回の文") },
    });
    await open([odd, UPCOMING_PLAIN]);
    expect(screen.queryByText(/出てはいけない/, { ignore: "" })).not.toBeInTheDocument();
    expect(practiceRowAfter(rowOf("これからの予約", /小林 八郎/))).toBeNull();
  });

  test("開始後でも practice_editable_from が無い応答（項目なし）では「練習を残す」が出ない", async () => {
    const noField = booking(11, 10, "加藤 九郎", -0.1, { editable: "none" });
    await open([noField]);
    expect(screen.queryByRole("button", { name: /練習を残す|練習を直す/, hidden: true })).not.toBeInTheDocument();
  });

  test("開始後でも practice_editable_from が null なら「練習を残す」が出ない（サーバーの決めを数え直さない）", async () => {
    const nullField = booking(12, 11, "吉田 十郎", -0.1, { editable: "null" });
    await open([nullField]);
    expect(screen.queryByRole("button", { name: /練習を残す|練習を直す/, hidden: true })).not.toBeInTheDocument();
  });

  test("practice_editable_from が今より先の時刻なら、開始後の行でも出ない。境目を過ぎれば出る", async () => {
    const future = booking(13, 12, "山口 十一郎", -0.1, { editable: "none" });
    future.practice_editable_from = new Date(Date.now() + 2 * HOUR).toISOString();
    await open([future]);
    expect(screen.queryByRole("button", { name: /練習を残す|練習を直す/, hidden: true })).not.toBeInTheDocument();
  });
});

describe("練習の項目が無い古い応答（D7）", () => {
  test("3 項目とも無い応答でも、表・やりたいことの段が今までどおり描け、練習の段は出ない", async () => {
    const legacy = booking(14, 13, "松本 十二郎", 48, { editable: "none" });
    const legacyPast = booking(15, 14, "井上 十三郎", -48, { editable: "none" });
    expect(legacy).not.toHaveProperty("practice");
    expect(legacy).not.toHaveProperty("practice_editable_from");
    expect(legacy).not.toHaveProperty("previous_practice");
    await open([legacy, legacyPast]);
    const headers = within(table("これからの予約")).getAllByRole("columnheader").map((h) => h.textContent);
    expect(headers).toEqual(["日時", "生徒", "メニュー", "状態", "操作", "メモ"]);
    const row = rowOf("これからの予約", /松本 十二郎/);
    expect(row.nextElementSibling).toHaveTextContent("やりたいこと:");
    expect(practiceRowAfter(row)).toBeNull();
    expect(practiceRowAfter(rowOf("終わった予約", /井上 十三郎/))).toBeNull();
    // 行の数 = 見出し 1 + 予約 1 + やりたいこと 1
    expect(within(table("これからの予約")).getAllByRole("row", { hidden: true })).toHaveLength(3);
  });
});

describe("開始前の行の前回の練習（D3）", () => {
  test("「次までの練習: 」「（10/28（水）のレッスンから）」と本文、まだのタグが出て、操作のボタンは無い", async () => {
    await open([UPCOMING_NOT_DONE]);
    const p = practiceOf("これからの予約", /高橋 次郎/);
    expect(p).toHaveTextContent("次までの練習:");
    expect(p).toHaveTextContent("（10/28（水）のレッスンから）");
    expect(p).toHaveTextContent(PRACTICE_BODY);
    expect(p).toHaveTextContent("まだ");
    expect(p).not.toHaveTextContent("やった");
    expect(within(p).queryByRole("button", { name: /練習を残す|練習を直す/ })).not.toBeInTheDocument();
  });

  test("done_at があれば「やった 10/30（金）」が出て、「まだ」は出ない", async () => {
    await open([AFTER_CALL, NEXT_OF_1]);
    const rows = within(table("これからの予約")).getAllByRole("row", { hidden: true });
    // 行: 見出し, 通話後の行, やりたいこと, 練習, 次の回の行, やりたいこと, 練習
    const next = practiceRowAfter(rows[4])!;
    expect(next).toHaveTextContent("（10/28（水）のレッスンから）");
    expect(next).toHaveTextContent("前の本文");
    expect(next).toHaveTextContent("やった 10/30（金）");
    expect(next).not.toHaveTextContent("まだ");
    expect(within(next).queryByRole("button", { name: /練習を残す|練習を直す/ })).not.toBeInTheDocument();
  });

  test("前回の練習が無い開始前の行には段が出ない（アプリで前回を探さない）", async () => {
    await open([UPCOMING_PLAIN, AFTER_CALL_EMPTY]);
    expect(practiceRowAfter(rowOf("これからの予約", /田中 三郎/))).toBeNull();
  });
});

describe("入力（S2）", () => {
  const field = () => screen.getByRole("textbox", { name: /次までの練習（.*さん/ });
  const keep = () => screen.getByRole("button", { name: "残す" });
  const cancel = () => screen.getByRole("button", { name: "やめる" });

  async function openForm(save?: Parameters<typeof mockApi>[1], target = AFTER_CALL_EMPTY, who = /佐藤 花子/) {
    const ctx = await open([target], save);
    await ctx.user.click(within(practiceOf("これからの予約", who)).getByRole("button", { name: /練習を残す|練習を直す/ }));
    return ctx;
  }

  test("開くと、見出しのラベル（生徒名・日付入り）・helper・文字数「0 / 300」と「残す」「やめる」が出て、「残す」は無効", async () => {
    await openForm();
    expect(field()).toHaveAttribute("rows", "4");
    // 設計 S2 の見えるラベル「次までの練習（山田 花子さん・10/28（水））」（日付は曜日つき）
    expect(field()).toHaveAccessibleName(/^次までの練習（佐藤 花子さん・\d+\/\d+（[日月火水木金土]））/);
    expect(screen.getByText("生徒は自分の予約で読めます。300 文字まで")).toBeInTheDocument();
    expect(screen.getByText("0 / 300")).toBeInTheDocument();
    expect(keep()).toBeDisabled();
    expect(cancel()).toBeEnabled();
  });

  test("直すときは、今の本文を入れた状態で開く", async () => {
    await openForm(undefined, AFTER_CALL, /鈴木 一郎/);
    expect(field()).toHaveValue("前の本文");
    expect(keep()).toBeEnabled();
  });

  test("空・空白だけ・改行だけでは「残す」が無効で、誤りの文も出ない", async () => {
    const { api } = await openForm();
    for (const text of ["", "   ", "\n\n", " \n 　 "]) {
      fireEvent.change(field(), { target: { value: text } });
      expect(keep()).toBeDisabled();
      expect(screen.queryByText(/300 文字を超えています/)).not.toBeInTheDocument();
    }
    expect(api.saveMyCoachBookingPractice).not.toHaveBeenCalled();
  });

  test("300 文字ちょうどは残せる。301 字目で誤りの文（超えた分）と「残す」無効・文字数が変わり、入れた文は切り捨てない", async () => {
    await openForm();
    fireEvent.change(field(), { target: { value: "あ".repeat(300) } });
    expect(screen.getByText("300 / 300")).toBeInTheDocument();
    expect(keep()).toBeEnabled();
    expect(screen.queryByText(/300 文字を超えています/)).not.toBeInTheDocument();

    fireEvent.change(field(), { target: { value: "あ".repeat(312) } });
    expect(screen.getByText("300 文字を超えています。あと 12 文字減らすと残せます。")).toBeInTheDocument();
    expect(screen.getByText("312 / 300")).toBeInTheDocument();
    expect(field()).toHaveAttribute("aria-invalid", "true");
    expect(field()).toHaveValue("あ".repeat(312)); // 貼り付けた文も全部残す
    expect(keep()).toBeDisabled();

    fireEvent.change(field(), { target: { value: "あ".repeat(300) } }); // 戻したらすぐ通常
    expect(screen.queryByText(/300 文字を超えています/)).not.toBeInTheDocument();
    expect(keep()).toBeEnabled();
  });

  test("文字数は絵文字を 1 字と数える（コードポイント）", async () => {
    await openForm();
    fireEvent.change(field(), { target: { value: "😀".repeat(300) } });
    expect(screen.getByText("300 / 300")).toBeInTheDocument();
    expect(keep()).toBeEnabled();
  });

  test("「残す」で saveMyCoachBookingPractice(予約の ID, { body }) を 1 回呼び、成功で入力を閉じて段に本文と「まだ」、「練習を残しました」が出る", async () => {
    const { api, user } = await openForm();
    fireEvent.change(field(), { target: { value: PRACTICE_BODY } });
    await user.click(keep());
    await waitFor(() => expect(api.saveMyCoachBookingPractice).toHaveBeenCalledTimes(1));
    expect(api.saveMyCoachBookingPractice).toHaveBeenCalledWith(idOf(AFTER_CALL_EMPTY), { body: PRACTICE_BODY });
    expect(await screen.findByText("練習を残しました")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /次までの練習（/ })).not.toBeInTheDocument();
    const p = practiceOf("これからの予約", /佐藤 花子/);
    expect(p).toHaveTextContent(PRACTICE_BODY);
    expect(p).toHaveTextContent("まだ");
    expect(within(p).getByRole("button", { name: "練習を直す" })).toBeInTheDocument();
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(1); // 読み直さない
  });

  test("直したときは「練習を直しました」。やったの記録（タグ）は残る", async () => {
    const { user } = await openForm(
      (_id, body) => ({ ok: true, data: { body: body.body, updated_at: "2026-11-01T01:00:00Z", done_at: DONE_AT } }),
      AFTER_CALL,
      /鈴木 一郎/,
    );
    fireEvent.change(field(), { target: { value: "直した本文" } });
    await user.click(keep());
    expect(await screen.findByText("練習を直しました")).toBeInTheDocument();
    const p = practiceOf("これからの予約", /鈴木 一郎/);
    expect(p).toHaveTextContent("直した本文");
    expect(p).toHaveTextContent("やった 10/30（金）");
  });

  test("送信中は「残す」も「やめる」も無効で、入力欄は読むだけ。二重に押しても呼ぶのは 1 回", async () => {
    let finish!: (r: Saved) => void;
    const pending = new Promise<Saved>((resolve) => (finish = resolve));
    const { api, user } = await openForm(() => pending);
    fireEvent.change(field(), { target: { value: PRACTICE_BODY } });
    await user.click(keep());
    await waitFor(() => expect(keep()).toBeDisabled());
    expect(cancel()).toBeDisabled();
    expect(field()).toHaveAttribute("readonly");
    await user.click(keep());
    await user.click(cancel());
    expect(api.saveMyCoachBookingPractice).toHaveBeenCalledTimes(1);
    expect(field()).toBeInTheDocument();
    finish({ ok: true, data: practice(PRACTICE_BODY) });
    expect(await screen.findByText("練習を残しました")).toBeInTheDocument();
  });

  test("失敗では入れた文が残り、「練習を残せませんでした。…」が alert で出て、「残す」「やめる」が元に戻る", async () => {
    const { user } = await openForm(() => ({ ok: false, message: "サーバーに接続できません。" }));
    fireEvent.change(field(), { target: { value: PRACTICE_BODY } });
    await user.click(keep());
    expect(await screen.findByRole("alert")).toHaveTextContent("練習を残せませんでした。もう一度「残す」を押してください。");
    expect(field()).toHaveValue(PRACTICE_BODY);
    expect(field()).not.toHaveAttribute("readonly");
    expect(keep()).toBeEnabled();
    expect(cancel()).toBeEnabled();
    expect(screen.queryByText("練習を残しました")).not.toBeInTheDocument();
    // 段は変わらない。入力は段の中で開いたまま（設計 S2: 入力はラベルの行の代わりに開く）で、練習は付いていない。
    // やめると、元の「—」と「練習を残す」に戻る
    const p = practiceRowAfter(rowOf("これからの予約", /佐藤 花子/))!;
    expect(within(p).getByRole("textbox", { name: /次までの練習（/ })).toBeInTheDocument();
    expect(p).not.toHaveTextContent(/まだ|やった/);
    await user.click(cancel());
    const after = practiceRowAfter(rowOf("これからの予約", /佐藤 花子/))!;
    expect(after).toHaveTextContent("—");
    expect(within(after).getByRole("button", { name: "練習を残す" })).toBeInTheDocument();
  });

  test("「やめる」は確かめずに閉じ、書きかけは捨てる。残してある本文は変わらず、API も呼ばない", async () => {
    const { api, user } = await openForm(undefined, AFTER_CALL, /鈴木 一郎/);
    fireEvent.change(field(), { target: { value: "書きかけ" } });
    await user.click(cancel());
    expect(screen.queryByRole("textbox", { name: /次までの練習（/ })).not.toBeInTheDocument();
    const p = practiceOf("これからの予約", /鈴木 一郎/);
    expect(p).toHaveTextContent("前の本文");
    expect(p).not.toHaveTextContent("書きかけ");
    expect(api.saveMyCoachBookingPractice).not.toHaveBeenCalled();
    // 開き直すと、書きかけではなく残してある本文
    await user.click(within(p).getByRole("button", { name: "練習を直す" }));
    expect(field()).toHaveValue("前の本文");
  });

  test("開ける入力は同時に 1 つだけ。別の行で開くと前の入力は閉じる", async () => {
    const { user } = await open([AFTER_CALL_EMPTY, PAST_EMPTY]);
    await user.click(within(practiceOf("これからの予約", /佐藤 花子/)).getByRole("button", { name: "練習を残す" }));
    expect(screen.getAllByRole("textbox", { name: /次までの練習（/ })).toHaveLength(1);
    const details = screen.getByText(/終わった予約（/);
    await user.click(details);
    await user.click(within(practiceOf("終わった予約", /山本 六郎/)).getByRole("button", { name: "練習を残す" }));
    const boxes = screen.getAllByRole("textbox", { name: /次までの練習（/ });
    expect(boxes).toHaveLength(1);
    expect(boxes[0]).toHaveAccessibleName(/山本 六郎さん/);
  });
});

describe("保存のあと、次の回の行の前回の練習も同じ画面で新しくなる（D9）", () => {
  test("通話後の行で練習を直すと、次の回の行の「前回の練習」も新しい本文になり、一覧を読み直さない", async () => {
    const { api, user } = await open([AFTER_CALL, NEXT_OF_1], (_id, body) => ({
      ok: true,
      data: { body: body.body, updated_at: "2026-11-01T01:00:00Z", done_at: DONE_AT },
    }));
    const rows = () => within(table("これからの予約")).getAllByRole("row", { hidden: true });
    expect(practiceRowAfter(rows()[4])).toHaveTextContent("前の本文"); // 次の回の行（前回の練習）

    await user.click(within(practiceRowAfter(rows()[1])!).getByRole("button", { name: "練習を直す" }));
    const box = screen.getByRole("textbox", { name: /次までの練習（/ });
    fireEvent.change(box, { target: { value: "新しい本文" } });
    await user.click(screen.getByRole("button", { name: "残す" }));
    await screen.findByText("練習を直しました");

    expect(api.saveMyCoachBookingPractice).toHaveBeenCalledWith(idOf(AFTER_CALL), { body: "新しい本文" });
    const own = practiceRowAfter(rows()[1])!;
    const next = practiceRowAfter(rows()[4])!;
    expect(own).toHaveTextContent("新しい本文");
    expect(next).toHaveTextContent("（10/28（水）のレッスンから）");
    expect(next).toHaveTextContent("新しい本文");
    expect(next).not.toHaveTextContent("前の本文");
    expect(next).toHaveTextContent("やった 10/30（金）");
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(1); // 2 回目を呼ばない
  });

  test("ほかの生徒の行の練習・前回の練習は変わらない", async () => {
    const { user } = await open([AFTER_CALL, NEXT_OF_1, UPCOMING_NOT_DONE]);
    const rows = () => within(table("これからの予約")).getAllByRole("row", { hidden: true });
    await user.click(within(practiceRowAfter(rows()[1])!).getByRole("button", { name: "練習を直す" }));
    fireEvent.change(screen.getByRole("textbox", { name: /次までの練習（/ }), { target: { value: "新しい本文" } });
    await user.click(screen.getByRole("button", { name: "残す" }));
    await screen.findByText("練習を直しました");
    const other = practiceOf("これからの予約", /高橋 次郎/);
    expect(other).toHaveTextContent(PRACTICE_BODY);
    expect(other).toHaveTextContent("まだ");
  });
});

describe("守る: 表と「やりたいこと」の段は今までどおり（coach-reads-lesson-goal-before-lesson）", () => {
  test("見出しの列は今までどおり。練習の段は列を足さず、やりたいことの段は予約の行の直後のまま", async () => {
    await open([AFTER_CALL_EMPTY, UPCOMING_NOT_DONE, PAST_DONE]);
    const headers = within(table("これからの予約")).getAllByRole("columnheader").map((h) => h.textContent);
    expect(headers).toEqual(["日時", "生徒", "メニュー", "状態", "操作", "メモ"]);
    const past = within(table("終わった予約")).getAllByRole("columnheader", { hidden: true }).map((h) => h.textContent);
    expect(past).toEqual(["日時", "生徒", "メニュー", "状態", "メモ"]);
    for (const [name, who] of [["これからの予約", /佐藤 花子/], ["これからの予約", /高橋 次郎/], ["終わった予約", /伊藤 四郎/]] as const) {
      expect(rowOf(name, who).nextElementSibling).toHaveTextContent("やりたいこと:");
    }
  });

  test("練習の段の colSpan は表ごとの列の数（これから 6・終わった 5）", async () => {
    await open([AFTER_CALL_EMPTY, PAST_DONE]);
    expect(practiceOf("これからの予約", /佐藤 花子/).querySelector("td")).toHaveAttribute("colspan", "6");
    expect(practiceOf("終わった予約", /伊藤 四郎/).querySelector("td")).toHaveAttribute("colspan", "5");
  });

  test("行の数: 書ける行・前回ありの行は 3 行 1 組、前回なしの開始前の行・キャンセル済みは練習の段を足さない", async () => {
    await open([AFTER_CALL_EMPTY, UPCOMING_NOT_DONE, UPCOMING_PLAIN, CANCELLED_UPCOMING]);
    // 見出し 1 + 書ける行 3 + 前回ありの開始前 3 + 前回なしの開始前 2（行とやりたいこと）+ キャンセル済み 1
    expect(within(table("これからの予約")).getAllByRole("row", { hidden: true })).toHaveLength(1 + 3 + 3 + 2 + 1);
  });
});
