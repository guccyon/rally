import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { CoachHome, coachPath, initialViewFrom } from "@/components/coach/CoachHome";
import { formatDateTime, formatTime } from "@/components/labels";

import { EMPTY_LESSON_STATS } from "./lessonStatsFixtures";
import { noNotifications } from "./notificationFixtures";

// コーチの生徒のメモ（tk-118 / t-621。ストーリー coach-reviews-student-note-before-lesson・設計 t-604 の screens.md の画面 1・2）。
// 入口は CoachHome（タブ notes）。coachApi は偽物で、入力はこのファイルの固定の値だけ（リポ外の設定は読まない。K-0186）。
// 確かめるのは単体の範囲（手元の状態・文言・呼び出しの引数）。実ブラウザでの見た目・折り返し・backend とのつなぎは確かめていない（K-0190）。
// 「メモを見る」（通話への参加）から開く経路の試験は tests/coachLiveSessionNotes.test.tsx。
// 偽物の API の引数の形は tests/coachApi.test.ts が実物の coachApi と突き合わせる。

const { coachApiMock } = vi.hoisted(() => ({ coachApiMock: vi.fn() }));
vi.mock("@/api/coach", () => ({ coachApi: coachApiMock }));

const STUDENT_A = "33333333-3333-4333-8333-333333333331";
const STUDENT_B = "33333333-3333-4333-8333-333333333332";
const STUDENT_C = "33333333-3333-4333-8333-333333333333";

const CONFLICT = "ほかの画面でメモが更新されています。読み直してから保存してください。";
const NOT_OPEN = "この生徒のメモは開けません。";
const NO_NAME = "（名前を表示できません）";

const summary = (id: string, name: string | undefined, excerpt?: string): Schemas["CoachStudentNoteSummary"] => ({
  student_id: id,
  ...(name === undefined ? {} : { student_display_name: name }),
  ...(excerpt === undefined ? {} : { note: { excerpt, updated_at: "2026-10-28T03:00:00Z" } }),
});

// API が返す並び（直近の接点の新しい順）。メモあり・なし・名前を出せない行が混ざる。
const STUDENTS = [
  summary(STUDENT_A, "鈴木 一郎", "バックハンドのテイクバックが遅れる"),
  summary(STUDENT_B, "佐藤 花子"),
  summary(STUDENT_C, undefined, "初回。膝が痛いと言っていた"),
];

const noteOf = (body: string, revision: number): Schemas["CoachStudentNote"] => ({
  body,
  revision,
  created_at: "2026-10-20T01:00:00Z",
  updated_at: "2026-10-21T04:05:00Z",
});
const detail = (
  id: string,
  name: string | undefined,
  note: Schemas["CoachStudentNote"] | null,
): Schemas["CoachStudentNoteDetail"] => ({
  student_id: id,
  ...(name === undefined ? {} : { student_display_name: name }),
  note,
  next_lesson: { booking_id: "b0000000-0000-4000-8000-000000000001", starts_at: "2026-10-28T03:00:00Z", ends_at: "2026-10-28T03:30:00Z" },
});

function mockApi(overrides: Partial<CoachApi> = {}) {
  const api = {
    // CoachHome が開いたときに呼ぶもの（中身は別の試験）
    listMyNotifications: noNotifications(),
    getMyLessonStats: vi.fn<CoachApi["getMyLessonStats"]>(async () => ({ ok: true, data: EMPTY_LESSON_STATS })),
    listMyCoachVideos: vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({ ok: true, data: { videos: [] } })),
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({ ok: true, data: { bookings: [] } })),
    listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({ ok: true, data: { threads: [] } })),
    // 生徒のメモ
    listMyStudentNotes: vi.fn<CoachApi["listMyStudentNotes"]>(async (filter) => ({
      ok: true,
      data: {
        students: STUDENTS.filter((s) =>
          filter?.note === "with" ? s.note : filter?.note === "without" ? !s.note : true,
        ),
      },
    })),
    getMyStudentNote: vi.fn<CoachApi["getMyStudentNote"]>(async (id) => ({
      ok: true,
      data:
        id === STUDENT_A
          ? detail(id, "鈴木 一郎", noteOf("バックハンドのテイクバックが遅れる", 3))
          : detail(id, id === STUDENT_B ? "佐藤 花子" : undefined, null),
    })),
    saveMyStudentNote: vi.fn<CoachApi["saveMyStudentNote"]>(async (id, body) => ({
      ok: true,
      data: detail(id, "鈴木 一郎", body.body.trim() === "" ? null : noteOf(body.body, (body.expected_revision ?? 0) + 1)),
    })),
    deleteMyStudentNote: vi.fn<CoachApi["deleteMyStudentNote"]>(async (id) => ({
      ok: true,
      data: detail(id, "鈴木 一郎", null),
    })),
    ...overrides,
  };
  coachApiMock.mockReturnValue(api);
  return api;
}

async function openNotesTab(overrides: Partial<CoachApi> = {}, initialView: "notes" | "tasks" = "tasks") {
  const api = mockApi(overrides);
  const user = userEvent.setup();
  const onViewChange = vi.fn();
  render(<CoachHome token="mock.coach.x" initialView={initialView} onViewChange={onViewChange} />);
  if (initialView === "tasks") await user.click(screen.getByRole("tab", { name: "生徒のメモ" }));
  return { api, user, onViewChange };
}

async function openStudent(user: ReturnType<typeof userEvent.setup>, name: string | RegExp) {
  await user.click(await screen.findByRole("button", { name: new RegExp(typeof name === "string" ? name : name.source) }));
  return screen.findByRole("textbox", { name: "メモ" });
}

const saveButton = () => screen.getByRole("button", { name: "保存する" });
const deleteButton = () => screen.queryByRole("button", { name: "メモを削除する" });

/** 2000 字までの文字列（絵文字は 1 字がコードポイント 1 つ・UTF-16 では 2 つ） */
const emojis = (n: number) => "🎾".repeat(n);
const typeLong = (el: HTMLElement, text: string) => userEvent.click(el).then(() => userEvent.paste(text));

beforeEach(() => {
  coachApiMock.mockReset();
});

describe("タブ「生徒のメモ」", () => {
  test("メニューに「生徒のメモ」が増え、URL は ?tab=notes で往復でき、開くと一覧を読む", async () => {
    expect(coachPath("notes")).toBe("/coach?tab=notes");
    expect(initialViewFrom(new URLSearchParams("tab=notes"))).toBe("notes");

    const { api, onViewChange } = await openNotesTab();
    expect(screen.getAllByRole("tab")).toHaveLength(10);
    expect(screen.getByRole("tab", { name: "生徒のメモ" })).toHaveAttribute("aria-selected", "true");
    expect(onViewChange).toHaveBeenCalledWith("notes");
    await screen.findByText("鈴木 一郎");
    expect(api.listMyStudentNotes).toHaveBeenCalled();
    // 既存のタブは並びも名前も変えない
    expect(screen.getAllByRole("tab").map((t) => t.textContent)).toEqual(
      expect.arrayContaining(["対応待ち", "予約枠", "レッスンメニュー", "動画の添削", "チャット", "通話への参加", "自分の評価", "自己紹介"]),
    );
  });

  test("?tab=notes で開くと直接一覧が出る", async () => {
    await openNotesTab({}, "notes");
    expect(await screen.findByText("佐藤 花子")).toBeInTheDocument();
  });
});

describe("画面 1: 生徒の一覧", () => {
  test("説明・件数・行（名前・メモの冒頭・無いとき「—」・名前を出せない行）を API の順で出す", async () => {
    await openNotesTab();
    await screen.findByText("鈴木 一郎");

    expect(screen.getByText("自分だけが見られるメモです。生徒には表示されません。")).toBeInTheDocument();
    expect(screen.getByText("3 人")).toBeInTheDocument();
    const rows = screen.getAllByRole("button", { name: /鈴木 一郎|佐藤 花子|名前を表示できません/ });
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining("鈴木 一郎"),
      expect.stringContaining("佐藤 花子"),
      expect.stringContaining(NO_NAME),
    ]);
    expect(rows[0]).toHaveTextContent("バックハンドのテイクバックが遅れる");
    expect(rows[0]).toHaveTextContent("更新");
    expect(rows[1]).toHaveTextContent("—");
    expect(rows[1]).not.toHaveTextContent("更新");
    expect(rows[2]).toHaveTextContent("初回。膝が痛いと言っていた");
  });

  test("絞り込みは「すべて」「メモあり」「メモなし」で、変えると一覧だけを note=with / without で読み直す", async () => {
    const { api, user } = await openNotesTab();
    await screen.findByText("鈴木 一郎");
    const select = screen.getByRole("combobox");
    expect(within(select).getAllByRole("option").map((o) => o.textContent)).toEqual(["すべて", "メモあり", "メモなし"]);

    await user.selectOptions(select, "メモあり");
    await waitFor(() => expect(api.listMyStudentNotes).toHaveBeenLastCalledWith({ note: "with" }));
    await waitFor(() => expect(screen.queryByText("佐藤 花子")).not.toBeInTheDocument());
    expect(screen.getByText("2 人")).toBeInTheDocument();

    await user.selectOptions(select, "メモなし");
    await waitFor(() => expect(api.listMyStudentNotes).toHaveBeenLastCalledWith({ note: "without" }));
    expect(await screen.findByText("佐藤 花子")).toBeInTheDocument();
    expect(screen.queryByText("鈴木 一郎")).not.toBeInTheDocument();
  });

  test("絞り込みで 0 件なら、「すべて」に戻す案内を出す（生徒がいないときの文言とは別）", async () => {
    const { user } = await openNotesTab({
      listMyStudentNotes: vi.fn<CoachApi["listMyStudentNotes"]>(async (filter) => ({
        ok: true,
        data: { students: filter?.note === "with" ? [] : [summary(STUDENT_B, "佐藤 花子")] },
      })),
    });
    await screen.findByText("佐藤 花子");
    await user.selectOptions(screen.getByRole("combobox"), "メモあり");

    expect(
      await screen.findByText("条件に合う生徒がいません。絞り込みを「すべて」に戻してください。"),
    ).toBeInTheDocument();
    expect(screen.queryByText(/まだ生徒がいません/)).not.toBeInTheDocument();
  });

  test("生徒が 1 人もいなければ「まだ生徒がいません。予約が入ると、ここに生徒が並びます。」", async () => {
    await openNotesTab({
      listMyStudentNotes: vi.fn<CoachApi["listMyStudentNotes"]>(async () => ({ ok: true, data: { students: [] } })),
    });
    expect(
      await screen.findByText("まだ生徒がいません。予約が入ると、ここに生徒が並びます。"),
    ).toBeInTheDocument();
  });

  test("読み込み中は一文を出し、失敗は消えない知らせを出す", async () => {
    let resolve!: (r: Awaited<ReturnType<CoachApi["listMyStudentNotes"]>>) => void;
    await openNotesTab({
      listMyStudentNotes: vi.fn<CoachApi["listMyStudentNotes"]>(() => new Promise((r) => (resolve = r))),
    });
    expect(screen.getByText("生徒のメモを読み込んでいます…")).toBeInTheDocument();
    resolve({ ok: false, message: "サーバーに接続できません。" });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("生徒のメモを読み込めませんでした。もう一度開いてください。");
    expect(screen.queryByText("生徒のメモを読み込んでいます…")).not.toBeInTheDocument();
  });
});

describe("画面 2: メモを読む・書く・直す・消す", () => {
  test("行を押すと、その生徒のメモを読んで欄に入れる（名前・次のレッスン・常に出す注意・欄を触るまで保存は無効）", async () => {
    const { api, user } = await openNotesTab();
    const field = await openStudent(user, "鈴木 一郎");

    expect(api.getMyStudentNote).toHaveBeenCalledWith(STUDENT_A);
    expect(screen.getByRole("heading", { name: "鈴木 一郎" })).toBeInTheDocument();
    expect(field).toHaveValue("バックハンドのテイクバックが遅れる");
    expect(screen.getByText("このメモは自分だけが見られます。生徒には表示されません。")).toBeInTheDocument();
    expect(screen.getByText(/次のレッスン/)).toBeInTheDocument();
    expect(screen.getByText(/前回のレッスン/)).toBeInTheDocument(); // 無いときは「—」
    expect(saveButton()).toBeDisabled();
    expect(deleteButton()).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "一覧に戻る" })).toBeInTheDocument();
  });

  test("メモなしの生徒は欄が空で、「メモを削除する」を出さない。名前を出せない生徒の見出しは「（名前を表示できません）」", async () => {
    const { user } = await openNotesTab();
    const field = await openStudent(user, NO_NAME);

    expect(field).toHaveValue("");
    expect(deleteButton()).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: NO_NAME })).toBeInTheDocument();
  });

  test("書き直して保存すると、開いたときの版（expected_revision）を付けて PUT し、「保存しました」を出して次の保存は新しい版で送る", async () => {
    const { api, user } = await openNotesTab();
    const field = await openStudent(user, "鈴木 一郎");

    await user.type(field, "。次はスプリットステップ");
    expect(saveButton()).toBeEnabled();
    await user.click(saveButton());

    await waitFor(() =>
      expect(api.saveMyStudentNote).toHaveBeenCalledWith(STUDENT_A, {
        body: "バックハンドのテイクバックが遅れる。次はスプリットステップ",
        expected_revision: 3,
      }),
    );
    expect(await screen.findByText("保存しました")).toBeInTheDocument();
    expect(saveButton()).toBeDisabled(); // 変更が無いので無効に戻る

    await user.type(field, "！");
    await user.click(saveButton());
    await waitFor(() => expect(api.saveMyStudentNote).toHaveBeenCalledTimes(2));
    expect(vi.mocked(api.saveMyStudentNote).mock.calls[1]![1].expected_revision).toBe(4);
  });

  test("メモなしの生徒に初めて書くときは expected_revision を null で送る", async () => {
    const { api, user } = await openNotesTab();
    const field = await openStudent(user, "佐藤 花子");
    await user.type(field, "初回。サーブが入らない");
    await user.click(saveButton());

    await waitFor(() =>
      expect(api.saveMyStudentNote).toHaveBeenCalledWith(STUDENT_B, { body: "初回。サーブが入らない", expected_revision: null }),
    );
  });

  test("送信中は保存を押せず、二重に押しても API は 1 回だけ", async () => {
    let resolve!: (r: Awaited<ReturnType<CoachApi["saveMyStudentNote"]>>) => void;
    const { api, user } = await openNotesTab({
      saveMyStudentNote: vi.fn<CoachApi["saveMyStudentNote"]>(() => new Promise((r) => (resolve = r))),
    });
    const field = await openStudent(user, "鈴木 一郎");
    await user.type(field, "あ");
    await user.dblClick(saveButton());

    expect(api.saveMyStudentNote).toHaveBeenCalledTimes(1);
    expect(saveButton()).toBeDisabled();
    resolve({ ok: true, data: detail(STUDENT_A, "鈴木 一郎", noteOf("x", 4)) });
    expect(await screen.findByText("保存しました")).toBeInTheDocument();
  });

  test("409（ほかの画面で更新済み）は知らせを出し、欄の文字を消さず、上書きの再送もしない", async () => {
    const { api, user } = await openNotesTab({
      saveMyStudentNote: vi.fn<CoachApi["saveMyStudentNote"]>(async () => ({
        ok: false,
        message: CONFLICT,
        code: "note_revision_conflict",
      })),
    });
    const field = await openStudent(user, "鈴木 一郎");
    await user.type(field, "書き足した分");
    await user.click(saveButton());

    expect(await screen.findByRole("alert")).toHaveTextContent(CONFLICT);
    expect(field).toHaveValue("バックハンドのテイクバックが遅れる書き足した分");
    expect(api.saveMyStudentNote).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("保存しました")).not.toBeInTheDocument();
    // 直して保存し直せる（失敗で保存が無効のままにならない）
    expect(saveButton()).toBeEnabled();
  });

  test("通信の失敗でも入れた文字を残し、もう一度「保存する」を押すよう案内する", async () => {
    const { user } = await openNotesTab({
      saveMyStudentNote: vi.fn<CoachApi["saveMyStudentNote"]>(async () => ({ ok: false, message: "サーバーに接続できません。" })),
    });
    const field = await openStudent(user, "鈴木 一郎");
    await user.type(field, "追記");
    await user.click(saveButton());

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "保存できませんでした。入力した内容は残っています。もう一度「保存する」を押してください。",
    );
    expect(field).toHaveValue("バックハンドのテイクバックが遅れる追記");
  });

  test("空（空白だけも）にして保存すると本文は空で PUT し、メモなしになる（削除ボタンは消え、確認は出ない）", async () => {
    const { api, user } = await openNotesTab();
    const field = await openStudent(user, "鈴木 一郎");
    await user.clear(field);
    await user.type(field, "  \n ");
    await user.click(saveButton());

    await waitFor(() => expect(api.saveMyStudentNote).toHaveBeenCalledTimes(1));
    expect(vi.mocked(api.saveMyStudentNote).mock.calls[0]![1].body.trim()).toBe("");
    expect(vi.mocked(api.saveMyStudentNote).mock.calls[0]![1].expected_revision).toBe(3);
    await waitFor(() => expect(deleteButton()).not.toBeInTheDocument());
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(field).toHaveValue("");
    expect(api.deleteMyStudentNote).not.toHaveBeenCalled();
  });

  test("字数はコードポイントで数える: 絵文字 2000 字は保存でき、2001 字は保存できず API も呼ばない", async () => {
    const { api, user } = await openNotesTab();
    const field = await openStudent(user, "佐藤 花子");

    await typeLong(field, emojis(2000)); // UTF-16 では 4000 だが 2000 字
    expect(screen.queryByText("2,000 字までです。超えた分を削ってください。")).not.toBeInTheDocument();
    expect(saveButton()).toBeEnabled();
    await user.click(saveButton());
    await waitFor(() => expect(api.saveMyStudentNote).toHaveBeenCalledTimes(1));
    expect([...vi.mocked(api.saveMyStudentNote).mock.calls[0]![1].body]).toHaveLength(2000);

    await typeLong(field, "あ"); // 2001 字
    expect(screen.getByText("2,000 字までです。超えた分を削ってください。")).toBeInTheDocument();
    expect(saveButton()).toBeDisabled();
    await user.click(saveButton());
    expect(api.saveMyStudentNote).toHaveBeenCalledTimes(1);
  });

  test("2001 字の絵文字（UTF-16 で 4002）でも超過になり、2000 字に減らすと保存できる", async () => {
    const { user } = await openNotesTab();
    const field = await openStudent(user, "佐藤 花子");
    await typeLong(field, emojis(2001));
    expect(screen.getByText("2,000 字までです。超えた分を削ってください。")).toBeInTheDocument();
    expect(saveButton()).toBeDisabled();

    // user-event の Backspace は UTF-16 の 1 単位（絵文字の半分）を消すので、2000 字に入れ直して確かめる
    await user.clear(field);
    await typeLong(field, emojis(2000));
    expect(screen.queryByText("2,000 字までです。超えた分を削ってください。")).not.toBeInTheDocument();
    expect(saveButton()).toBeEnabled();
  });

  test("404 は「この生徒のメモは開けません。」と戻るボタンだけで、欄も保存も出さない", async () => {
    const { user } = await openNotesTab({
      getMyStudentNote: vi.fn<CoachApi["getMyStudentNote"]>(async () => ({ ok: false, message: "見つかりません", code: "not_found" })),
    });
    await user.click(await screen.findByRole("button", { name: /鈴木 一郎/ }));

    expect(await screen.findByText(NOT_OPEN)).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "メモ" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "保存する" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "一覧に戻る" }));
    expect(await screen.findByText("3 人")).toBeInTheDocument();
  });

  test("削除は確認（題は疑問の文・danger）を経て、開いたときの版で DELETE し、メモなしの表示に変わる", async () => {
    const { api, user } = await openNotesTab();
    const field = await openStudent(user, "鈴木 一郎");

    await user.click(deleteButton()!);
    expect(await screen.findByText("メモを削除しますか")).toBeInTheDocument();
    expect(screen.getByText("鈴木 一郎さんのメモを削除します。削除したメモは元に戻せません。")).toBeInTheDocument();
    expect(api.deleteMyStudentNote).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "やめる" }));
    expect(screen.queryByText("メモを削除しますか")).not.toBeInTheDocument();
    expect(field).toHaveValue("バックハンドのテイクバックが遅れる");

    await user.click(deleteButton()!);
    await user.click(await screen.findByRole("button", { name: "削除する" }));
    await waitFor(() => expect(api.deleteMyStudentNote).toHaveBeenCalledWith(STUDENT_A, 3));
    await waitFor(() => expect(deleteButton()).not.toBeInTheDocument());
    expect(field).toHaveValue("");
  });

  test("名前を出せない生徒の削除の確認は「この生徒のメモを削除します。…」", async () => {
    const { user } = await openNotesTab({
      getMyStudentNote: vi.fn<CoachApi["getMyStudentNote"]>(async (id) => ({
        ok: true,
        data: detail(id, undefined, noteOf("初回。膝が痛い", 1)),
      })),
    });
    await openStudent(user, NO_NAME);
    await user.click(deleteButton()!);
    expect(await screen.findByText("この生徒のメモを削除します。削除したメモは元に戻せません。")).toBeInTheDocument();
  });

  test("削除が 409 なら知らせを出し、欄の文字を残す", async () => {
    const { user } = await openNotesTab({
      deleteMyStudentNote: vi.fn<CoachApi["deleteMyStudentNote"]>(async () => ({
        ok: false,
        message: CONFLICT,
        code: "note_revision_conflict",
      })),
    });
    const field = await openStudent(user, "鈴木 一郎");
    await user.click(deleteButton()!);
    await user.click(await screen.findByRole("button", { name: "削除する" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(CONFLICT);
    expect(field).toHaveValue("バックハンドのテイクバックが遅れる");
  });
});

describe("画面 2: 補足（次のレッスン・前回・メモの更新）と欄の helper", () => {
  const termValue = (term: string) => screen.getByText(term, { selector: "dt" }).nextElementSibling as HTMLElement;

  test("開いたとき「メモの更新」に updated_at が出て、次のレッスンは終わりの時刻まで、前回が無ければ「—」", async () => {
    const { user } = await openNotesTab();
    await openStudent(user, "鈴木 一郎");

    expect(termValue("メモの更新")).toHaveTextContent(formatDateTime("2026-10-21T04:05:00Z"));
    expect(termValue("次のレッスン")).toHaveTextContent(
      `${formatDateTime("2026-10-28T03:00:00Z")}〜${formatTime("2026-10-28T03:30:00Z")}`,
    );
    expect(termValue("前回のレッスン")).toHaveTextContent("—");
  });

  test("保存の応答の updated_at に表示が変わる。メモなしの生徒は「メモの更新」が「—」", async () => {
    const LATER = "2026-11-02T09:30:00Z";
    const { user } = await openNotesTab({
      saveMyStudentNote: vi.fn<CoachApi["saveMyStudentNote"]>(async (id, body) => ({
        ok: true,
        data: detail(id, "鈴木 一郎", { ...noteOf(body.body, 4), updated_at: LATER }),
      })),
    });
    const field = await openStudent(user, "鈴木 一郎");
    await user.type(field, "！");
    await user.click(saveButton());

    await waitFor(() => expect(termValue("メモの更新")).toHaveTextContent(formatDateTime(LATER)));
    await user.click(screen.getByRole("button", { name: "一覧に戻る" }));
    await openStudent(user, "佐藤 花子");
    expect(termValue("メモの更新")).toHaveTextContent("—");
  });

  test("欄に helper「前回のつまずき・次に試すことなど。2,000 字まで」が出る", async () => {
    const { user } = await openNotesTab();
    await openStudent(user, "鈴木 一郎");
    expect(screen.getByText("前回のつまずき・次に試すことなど。2,000 字まで")).toBeInTheDocument();
  });
});

describe("保存せずに移る確認", () => {
  async function dirty() {
    const ctx = await openNotesTab();
    const field = await openStudent(ctx.user, "鈴木 一郎");
    await ctx.user.type(field, "未保存の追記");
    return { ...ctx, field };
  }

  test("変更が無ければ、戻る・タブの切り替えで確認を出さない", async () => {
    const { user } = await openNotesTab();
    await openStudent(user, "鈴木 一郎");
    await user.click(screen.getByRole("button", { name: "一覧に戻る" }));
    expect(screen.queryByText("保存せずに移りますか")).not.toBeInTheDocument();
    expect(await screen.findByText("3 人")).toBeInTheDocument();
  });

  test("未保存で「一覧に戻る」を押すと確認が出て、「このまま編集する」なら欄の文字を残して留まる", async () => {
    const { user, field } = await dirty();
    await user.click(screen.getByRole("button", { name: "一覧に戻る" }));

    expect(await screen.findByText("保存せずに移りますか")).toBeInTheDocument();
    expect(screen.getByText("保存していない変更があります。移ると変更は失われます。")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "このまま編集する" }));
    expect(screen.queryByText("保存せずに移りますか")).not.toBeInTheDocument();
    expect(field).toHaveValue("バックハンドのテイクバックが遅れる未保存の追記");
  });

  test("「移る」で変更を捨てて一覧に戻る。開き直すと保存済みの内容", async () => {
    const { api, user } = await dirty();
    await user.click(screen.getByRole("button", { name: "一覧に戻る" }));
    await user.click(await screen.findByRole("button", { name: "移る" }));

    expect(await screen.findByText("3 人")).toBeInTheDocument();
    expect(api.saveMyStudentNote).not.toHaveBeenCalled();
    const field = await openStudent(user, "鈴木 一郎");
    expect(field).toHaveValue("バックハンドのテイクバックが遅れる");
  });

  test("未保存で別のタブ・「お知らせ」を押しても確認が出て、「このまま編集する」ならタブは変わらない", async () => {
    const { user, field } = await dirty();
    await user.click(screen.getByRole("tab", { name: "自分の評価" }));
    expect(await screen.findByText("保存せずに移りますか")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "このまま編集する" }));
    expect(screen.getByRole("tab", { name: "生徒のメモ" })).toHaveAttribute("aria-selected", "true");
    expect(field).toHaveValue("バックハンドのテイクバックが遅れる未保存の追記");

    await user.click(screen.getByRole("button", { name: "お知らせ" }));
    expect(await screen.findByText("保存せずに移りますか")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "移る" }));
    expect(screen.queryByRole("textbox", { name: "メモ" })).not.toBeInTheDocument();
  });

  test("保存したあとは変更が無い扱いに戻り、確認を出さない", async () => {
    const { user } = await dirty();
    await user.click(saveButton());
    await screen.findByText("保存しました");
    await user.click(screen.getByRole("button", { name: "一覧に戻る" }));
    expect(screen.queryByText("保存せずに移りますか")).not.toBeInTheDocument();
  });
});

// tk-139: 一覧の「名前で探す」欄（ui_design の StudentList）。語は API の結果を手元で絞るだけで、API は呼び直さない。
describe("画面 1: 名前で探す", () => {
  const NAME_GUIDE = "名前に合う生徒がいません。名前を直すか、欄を空にしてください。";
  const ALL_GUIDE = "条件に合う生徒がいません。絞り込みを「すべて」に戻してください。";
  const nameField = () => screen.getByLabelText("名前で探す");
  const personCount = (n: number) => screen.getByText(`${n} 人`);
  const rowNames = () =>
    screen
      .queryAllByRole("button", { name: /鈴木|佐藤|山田|田中|Tanaka|SUZUKI|名前を表示できません/ })
      .map((r) => r.textContent ?? "");

  const WIDE = [
    summary(STUDENT_A, "山田 太郎", "左足の踏み込み"),
    summary(STUDENT_B, "佐藤 花子"),
    summary(STUDENT_C, "山田 花子"),
  ];
  const listOf = (students: Schemas["CoachStudentNoteSummary"][]) =>
    vi.fn<CoachApi["listMyStudentNotes"]>(async (filter) => ({
      ok: true,
      data: {
        students: students.filter((s) => (filter?.note === "with" ? s.note : filter?.note === "without" ? !s.note : true)),
      },
    }));

  test("欄がある（ラベル「名前で探す」・プレースホルダー・最大 50 字）。語が空のときは全員を API の順で出す", async () => {
    await openNotesTab();
    await screen.findByText("鈴木 一郎");
    expect(nameField()).toHaveValue("");
    expect(nameField()).toHaveAttribute("placeholder", "名前の一部を入れてください");
    expect(nameField()).toHaveAttribute("maxlength", "50");
    expect(personCount(3)).toBeInTheDocument();
    expect(rowNames()).toHaveLength(3);
  });

  test("名前の一部（部分一致）で絞り、件数は絞ったあとの人数。並びは API の順のまま", async () => {
    const { user } = await openNotesTab({ listMyStudentNotes: listOf(WIDE) });
    await screen.findByText("山田 太郎");

    await user.type(nameField(), "山田");
    expect(rowNames().map((t) => t.replace(/\s+/g, ""))).toEqual([
      expect.stringContaining("山田太郎"),
      expect.stringContaining("山田花子"),
    ]);
    expect(screen.queryByText("佐藤 花子")).not.toBeInTheDocument();
    expect(personCount(2)).toBeInTheDocument();
    expect(screen.queryByText("3 人")).not.toBeInTheDocument();

    // 名のほうの語でも当たる
    await user.clear(nameField());
    await user.type(nameField(), "花子");
    expect(personCount(2)).toBeInTheDocument();
    expect(screen.queryByText("山田 太郎")).not.toBeInTheDocument();
  });

  test("前後の空白は除いて比べる（前後に空白があっても同じ結果）", async () => {
    const { user } = await openNotesTab();
    await screen.findByText("鈴木 一郎");
    await user.type(nameField(), "  佐藤  ");
    expect(await screen.findByText("佐藤 花子")).toBeInTheDocument();
    expect(screen.queryByText("鈴木 一郎")).not.toBeInTheDocument();
    expect(personCount(1)).toBeInTheDocument();
  });

  test("英字の大文字と小文字は区別しない", async () => {
    const { user } = await openNotesTab({
      listMyStudentNotes: listOf([summary(STUDENT_A, "Tanaka Ken"), summary(STUDENT_B, "SUZUKI Mai"), summary(STUDENT_C, "佐藤 花子")]),
    });
    await screen.findByText("Tanaka Ken");

    await user.type(nameField(), "TANAKA");
    expect(rowNames()).toEqual([expect.stringContaining("Tanaka Ken")]);

    await user.clear(nameField());
    await user.type(nameField(), "suz");
    expect(rowNames()).toEqual([expect.stringContaining("SUZUKI Mai")]);
    expect(personCount(1)).toBeInTheDocument();
  });

  test("空白だけなら絞らず全員を出す。0 人の案内も出さない", async () => {
    const { user } = await openNotesTab();
    await screen.findByText("鈴木 一郎");
    await user.type(nameField(), "   ");
    expect(personCount(3)).toBeInTheDocument();
    expect(rowNames()).toHaveLength(3);
    expect(screen.queryByText(NAME_GUIDE)).not.toBeInTheDocument();
  });

  test("名前を引けない生徒（「（名前を表示できません）」）は、語が入っていると出ない。語が名前の案内文の一部でも当たらない", async () => {
    const { user } = await openNotesTab();
    await screen.findByText("鈴木 一郎");

    await user.type(nameField(), "一郎");
    expect(screen.queryByText(NO_NAME)).not.toBeInTheDocument();

    await user.clear(nameField());
    await user.type(nameField(), "名前"); // 「（名前を表示できません）」の字面には含まれるが、名前ではない
    expect(screen.queryByText(NO_NAME)).not.toBeInTheDocument();
    expect(await screen.findByText(NAME_GUIDE)).toBeInTheDocument();

    await user.clear(nameField());
    expect(await screen.findByText(NO_NAME)).toBeInTheDocument(); // 語を消せば戻る
    expect(personCount(3)).toBeInTheDocument();
  });

  test("入力しても listMyStudentNotes を呼び直さず、読み込み中の一文も出さない", async () => {
    const { api, user } = await openNotesTab();
    await screen.findByText("鈴木 一郎");
    const before = vi.mocked(api.listMyStudentNotes).mock.calls.length;

    await user.type(nameField(), "鈴");
    expect(screen.queryByText("生徒のメモを読み込んでいます…")).not.toBeInTheDocument();
    await user.type(nameField(), "木");
    await user.clear(nameField());
    await user.type(nameField(), "存在しない名前");
    expect(await screen.findByText(NAME_GUIDE)).toBeInTheDocument();

    expect(api.listMyStudentNotes).toHaveBeenCalledTimes(before);
    expect(api.getMyStudentNote).not.toHaveBeenCalled();
  });

  test("名前の語で 0 人なら、名前が原因と分かる案内を一覧の位置に出す（件数の行・一覧は出さず、「すべて」に戻す案内や「まだ生徒がいません」にしない）", async () => {
    const { user } = await openNotesTab();
    await screen.findByText("鈴木 一郎");
    await user.type(nameField(), "存在しない名前");

    expect(await screen.findByText(NAME_GUIDE)).toBeInTheDocument();
    expect(screen.queryByText(ALL_GUIDE)).not.toBeInTheDocument();
    expect(screen.queryByText(/まだ生徒がいません/)).not.toBeInTheDocument();
    expect(screen.queryByText(/^\d+ 人$/)).not.toBeInTheDocument();
    expect(rowNames()).toHaveLength(0);
    expect(nameField()).toHaveValue("存在しない名前"); // 欄は出したまま。直して戻れる

    await user.clear(nameField());
    expect(personCount(3)).toBeInTheDocument();
    expect(screen.queryByText(NAME_GUIDE)).not.toBeInTheDocument();
  });

  test("生徒が 0 人（API が空）のときは、語があっても今の案内のまま。名前の案内は出さない", async () => {
    const empty = vi.fn<CoachApi["listMyStudentNotes"]>(async () => ({ ok: true, data: { students: [] } }));
    const { user } = await openNotesTab({ listMyStudentNotes: empty });
    expect(await screen.findByText("まだ生徒がいません。予約が入ると、ここに生徒が並びます。")).toBeInTheDocument();

    await user.type(nameField(), "鈴木");
    expect(screen.getByText("まだ生徒がいません。予約が入ると、ここに生徒が並びます。")).toBeInTheDocument();
    expect(screen.queryByText(NAME_GUIDE)).not.toBeInTheDocument();

    // Select が「すべて」以外で API が空なら、今の「すべて」に戻す案内（語があっても同じ）
    await user.selectOptions(screen.getByRole("combobox"), "メモあり");
    expect(await screen.findByText(ALL_GUIDE)).toBeInTheDocument();
    expect(screen.queryByText(NAME_GUIDE)).not.toBeInTheDocument();
  });

  test("「メモあり／メモなし」とは AND。Select を変えて読み直しても入れた語は残る", async () => {
    const { api, user } = await openNotesTab({ listMyStudentNotes: listOf(WIDE) });
    await screen.findByText("山田 太郎");
    await user.type(nameField(), "山田");
    expect(personCount(2)).toBeInTheDocument();

    await user.selectOptions(screen.getByRole("combobox"), "メモあり"); // メモがあるのは山田 太郎だけ
    await waitFor(() => expect(api.listMyStudentNotes).toHaveBeenLastCalledWith({ note: "with" }));
    expect(nameField()).toHaveValue("山田");
    expect(await screen.findByText("1 人")).toBeInTheDocument();
    expect(screen.getByText("山田 太郎")).toBeInTheDocument();

    await user.selectOptions(screen.getByRole("combobox"), "メモなし"); // 山田 花子だけ（佐藤 花子は語で落ちる）
    await waitFor(() => expect(api.listMyStudentNotes).toHaveBeenLastCalledWith({ note: "without" }));
    expect(nameField()).toHaveValue("山田");
    expect(await screen.findByText("山田 花子")).toBeInTheDocument();
    expect(screen.queryByText("佐藤 花子")).not.toBeInTheDocument();
    expect(screen.queryByText("山田 太郎")).not.toBeInTheDocument();
    expect(personCount(1)).toBeInTheDocument();

    // 読み直した結果が語で 0 人になれば名前の案内（API は 1 人以上返している）
    await user.clear(nameField());
    await user.type(nameField(), "太郎");
    expect(await screen.findByText(NAME_GUIDE)).toBeInTheDocument();
  });

  test("読み込み中も欄は使え、読み終えたら語で絞る（語は消えない）", async () => {
    let resolve!: (r: Awaited<ReturnType<CoachApi["listMyStudentNotes"]>>) => void;
    const { user } = await openNotesTab({
      listMyStudentNotes: vi.fn<CoachApi["listMyStudentNotes"]>(() => new Promise((r) => (resolve = r))),
    });
    expect(screen.getByText("生徒のメモを読み込んでいます…")).toBeInTheDocument();
    await user.type(nameField(), "佐藤");
    resolve({ ok: true, data: { students: STUDENTS } });

    expect(await screen.findByText("佐藤 花子")).toBeInTheDocument();
    expect(screen.queryByText("鈴木 一郎")).not.toBeInTheDocument();
    expect(nameField()).toHaveValue("佐藤");
    expect(personCount(1)).toBeInTheDocument();
  });

  test("読み込みに失敗したら今の知らせを出し、欄は出したまま。語を入れても一覧は出ない", async () => {
    const { user } = await openNotesTab({
      listMyStudentNotes: vi.fn<CoachApi["listMyStudentNotes"]>(async () => ({ ok: false, message: "サーバーに接続できません。" })),
    });
    expect(await screen.findByRole("alert")).toHaveTextContent("生徒のメモを読み込めませんでした。もう一度開いてください。");
    await user.type(nameField(), "鈴木");
    expect(screen.getByRole("alert")).toHaveTextContent("生徒のメモを読み込めませんでした。もう一度開いてください。");
    expect(screen.queryByText(NAME_GUIDE)).not.toBeInTheDocument();
    expect(rowNames()).toHaveLength(0);
  });

  test("生徒を開いて「一覧に戻る」で戻ると、入れた語が残り、その語で絞った一覧が出る（欄にフォーカスは置かない）", async () => {
    const { user } = await openNotesTab();
    await screen.findByText("鈴木 一郎");
    await user.type(nameField(), "佐藤");
    await openStudent(user, "佐藤 花子");
    expect(screen.queryByLabelText("名前で探す")).not.toBeInTheDocument(); // 開いている間は欄が無い（画面 2）

    await user.click(screen.getByRole("button", { name: "一覧に戻る" }));
    expect(await screen.findByText("1 人")).toBeInTheDocument();
    expect(nameField()).toHaveValue("佐藤");
    expect(screen.getByText("佐藤 花子")).toBeInTheDocument();
    expect(screen.queryByText("鈴木 一郎")).not.toBeInTheDocument();
    expect(nameField()).not.toHaveFocus();
    expect(screen.getByRole("combobox")).toHaveDisplayValue("すべて");
  });

  test("戻ったときの語は、語を消せば全員に戻り、メモの保存・削除の流れは今のまま", async () => {
    const { api, user } = await openNotesTab();
    await screen.findByText("鈴木 一郎");
    await user.type(nameField(), "鈴木");
    const field = await openStudent(user, "鈴木 一郎");
    await user.type(field, "！");
    await user.click(saveButton());
    await waitFor(() =>
      expect(api.saveMyStudentNote).toHaveBeenCalledWith(STUDENT_A, {
        body: "バックハンドのテイクバックが遅れる！",
        expected_revision: 3,
      }),
    );
    await user.click(screen.getByRole("button", { name: "一覧に戻る" }));
    expect(await screen.findByText("1 人")).toBeInTheDocument();
    await user.clear(nameField());
    expect(personCount(3)).toBeInTheDocument();
  });
});
