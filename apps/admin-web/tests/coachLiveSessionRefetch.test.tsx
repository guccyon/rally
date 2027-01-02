import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import type { CoachApi } from "@/api/coach";
import type { Schemas } from "@/api/client";
import { LiveSessionPanel } from "@/components/coach/LiveSessionPanel";

import { booking, lateness } from "./latenessFixtures";
import { fakeLocalMedia } from "./localMediaFake";

// 「通話への参加」を開いたままの 1 分ごとの取り直し（tk-156 / t-824。設計書 §6。D4a・D4b）。
// 一覧表示中（入室前チェックも通話も無い）だけ 60 秒ごとに listMyCoachBookings を呼び直し、成功したら一覧と時計のずれを置き換える。
// 裏の取り直しなので、読み込み中の表示にしない・失敗は何も変えない・練習の入力と結果の 1 行には触らない・保存・入室より古い結果は捨てる。
// 時計は全部の時計を作り物にして、60 秒を進める（setInterval でも setTimeout でも数えられる）。押す操作は fireEvent（userEvent の待ちは作り物の setTimeout では進まない）。
// 確かめていない範囲（K-0190）: 実機の表示・実際の通信の遅れ・ブラウザのタブが裏に回ったときの時計の間引きは確かめていない。
// 実装が入るまでは、取り直しが呼ばれないために落ちる（書き誤りではない）。

const MINUTE = 60_000;
const POLL = MINUTE;
const NOW = new Date("2026-11-08T03:00:00Z");
const STUDENT_ID = "33333333-3333-4333-8333-333333333333";
const SESSION_ID = "55555555-5555-4555-8555-555555555555";

type List = Schemas["CoachBooking"][];
type Listed = Awaited<ReturnType<CoachApi["listMyCoachBookings"]>>;
type Saved = Awaited<ReturnType<CoachApi["saveMyCoachBookingPractice"]>>;

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => {
    resolve = r;
  });
  return { promise, resolve };
}

const okList = (bookings: List, clockOffsetMs?: number): Listed => ({
  ok: true,
  data: { bookings },
  ...(clockOffsetMs === undefined ? {} : { clockOffsetMs }),
});

/** 1 回目は first。2 回目以降は next に積んだ順（積んでなければ最後の応答をくり返す） */
function mockApi(first: List, save?: (bookingId: string, body: { body: string }) => Promise<Saved>) {
  const queue: Array<() => Promise<Listed> | Listed> = [];
  let last: Listed = okList(first);
  const listMyCoachBookings = vi.fn<CoachApi["listMyCoachBookings"]>(async () => {
    const step = queue.shift();
    if (step) last = await step();
    return last;
  });
  const api = {
    listMyCoachBookings,
    startLiveLessonSession: vi.fn<CoachApi["startLiveLessonSession"]>(async (input) => ({
      ok: true,
      data: {
        session_id: SESSION_ID,
        booking_id: input.booking_id,
        student_id: STUDENT_ID,
        coach_id: "22222222-2222-4222-8222-222222222222",
        status: "in_progress",
        started_at: new Date(Date.now()).toISOString(),
        ended_at: null,
        duration_sec: null,
        room_token: "mock-room",
      },
    })),
    endLiveLessonSession: vi.fn<CoachApi["endLiveLessonSession"]>(async () => ({
      ok: true,
      data: {
        session_id: SESSION_ID,
        booking_id: "a0000000-0000-4000-8000-000000000001",
        student_id: STUDENT_ID,
        coach_id: "22222222-2222-4222-8222-222222222222",
        status: "ended",
        started_at: NOW.toISOString(),
        ended_at: new Date(Date.now()).toISOString(),
        duration_sec: 60,
        room_token: "mock-room",
      },
    })),
    saveMyCoachBookingPractice: vi.fn<CoachApi["saveMyCoachBookingPractice"]>(
      async (bookingId: string, body: { body: string }) =>
        save ? await save(bookingId, body) : { ok: true, data: { body: body.body.trim(), updated_at: "2026-11-08T03:00:30Z", done_at: null } },
    ),
  };
  return { api, next: (step: () => Promise<Listed> | Listed) => queue.push(step) };
}

/** 作り物の時計を進め、待っている Promise を流す */
async function tick(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

/** クリック。作り物の時計のもとでは userEvent の待ち（setTimeout）が進まないので、fireEvent で押して Promise を流す */
async function press(element: HTMLElement) {
  fireEvent.click(element);
  await tick(0);
}

async function open(api: ReturnType<typeof mockApi>["api"]) {
  render(<LiveSessionPanel api={api} media={fakeLocalMedia().media} />);
  await tick(0);
  expect(screen.getByRole("table", { name: "これからの予約" })).toBeInTheDocument();
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
});

afterEach(() => {
  vi.useRealTimers();
});

const upcoming = () => screen.getByRole("table", { name: "これからの予約" });
const rowOf = (student: RegExp) => within(upcoming()).getByRole("row", { name: student, hidden: true });
const lateRow = (student: RegExp) => {
  const next = rowOf(student).nextElementSibling as HTMLElement | null;
  return next?.getAttribute("aria-label") === "遅れの知らせ" ? next : null;
};

describe("D4a 開いたまま 60 秒進めると、新しい知らせ・取り消しが表に出る", () => {
  test("59.999 秒では呼ばず、60 秒ちょうどで 1 回呼ぶ。新しい知らせの行が出て、取り消された知らせの行が消える", async () => {
    const A = booking(1, "鈴木 一郎", 24);
    const B = booking(2, "佐藤 花子", 48, { lateness: lateness(15) });
    const { api, next } = mockApi([A, B]);
    await open(api);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(1);
    expect(lateRow(/鈴木 一郎/)).toBeNull();
    expect(lateRow(/佐藤 花子/)).not.toBeNull();

    next(() => okList([booking(1, "鈴木 一郎", 24, { lateness: lateness(10) }), booking(2, "佐藤 花子", 48, { lateness: null })]));
    await tick(POLL - 1);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(1);

    await tick(1);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(2);
    expect(lateRow(/鈴木 一郎/)).toHaveTextContent("10 分ほど遅れます");
    expect(lateRow(/佐藤 花子/)).toBeNull();
    expect(screen.queryByText("読み込み中…")).not.toBeInTheDocument();
  });

  test("取り直しの返事を待っている間も、読み込み中の表示にならず、前の表がそのまま見えている", async () => {
    const { api, next } = mockApi([booking(1, "鈴木 一郎", 24, { lateness: lateness(5) })]);
    await open(api);
    const pending = deferred<Listed>();
    next(() => pending.promise);

    await tick(POLL);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(2);
    expect(screen.queryByText("読み込み中…")).not.toBeInTheDocument();
    expect(lateRow(/鈴木 一郎/)).toHaveTextContent("5 分ほど遅れます");

    await act(async () => pending.resolve(okList([booking(1, "鈴木 一郎", 24, { lateness: lateness(30) })])));
    expect(lateRow(/鈴木 一郎/)).toHaveTextContent("30 分ほど遅れます");
    expect(screen.queryByText("読み込み中…")).not.toBeInTheDocument();
  });

  test("60 秒ごとにくり返す（120 秒で 3 回目）。閉じる（アンマウント）と止まる", async () => {
    const { api } = mockApi([booking(1, "鈴木 一郎", 24)]);
    const view = render(<LiveSessionPanel api={api} media={fakeLocalMedia().media} />);
    await tick(0);
    await tick(POLL);
    await tick(POLL);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(3);

    view.unmount();
    await tick(POLL * 3);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(3);
  });

  test("成功した取り直しは clockOffset を置き換える（サーバーの時計が進んでいれば、入室前チェックが開ける時刻になる）", async () => {
    // 開始は今の 8 分後。入室前チェックは開始 5 分前から。60 秒後は端末の時計で残り 7 分（まだ）
    const starts = 8 / 60;
    const { api, next } = mockApi([booking(1, "鈴木 一郎", starts)]);
    await open(api);
    expect(rowOf(/鈴木 一郎/)).toHaveTextContent("開始 5 分前から入室前チェックができます");

    // サーバーの時計が端末より 3 分進んでいる応答。置き換えれば残り 4 分（開ける）
    next(() => okList([booking(1, "鈴木 一郎", starts)].map((b) => ({ ...b, booking: { ...b.booking, starts_at: new Date(NOW.getTime() + 8 * MINUTE).toISOString() } })), 3 * MINUTE));
    await tick(POLL);

    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(2);
    expect(within(rowOf(/鈴木 一郎/)).getByRole("button", { name: "入室前チェック" })).toBeEnabled();
  });
});

describe("D4b 取り直しの失敗では何も変えない", () => {
  test("失敗しても前の表と遅れの行が残り、一覧全体の失敗の表示は出ない。次の取り直しが成功すれば更新される", async () => {
    const { api, next } = mockApi([booking(1, "鈴木 一郎", 24, { lateness: lateness(10) })]);
    await open(api);

    next(() => ({ ok: false, message: "一覧を読み込めませんでした。" }));
    await tick(POLL);

    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(2);
    expect(upcoming()).toBeInTheDocument();
    expect(lateRow(/鈴木 一郎/)).toHaveTextContent("10 分ほど遅れます");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByText(/読み込めませんでした|読み込み中/)).not.toBeInTheDocument();

    next(() => okList([booking(1, "鈴木 一郎", 24, { lateness: lateness(20) })]));
    await tick(POLL);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(3);
    expect(lateRow(/鈴木 一郎/)).toHaveTextContent("20 分ほど遅れます");
  });
});

describe("D4b 練習の入力を開いている間に取り直しが来ても、入力に触らない", () => {
  const editable = () => booking(1, "鈴木 一郎", -0.1);
  const practiceButton = () => within(rowOf(/鈴木 一郎/).nextElementSibling!.nextElementSibling as HTMLElement).getByRole("button", { name: "練習を残す" });
  const field = () => screen.getByRole("textbox", { name: /次までの練習（/ });

  test("入力を開いて書きかけの間に取り直しが来ても、入力は開いたままで書きかけの文が残る（知らせの行は出る）", async () => {
    const { api, next } = mockApi([editable()]);
    await open(api);
    await press(practiceButton());
    fireEvent.change(field(), { target: { value: "壁打ちでフォアを 50 球、途中まで" } });

    next(() => okList([booking(1, "鈴木 一郎", -0.1, { lateness: lateness(10) })]));
    await tick(POLL);

    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(2);
    expect(lateRow(/鈴木 一郎/)).toHaveTextContent("10 分ほど遅れます");
    expect(field()).toHaveValue("壁打ちでフォアを 50 球、途中まで");
    expect(screen.getByRole("button", { name: "残す" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "やめる" })).toBeInTheDocument();
  });

  test("残した直後の「練習を残しました」の 1 行も、取り直しで消えない", async () => {
    const { api, next } = mockApi([editable()]);
    await open(api);
    await press(practiceButton());
    fireEvent.change(field(), { target: { value: "サーブ練習" } });
    await press(screen.getByRole("button", { name: "残す" }));
    expect(screen.getByText("練習を残しました")).toBeInTheDocument();

    next(() => okList([booking(1, "鈴木 一郎", -0.1, { lateness: lateness(5), practice: { body: "サーブ練習", updated_at: "2026-11-08T03:00:30Z", done_at: null } })]));
    await tick(POLL);

    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(2);
    expect(screen.getByText("練習を残しました")).toBeInTheDocument();
    expect(screen.getByText("サーブ練習")).toBeInTheDocument();
  });
});

describe("D4b 保存より前に出した取り直しの結果が、保存の後に届いても、保存した値が残る", () => {
  test("取り直しを出す → 練習を保存する → 古い取り直しの結果（保存前の練習）が届く、で保存した値のまま", async () => {
    const OLD = { body: "古い本文", updated_at: "2026-11-01T00:00:00Z", done_at: null };
    const { api, next } = mockApi([booking(1, "鈴木 一郎", -0.1, { practice: OLD })]);
    await open(api);

    // 60 秒で取り直しを出すが、返事は止めておく（保存前の状態のまま）
    const stale = deferred<Listed>();
    next(() => stale.promise);
    await tick(POLL);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(2);

    // その間に練習を直して保存する
    const row = rowOf(/鈴木 一郎/);
    await press(within(row.nextElementSibling!.nextElementSibling as HTMLElement).getByRole("button", { name: "練習を直す" }));
    fireEvent.change(screen.getByRole("textbox", { name: /次までの練習（/ }), { target: { value: "新しい本文" } });
    await press(screen.getByRole("button", { name: "残す" }));
    expect(screen.getByText("新しい本文")).toBeInTheDocument();

    // 保存の後に、保存前の状態の取り直しの結果が届く（遅れの知らせの行だけは新しい）
    await act(async () => stale.resolve(okList([booking(1, "鈴木 一郎", -0.1, { practice: OLD, lateness: lateness(10) })])));

    expect(screen.getByText("新しい本文")).toBeInTheDocument();
    expect(screen.queryByText("古い本文")).not.toBeInTheDocument();
  });

  test("保存のあとに出した取り直しの結果は受け取る（捨てるのは保存より前に出したものだけ）", async () => {
    const { api, next } = mockApi([booking(1, "鈴木 一郎", -0.1)]);
    await open(api);
    const row = rowOf(/鈴木 一郎/);
    await press(within(row.nextElementSibling!.nextElementSibling as HTMLElement).getByRole("button", { name: "練習を残す" }));
    fireEvent.change(screen.getByRole("textbox", { name: /次までの練習（/ }), { target: { value: "保存した本文" } });
    await press(screen.getByRole("button", { name: "残す" }));

    next(() => okList([booking(1, "鈴木 一郎", -0.1, { lateness: lateness(15), practice: { body: "保存した本文", updated_at: "2026-11-08T03:00:30Z", done_at: null } })]));
    await tick(POLL);

    expect(lateRow(/鈴木 一郎/)).toHaveTextContent("15 分ほど遅れます");
    expect(screen.getByText("保存した本文")).toBeInTheDocument();
  });
});

describe("D4b 入室前チェック中・通話中は止まり、戻ったら 1 回読み直して数え直す", () => {
  // 既定は開始の 3 分前（入室前チェックが開ける）。0 なら開始時刻ちょうどで、「入室する」も押せる
  async function openCheck(startsInMinutes = 3) {
    const mocked = mockApi([booking(1, "鈴木 一郎", startsInMinutes / 60)]);
    await open(mocked.api);
    await press(within(rowOf(/鈴木 一郎/)).getByRole("button", { name: "入室前チェック" }));
    await tick(0);
    expect(screen.getByRole("heading", { name: "入室前チェック" })).toBeInTheDocument();
    return mocked;
  }

  test("入室前チェック中は 60 秒を何度進めても呼ばない。閉じたら 1 回読み直し、そこから 60 秒で次を呼ぶ", async () => {
    const { api } = await openCheck();
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(1);

    await tick(POLL * 3);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(1);

    await press(screen.getByRole("button", { name: "チェックをやめる" }));
    await tick(0);
    expect(screen.queryByRole("heading", { name: "入室前チェック" })).not.toBeInTheDocument();
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(2);

    // 閉じた時点から 60 秒を数え直す（チェックを開く前からの数えを引き継がない）
    await tick(POLL - 1);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(2);
    await tick(1);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(3);
  });

  test("通話中は呼ばない。通話を終えたら 1 回だけ読み直し、そこから 60 秒で次を呼ぶ", async () => {
    const { api } = await openCheck(0);
    // カメラの流れが開けてから入室できる（coachPrejoinCheck.test.tsx と同じ）
    await tick(0);
    expect(screen.getByRole("img", { name: "自分のカメラの映り（左右反転）" })).toBeInTheDocument();
    await press(screen.getByRole("button", { name: "入室する" }));
    await tick(0);
    expect(screen.getByRole("heading", { name: "ビデオ通話中" })).toBeInTheDocument();
    const afterJoin = api.listMyCoachBookings.mock.calls.length;

    await tick(POLL * 3);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(afterJoin);

    await press(screen.getByRole("button", { name: "通話を終了" }));
    await tick(0);
    expect(screen.getByRole("table", { name: "これからの予約" })).toBeInTheDocument();
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(afterJoin + 1);

    await tick(POLL - 1);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(afterJoin + 1);
    await tick(1);
    expect(api.listMyCoachBookings).toHaveBeenCalledTimes(afterJoin + 2);
  });
});
