import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { CoachHome, coachPath } from "@/components/coach/CoachHome";

import { EMPTY_LESSON_STATS } from "./lessonStatsFixtures";
import { noNotifications } from "./notificationFixtures";

// コーチの予約枠タブの「休みの予告」の欄（tk-164 / t-845。親 tk-159。ストーリー coach-announces-time-off、ADR 0028）。
// 入口は CoachHome（予約枠タブ）。coachApi は偽物で、入力はこのファイルの固定の値だけ（リポ外の設定は読まない。K-0186）。
// 文言はストーリーの sees を正にする。お休み中の判定は、サーバーの今（応答の clockOffsetMs）と starts_at の前後で作る。
// 確かめるのは単体の範囲（手元の状態・文言・呼び出しの引数）。実ブラウザでの幅 390px の縦積み・48px の実寸・
// backend とのつなぎは確かめていない（K-0190）。
// 「条件 N」は t-845 の受け入れ条件の番号（PR 本文の対応表）。

const { coachApiMock } = vi.hoisted(() => ({ coachApiMock: vi.fn() }));
vi.mock("@/api/coach", () => ({ coachApi: coachApiMock }));

type Notice = Schemas["CoachTimeOffNotice"];
type NoticeList = Schemas["CoachTimeOffNoticeList"];

// サーバーの今 = 2027-01-02（土）12:00 日本時間。端末の時計は 3 日ずらして、サーバーの時計に合わせているかを見分ける。
const SERVER_NOW = Date.parse("2027-01-02T03:00:00Z");
const DEVICE_NOW = SERVER_NOW - 3 * 24 * 3600 * 1000;

const MSG = {
  empty: "まだ休みの予告はありません。休む予定があれば、期間を入れて残せます。",
  loading: "休みの予告を読み込んでいます…",
  loadFailed: "休みの予告を読み込めませんでした。「もう一度読み込む」で読み直せます。",
  scope: "すでに入っている予約と公開済みの枠は変わりません",
  created: "予告を残しました。生徒のコーチの紹介に出ています。",
  updated: "予告を直しました。",
  withdrawn: "予告を取り消しました。",
  withdrawFailed: "予告を取り消せませんでした。もう一度「取り消す」を押してください。",
  saveFailed: "予告を残せませんでした。入れた内容はそのままです。もう一度「予告を残す」を押してください。",
  ongoingNote: "お休みが始まっているので、直せるのは終わりの日とひとことだけです。",
  endBeforeStart: "終わりの日は、始まりの日と同じかそれより後にしてください。",
  past: "始まりの日は今日以降にしてください。",
  tooFar: "始まりの日は 1 年先までにしてください。",
  tooLong: "期間は 31 日までにしてください。",
  messageTooLong: "ひとことは 100 字までにしてください。",
  overlaps: "ほかの予告と期間が重なっています。重なる予告を直すか、期間を変えてください。",
  started: "お休みが始まったので、始まりの日は変えられません。",
  ended: "この予告はもう終わっています。",
} as const;

const jst = (date: string) => new Date(`${date}T00:00:00+09:00`).toISOString();
const nextDay = (date: string) => new Date(Date.parse(`${date}T00:00:00Z`) + 86_400_000).toISOString().slice(0, 10);

const noticeOf = (id: string, startsOn: string, endsOn: string, message: string | null = null): Notice => ({
  notice_id: id,
  starts_on: startsOn,
  ends_on: endsOn,
  returns_on: nextDay(endsOn),
  starts_at: jst(startsOn),
  ends_at: jst(nextDay(endsOn)),
  message,
  created_at: "2026-12-20T01:00:00Z",
  updated_at: "2026-12-20T01:00:00Z",
});

const listOf = (notices: Notice[], limits: Partial<NoticeList> = {}): NoticeList => ({
  notices,
  earliest_starts_on: "2027-01-02",
  latest_starts_on: "2028-01-02",
  max_days: 31,
  max_message_length: 100,
  ...limits,
});

// これから（1/10 日 〜 1/16 土）と、お休み中（12/30 水 〜 1/5 火。サーバーの今は 1/2）
const UPCOMING = noticeOf("a0000000-0000-4000-8000-000000000001", "2027-01-10", "2027-01-16", "大会の引率です。");
const ONGOING = noticeOf("a0000000-0000-4000-8000-000000000002", "2026-12-30", "2027-01-05", "年末年始は休みます。");
const NEW_ID = "a0000000-0000-4000-8000-0000000000ff";

const conflict = (code: "time_off_notice_overlaps" | "time_off_notice_started" | "time_off_notice_ended") =>
  ({ ok: false, message: MSG[code === "time_off_notice_overlaps" ? "overlaps" : code === "time_off_notice_started" ? "started" : "ended"], code }) as const;

/** 一覧の応答を持つ偽物。残す・直す・取り消すの成功は持っている一覧を更新し（始まりの早い順）、あとの読み直しにも反映する。 */
function mockApi(overrides: Partial<CoachApi> = {}, initial: NoticeList = listOf([UPCOMING]), clockOffsetMs = SERVER_NOW - DEVICE_NOW) {
  let current: NoticeList = structuredClone(initial);
  const sorted = (notices: Notice[]) => [...notices].sort((a, b) => a.starts_at.localeCompare(b.starts_at));
  const api = {
    listMyNotifications: noNotifications(),
    getMyLessonStats: vi.fn<CoachApi["getMyLessonStats"]>(async () => ({ ok: true, data: EMPTY_LESSON_STATS })),
    listMyCoachVideos: vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({ ok: true, data: { videos: [] } })),
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({ ok: true, data: { bookings: [] } })),
    listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({ ok: true, data: { threads: [] } })),
    listMyCoachSlots: vi.fn<CoachApi["listMyCoachSlots"]>(async () => ({ ok: true, data: { slots: [] } })),
    listMyLessonMenus: vi.fn<CoachApi["listMyLessonMenus"]>(async () => ({
      ok: true,
      data: { coach_id: "22222222-2222-4222-8222-222222222222", lesson_menus: [] },
    })),
    publishSlot: vi.fn<CoachApi["publishSlot"]>(),
    withdrawMySlot: vi.fn<CoachApi["withdrawMySlot"]>(),
    previewWeeklySlots: vi.fn<CoachApi["previewWeeklySlots"]>(),
    publishWeeklySlots: vi.fn<CoachApi["publishWeeklySlots"]>(),
    // 休みの予告
    listMyCoachTimeOffNotices: vi.fn<CoachApi["listMyCoachTimeOffNotices"]>(async () => ({
      ok: true,
      data: structuredClone(current),
      clockOffsetMs,
    })),
    createMyCoachTimeOffNotice: vi.fn<CoachApi["createMyCoachTimeOffNotice"]>(async (body) => {
      const made = noticeOf(NEW_ID, body.starts_on, body.ends_on, body.message ?? null);
      current = { ...current, notices: sorted([...current.notices, made]) };
      return { ok: true, data: made };
    }),
    updateMyCoachTimeOffNotice: vi.fn<CoachApi["updateMyCoachTimeOffNotice"]>(async (id, body) => {
      const made = noticeOf(id, body.starts_on, body.ends_on, body.message ?? null);
      current = { ...current, notices: sorted(current.notices.map((n) => (n.notice_id === id ? made : n))) };
      return { ok: true, data: made };
    }),
    withdrawMyCoachTimeOffNotice: vi.fn<CoachApi["withdrawMyCoachTimeOffNotice"]>(async (id) => {
      current = { ...current, notices: current.notices.filter((n) => n.notice_id !== id) };
      return { ok: true, data: undefined as never };
    }),
    ...overrides,
  };
  coachApiMock.mockReturnValue(api);
  return api;
}

type User = ReturnType<typeof userEvent.setup>;

async function openSlotsTab(overrides: Partial<CoachApi> = {}, list: NoticeList = listOf([UPCOMING]), clockOffsetMs?: number) {
  const api = mockApi(overrides, list, clockOffsetMs);
  const user = userEvent.setup();
  const onViewChange = vi.fn();
  render(<CoachHome token="mock.coach.x" onViewChange={onViewChange} />);
  await user.click(screen.getByRole("tab", { name: "予約枠" }));
  return { api, user, onViewChange };
}

const startField = () => screen.getByLabelText(/^始まり/);
const endField = () => screen.getByLabelText(/^終わり/);
const messageField = () => screen.getByLabelText(/^生徒へのひとこと/);
const saveNew = () => screen.getByRole("button", { name: "予告を残す" });
const saveEdit = () => screen.getByRole("button", { name: "直した内容を残す" });
const setDate = (el: HTMLElement, value: string) => fireEvent.change(el, { target: { value } });
const paste = async (el: HTMLElement, text: string) => {
  await userEvent.click(el);
  await userEvent.paste(text);
};
const text = () => document.body.textContent ?? "";
const editButtons = () => screen.getAllByRole("button", { name: "期間を直す" });
const withdrawButtons = () => screen.getAllByRole("button", { name: "取り消す" });

async function openNew(user: User) {
  await user.click(await screen.findByRole("button", { name: "休みを予告する" }));
  await screen.findByRole("button", { name: "予告を残す" });
}

async function fillNew(user: User, start: string, end: string, message?: string) {
  await openNew(user);
  setDate(startField(), start);
  setDate(endField(), end);
  if (message) await paste(messageField(), message);
}

beforeEach(() => {
  coachApiMock.mockReset();
  // Date だけを固定する（setTimeout は本物のまま。userEvent・waitFor はそのまま動く）
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(DEVICE_NOW);
});
afterEach(() => {
  vi.useRealTimers();
});

describe("条件 1: 空・読み込み中・読み込みの失敗（欄の中だけで起きる）", () => {
  test("予告が 0 件なら、空の案内と「休みを予告する」を出す", async () => {
    await openSlotsTab({}, listOf([]));
    expect(await screen.findByText(MSG.empty)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "休みを予告する" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "期間を直す" })).not.toBeInTheDocument();
  });

  test("読み込み中は「休みの予告を読み込んでいます…」を出し、終われば消える", async () => {
    let resolve!: (r: Awaited<ReturnType<CoachApi["listMyCoachTimeOffNotices"]>>) => void;
    await openSlotsTab({
      listMyCoachTimeOffNotices: vi.fn<CoachApi["listMyCoachTimeOffNotices"]>(() => new Promise((r) => (resolve = r))),
    });
    expect(await screen.findByText(MSG.loading)).toBeInTheDocument();
    expect(screen.queryByText(MSG.empty)).not.toBeInTheDocument();
    resolve({ ok: true, data: listOf([]) });
    expect(await screen.findByText(MSG.empty)).toBeInTheDocument();
    expect(screen.queryByText(MSG.loading)).not.toBeInTheDocument();
  });

  test("読み込みに失敗したら欄の中に知らせと「もう一度読み込む」を出し、押すと読み直せる。公開フォームと「毎週まとめて公開する」はそのまま使える", async () => {
    let calls = 0;
    const { user, api } = await openSlotsTab({
      listMyCoachTimeOffNotices: vi.fn<CoachApi["listMyCoachTimeOffNotices"]>(async () => {
        calls += 1;
        return calls === 1 ? { ok: false, message: "サーバーに接続できません。" } : { ok: true, data: listOf([UPCOMING]) };
      }),
    });
    expect(await screen.findByText(MSG.loadFailed)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "枠を公開" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "毎週まとめて公開する" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "休みを予告する" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "もう一度読み込む" }));
    expect(await screen.findByRole("button", { name: "期間を直す" })).toBeInTheDocument();
    expect(screen.queryByText(MSG.loadFailed)).not.toBeInTheDocument();
    expect(api.listMyCoachTimeOffNotices).toHaveBeenCalledTimes(2);
  });
});

describe("条件 9: 配置と説明（予約枠タブの「毎週まとめて公開する」の下・URL は ?tab=slots のまま）", () => {
  test("「休みの予告」は h3 で、公開フォーム・「毎週まとめて公開する」の下に出る。説明に「すでに入っている予約と公開済みの枠は変わりません」が出る", async () => {
    await openSlotsTab({}, listOf([]));
    const heading = await screen.findByRole("heading", { level: 3, name: "休みの予告" });
    const bulk = screen.getByRole("button", { name: "毎週まとめて公開する" });
    const publish = screen.getByRole("button", { name: "枠を公開" });
    expect(bulk.compareDocumentPosition(heading) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(publish.compareDocumentPosition(bulk) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(within(screen.getByRole("region", { name: "予約枠" })).getByText(new RegExp(MSG.scope))).toBeInTheDocument();
  });

  test("欄の最大の幅は 768px（max-w-3xl か max-w-[768px]）", async () => {
    await openSlotsTab({}, listOf([]));
    const heading = await screen.findByRole("heading", { level: 3, name: "休みの予告" });
    let el: HTMLElement | null = heading;
    let found = false;
    while (el && el !== document.body) {
      if (/(^|\s)max-w-(3xl|\[768px\])(\s|$)/.test(el.className)) found = true;
      el = el.parentElement;
    }
    expect(found).toBe(true);
  });

  test("守る: 欄を開いても開閉しても URL は ?tab=slots のまま（view は増えない）", async () => {
    const { user, onViewChange } = await openSlotsTab({}, listOf([]));
    expect(coachPath("slots")).toBe("/coach?tab=slots");
    await openNew(user);
    await user.click(screen.getByRole("button", { name: "やめる" }));
    expect(onViewChange.mock.calls.every(([view]) => view === "tasks" || view === "slots")).toBe(true);
    expect(onViewChange).not.toHaveBeenCalledWith("slots_bulk");
  });
});

describe("条件 2: 予告を残す", () => {
  test("期間とひとことを入れて「予告を残す」を押すと POST し、フォームが閉じて成功の 1 行と行（期間・戻る日・ひとこと）が出る。確認のダイアログは出ない", async () => {
    const { api, user } = await openSlotsTab({}, listOf([]));
    await fillNew(user, "2027-01-20", "2027-01-26", "大会の引率です。");
    await user.click(saveNew());

    await waitFor(() =>
      expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledWith({
        starts_on: "2027-01-20",
        ends_on: "2027-01-26",
        message: "大会の引率です。",
      }),
    );
    expect(await screen.findByText(MSG.created)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "予告を残す" })).not.toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await screen.findByRole("button", { name: "期間を直す" });
    expect(text()).toContain("1/20（水）〜1/26（火）");
    expect(text()).toContain("1/27（水）");
    expect(text()).toContain("大会の引率です。");
    expect(screen.queryByText(MSG.empty)).not.toBeInTheDocument();
  });

  test("ひとこと（任意）は空のままでも残せ、「なし」として送る。行には「—」が出る", async () => {
    const { api, user } = await openSlotsTab({}, listOf([]));
    await fillNew(user, "2027-01-20", "2027-01-26");
    await user.click(saveNew());
    await waitFor(() => expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledTimes(1));
    const body = vi.mocked(api.createMyCoachTimeOffNotice).mock.calls[0]![0];
    expect(body.message ?? null).toBeNull();
    await screen.findByRole("button", { name: "期間を直す" });
    expect(text()).toContain("—");
  });

  test("送信中は「予告を残す」も「やめる」も押せず、二重に押しても API は 1 回だけ", async () => {
    let resolve!: (r: Awaited<ReturnType<CoachApi["createMyCoachTimeOffNotice"]>>) => void;
    const { api, user } = await openSlotsTab(
      { createMyCoachTimeOffNotice: vi.fn<CoachApi["createMyCoachTimeOffNotice"]>(() => new Promise((r) => (resolve = r))) },
      listOf([]),
    );
    await fillNew(user, "2027-01-20", "2027-01-26");
    await user.click(saveNew());
    await waitFor(() => expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledTimes(1));
    expect(saveNew()).toBeDisabled();
    expect(screen.getByRole("button", { name: "やめる" })).toBeDisabled();
    await user.click(saveNew());
    expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledTimes(1);

    resolve({ ok: true, data: noticeOf(NEW_ID, "2027-01-20", "2027-01-26") });
    expect(await screen.findByText(MSG.created)).toBeInTheDocument();
  });

  test("「やめる」でフォームを閉じ、API は呼ばない", async () => {
    const { api, user } = await openSlotsTab({}, listOf([]));
    await fillNew(user, "2027-01-20", "2027-01-26", "途中");
    await user.click(screen.getByRole("button", { name: "やめる" }));
    expect(screen.queryByRole("button", { name: "予告を残す" })).not.toBeInTheDocument();
    expect(api.createMyCoachTimeOffNotice).not.toHaveBeenCalled();
    expect(screen.getByText(MSG.empty)).toBeInTheDocument();
  });

  test("保存に失敗したら、入れた値を消さず、失敗の知らせを出して、もう一度押せる", async () => {
    let calls = 0;
    const { api, user } = await openSlotsTab(
      {
        createMyCoachTimeOffNotice: vi.fn<CoachApi["createMyCoachTimeOffNotice"]>(async (body) => {
          calls += 1;
          return calls === 1
            ? { ok: false, message: "サーバーに接続できません。" }
            : { ok: true, data: noticeOf(NEW_ID, body.starts_on, body.ends_on, body.message ?? null) };
        }),
      },
      listOf([]),
    );
    await fillNew(user, "2027-01-20", "2027-01-26", "大会");
    await user.click(saveNew());
    expect(await screen.findByText(MSG.saveFailed)).toBeInTheDocument();
    expect(startField()).toHaveValue("2027-01-20");
    expect(endField()).toHaveValue("2027-01-26");
    expect(messageField()).toHaveValue("大会");
    await user.click(saveNew());
    expect(await screen.findByText(MSG.created)).toBeInTheDocument();
    expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledTimes(2);
  });
});

describe("条件 3: 2 件目を足す（始まりの早い順。お休み中の行の頭に「お休み中」）", () => {
  test("1 件以上あれば「休みを予告する」が出て、重ならない 2 件目を残すと始まりの早い順に並ぶ", async () => {
    const { api, user } = await openSlotsTab();
    await screen.findByRole("button", { name: "期間を直す" });
    expect(screen.queryByText(MSG.empty)).not.toBeInTheDocument();
    await fillNew(user, "2027-01-04", "2027-01-06", "短い休み");
    await user.click(saveNew());
    await screen.findByText(MSG.created);

    expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledTimes(1);
    expect(editButtons()).toHaveLength(2);
    expect(text().indexOf("1/4（月）〜1/6（水）")).toBeGreaterThan(-1);
    expect(text().indexOf("1/4（月）〜1/6（水）")).toBeLessThan(text().indexOf("1/10（日）〜1/16（土）"));
    expect(screen.getByRole("button", { name: "休みを予告する" })).toBeEnabled();
  });

  test("サーバーの今が starts_at 以降の予告だけに「お休み中」が出る（端末の時計はサーバーより 3 日遅れ）", async () => {
    await openSlotsTab({}, listOf([ONGOING, UPCOMING]));
    await screen.findAllByRole("button", { name: "期間を直す" });
    expect(editButtons()).toHaveLength(2);
    expect(text().match(/お休み中/g)).toHaveLength(1);
    expect(text().indexOf("お休み中")).toBeLessThan(text().indexOf("1/10（日）〜1/16（土）"));
    expect(text().indexOf("12/30（水）〜1/5（火）")).toBeLessThan(text().indexOf("1/10（日）〜1/16（土）"));
  });

  test("端末の時計だけが進んでいても（端末は 1/12）、サーバーの今（1/2）を見て、これからの予告に「お休み中」を出さない", async () => {
    vi.setSystemTime(Date.parse("2027-01-12T03:00:00Z"));
    await openSlotsTab({}, listOf([UPCOMING]), SERVER_NOW - Date.parse("2027-01-12T03:00:00Z"));
    await screen.findByRole("button", { name: "期間を直す" });
    expect(text()).not.toContain("お休み中");
  });

  test("境目: サーバーの今が starts_at の 1 秒前ならまだ「これから」", async () => {
    await openSlotsTab({}, listOf([UPCOMING]), Date.parse(UPCOMING.starts_at) - 1000 - DEVICE_NOW);
    await screen.findByRole("button", { name: "期間を直す" });
    expect(text()).not.toContain("お休み中");
  });

  test("境目: サーバーの今が starts_at ちょうどなら「お休み中」", async () => {
    await openSlotsTab({}, listOf([UPCOMING]), Date.parse(UPCOMING.starts_at) - DEVICE_NOW);
    await screen.findByRole("button", { name: "期間を直す" });
    expect(text()).toContain("お休み中");
  });
});

describe("条件 4: これからの予告は全部直せる", () => {
  test("「期間を直す」で今の値が入ったフォームが開き（題は「休みの予告を直す」・説明の文なし）、始まりの日も変えて「直した内容を残す」で PUT する", async () => {
    const { api, user } = await openSlotsTab();
    await user.click(await screen.findByRole("button", { name: "期間を直す" }));
    expect(await screen.findByRole("heading", { name: "休みの予告を直す" })).toBeInTheDocument();
    expect(screen.queryByText(MSG.ongoingNote)).not.toBeInTheDocument();
    expect(startField()).toHaveValue("2027-01-10");
    expect(startField()).toBeEnabled();
    expect(endField()).toHaveValue("2027-01-16");
    expect(messageField()).toHaveValue("大会の引率です。");

    setDate(startField(), "2027-01-12");
    setDate(endField(), "2027-01-18");
    await user.clear(messageField());
    await user.type(messageField(), "日程が変わりました。");
    await user.click(saveEdit());

    await waitFor(() =>
      expect(api.updateMyCoachTimeOffNotice).toHaveBeenCalledWith(UPCOMING.notice_id, {
        starts_on: "2027-01-12",
        ends_on: "2027-01-18",
        message: "日程が変わりました。",
      }),
    );
    expect(await screen.findByText(MSG.updated)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "直した内容を残す" })).not.toBeInTheDocument();
    expect(text()).toContain("1/12（火）〜1/18（月）");
    expect(text()).not.toContain("1/10（日）〜1/16（土）");
  });

  test("直す途中で「やめる」と、API は呼ばず、行は元のまま", async () => {
    const { api, user } = await openSlotsTab();
    await user.click(await screen.findByRole("button", { name: "期間を直す" }));
    setDate(endField(), "2027-01-20");
    await user.click(screen.getByRole("button", { name: "やめる" }));
    expect(api.updateMyCoachTimeOffNotice).not.toHaveBeenCalled();
    expect(text()).toContain("1/10（日）〜1/16（土）");
  });
});

describe("条件 5: お休み中は終わりの日とひとことだけ直せる（案 A）", () => {
  async function openOngoingEdit() {
    const ctx = await openSlotsTab({}, listOf([ONGOING]));
    await ctx.user.click(await screen.findByRole("button", { name: "期間を直す" }));
    await screen.findByRole("heading", { name: "休みの予告を直す（お休み中）" });
    return ctx;
  }

  test("題は「休みの予告を直す（お休み中）」。始まりの日は押せず値だけ見え、その下に説明の文が出る。終わりの日とひとことは直せる", async () => {
    await openOngoingEdit();
    expect(screen.queryByRole("heading", { name: "休みの予告を直す" })).not.toBeInTheDocument();
    expect(startField()).toBeDisabled();
    expect(startField()).toHaveValue("2026-12-30");
    expect(screen.getByText(MSG.ongoingNote)).toBeInTheDocument();
    expect(endField()).toBeEnabled();
    expect(endField()).toHaveValue("2027-01-05");
    expect(messageField()).toBeEnabled();
    expect(messageField()).toHaveValue("年末年始は休みます。");
  });

  test("終わりの日を延ばし・ひとことを直して残すと、始まりの日は元のまま PUT に載り、行が変わる", async () => {
    const { api, user } = await openOngoingEdit();
    setDate(endField(), "2027-01-08");
    await user.clear(messageField());
    await user.type(messageField(), "延びます。");
    await user.click(saveEdit());
    await waitFor(() =>
      expect(api.updateMyCoachTimeOffNotice).toHaveBeenCalledWith(ONGOING.notice_id, {
        starts_on: "2026-12-30",
        ends_on: "2027-01-08",
        message: "延びます。",
      }),
    );
    expect(await screen.findByText(MSG.updated)).toBeInTheDocument();
    expect(text()).toContain("12/30（水）〜1/8（金）");
    expect(text()).toContain("お休み中");
  });

  test("早く戻る: 終わりの日を今日（サーバーの今の日付 2027-01-02）にできる。始まりの日が今日より前でも「今日以降」の誤りは出ない", async () => {
    const { api, user } = await openOngoingEdit();
    setDate(endField(), "2027-01-02");
    await user.click(saveEdit());
    await waitFor(() =>
      expect(api.updateMyCoachTimeOffNotice).toHaveBeenCalledWith(ONGOING.notice_id, {
        starts_on: "2026-12-30",
        ends_on: "2027-01-02",
        message: "年末年始は休みます。",
      }),
    );
    expect(screen.queryByText(MSG.past)).not.toBeInTheDocument();
  });

  test("終わりの日を今日より前（昨日）にはできない。誤りは終わりの日の欄に出て、API は呼ばない", async () => {
    const { api, user } = await openOngoingEdit();
    setDate(endField(), "2027-01-01");
    await user.click(saveEdit());
    expect(endField()).toHaveAttribute("aria-invalid", "true");
    expect(startField()).not.toHaveAttribute("aria-invalid", "true");
    expect(api.updateMyCoachTimeOffNotice).not.toHaveBeenCalled();
    expect(endField()).toHaveValue("2027-01-01");
  });

  test("期間の上限は元の始まりの日から数える（12/30 から 31 日目の 1/29 はよく、32 日目の 1/30 は誤り）", async () => {
    const { api, user } = await openOngoingEdit();
    setDate(endField(), "2027-01-30");
    await user.click(saveEdit());
    expect(await screen.findByText(MSG.tooLong)).toBeInTheDocument();
    expect(api.updateMyCoachTimeOffNotice).not.toHaveBeenCalled();
    setDate(endField(), "2027-01-29");
    await user.click(saveEdit());
    await waitFor(() => expect(api.updateMyCoachTimeOffNotice).toHaveBeenCalledTimes(1));
  });
});

describe("条件 6: 取り消す（確認なし・失敗は行の下に知らせ）", () => {
  test("「取り消す」で確認のダイアログを出さずに DELETE し、行が消えて「予告を取り消しました。」が出る。お休み中の予告も取り消せる", async () => {
    const { api, user } = await openSlotsTab({}, listOf([ONGOING, UPCOMING]));
    await screen.findAllByRole("button", { name: "取り消す" });
    await user.click(withdrawButtons()[0]!);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await waitFor(() => expect(api.withdrawMyCoachTimeOffNotice).toHaveBeenCalledWith(ONGOING.notice_id));
    expect(await screen.findByText(MSG.withdrawn)).toBeInTheDocument();
    expect(withdrawButtons()).toHaveLength(1);
    expect(text()).not.toContain("12/30（水）");
    expect(text()).toContain("1/10（日）〜1/16（土）");
  });

  test("最後の 1 件を取り消すと空の案内に戻る", async () => {
    const { user } = await openSlotsTab();
    await user.click(await screen.findByRole("button", { name: "取り消す" }));
    expect(await screen.findByText(MSG.empty)).toBeInTheDocument();
  });

  test("失敗したら行は残り、その行の下に知らせが出る（もう一度押せる）", async () => {
    let calls = 0;
    const { api, user } = await openSlotsTab(
      {
        withdrawMyCoachTimeOffNotice: vi.fn<CoachApi["withdrawMyCoachTimeOffNotice"]>(async () => {
          calls += 1;
          return calls === 1 ? { ok: false, message: "サーバーに接続できません。" } : { ok: true, data: undefined as never };
        }),
      },
    );
    await user.click(await screen.findByRole("button", { name: "取り消す" }));
    expect(await screen.findByText(MSG.withdrawFailed)).toBeInTheDocument();
    expect(text()).toContain("1/10（日）〜1/16（土）");
    const notice = screen.getByText(MSG.withdrawFailed);
    const row = screen.getByRole("button", { name: "取り消す" });
    expect(row.compareDocumentPosition(notice) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.queryByText(MSG.withdrawn)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "取り消す" }));
    expect(await screen.findByText(MSG.withdrawn)).toBeInTheDocument();
    expect(api.withdrawMyCoachTimeOffNotice).toHaveBeenCalledTimes(2);
    expect(screen.queryByText(MSG.withdrawFailed)).not.toBeInTheDocument();
  });
});

describe("条件 7: 送る前の欄ごとの誤り（一覧の応答の値で確かめ、API は呼ばない・入れた値は消えない）", () => {
  const cases: {
    name: string;
    start: string;
    end: string;
    message?: string;
    error: string;
    field: "date" | "message";
  }[] = [
    { name: "終わり < 始まり", start: "2027-01-20", end: "2027-01-19", error: MSG.endBeforeStart, field: "date" },
    { name: "始まりが過去（昨日）", start: "2027-01-01", end: "2027-01-05", error: MSG.past, field: "date" },
    { name: "始まりが 1 年先より先", start: "2028-01-03", end: "2028-01-05", error: MSG.tooFar, field: "date" },
    { name: "32 日（31 日超え）", start: "2027-01-10", end: "2027-02-10", error: MSG.tooLong, field: "date" },
    { name: "ひとこと 101 字", start: "2027-01-10", end: "2027-01-12", message: "あ".repeat(101), error: MSG.messageTooLong, field: "message" },
  ];

  test.each(cases)("$name: 直す欄だけに印と文が出て、API は呼ばず、入れた値は残る", async ({ start, end, message, error, field }) => {
    const { api, user } = await openSlotsTab({}, listOf([]));
    await fillNew(user, start, end, message);
    await user.click(saveNew());

    expect(await screen.findByText(error)).toBeInTheDocument();
    expect(api.createMyCoachTimeOffNotice).not.toHaveBeenCalled();
    expect(startField()).toHaveValue(start);
    expect(endField()).toHaveValue(end);
    if (message) expect(messageField()).toHaveValue(message);
    const dateMarked = [startField(), endField()].some((el) => el.getAttribute("aria-invalid") === "true");
    const messageMarked = messageField().getAttribute("aria-invalid") === "true";
    expect(dateMarked).toBe(field === "date");
    expect(messageMarked).toBe(field === "message");
  });

  test("直すと誤りが消え、そのまま残せる", async () => {
    const { api, user } = await openSlotsTab({}, listOf([]));
    await fillNew(user, "2027-01-20", "2027-01-19");
    await user.click(saveNew());
    await screen.findByText(MSG.endBeforeStart);
    setDate(endField(), "2027-01-22");
    await user.click(saveNew());
    await waitFor(() => expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledTimes(1));
    expect(screen.queryByText(MSG.endBeforeStart)).not.toBeInTheDocument();
  });

  test("境目はよい: 始まりが今日・始まりが上限の日・ちょうど 31 日・始まりと終わりが同じ日・ひとこと 100 字（絵文字はコードポイントで数える）", async () => {
    const { api, user } = await openSlotsTab({}, listOf([]));
    const ok: [string, string, string?][] = [
      ["2027-01-02", "2027-01-02"],
      ["2028-01-02", "2028-01-02"],
      ["2027-01-10", "2027-02-09"],
      ["2027-01-10", "2027-01-12", "🎾".repeat(100)],
    ];
    for (const [i, [start, end, message]] of ok.entries()) {
      await fillNew(user, start, end, message);
      await user.click(saveNew());
      await waitFor(() => expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledTimes(i + 1));
      await screen.findByText(MSG.created);
      await screen.findByRole("button", { name: "休みを予告する" });
    }
    expect(vi.mocked(api.createMyCoachTimeOffNotice).mock.calls[3]![0].message).toBe("🎾".repeat(100));
  });

  test("日付の下限・上限・日数・字数は一覧の応答の値を使う（自前の 31・100・日本時間の計算を持たない）", async () => {
    const limits = { earliest_starts_on: "2027-02-01", latest_starts_on: "2027-03-01", max_days: 7, max_message_length: 20 };
    const { api, user } = await openSlotsTab({}, listOf([], limits));

    await fillNew(user, "2027-01-31", "2027-02-02");
    await user.click(saveNew());
    expect(await screen.findByText(MSG.past)).toBeInTheDocument();

    setDate(startField(), "2027-03-02");
    setDate(endField(), "2027-03-03");
    await user.click(saveNew());
    expect(await screen.findByText(MSG.tooFar)).toBeInTheDocument();

    setDate(startField(), "2027-02-10");
    setDate(endField(), "2027-02-17");
    await user.click(saveNew());
    expect(await screen.findByText("期間は 7 日までにしてください。")).toBeInTheDocument();

    setDate(endField(), "2027-02-16");
    await paste(messageField(), "あ".repeat(21));
    await user.click(saveNew());
    expect(await screen.findByText("ひとことは 20 字までにしてください。")).toBeInTheDocument();
    expect(api.createMyCoachTimeOffNotice).not.toHaveBeenCalled();

    await user.clear(messageField());
    await paste(messageField(), "あ".repeat(20));
    await user.click(saveNew());
    await waitFor(() =>
      expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledWith({
        starts_on: "2027-02-10",
        ends_on: "2027-02-16",
        message: "あ".repeat(20),
      }),
    );
  });
});

describe("条件 8: 409・422 の知らせ・一覧の読み直し・入れた値を消さない", () => {
  test("重なり（409 time_off_notice_overlaps）は日付の欄の下に出て、入れた値は消えない", async () => {
    const { api, user } = await openSlotsTab(
      { createMyCoachTimeOffNotice: vi.fn<CoachApi["createMyCoachTimeOffNotice"]>(async () => conflict("time_off_notice_overlaps")) },
      listOf([UPCOMING]),
    );
    await fillNew(user, "2027-01-12", "2027-01-14", "重なる");
    await user.click(saveNew());

    expect(await screen.findByText(MSG.overlaps)).toBeInTheDocument();
    expect(api.createMyCoachTimeOffNotice).toHaveBeenCalledTimes(1);
    expect([startField(), endField()].some((el) => el.getAttribute("aria-invalid") === "true")).toBe(true);
    expect(messageField().getAttribute("aria-invalid")).not.toBe("true");
    expect(startField()).toHaveValue("2027-01-12");
    expect(endField()).toHaveValue("2027-01-14");
    expect(messageField()).toHaveValue("重なる");
    // 日付の欄より後ろ（下）にある
    expect(endField().compareDocumentPosition(screen.getByText(MSG.overlaps)) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(messageField().compareDocumentPosition(screen.getByText(MSG.overlaps)) & Node.DOCUMENT_POSITION_FOLLOWING).toBeFalsy();
  });

  test("直すときの重なり（PUT の 409）も日付の欄の下に出る", async () => {
    const { user } = await openSlotsTab(
      { updateMyCoachTimeOffNotice: vi.fn<CoachApi["updateMyCoachTimeOffNotice"]>(async () => conflict("time_off_notice_overlaps")) },
      listOf([UPCOMING]),
    );
    await user.click(await screen.findByRole("button", { name: "期間を直す" }));
    setDate(endField(), "2027-01-20");
    await user.click(saveEdit());
    expect(await screen.findByText(MSG.overlaps)).toBeInTheDocument();
    expect(endField()).toHaveValue("2027-01-20");
  });

  test("画面を開いたままお休みが始まっていた（409 time_off_notice_started）: 知らせを出し、一覧を読み直し、入れた値は消えない", async () => {
    const { api, user } = await openSlotsTab(
      { updateMyCoachTimeOffNotice: vi.fn<CoachApi["updateMyCoachTimeOffNotice"]>(async () => conflict("time_off_notice_started")) },
      listOf([UPCOMING]),
    );
    await user.click(await screen.findByRole("button", { name: "期間を直す" }));
    setDate(startField(), "2027-01-12");
    await user.clear(messageField());
    await user.type(messageField(), "書き直し");
    await user.click(saveEdit());

    expect(await screen.findByText(MSG.started)).toBeInTheDocument();
    await waitFor(() => expect(api.listMyCoachTimeOffNotices).toHaveBeenCalledTimes(2));
    expect(messageField()).toHaveValue("書き直し");
    expect(startField()).toHaveValue("2027-01-12");
  });

  // 契約の一覧は終わっていない予告だけを返す。読み直しでは終わった予告が一覧から消える
  const listThenWithout = () =>
    vi
      .fn<CoachApi["listMyCoachTimeOffNotices"]>()
      .mockResolvedValueOnce({ ok: true, data: listOf([UPCOMING]), clockOffsetMs: SERVER_NOW - DEVICE_NOW })
      .mockResolvedValue({ ok: true, data: listOf([]), clockOffsetMs: SERVER_NOW - DEVICE_NOW });

  test("画面を開いたまま予告が終わっていた（409 time_off_notice_ended）: 読み直しで行もフォームも消えても、知らせは欄の頭に残る", async () => {
    const { api, user } = await openSlotsTab({
      listMyCoachTimeOffNotices: listThenWithout(),
      updateMyCoachTimeOffNotice: vi.fn<CoachApi["updateMyCoachTimeOffNotice"]>(async () => conflict("time_off_notice_ended")),
    });
    await user.click(await screen.findByRole("button", { name: "期間を直す" }));
    setDate(endField(), "2027-01-20");
    await user.click(saveEdit());
    await waitFor(() => expect(api.listMyCoachTimeOffNotices).toHaveBeenCalledTimes(2));
    expect(await screen.findByText(MSG.ended)).toBeInTheDocument();
    expect(screen.queryByText("大会の引率です。")).toBeNull();
    expect(screen.queryByText("休みの予告を直す")).toBeNull();
    expect(screen.queryByRole("button", { name: "直した内容を残す" })).toBeNull();
  });

  test("取り消しで 409 time_off_notice_ended が返ったら、読み直しで行が消えても知らせは欄の頭に残り、取り消しの成功の文は出ない", async () => {
    const { api, user } = await openSlotsTab({
      listMyCoachTimeOffNotices: listThenWithout(),
      withdrawMyCoachTimeOffNotice: vi.fn<CoachApi["withdrawMyCoachTimeOffNotice"]>(async () => conflict("time_off_notice_ended")),
    });
    await user.click(await screen.findByRole("button", { name: "取り消す" }));
    await waitFor(() => expect(api.listMyCoachTimeOffNotices).toHaveBeenCalledTimes(2));
    expect(await screen.findByText(MSG.ended)).toBeInTheDocument();
    expect(screen.queryByText("大会の引率です。")).toBeNull();
    expect(screen.queryByText(MSG.withdrawn)).toBeNull();
  });

  test("サーバーの 422（validation_failed）でも入れた値は消えず、失敗の知らせが出て、API の誤りを成功に見せない", async () => {
    const { user } = await openSlotsTab(
      {
        createMyCoachTimeOffNotice: vi.fn<CoachApi["createMyCoachTimeOffNotice"]>(async () => ({
          ok: false,
          message: "入力を確かめてください。",
          code: "validation_failed",
        })),
      },
      listOf([]),
    );
    await fillNew(user, "2027-01-20", "2027-01-26", "ひとこと");
    await user.click(saveNew());
    await waitFor(() => expect(screen.queryByText(MSG.created)).not.toBeInTheDocument());
    expect(await screen.findByRole("button", { name: "予告を残す" })).toBeEnabled();
    expect(startField()).toHaveValue("2027-01-20");
    expect(endField()).toHaveValue("2027-01-26");
    expect(messageField()).toHaveValue("ひとこと");
    expect(screen.getByText(/入れた内容はそのままです|入力を確かめてください/)).toBeInTheDocument();
  });
});

describe("守る: coach-publishes-weekly-slots（同じ予約枠タブ）", () => {
  test("欄を足しても、公開フォーム（枠を公開）と「毎週まとめて公開する」が残り、確認のダイアログは出ない", async () => {
    await openSlotsTab();
    await screen.findByRole("button", { name: "期間を直す" });
    expect(screen.getByRole("button", { name: "枠を公開" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "毎週まとめて公開する" })).toBeEnabled();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  test("ほかのタブ（対応待ち）には休みの予告の欄も、一覧の取得も出ない", async () => {
    const api = mockApi();
    render(<CoachHome token="mock.coach.x" />);
    await screen.findByRole("tab", { name: "予約枠" });
    expect(screen.queryByRole("heading", { name: "休みの予告" })).not.toBeInTheDocument();
    expect(api.listMyCoachTimeOffNotices).not.toHaveBeenCalled();
  });
});
