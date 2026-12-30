// コーチの予約枠タブ「毎週まとめて公開する」画面（/coach?tab=slots&view=bulk。ADR 0021・tk-125）の受け入れの試験。
// 画面の決めの正本は設計書 t-633 版 2 の §3「画面の細かい決め」と §6。実装の前に書いたので、実装が無い間は
// 「@/components/coach/BulkPublishSlots が無い」で落ちる。
//
// 実装に求める接合点（この試験が先に決めた。provisional に記録）:
//   - `BulkPublishSlots({ api, onBack })`  api は CoachApi の listMyLessonMenus・previewWeeklySlots・publishWeeklySlots
//   - 欄のラベル: スポーツ・レッスンメニュー・曜日・開始時刻・終了時刻・定員・最初の日・週数。ボタン: 内容を確かめる
//   - 週数の選択肢の value は数（"4"）。選べない週数は option が無いか disabled
//   - 行は <li> か <tr>。日時は「10/28（水）10:00〜11:00」の 1 つの文字列（日本時間）。行の操作は「10/28（水）を外す」「…を戻す」
//   - 確認のダイアログは ConfirmDialog（role=alertdialog・題は「n 件のスロットを公開する」）
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { BulkPublishSlots } from "@/components/coach/BulkPublishSlots";

const COACH_ID = "22222222-2222-4222-8222-222222222222";
const WEEK = 7 * 24 * 60 * 60 * 1000;
// 2026-10-20（火）12:00 JST。最初の日の 10/28（水）はこの 8 日後。
const NOW = new Date("2026-10-20T03:00:00Z");
// 第 1 回 = 2026-10-28（水）10:00 JST。サーバーの返し方（UTC の Z）にしておく。画面は日本時間で出す。
const FIRST_START = Date.parse("2026-10-28T01:00:00Z");

type Outcome = Schemas["WeeklySlotOutcome"];
const DAYS = ["10/28（水）", "11/4（水）", "11/11（水）", "11/18（水）"] as const;
const TIME = "10:00〜11:00";

function occurrence(week: number, outcome: Outcome): Schemas["WeeklySlotOccurrence"] {
  const start = FIRST_START + week * WEEK;
  return {
    starts_at: new Date(start).toISOString(),
    ends_at: new Date(start + 60 * 60 * 1000).toISOString(),
    outcome,
    ...(outcome === "published" ? { slot_id: `c0000000-0000-4000-8000-00000000000${week}` } : {}),
    ...(outcome === "overlaps" ? { overlapping_slot_id: "d0000000-0000-4000-8000-000000000001" } : {}),
  };
}

function preview(...outcomes: Outcome[]): Schemas["WeeklySlotPreview"] {
  return {
    occurrences: outcomes.map((outcome, week) => occurrence(week, outcome)),
    publishable_count: outcomes.filter((outcome) => outcome === "publishable").length,
  };
}

function published(...outcomes: Outcome[]): Schemas["WeeklySlotPublicationResult"] {
  return {
    occurrences: outcomes.map((outcome, week) => occurrence(week, outcome)),
    published_count: outcomes.filter((outcome) => outcome === "published").length,
  };
}

const ALL_PUBLISHABLE = preview("publishable", "publishable", "publishable", "publishable");

function noMenus() {
  return vi.fn<CoachApi["listMyLessonMenus"]>(async () => ({
    ok: true,
    data: { coach_id: COACH_ID, lesson_menus: [] },
  }));
}

type Api = Pick<CoachApi, "listMyLessonMenus" | "previewWeeklySlots" | "publishWeeklySlots">;

function renderBulk(api: Partial<Api> = {}, onBack = vi.fn()) {
  const full: Api = {
    listMyLessonMenus: noMenus(),
    previewWeeklySlots: vi.fn<CoachApi["previewWeeklySlots"]>(async () => ({ ok: true, data: ALL_PUBLISHABLE })),
    publishWeeklySlots: vi.fn<CoachApi["publishWeeklySlots"]>(),
    ...api,
  };
  render(<BulkPublishSlots api={full} onBack={onBack} />);
  return { api: full, onBack };
}

function previewReturning(data: Schemas["WeeklySlotPreview"]) {
  return vi.fn<CoachApi["previewWeeklySlots"]>(async () => ({ ok: true, data }));
}

type User = ReturnType<typeof userEvent.setup>;

interface Conditions {
  firstDay?: string;
  weekday?: string;
  start?: string;
  end?: string;
  weeks?: number;
}

async function fillConditions(user: User, c: Conditions = {}) {
  const { firstDay = "2026-10-28", weekday = "水", start = "10:00", end = "11:00", weeks = 4 } = c;
  await user.selectOptions(screen.getByLabelText("スポーツ"), "テニス");
  await user.selectOptions(screen.getByLabelText("曜日"), weekday);
  await user.type(screen.getByLabelText("開始時刻"), start);
  await user.type(screen.getByLabelText("終了時刻"), end);
  await user.type(screen.getByLabelText("最初の日"), firstDay);
  await user.selectOptions(screen.getByLabelText("週数"), String(weeks));
}

async function check(user: User, conditions?: Conditions) {
  await fillConditions(user, conditions);
  await user.click(screen.getByRole("button", { name: "内容を確かめる" }));
  await screen.findByRole("button", { name: `${DAYS[0]}を外す` });
}

/** 日ごとの一覧の、その日の行（日時の文字列を持つ <li> か <tr>）。 */
function rowOf(day: (typeof DAYS)[number]): HTMLElement {
  const row = screen.getAllByText(new RegExp(`${day.replace(/[（）]/g, "\\$&")}\\s*${TIME}`))[0]!.closest("li, tr");
  if (!row) throw new Error(`${day} の行が無い`);
  return row as HTMLElement;
}

/** 「公開する」の主のボタン（「4 件を公開する」。0 件のときの名前は決めない）。ダイアログが開いているときはその外。 */
function publishButton() {
  return screen.getByRole("button", { name: /^(\d+ 件を)?公開する$/ });
}

async function publishFromDialog(user: User) {
  await user.click(publishButton());
  const dialog = await screen.findByRole("alertdialog");
  await user.click(within(dialog).getByRole("button", { name: /件を公開する$/ }));
}

beforeEach(() => {
  // Date だけを固定する（userEvent・waitFor のタイマーは本物のまま）。
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(NOW);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("条件から確かめる（first_starts_at は日本時間・プレビューに excluded_starts_at を載せない）", () => {
  test("条件を入れて「内容を確かめる」を押すと、日本時間の +09:00 で組んだ条件でプレビューを呼び、日ごとの一覧を出す", async () => {
    const user = userEvent.setup();
    const { api } = renderBulk();
    expect(screen.getByRole("heading", { name: "毎週まとめて公開する" })).toBeInTheDocument();
    // 条件が揃うまでは押せない
    expect(screen.getByRole("button", { name: "内容を確かめる" })).toBeDisabled();

    await check(user);

    expect(api.previewWeeklySlots).toHaveBeenCalledTimes(1);
    const body = vi.mocked(api.previewWeeklySlots).mock.calls[0]![0];
    expect(body).toMatchObject({
      sport: "tennis",
      first_starts_at: "2026-10-28T10:00:00+09:00",
      first_ends_at: "2026-10-28T11:00:00+09:00",
      weeks: 4,
    });
    // プレビューは全部の回を判定して返す。外す週は画面の中で扱い、依頼には載せない。
    expect(body).not.toHaveProperty("excluded_starts_at");
    for (const day of DAYS) expect(rowOf(day)).toHaveTextContent(`${day}${TIME}`);
    expect(screen.getByText(/毎週水曜 10:00〜11:00 のスロットを 4 件公開します。/)).toBeInTheDocument();
    expect(publishButton()).toHaveAccessibleName("4 件を公開する");
    // 列の見出しは「公開する」でなく「この週」
    expect(screen.getAllByText("この週").length).toBeGreaterThan(0);
  });

  test("最初の日が曜日に合わなければ次のその曜日にする（helper に出し、依頼にもその日を使う）", async () => {
    const user = userEvent.setup();
    const { api } = renderBulk();
    // 10/26 は月曜。曜日は水 → 10/28
    await fillConditions(user, { firstDay: "2026-10-26" });
    expect(screen.getByText(/最初に公開されるのは 10\/28（水）です/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "内容を確かめる" }));
    await screen.findByRole("button", { name: `${DAYS[0]}を外す` });
    expect(vi.mocked(api.previewWeeklySlots).mock.calls[0]![0]).toMatchObject({
      first_starts_at: "2026-10-28T10:00:00+09:00",
      first_ends_at: "2026-10-28T11:00:00+09:00",
    });
  });

  test("曜日が過ぎた日（木）を最初の日にすると、次の週の水曜（11/4）から", async () => {
    const user = userEvent.setup();
    const { api } = renderBulk();
    await fillConditions(user, { firstDay: "2026-10-29" });
    expect(screen.getByText(/最初に公開されるのは 11\/4（水）です/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "内容を確かめる" }));
    await vi.waitFor(() => expect(api.previewWeeklySlots).toHaveBeenCalledTimes(1));
    expect(vi.mocked(api.previewWeeklySlots).mock.calls[0]![0].first_starts_at).toBe("2026-11-04T10:00:00+09:00");
  });

  // ブラウザの時間帯を変えても同じ文字列になる（toISOString に頼らない）。
  describe.each([
    { tz: "UTC", offset: 0 },
    { tz: "America/Los_Angeles", offset: 420 },
    { tz: "Asia/Tokyo", offset: -540 },
    { tz: "Pacific/Kiritimati", offset: -840 },
  ])("ブラウザの時間帯が $tz", ({ tz, offset }) => {
    const originalTz = process.env.TZ;
    beforeEach(() => {
      process.env.TZ = tz;
    });
    afterEach(() => {
      if (originalTz === undefined) delete process.env.TZ;
      else process.env.TZ = originalTz;
    });

    test.each([
      ["10:00", "11:00", "2026-10-28T10:00:00+09:00", "2026-10-28T11:00:00+09:00"],
      // 日本時間の 0 時台は UTC では前の日になる
      ["00:30", "01:30", "2026-10-28T00:30:00+09:00", "2026-10-28T01:30:00+09:00"],
    ])("開始 %s・終了 %s は +09:00 の同じ文字列で送る", async (start, end, startsAt, endsAt) => {
      expect(new Date("2026-10-28T01:00:00Z").getTimezoneOffset()).toBe(offset);
      const user = userEvent.setup();
      const { api } = renderBulk();
      await check(user, { start, end });
      const body = vi.mocked(api.previewWeeklySlots).mock.calls[0]![0];
      expect(body.first_starts_at).toBe(startsAt);
      expect(body.first_ends_at).toBe(endsAt);
    });

    test("まとめ公開の依頼の first_starts_at も同じ（外した週は開始の瞬間で指す）", async () => {
      const user = userEvent.setup();
      const publishWeeklySlots = vi.fn<CoachApi["publishWeeklySlots"]>(async () => ({
        ok: true,
        data: published("published", "excluded", "published", "published"),
      }));
      renderBulk({ publishWeeklySlots });
      await check(user);
      await user.click(screen.getByRole("button", { name: `${DAYS[1]}を外す` }));
      await publishFromDialog(user);
      const body = publishWeeklySlots.mock.calls[0]![0];
      expect(body.first_starts_at).toBe("2026-10-28T10:00:00+09:00");
      expect(body.excluded_starts_at!.map((value) => Date.parse(value))).toEqual([FIRST_START + WEEK]);
    });
  });

  test("レッスンメニューを選ぶと、終了は開始＋メニューの時間（日本時間）で決まり、終了時刻は読み取り専用", async () => {
    const user = userEvent.setup();
    const menu: Schemas["LessonMenu"] = {
      lesson_menu_id: "a0000000-0000-4000-8000-000000000002",
      coach_id: COACH_ID,
      sport: "tennis",
      lesson_type: "live_lesson",
      name: "サーブ特訓",
      description: "",
      duration_minutes: 90,
      is_published: true,
      created_at: "2026-10-01T01:00:00Z",
    };
    const listMyLessonMenus = vi.fn<CoachApi["listMyLessonMenus"]>(async () => ({
      ok: true,
      data: { coach_id: COACH_ID, lesson_menus: [menu] },
    }));
    const { api } = renderBulk({ listMyLessonMenus });
    await user.selectOptions(screen.getByLabelText("スポーツ"), "テニス");
    await user.selectOptions(await screen.findByLabelText("レッスンメニュー"), menu.lesson_menu_id);
    expect(screen.getByLabelText("終了時刻")).toHaveAttribute("readonly");
    await user.selectOptions(screen.getByLabelText("曜日"), "水");
    await user.type(screen.getByLabelText("開始時刻"), "10:00");
    await user.type(screen.getByLabelText("最初の日"), "2026-10-28");
    await user.selectOptions(screen.getByLabelText("週数"), "4");
    await user.click(screen.getByRole("button", { name: "内容を確かめる" }));
    await screen.findByRole("button", { name: `${DAYS[0]}を外す` });
    expect(vi.mocked(api.previewWeeklySlots).mock.calls[0]![0]).toMatchObject({
      lesson_menu_id: menu.lesson_menu_id,
      first_ends_at: "2026-10-28T11:30:00+09:00",
    });
  });

  test("プレビューが読めなかったときは一覧を出さず、直し方と「もう一度確かめる」を出す（確かめていない一覧で公開させない）", async () => {
    const user = userEvent.setup();
    const previewWeeklySlots = vi
      .fn<CoachApi["previewWeeklySlots"]>()
      .mockResolvedValueOnce({ ok: false, message: "サーバーに接続できません。" })
      .mockResolvedValueOnce({ ok: true, data: ALL_PUBLISHABLE });
    renderBulk({ previewWeeklySlots });
    await fillConditions(user);
    await user.click(screen.getByRole("button", { name: "内容を確かめる" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "内容を確かめられませんでした。通信を確かめて、もう一度お試しください。",
    );
    expect(screen.queryByRole("button", { name: /を外す$/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /公開する$/ })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "もう一度確かめる" }));
    expect(await screen.findByRole("button", { name: `${DAYS[0]}を外す` })).toBeInTheDocument();
    expect(previewWeeklySlots).toHaveBeenCalledTimes(2);
  });
});

describe("週数（2〜12・366 日を超える週数は選べない）", () => {
  function selectableWeekValues(): number[] {
    return within(screen.getByLabelText("週数"))
      .getAllByRole("option")
      .filter((option) => !(option as HTMLOptionElement).disabled)
      .map((option) => Number((option as HTMLOptionElement).value));
  }

  test("最初の日が近ければ 2〜12 が選べ、初期値は 4", () => {
    renderBulk();
    expect(selectableWeekValues()).toEqual([2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    expect(screen.getByLabelText("週数")).toHaveValue("4");
  });

  test("最後の回が今から 366 日を超える週数は選べない（2027-09-22 始まりなら 5 週まで）", async () => {
    const user = userEvent.setup();
    renderBulk();
    await user.selectOptions(screen.getByLabelText("曜日"), "水");
    await user.type(screen.getByLabelText("開始時刻"), "10:00");
    await user.type(screen.getByLabelText("最初の日"), "2027-09-22");
    expect(selectableWeekValues()).toEqual([2, 3, 4, 5]);
  });

  test("366 日ちょうど近くの境目: 2027-10-13 始まりなら 2 週だけ", async () => {
    const user = userEvent.setup();
    renderBulk();
    await user.selectOptions(screen.getByLabelText("曜日"), "水");
    await user.type(screen.getByLabelText("開始時刻"), "10:00");
    await user.type(screen.getByLabelText("最初の日"), "2027-10-13");
    expect(selectableWeekValues()).toEqual([2]);
  });
});

describe("外す・戻す", () => {
  test("外すと冒頭の 1 文と「n 件を公開する」の件数が減り、外した行に「公開しない」が出て、読み上げの名前に日付が入る", async () => {
    const user = userEvent.setup();
    renderBulk();
    await check(user);
    expect(rowOf(DAYS[1])).not.toHaveTextContent("公開しない");

    const remove = screen.getByRole("button", { name: "11/4（水）を外す" });
    expect(remove).toHaveTextContent("外す");
    await user.click(remove);

    expect(screen.getByText(/スロットを 3 件公開します。/)).toBeInTheDocument();
    expect(publishButton()).toHaveAccessibleName("3 件を公開する");
    expect(rowOf(DAYS[1])).toHaveTextContent("公開しない");
    // 外した行は「戻す」になる（読み上げに日付）
    const restore = screen.getByRole("button", { name: "11/4（水）を戻す" });
    expect(restore).toHaveTextContent("戻す");
    expect(screen.queryByRole("button", { name: "11/4（水）を外す" })).not.toBeInTheDocument();
    // ほかの行は変わらない
    expect(rowOf(DAYS[0])).not.toHaveTextContent("公開しない");

    await user.click(restore);
    expect(screen.getByText(/スロットを 4 件公開します。/)).toBeInTheDocument();
    expect(publishButton()).toHaveAccessibleName("4 件を公開する");
    expect(rowOf(DAYS[1])).not.toHaveTextContent("公開しない");
  });

  test("全部外すと「公開する」が無効になり、「公開できる週がありません。条件を変えてください。」を出す", async () => {
    const user = userEvent.setup();
    renderBulk();
    await check(user);
    for (const day of DAYS) await user.click(screen.getByRole("button", { name: `${day}を外す` }));

    expect(publishButton()).toBeDisabled();
    expect(screen.getByText("公開できる週がありません。条件を変えてください。")).toBeInTheDocument();
    // 1 つ戻せばまた押せる
    await user.click(screen.getByRole("button", { name: `${DAYS[2]}を戻す` }));
    expect(publishButton()).toBeEnabled();
    expect(publishButton()).toHaveAccessibleName("1 件を公開する");
  });

  test("確かめた結果で公開できる週が 0 件（全部重なり）なら、行は外せず、公開は押せない", async () => {
    const user = userEvent.setup();
    renderBulk({ previewWeeklySlots: previewReturning(preview("overlaps", "overlaps", "overlaps", "overlaps")) });
    await fillConditions(user);
    await user.click(screen.getByRole("button", { name: "内容を確かめる" }));

    expect(await screen.findByText("公開できる週がありません。条件を変えてください。")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /を外す$/ })).not.toBeInTheDocument();
    expect(publishButton()).toBeDisabled();
  });
});

describe("outcome ごとの行の文言（確かめる段）", () => {
  test.each<[Outcome, string, string]>([
    ["publishable", "公開できます", "外す"],
    ["overlaps", "すでに枠があります（重なるため公開されません）", ""],
    ["starts_in_the_past", "過去の日時です（公開されません）", ""],
    ["starts_too_far_ahead", "1 年より先の日時です（公開されません）", ""],
  ])("%s → 「%s」。公開できない行は外せない（操作は無く、列は「—」）", async (outcome, label, action) => {
    const user = userEvent.setup();
    renderBulk({ previewWeeklySlots: previewReturning(preview(outcome, "publishable", "publishable", "publishable")) });
    await fillConditions(user);
    await user.click(screen.getByRole("button", { name: "内容を確かめる" }));
    await screen.findAllByText(label);

    const row = rowOf(DAYS[0]);
    expect(row).toHaveTextContent(label);
    if (action) {
      expect(within(row).getByRole("button", { name: `${DAYS[0]}を${action}` })).toBeInTheDocument();
    } else {
      expect(within(row).queryByRole("button")).not.toBeInTheDocument();
      expect(row).toHaveTextContent("—");
      // 公開の件数から引く
      expect(screen.getByText(/スロットを 3 件公開します。/)).toBeInTheDocument();
    }
  });
});

describe("条件を変えると確認の一覧が消える", () => {
  test.each<[string, (user: User) => Promise<void>]>([
    ["定員", (user) => user.selectOptions(screen.getByLabelText("定員"), "2")],
    ["週数", (user) => user.selectOptions(screen.getByLabelText("週数"), "5")],
    ["開始時刻", async (user) => {
      await user.clear(screen.getByLabelText("開始時刻"));
      await user.type(screen.getByLabelText("開始時刻"), "09:00");
    }],
    ["スポーツ", (user) => user.selectOptions(screen.getByLabelText("スポーツ"), "ゴルフ")],
  ])("%sを変えると一覧・件数・公開するが消え、「内容を確かめる」を押し直すまで公開できない", async (_name, change) => {
    const user = userEvent.setup();
    const { api } = renderBulk();
    await check(user);
    expect(publishButton()).toBeInTheDocument();

    await change(user);

    expect(screen.queryByRole("button", { name: /を外す$/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/スロットを \d+ 件公開します。/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /公開する$/ })).not.toBeInTheDocument();
    expect(api.publishWeeklySlots).not.toHaveBeenCalled();
  });

  test("押し直した新しい一覧に同じ開始の回があれば、外したまま残す（開始時刻で指す）", async () => {
    const user = userEvent.setup();
    const { api } = renderBulk();
    await check(user);
    await user.click(screen.getByRole("button", { name: `${DAYS[1]}を外す` }));
    await user.selectOptions(screen.getByLabelText("定員"), "2");
    expect(screen.queryByRole("button", { name: /を戻す$/ })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "内容を確かめる" }));
    expect(await screen.findByRole("button", { name: `${DAYS[1]}を戻す` })).toBeInTheDocument();
    expect(api.previewWeeklySlots).toHaveBeenCalledTimes(2);
    expect(screen.getByText(/スロットを 3 件公開します。/)).toBeInTheDocument();
  });
});

describe("確認のダイアログと公開の依頼（外した週の開始時刻が入る）", () => {
  test("「公開する」で確認のダイアログが出る。件数入りの題と本文、「やめる」では依頼しない", async () => {
    const user = userEvent.setup();
    const { api } = renderBulk();
    await check(user);
    await user.click(screen.getByRole("button", { name: `${DAYS[1]}を外す` }));
    await user.click(publishButton());

    const dialog = await screen.findByRole("alertdialog", { name: "3 件のスロットを公開する" });
    expect(dialog).toHaveTextContent("毎週水曜 10:00〜11:00 のテニスのスロットを");
    expect(dialog).toHaveTextContent("10/28（水）から 11/18（水）まで 3 件公開します。");
    expect(dialog).toHaveTextContent("公開すると生徒が予約できるようになります。");
    await user.click(within(dialog).getByRole("button", { name: "やめる" }));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(api.publishWeeklySlots).not.toHaveBeenCalled();
    // やめたら外した週も残る
    expect(screen.getByRole("button", { name: `${DAYS[1]}を戻す` })).toBeInTheDocument();
  });

  test("確認で公開すると、条件と外した週の開始時刻（excluded_starts_at）を載せて 1 回だけ依頼する。二重に押しても 1 回", async () => {
    const user = userEvent.setup();
    let release: (value: Awaited<ReturnType<CoachApi["publishWeeklySlots"]>>) => void = () => {};
    const publishWeeklySlots = vi.fn<CoachApi["publishWeeklySlots"]>(
      () => new Promise((resolve) => (release = resolve)),
    );
    renderBulk({ publishWeeklySlots });
    await check(user);
    await user.click(screen.getByRole("button", { name: `${DAYS[1]}を外す` }));
    await user.click(screen.getByRole("button", { name: `${DAYS[3]}を外す` }));
    await user.click(publishButton());
    const dialog = await screen.findByRole("alertdialog");
    await user.dblClick(within(dialog).getByRole("button", { name: "2 件を公開する" }));

    expect(publishWeeklySlots).toHaveBeenCalledTimes(1);
    const body = publishWeeklySlots.mock.calls[0]![0];
    expect(body).toMatchObject({
      sport: "tennis",
      first_starts_at: "2026-10-28T10:00:00+09:00",
      first_ends_at: "2026-10-28T11:00:00+09:00",
      weeks: 4,
    });
    expect(body.excluded_starts_at!.map((value) => Date.parse(value)).sort()).toEqual([
      FIRST_START + WEEK,
      FIRST_START + 3 * WEEK,
    ]);
    release({ ok: true, data: published("published", "excluded", "published", "excluded") });
    expect(await screen.findByRole("status")).toHaveTextContent("2 件のスロットを公開しました。");
  });

  test("外した週がなければ excluded_starts_at は空か無い", async () => {
    const user = userEvent.setup();
    const publishWeeklySlots = vi.fn<CoachApi["publishWeeklySlots"]>(async () => ({
      ok: true,
      data: published("published", "published", "published", "published"),
    }));
    renderBulk({ publishWeeklySlots });
    await check(user);
    await publishFromDialog(user);
    await screen.findByRole("status");
    expect(publishWeeklySlots.mock.calls[0]![0].excluded_starts_at ?? []).toEqual([]);
  });
});

describe("公開の応答ごとの知らせと一覧（設計書 §3 の表の 5 行）", () => {
  const FAILED_CONNECTION = "スロットを公開できませんでした。通信を確かめて、もう一度公開してください。";

  async function publishWith(
    result: Awaited<ReturnType<CoachApi["publishWeeklySlots"]>>,
    options: { exclude?: number[]; onBack?: () => void } = {},
  ) {
    const user = userEvent.setup();
    const publishWeeklySlots = vi.fn<CoachApi["publishWeeklySlots"]>(async () => result);
    const rendered = renderBulk({ publishWeeklySlots }, options.onBack as never);
    await check(user);
    for (const week of options.exclude ?? []) {
      await user.click(screen.getByRole("button", { name: `${DAYS[week]}を外す` }));
    }
    await publishFromDialog(user);
    return { user, publishWeeklySlots, ...rendered };
  }

  test("1 行目 200・全件（published_count が対象の数と同じ）: 成功の知らせ「n 件のスロットを公開しました。」と「予約枠に戻る」。一覧は公開しました／公開しない", async () => {
    const { user, onBack } = await publishWith(
      { ok: true, data: published("published", "excluded", "published", "published") },
      { exclude: [1] },
    );

    const notice = await screen.findByRole("status");
    expect(notice).toHaveTextContent("3 件のスロットを公開しました。");
    expect(rowOf(DAYS[0])).toHaveTextContent("公開しました");
    expect(rowOf(DAYS[1])).toHaveTextContent("公開しない");
    expect(rowOf(DAYS[2])).toHaveTextContent("公開しました");
    expect(screen.queryByText(/通信を確かめて/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "予約枠に戻る" }));
    expect(onBack).toHaveBeenCalled();
  });

  test("2 行目 200・一部（1 件以上で対象より少ない）: 失敗 inline「n 件のうち m 件を公開しました。10/28（水）は別のスロットと重なり公開できませんでした。」。一覧は結果の状態", async () => {
    await publishWith({ ok: true, data: published("overlaps", "published", "published", "published") });

    const notice = await screen.findByRole("alert");
    expect(notice).toHaveTextContent(
      "4 件のうち 3 件を公開しました。10/28（水）は別のスロットと重なり公開できませんでした。",
    );
    expect(notice).not.toHaveTextContent("通信を確かめて");
    expect(rowOf(DAYS[0])).toHaveTextContent("公開できませんでした");
    expect(rowOf(DAYS[1])).toHaveTextContent("公開しました");
    // 直す手がかり
    expect(screen.getByText(/ほかの時間を選んで 1 件ずつ公開できます/)).toBeInTheDocument();
  });

  test("3 行目 200・published_count が 0（過去・重なりが混ざる）: 5xx の文を出さず「公開できたスロットはありませんでした。どの週も、別のスロットと重なっているか公開できない日時です。」", async () => {
    const { user, onBack } = await publishWith(
      { ok: true, data: published("overlaps", "starts_in_the_past", "overlaps", "starts_too_far_ahead") },
    );

    const notice = await screen.findByRole("alert");
    expect(notice).toHaveTextContent("公開できたスロットはありませんでした。");
    expect(notice).toHaveTextContent("どの週も、別のスロットと重なっているか公開できない日時です。");
    expect(notice).not.toHaveTextContent("どの週も別のスロットと重なっていました。");
    expect(screen.getByText(/ほかの時間を選んで 1 件ずつ公開できます/)).toBeInTheDocument();
    // 5xx の文は 200 の 0 件では出さない
    expect(screen.queryByText(/通信を確かめて/)).not.toBeInTheDocument();
    expect(screen.queryByText(/もう一度公開してください/)).not.toBeInTheDocument();
    // 一覧は結果の状態。題は「結果」。「予約枠に戻る」と「条件を直す」を出す
    expect(screen.getByRole("heading", { name: "結果" })).toBeInTheDocument();
    for (const day of DAYS) expect(rowOf(day)).toHaveTextContent("公開できませんでした");
    expect(screen.getByRole("button", { name: "条件を直す" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "予約枠に戻る" }));
    expect(onBack).toHaveBeenCalled();
  });

  test("3 行目の続き: 外した週を除く全部が overlaps のときは 2 文目が「どの週も別のスロットと重なっていました。」", async () => {
    await publishWith(
      { ok: true, data: published("overlaps", "excluded", "overlaps", "overlaps") },
      { exclude: [1] },
    );

    const notice = await screen.findByRole("alert");
    expect(notice).toHaveTextContent("公開できたスロットはありませんでした。どの週も別のスロットと重なっていました。");
    expect(notice).not.toHaveTextContent("別のスロットと重なっているか公開できない日時です");
    expect(screen.queryByText(/通信を確かめて/)).not.toBeInTheDocument();
    expect(rowOf(DAYS[1])).toHaveTextContent("公開しない");
    expect(rowOf(DAYS[0])).toHaveTextContent("公開できませんでした");
  });

  test("4 行目 422: 「スロットを公開できませんでした。」＋サーバーの理由。一覧は確認のときのまま（外した状態も残り、結果の状態にしない）", async () => {
    const { user } = await publishWith(
      { ok: false, code: "validation_failed", message: "開始が過去の回があります（テスト）。" },
      { exclude: [1] },
    );

    const notice = await screen.findByRole("alert");
    expect(notice).toHaveTextContent("スロットを公開できませんでした。");
    expect(notice).toHaveTextContent("開始が過去の回があります（テスト）。");
    expect(notice).not.toHaveTextContent("通信を確かめて");
    // 確認のときの一覧のまま: 外した状態が残り、操作もできる。結果の題・状態にならない
    expect(screen.getByRole("button", { name: `${DAYS[1]}を戻す` })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: `${DAYS[0]}を外す` })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "結果" })).not.toBeInTheDocument();
    expect(screen.queryByText("公開しました")).not.toBeInTheDocument();
    // 入れた条件は残り、もう一度公開できる
    expect(screen.getByLabelText("開始時刻")).toHaveValue("10:00");
    expect(publishButton()).toBeEnabled();
    await user.click(publishButton());
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
  });

  test.each([
    ["5xx（code なし）", { ok: false, message: "サーバーでエラーが発生しました。" }],
    ["通信の失敗", { ok: false, message: "サーバーに接続できません。" }],
  ] as const)("5 行目 %s: 「通信を確かめて、もう一度公開してください。」。一覧は確認のときのまま、条件と外した週も残る", async (_name, failure) => {
    const { publishWeeklySlots } = await publishWith(failure, { exclude: [2] });

    const notice = await screen.findByRole("alert");
    expect(notice).toHaveTextContent(FAILED_CONNECTION);
    expect(screen.queryByRole("heading", { name: "結果" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "内容の確認" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: `${DAYS[2]}を戻す` })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: `${DAYS[0]}を外す` })).toBeInTheDocument();
    expect(screen.getByLabelText("最初の日")).toHaveValue("2026-10-28");
    expect(publishButton()).toHaveAccessibleName("3 件を公開する");
    expect(publishWeeklySlots).toHaveBeenCalledTimes(1);
  });
});

describe("結果の段の行の文言（outcome ごと）", () => {
  test.each<[Outcome, string, string]>([
    ["overlaps", "重なり", "別のスロットと重なり"],
    ["starts_in_the_past", "過去", "過去の日時"],
    ["starts_too_far_ahead", "1 年より先", "1 年より先の日時"],
  ])("%s の行は「公開できませんでした」と理由（%s）を出す。公開できた行は「公開しました」", async (outcome, keyword) => {
    const user = userEvent.setup();
    const publishWeeklySlots = vi.fn<CoachApi["publishWeeklySlots"]>(async () => ({
      ok: true,
      data: published(outcome, "published", "published", "published"),
    }));
    renderBulk({ publishWeeklySlots });
    await check(user);
    await publishFromDialog(user);
    await screen.findByRole("alert");

    const failed = rowOf(DAYS[0]);
    expect(failed).toHaveTextContent("公開できませんでした");
    expect(failed).toHaveTextContent(keyword);
    expect(rowOf(DAYS[1])).toHaveTextContent("公開しました");
    expect(rowOf(DAYS[1])).not.toHaveTextContent("公開できませんでした");
    // 結果の行には外す・戻すを出さない（もう公開した後）
    expect(screen.queryByRole("button", { name: /を外す$|を戻す$/ })).not.toBeInTheDocument();
  });
});

describe("入口と、1 件の公開は変えない", () => {
  test("「毎週まとめて公開する」の画面から「予約枠に戻る」で予約枠のタブ（枠を公開）に戻る", async () => {
    const user = userEvent.setup();
    const { onBack } = renderBulk();
    await user.click(screen.getByRole("button", { name: "予約枠に戻る" }));
    expect(onBack).toHaveBeenCalledTimes(1);
  });
});

// jsdom は CSS の幅を解釈しないので、phone 幅で横に動かない作りは構造で確かめる（実際の幅は CI の画面のキャプチャ・目視）:
// 日ごとの行の並びの中に、横スクロールの包み（overflow-x）や固定幅（min-w-[…px]）を持ち込まない。
describe("phone 幅（600px 未満）", () => {
  test("日ごとの行の並びに、横に動かす指定を持ち込まない", async () => {
    const user = userEvent.setup();
    renderBulk();
    await check(user);
    const list = rowOf(DAYS[0]).closest("ul, ol, table")!;
    expect(list).toBeTruthy();
    for (const element of [list, ...Array.from(list.querySelectorAll<HTMLElement>("*"))]) {
      expect(element.className, element.tagName).not.toMatch(/\boverflow-x-(auto|scroll)\b/);
      expect(element.className, element.tagName).not.toMatch(/\bmin-w-\[\d+px\]/);
    }
  });
});

// 承認済みのデザイン coach-slots-bulk の欄 1「内容を確かめる」: 押すと欄 2 を出し、そこへ移す（スクリーンリーダーには見出しを読ませる）。
// phone 幅では一覧が押したボタンより下の画面の外に出るので、成功でも失敗でもフォーカスとスクロールを欄「内容の確認」へ移す（検査の指摘 f1）。
// jsdom には scrollIntoView が無いので差し替え、終わったら戻す。
describe("「内容を確かめる」の後、欄「内容の確認」へ移す", () => {
  const originalScrollIntoView = Element.prototype.scrollIntoView;
  let scrollIntoView: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView as unknown as Element["scrollIntoView"];
  });

  afterEach(() => {
    Element.prototype.scrollIntoView = originalScrollIntoView;
  });

  /** フォーカスが見出し「内容の確認」か、それを含む欄の包み（条件の欄やページ全体ではない）にある。 */
  function expectFocusOnCheckSection() {
    const heading = screen.getByRole("heading", { name: "内容の確認" });
    const active = document.activeElement as HTMLElement | null;
    expect(active).not.toBeNull();
    expect(active).not.toBe(document.body);
    expect(active!.contains(heading), `フォーカスは <${active!.tagName}> にある`).toBe(true);
    expect(active!.contains(screen.getByRole("button", { name: "内容を確かめる" }))).toBe(false);
  }

  test("成功の応答: 一覧が出たとき、フォーカスは見出し「内容の確認」に移り、scrollIntoView が呼ばれる", async () => {
    const user = userEvent.setup();
    renderBulk();
    await check(user);

    await waitFor(() => expectFocusOnCheckSection());
    expect(scrollIntoView).toHaveBeenCalled();
  });

  test("失敗の応答: 直し方が出たときも、フォーカスは見出し「内容の確認」に移り、scrollIntoView が呼ばれる", async () => {
    const user = userEvent.setup();
    renderBulk({
      previewWeeklySlots: vi.fn<CoachApi["previewWeeklySlots"]>(async () => ({
        ok: false,
        message: "サーバーに接続できません。",
      })),
    });
    await fillConditions(user);
    await user.click(screen.getByRole("button", { name: "内容を確かめる" }));
    await screen.findByRole("alert");

    await waitFor(() => expectFocusOnCheckSection());
    expect(scrollIntoView).toHaveBeenCalled();
  });
});
