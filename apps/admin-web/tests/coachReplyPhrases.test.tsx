import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import {
  CoachHome,
  coachPath,
  initialViewFrom,
} from "@/components/coach/CoachHome";

import {
  COACH_REPLY_PHRASES,
  COACH_REPLY_PHRASES_EMPTY,
} from "../screenshots/fixtures";
import { EMPTY_LESSON_STATS } from "./lessonStatsFixtures";
import { noNotifications } from "./notificationFixtures";

// コーチのタブ「定型文」（tk-137 / t-672。親 tk-129・ストーリー coach-replies-with-saved-phrase の前半・設計 S1 coach-phrases / S2 coach-phrase-edit）。
// 入口は CoachHome（タブ phrases）。coachApi は偽物で、入力はこのファイルの固定の値と screenshots/fixtures.ts の応答だけ（リポ外の設定は読まない。K-0186）。
// 確かめるのは単体の範囲（手元の状態・文言・呼び出しの引数）。実ブラウザでの 600px 未満の見た目・折り返し・48px の実寸・backend とのつなぎは確かめていない（K-0190）。
// 600px 未満と 48px は jsdom で測れないので、「1 列を崩さないクラス」「押す所の最小の高さのクラス（min-h-12 以上）」を持つことで確かめる。
// 返信欄からの呼び出しは t6（tk-138）の試験。偽物の API の引数の形は tests/coachApi.test.ts が実物と突き合わせる。

const { coachApiMock } = vi.hoisted(() => ({ coachApiMock: vi.fn() }));
vi.mock("@/api/coach", () => ({ coachApi: coachApiMock }));

type Phrase = Schemas["CoachReplyPhrase"];
type PhraseList = Schemas["CoachReplyPhraseList"];

const [THANKS, BELONGINGS, NEXT] = COACH_REPLY_PHRASES.phrases as [
  Phrase,
  Phrase,
  Phrase,
];

const CONFLICT =
  "別の画面で先に直されています。一覧へ戻って、もう一度開いてください。";
const LIMIT =
  "定型文は 30 件までです。使わない定型文を消してから追加してください。";
const SAVE_FAILED =
  "保存できませんでした。もう一度「保存する」を押してください。";

/** openapi.yaml の Error の形（code と message）。 */
const conflict = (
  code: "reply_phrase_limit_reached" | "reply_phrase_revision_conflict",
) => ({ ok: false, message: "conflict", code }) as const;
const notFound = {
  ok: false,
  message: "見つかりません",
  code: "not_found",
} as const;
const invalid = {
  ok: false,
  message: "title is blank",
  code: "validation_failed",
} as const;

const phraseOf = (
  id: string,
  title: string,
  body: string,
  revision = 1,
): Phrase => ({
  phrase_id: id,
  title,
  body,
  revision,
  created_at: "2026-10-21T01:00:00Z",
  updated_at: "2026-10-21T01:00:00Z",
});

const listOf = (phrases: Phrase[], max_phrases = 30): PhraseList => ({
  phrases,
  max_phrases,
});

/** 一覧の応答を持つ偽物。追加・直す・消すの成功は、持っている一覧を更新して、あとの読み直しにも反映する。 */
function mockApi(
  overrides: Partial<CoachApi> = {},
  initial: PhraseList = COACH_REPLY_PHRASES,
) {
  let current: PhraseList = structuredClone(initial);
  const api = {
    // CoachHome が開いたときに呼ぶもの（中身は別の試験）
    listMyNotifications: noNotifications(),
    getMyLessonStats: vi.fn<CoachApi["getMyLessonStats"]>(async () => ({
      ok: true,
      data: EMPTY_LESSON_STATS,
    })),
    listMyCoachVideos: vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({
      ok: true,
      data: { videos: [] },
    })),
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({
      ok: true,
      data: { bookings: [] },
    })),
    listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({
      ok: true,
      data: { threads: [] },
    })),
    listMyStudentNotes: vi.fn<CoachApi["listMyStudentNotes"]>(async () => ({
      ok: true,
      data: { students: [] },
    })),
    // 定型文
    listMyReplyPhrases: vi.fn<CoachApi["listMyReplyPhrases"]>(async () => ({
      ok: true,
      data: structuredClone(current),
    })),
    createMyReplyPhrase: vi.fn<CoachApi["createMyReplyPhrase"]>(
      async (body) => {
        const made = phraseOf(
          "b0000000-0000-4000-8000-0000000000ff",
          body.title,
          body.body,
        );
        current = { ...current, phrases: [made, ...current.phrases] };
        return { ok: true, data: made };
      },
    ),
    updateMyReplyPhrase: vi.fn<CoachApi["updateMyReplyPhrase"]>(
      async (id, body) => {
        const made = phraseOf(
          id,
          body.title,
          body.body,
          body.expected_revision + 1,
        );
        current = {
          ...current,
          phrases: current.phrases.map((p) => (p.phrase_id === id ? made : p)),
        };
        return { ok: true, data: made };
      },
    ),
    deleteMyReplyPhrase: vi.fn<CoachApi["deleteMyReplyPhrase"]>(async (id) => {
      current = {
        ...current,
        phrases: current.phrases.filter((p) => p.phrase_id !== id),
      };
      return { ok: true, data: structuredClone(current) };
    }),
    ...overrides,
  };
  coachApiMock.mockReturnValue(api);
  return api;
}

async function openPhrasesTab(
  overrides: Partial<CoachApi> = {},
  opts: { initialView?: "phrases" | "tasks"; list?: PhraseList } = {},
) {
  const { initialView = "tasks", list } = opts;
  const api = mockApi(overrides, list);
  const user = userEvent.setup();
  const onViewChange = vi.fn();
  render(
    <CoachHome
      token="mock.coach.x"
      initialView={initialView}
      onViewChange={onViewChange}
    />,
  );
  if (initialView === "tasks")
    await user.click(screen.getByRole("tab", { name: "定型文" }));
  return { api, user, onViewChange };
}

const rowOf = (title: string) =>
  screen.findByRole("button", { name: new RegExp(title) });
const field = (name: "題" | "本文") => screen.getByRole("textbox", { name });
const saveButton = () => screen.getByRole("button", { name: "保存する" });
const dialog = () => screen.findByRole("alertdialog");

async function openAdd(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "追加する" }));
  return screen.findByRole("heading", { name: "定型文を追加する" });
}

async function openEdit(
  user: ReturnType<typeof userEvent.setup>,
  title: string,
) {
  await user.click(await rowOf(title));
  return screen.findByRole("heading", { name: "定型文を直す" });
}

/** 絵文字は UTF-16 で 2 つ・コードポイントで 1 つ */
const emojis = (n: number) => "🎾".repeat(n);
const paste = async (el: HTMLElement, text: string) => {
  await userEvent.click(el);
  await userEvent.paste(text);
};

beforeEach(() => {
  coachApiMock.mockReset();
});

describe("タブ「定型文」", () => {
  test("メニューに「定型文」が「自分の評価」の後・「自己紹介」の前に増え、URL は ?tab=phrases で往復でき、開くと一覧を読む", async () => {
    expect(coachPath("phrases")).toBe("/coach?tab=phrases");
    expect(initialViewFrom(new URLSearchParams("tab=phrases"))).toBe("phrases");

    const { api, onViewChange } = await openPhrasesTab();
    const titles = screen.getAllByRole("tab").map((t) => t.textContent);
    expect(titles).toHaveLength(10);
    expect(titles.indexOf("定型文")).toBe(titles.indexOf("自分の評価") + 1);
    expect(titles.indexOf("自己紹介")).toBe(titles.indexOf("定型文") + 1);
    expect(screen.getByRole("tab", { name: "定型文" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(onViewChange).toHaveBeenCalledWith("phrases");
    await screen.findByText("お礼");
    expect(api.listMyReplyPhrases).toHaveBeenCalled();
  });

  test("守る: 既存のタブ（生徒のメモを含む）は名前も並びも変わらず、定型文以外の並びは今のまま", async () => {
    await openPhrasesTab();
    const titles = screen.getAllByRole("tab").map((t) => t.textContent);
    expect(titles.filter((t) => t !== "定型文")).toEqual([
      "対応待ち",
      "予約枠",
      "レッスンメニュー",
      "動画の添削",
      "チャット",
      "通話への参加",
      "生徒のメモ",
      "自分の評価",
      "自己紹介",
    ]);
    expect(initialViewFrom(new URLSearchParams("tab=notes"))).toBe("notes");
    expect(initialViewFrom(new URLSearchParams("tab=profile"))).toBe("profile");
    expect(initialViewFrom(new URLSearchParams("tab=unknown"))).not.toBe(
      "phrases",
    );
  });

  test("守る: 生徒のメモのタブは、定型文のタブを通ったあとも今までどおり一覧を読める", async () => {
    const { api, user } = await openPhrasesTab();
    await screen.findByText("お礼");
    await user.click(screen.getByRole("tab", { name: "生徒のメモ" }));
    await waitFor(() => expect(api.listMyStudentNotes).toHaveBeenCalled());
    expect(
      screen.queryByRole("button", { name: "追加する" }),
    ).not.toBeInTheDocument();
  });

  test("?tab=phrases で開くと直接一覧が出る", async () => {
    await openPhrasesTab({}, { initialView: "phrases" });
    expect(await screen.findByText("持ち物")).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "定型文" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });
});

describe("画面 S1: 一覧", () => {
  test("見出し・説明・「追加する」・件数と、行（題と本文）を API の順（新しい順）のまま出す", async () => {
    await openPhrasesTab();
    await screen.findByText("お礼");

    expect(
      screen.getByText(
        "返信でよく使う文を、自分用に残せます。生徒には見えません。",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "追加する" }),
    ).toBeInTheDocument();
    expect(screen.getByText("3 件")).toBeInTheDocument();
    const rows = screen.getAllByRole("button", {
      name: /お礼|持ち物|次回の案内/,
    });
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining("お礼"),
      expect.stringContaining("持ち物"),
      expect.stringContaining("次回の案内"),
    ]);
    expect(rows[0]).toHaveTextContent(THANKS.body);
    expect(rows[1]).toHaveTextContent(BELONGINGS.body);
    expect(rows[2]).toHaveTextContent(NEXT.body);
  });

  test("画面で並べ直さない: API が返した順がそのまま行の順になる", async () => {
    await openPhrasesTab({}, { list: listOf([NEXT, THANKS, BELONGINGS]) });
    await screen.findByText("お礼");
    const rows = screen.getAllByRole("button", {
      name: /お礼|持ち物|次回の案内/,
    });
    expect(rows.map((r) => r.textContent)).toEqual([
      expect.stringContaining("次回の案内"),
      expect.stringContaining("お礼"),
      expect.stringContaining("持ち物"),
    ]);
  });

  test("0 件なら空の案内を出し、件数は出さず、「追加する」は押せる", async () => {
    const { user } = await openPhrasesTab(
      {},
      { list: COACH_REPLY_PHRASES_EMPTY },
    );
    expect(
      await screen.findByText(
        "まだ定型文はありません。お礼や持ち物の案内など、よく送る文を残しておくと、返信のときに呼び出せます。",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/^\d+ 件$/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "追加する" })).toBeEnabled();
    await openAdd(user);
  });

  test("読み込み中は一文を出し、失敗は「タブを開き直すと…」の消えない知らせを出す（追加の入口は出さない）", async () => {
    let resolve!: (
      r: Awaited<ReturnType<CoachApi["listMyReplyPhrases"]>>,
    ) => void;
    await openPhrasesTab({
      listMyReplyPhrases: vi.fn<CoachApi["listMyReplyPhrases"]>(
        () => new Promise((r) => (resolve = r)),
      ),
    });
    expect(
      await screen.findByText("定型文を読み込んでいます…"),
    ).toBeInTheDocument();
    resolve({ ok: false, message: "サーバーに接続できません。" });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "定型文を読み込めませんでした。タブを開き直すと、もう一度読み込めます。",
    );
    expect(
      screen.queryByText("定型文を読み込んでいます…"),
    ).not.toBeInTheDocument();
  });

  test("上限（max_phrases）の 30 件でも「追加する」は押せ、件数は上限ではなく実数を出す", async () => {
    const thirty = Array.from({ length: 30 }, (_, i) =>
      phraseOf(
        `c0000000-0000-4000-8000-${String(i).padStart(12, "0")}`,
        `題${i + 1}`,
        `本文${i + 1}`,
      ),
    );
    const { user } = await openPhrasesTab({}, { list: listOf(thirty) });
    await screen.findByText("題1");
    expect(screen.getByText("30 件")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "追加する" })).toBeEnabled();
    await openAdd(user);
  });
});

describe("画面 S2: 追加", () => {
  test("「追加する」で空のフォームが開く（見出し・ラベル・helper・保存・やめる。「消す」は出さない）", async () => {
    const { user } = await openPhrasesTab();
    await openAdd(user);

    expect(field("題")).toHaveValue("");
    expect(field("本文")).toHaveValue("");
    expect(
      screen.getByText("一覧で探すときの名前です（例: 持ち物）"),
    ).toBeInTheDocument();
    expect(screen.getByText("あと 200 文字")).toBeInTheDocument();
    expect(saveButton()).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "やめる" })).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "消す" }),
    ).not.toBeInTheDocument();
  });

  test("題と本文を入れて保存すると、題・本文だけで POST し、一覧に戻って新しい行が先頭に出て「定型文を保存しました。」を出す", async () => {
    const { api, user } = await openPhrasesTab();
    await openAdd(user);
    await user.type(field("題"), "遅刻の連絡");
    await user.type(field("本文"), "遅れる場合は開始前にご連絡ください。");
    await user.click(saveButton());

    await waitFor(() =>
      expect(api.createMyReplyPhrase).toHaveBeenCalledWith({
        title: "遅刻の連絡",
        body: "遅れる場合は開始前にご連絡ください。",
      }),
    );
    expect(
      await screen.findByText("定型文を保存しました。"),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: "定型文を追加する" }),
    ).not.toBeInTheDocument();
    const rows = await screen.findAllByRole("button", {
      name: /遅刻の連絡|お礼|持ち物|次回の案内/,
    });
    expect(rows[0]).toHaveTextContent("遅刻の連絡");
    expect(screen.getByText("4 件")).toBeInTheDocument();
  });

  test("前後の空白・改行は切らずに送る（契約は書いたとおりに残す）", async () => {
    const { api, user } = await openPhrasesTab();
    await openAdd(user);
    await user.type(field("題"), "題");
    await paste(field("本文"), " 一行目\n二行目 ");
    await user.click(saveButton());
    await waitFor(() =>
      expect(api.createMyReplyPhrase).toHaveBeenCalledWith({
        title: "題",
        body: " 一行目\n二行目 ",
      }),
    );
  });

  test("送信中は保存を押せず、二重に押しても API は 1 回だけ", async () => {
    let resolve!: (
      r: Awaited<ReturnType<CoachApi["createMyReplyPhrase"]>>,
    ) => void;
    const { api, user } = await openPhrasesTab({
      createMyReplyPhrase: vi.fn<CoachApi["createMyReplyPhrase"]>(
        () => new Promise((r) => (resolve = r)),
      ),
    });
    await openAdd(user);
    await user.type(field("題"), "題");
    await user.type(field("本文"), "本文");
    await user.dblClick(saveButton());

    expect(api.createMyReplyPhrase).toHaveBeenCalledTimes(1);
    expect(saveButton()).toBeDisabled();
    resolve({
      ok: true,
      data: phraseOf("b0000000-0000-4000-8000-0000000000ff", "題", "本文"),
    });
    expect(
      await screen.findByText("定型文を保存しました。"),
    ).toBeInTheDocument();
  });

  test("「やめる」は確認なしで一覧に戻り、書きかけは残らず、API は呼ばない", async () => {
    const { api, user } = await openPhrasesTab();
    await openAdd(user);
    await user.type(field("題"), "書きかけ");
    await user.click(screen.getByRole("button", { name: "やめる" }));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(await screen.findByText("3 件")).toBeInTheDocument();
    expect(api.createMyReplyPhrase).not.toHaveBeenCalled();
    await openAdd(user);
    expect(field("題")).toHaveValue("");
  });
});

describe("画面 S2: 入力の誤り（§5.1）", () => {
  test("題が空（空白だけも）なら「題を入力してください。」、本文が空なら「本文を入力してください。」を出し、API は呼ばない", async () => {
    const { api, user } = await openPhrasesTab();
    await openAdd(user);
    await user.type(field("題"), "   ");
    await user.click(saveButton());

    expect(
      await screen.findByText("題を入力してください。"),
    ).toBeInTheDocument();
    expect(screen.getByText("本文を入力してください。")).toBeInTheDocument();
    expect(field("題")).toBeInvalid();
    expect(field("本文")).toBeInvalid();
    expect(api.createMyReplyPhrase).not.toHaveBeenCalled();
  });

  test("本文だけ空なら本文の欄だけに印が付く", async () => {
    const { user } = await openPhrasesTab();
    await openAdd(user);
    await user.type(field("題"), "題");
    await user.click(saveButton());

    expect(
      await screen.findByText("本文を入力してください。"),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("題を入力してください。"),
    ).not.toBeInTheDocument();
    expect(field("題")).not.toBeInvalid();
    expect(field("本文")).toBeInvalid();
  });

  test("欄を離れたときにも確かめる（題を空のまま本文へ移ると題の誤りが出る）", async () => {
    const { user } = await openPhrasesTab();
    await openAdd(user);
    await user.click(field("題"));
    await user.click(field("本文"));
    expect(
      await screen.findByText("題を入力してください。"),
    ).toBeInTheDocument();
  });

  test("本文はコードポイントで数える: 絵文字 200 字は保存でき「あと 0 文字」、201 字は「本文は 200 文字までです。1 文字減らしてください。」で保存できない", async () => {
    const { api, user } = await openPhrasesTab();
    await openAdd(user);
    await user.type(field("題"), "題");
    await paste(field("本文"), emojis(200)); // UTF-16 では 400 だが 200 字
    expect(screen.getByText("あと 0 文字")).toBeInTheDocument();
    expect(screen.queryByText(/文字までです/)).not.toBeInTheDocument();
    await user.click(saveButton());
    await waitFor(() =>
      expect(api.createMyReplyPhrase).toHaveBeenCalledTimes(1),
    );
    expect([
      ...vi.mocked(api.createMyReplyPhrase).mock.calls[0]![0].body,
    ]).toHaveLength(200);
  });

  test("本文 201 字は超過の文言を出し、API を呼ばず、入れた値は残る。200 字に直せば保存できる", async () => {
    const { api, user } = await openPhrasesTab();
    await openAdd(user);
    await user.type(field("題"), "題");
    await paste(field("本文"), emojis(201));
    await user.click(saveButton());

    expect(
      await screen.findByText(
        "本文は 200 文字までです。1 文字減らしてください。",
      ),
    ).toBeInTheDocument();
    expect(field("本文")).toBeInvalid();
    expect(api.createMyReplyPhrase).not.toHaveBeenCalled();
    expect([...(field("本文") as HTMLTextAreaElement).value]).toHaveLength(201);

    await user.clear(field("本文"));
    await paste(field("本文"), emojis(200));
    await user.click(saveButton());
    await waitFor(() =>
      expect(api.createMyReplyPhrase).toHaveBeenCalledTimes(1),
    );
  });

  test("本文 210 字なら「10 文字減らしてください。」と、超えた数を出す", async () => {
    const { user } = await openPhrasesTab();
    await openAdd(user);
    await user.type(field("題"), "題");
    await paste(field("本文"), "あ".repeat(210));
    await user.click(saveButton());
    expect(
      await screen.findByText(
        "本文は 200 文字までです。10 文字減らしてください。",
      ),
    ).toBeInTheDocument();
  });

  test("題は 50 文字まで: 51 文字は「題は 50 文字までです。1 文字減らしてください。」で API を呼ばず、50 文字は保存できる", async () => {
    const { api, user } = await openPhrasesTab();
    await openAdd(user);
    await user.type(field("本文"), "本文");
    await paste(field("題"), "題".repeat(51));
    await user.click(saveButton());
    expect(
      await screen.findByText("題は 50 文字までです。1 文字減らしてください。"),
    ).toBeInTheDocument();
    expect(field("題")).toBeInvalid();
    expect(api.createMyReplyPhrase).not.toHaveBeenCalled();

    await user.clear(field("題"));
    await paste(field("題"), emojis(50)); // コードポイントで 50
    await user.click(saveButton());
    await waitFor(() =>
      expect(api.createMyReplyPhrase).toHaveBeenCalledTimes(1),
    );
  });

  test("サーバーが 422 を返したら保存の失敗の文を消えない知らせで出し、入れた値を消さない", async () => {
    const { user } = await openPhrasesTab({
      createMyReplyPhrase: vi.fn<CoachApi["createMyReplyPhrase"]>(
        async () => invalid,
      ),
    });
    await openAdd(user);
    await user.type(field("題"), "題");
    await user.type(field("本文"), "本文");
    await user.click(saveButton());

    expect(await screen.findByRole("alert")).toHaveTextContent(SAVE_FAILED);
    expect(field("題")).toHaveValue("題");
    expect(field("本文")).toHaveValue("本文");
    expect(saveButton()).toBeEnabled(); // 直して押し直せる
  });

  test("通信の失敗でも入れた値を残し、保存の失敗の文を出す", async () => {
    const { user } = await openPhrasesTab({
      createMyReplyPhrase: vi.fn<CoachApi["createMyReplyPhrase"]>(async () => ({
        ok: false,
        message: "サーバーに接続できません。",
      })),
    });
    await openAdd(user);
    await user.type(field("題"), "題");
    await user.type(field("本文"), "本文");
    await user.click(saveButton());

    expect(await screen.findByRole("alert")).toHaveTextContent(SAVE_FAILED);
    expect(field("題")).toHaveValue("題");
    expect(field("本文")).toHaveValue("本文");
  });
});

describe("画面 S2: 31 件目（reply_phrase_limit_reached）", () => {
  test("31 件目は result_message に上限の文言を出し、入れた題・本文を消さず、一覧へも戻らない（30 は max_phrases から作る）", async () => {
    const { api, user } = await openPhrasesTab({
      createMyReplyPhrase: vi.fn<CoachApi["createMyReplyPhrase"]>(async () =>
        conflict("reply_phrase_limit_reached"),
      ),
    });
    await openAdd(user);
    await user.type(field("題"), "31 件目");
    await user.type(field("本文"), "入れた本文");
    await user.click(saveButton());

    expect(await screen.findByRole("alert")).toHaveTextContent(LIMIT);
    expect(field("題")).toHaveValue("31 件目");
    expect(field("本文")).toHaveValue("入れた本文");
    expect(
      screen.getByRole("heading", { name: "定型文を追加する" }),
    ).toBeInTheDocument();
    expect(api.createMyReplyPhrase).toHaveBeenCalledTimes(1);
    expect(
      screen.queryByText("定型文を保存しました。"),
    ).not.toBeInTheDocument();
  });

  test("上限の数は一覧の max_phrases で変わる（max_phrases が 20 なら「20 件まで」）", async () => {
    const { user } = await openPhrasesTab(
      {
        createMyReplyPhrase: vi.fn<CoachApi["createMyReplyPhrase"]>(async () =>
          conflict("reply_phrase_limit_reached"),
        ),
      },
      { list: listOf(COACH_REPLY_PHRASES.phrases, 20) },
    );
    await openAdd(user);
    await user.type(field("題"), "題");
    await user.type(field("本文"), "本文");
    await user.click(saveButton());

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "定型文は 20 件までです。使わない定型文を消してから追加してください。",
    );
    expect(alert).not.toHaveTextContent("30 件");
  });

  test("上限のあと、使わない定型文を消してから戻って追加し直せる（入れた値は消さない・消した後に保存が通る）", async () => {
    let full = true;
    const { api, user } = await openPhrasesTab({
      createMyReplyPhrase: vi.fn<CoachApi["createMyReplyPhrase"]>(
        async (body) =>
          full
            ? conflict("reply_phrase_limit_reached")
            : {
                ok: true,
                data: phraseOf(
                  "b0000000-0000-4000-8000-0000000000ff",
                  body.title,
                  body.body,
                ),
              },
      ),
    });
    await openAdd(user);
    await user.type(field("題"), "題");
    await user.type(field("本文"), "本文");
    await user.click(saveButton());
    await screen.findByText(LIMIT);

    full = false; // 別の画面で使わない定型文を消した
    await user.click(saveButton());
    await waitFor(() =>
      expect(api.createMyReplyPhrase).toHaveBeenCalledTimes(2),
    );
    expect(
      await screen.findByText("定型文を保存しました。"),
    ).toBeInTheDocument();
  });
});

describe("画面 S2: 直す", () => {
  test("行を押すと、その定型文の題・本文を入れた「定型文を直す」が開く（一覧の行のデータで開き、「消す」が出る）", async () => {
    const { api, user } = await openPhrasesTab();
    await openEdit(user, "持ち物");

    expect(field("題")).toHaveValue(BELONGINGS.title);
    expect(field("本文")).toHaveValue(BELONGINGS.body);
    expect(
      screen.getByText(`あと ${200 - [...BELONGINGS.body].length} 文字`),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "消す" })).toBeInTheDocument();
    expect(saveButton()).toBeInTheDocument();
    expect(api.listMyReplyPhrases).toHaveBeenCalledTimes(1); // 1 件を読む操作は無い
  });

  test("直して保存すると、開いたときの版（expected_revision）を付けて PUT し、一覧に戻って「定型文を保存しました。」を出す", async () => {
    const { api, user } = await openPhrasesTab();
    await openEdit(user, "持ち物");
    await user.clear(field("題"));
    await user.type(field("題"), "持ち物の案内");
    await user.click(saveButton());

    await waitFor(() =>
      expect(api.updateMyReplyPhrase).toHaveBeenCalledWith(
        BELONGINGS.phrase_id,
        {
          title: "持ち物の案内",
          body: BELONGINGS.body,
          expected_revision: 2,
        },
      ),
    );
    expect(
      await screen.findByText("定型文を保存しました。"),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole("button", { name: /持ち物の案内/ }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: "定型文を直す" }),
    ).not.toBeInTheDocument();
  });

  test("直して保存し直したあとに、もう一度開くと新しい版（revision + 1）を付けて送る", async () => {
    const { api, user } = await openPhrasesTab();
    await openEdit(user, "お礼");
    await user.type(field("題"), "！");
    await user.click(saveButton());
    await screen.findByText("定型文を保存しました。");

    await openEdit(user, "お礼！");
    await user.type(field("題"), "？");
    await user.click(saveButton());
    await waitFor(() =>
      expect(api.updateMyReplyPhrase).toHaveBeenCalledTimes(2),
    );
    expect(
      vi.mocked(api.updateMyReplyPhrase).mock.calls[1]![1].expected_revision,
    ).toBe(2);
  });

  test("直すときも空・超過は送る前に止め、API は呼ばない（本文を空にすると「本文を入力してください。」）", async () => {
    const { api, user } = await openPhrasesTab();
    await openEdit(user, "持ち物");
    await user.clear(field("本文"));
    await user.click(saveButton());

    expect(
      await screen.findByText("本文を入力してください。"),
    ).toBeInTheDocument();
    expect(field("題")).toHaveValue("持ち物");
    expect(api.updateMyReplyPhrase).not.toHaveBeenCalled();
  });

  test("「やめる」は確認なしで一覧に戻り、直した分は保存されない", async () => {
    const { api, user } = await openPhrasesTab();
    await openEdit(user, "持ち物");
    await user.type(field("題"), "直しかけ");
    await user.click(screen.getByRole("button", { name: "やめる" }));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(await screen.findByText("3 件")).toBeInTheDocument();
    expect(api.updateMyReplyPhrase).not.toHaveBeenCalled();
    expect(screen.queryByText(/直しかけ/)).not.toBeInTheDocument();
  });

  test("409（別の画面で先に直された）は文言を出し、入れた値を消さず、上書きの再送もしない", async () => {
    const { api, user } = await openPhrasesTab({
      updateMyReplyPhrase: vi.fn<CoachApi["updateMyReplyPhrase"]>(async () =>
        conflict("reply_phrase_revision_conflict"),
      ),
    });
    await openEdit(user, "持ち物");
    await user.type(field("題"), "追記");
    await user.click(saveButton());

    expect(await screen.findByRole("alert")).toHaveTextContent(CONFLICT);
    expect(field("題")).toHaveValue("持ち物追記");
    expect(api.updateMyReplyPhrase).toHaveBeenCalledTimes(1);
    expect(
      screen.queryByText("定型文を保存しました。"),
    ).not.toBeInTheDocument();
    expect(screen.queryByText(SAVE_FAILED)).not.toBeInTheDocument(); // 通信の失敗の文とは別
  });

  test("409 のあと、一覧へ戻って開き直すと、サーバーの最新（直されたあとの版）で開く", async () => {
    let calls = 0;
    const api = mockApi({
      updateMyReplyPhrase: vi.fn<CoachApi["updateMyReplyPhrase"]>(async () =>
        conflict("reply_phrase_revision_conflict"),
      ),
      listMyReplyPhrases: vi.fn<CoachApi["listMyReplyPhrases"]>(async () => ({
        ok: true,
        data: listOf(
          calls++ === 0
            ? COACH_REPLY_PHRASES.phrases
            : [
                { ...BELONGINGS, body: "別の画面で直した本文", revision: 3 },
                THANKS,
                NEXT,
              ],
        ),
      })),
    });
    void api;
    const user = userEvent.setup();
    render(
      <CoachHome
        token="mock.coach.x"
        initialView="phrases"
        onViewChange={vi.fn()}
      />,
    );
    await user.click(await rowOf("持ち物"));
    await user.type(field("題"), "追記");
    await user.click(saveButton());
    await screen.findByText(CONFLICT);

    await user.click(screen.getByRole("button", { name: "やめる" }));
    await user.click(await rowOf("持ち物"));
    expect(
      await screen.findByRole("heading", { name: "定型文を直す" }),
    ).toBeInTheDocument();
    expect(field("本文")).toHaveValue("別の画面で直した本文");
    await user.click(saveButton());
    await waitFor(() =>
      expect(
        vi.mocked(api.updateMyReplyPhrase).mock.calls.at(-1)![1]
          .expected_revision,
      ).toBe(3),
    );
  });

  test("直すの 404（もう無い）も同じ文言で、入れた値を消さない", async () => {
    const { user } = await openPhrasesTab({
      updateMyReplyPhrase: vi.fn<CoachApi["updateMyReplyPhrase"]>(
        async () => notFound,
      ),
    });
    await openEdit(user, "持ち物");
    await user.type(field("本文"), "追記");
    await user.click(saveButton());

    expect(await screen.findByRole("alert")).toHaveTextContent(CONFLICT);
    expect(field("本文")).toHaveValue(`${BELONGINGS.body}追記`);
  });

  test("直すの 422 は保存の失敗の文を出し、値を残す", async () => {
    const { user } = await openPhrasesTab({
      updateMyReplyPhrase: vi.fn<CoachApi["updateMyReplyPhrase"]>(
        async () => invalid,
      ),
    });
    await openEdit(user, "持ち物");
    await user.type(field("題"), "追記");
    await user.click(saveButton());
    expect(await screen.findByRole("alert")).toHaveTextContent(SAVE_FAILED);
    expect(field("題")).toHaveValue("持ち物追記");
  });
});

describe("画面 S2: 消す（確認つき）", () => {
  test("「消す」は確認（題「定型文を消す」・danger・対象の題を入れた本文）を経て、開いたときの版で DELETE し、一覧に戻って「定型文を消しました。」を出す", async () => {
    const { api, user } = await openPhrasesTab();
    await openEdit(user, "持ち物");
    await user.click(screen.getByRole("button", { name: "消す" }));

    const confirm = await dialog();
    expect(within(confirm).getByText("定型文を消す")).toBeInTheDocument();
    expect(
      within(confirm).getByText(
        "「持ち物」を消します。消すと元に戻せません。返信にすでに入れた文は変わりません。",
      ),
    ).toBeInTheDocument();
    expect(api.deleteMyReplyPhrase).not.toHaveBeenCalled(); // 確認の前には消さない

    await user.click(within(confirm).getByRole("button", { name: "消す" }));
    await waitFor(() =>
      expect(api.deleteMyReplyPhrase).toHaveBeenCalledWith(
        BELONGINGS.phrase_id,
        2,
      ),
    );
    expect(await screen.findByText("定型文を消しました。")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /持ち物/ }),
    ).not.toBeInTheDocument();
    expect(screen.getByText("2 件")).toBeInTheDocument();
  });

  test("確認の「やめる」は何も消さず、確認だけを閉じて直す画面に留まる（入れた値も残る）", async () => {
    const { api, user } = await openPhrasesTab();
    await openEdit(user, "持ち物");
    await user.type(field("題"), "追記");
    await user.click(screen.getByRole("button", { name: "消す" }));
    await user.click(
      within(await dialog()).getByRole("button", { name: "やめる" }),
    );

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(api.deleteMyReplyPhrase).not.toHaveBeenCalled();
    expect(
      screen.getByRole("heading", { name: "定型文を直す" }),
    ).toBeInTheDocument();
    expect(field("題")).toHaveValue("持ち物追記");
  });

  test("最後の 1 件を消すと、空の案内に変わる", async () => {
    const { user } = await openPhrasesTab({}, { list: listOf([THANKS]) });
    await openEdit(user, "お礼");
    await user.click(screen.getByRole("button", { name: "消す" }));
    await user.click(
      within(await dialog()).getByRole("button", { name: "消す" }),
    );
    expect(
      await screen.findByText(/まだ定型文はありません/),
    ).toBeInTheDocument();
  });

  test("消すが 409 なら同じ文言を出し、一覧へは戻らず、再送もしない", async () => {
    const { api, user } = await openPhrasesTab({
      deleteMyReplyPhrase: vi.fn<CoachApi["deleteMyReplyPhrase"]>(async () =>
        conflict("reply_phrase_revision_conflict"),
      ),
    });
    await openEdit(user, "持ち物");
    await user.click(screen.getByRole("button", { name: "消す" }));
    await user.click(
      within(await dialog()).getByRole("button", { name: "消す" }),
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(CONFLICT);
    expect(
      screen.getByRole("heading", { name: "定型文を直す" }),
    ).toBeInTheDocument();
    expect(api.deleteMyReplyPhrase).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("定型文を消しました。")).not.toBeInTheDocument();
  });

  test("消すが通信の失敗なら「消せませんでした。もう一度「消す」を押してください。」を出し、直す画面に留まる", async () => {
    const { user } = await openPhrasesTab({
      deleteMyReplyPhrase: vi.fn<CoachApi["deleteMyReplyPhrase"]>(async () => ({
        ok: false,
        message: "サーバーに接続できません。",
      })),
    });
    await openEdit(user, "持ち物");
    await user.click(screen.getByRole("button", { name: "消す" }));
    await user.click(
      within(await dialog()).getByRole("button", { name: "消す" }),
    );

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "消せませんでした。もう一度「消す」を押してください。",
    );
    expect(
      screen.getByRole("heading", { name: "定型文を直す" }),
    ).toBeInTheDocument();
    expect(field("題")).toHaveValue("持ち物");
  });

  test("消すの確認で二重に押しても API は 1 回だけ", async () => {
    let resolve!: (
      r: Awaited<ReturnType<CoachApi["deleteMyReplyPhrase"]>>,
    ) => void;
    const { api, user } = await openPhrasesTab({
      deleteMyReplyPhrase: vi.fn<CoachApi["deleteMyReplyPhrase"]>(
        () => new Promise((r) => (resolve = r)),
      ),
    });
    await openEdit(user, "持ち物");
    await user.click(screen.getByRole("button", { name: "消す" }));
    await user.dblClick(
      within(await dialog()).getByRole("button", { name: "消す" }),
    );

    expect(api.deleteMyReplyPhrase).toHaveBeenCalledTimes(1);
    resolve({ ok: true, data: listOf([THANKS, NEXT]) });
    expect(await screen.findByText("定型文を消しました。")).toBeInTheDocument();
  });
});

describe("スマホの幅（600px 未満で 1 列・押す所は 48px 以上）", () => {
  // jsdom は幅も高さも測れない。実寸はキャプチャと実機で見る（確かめていない範囲）。ここでは Tailwind のクラスで表す。
  const MIN_HEIGHT = /^min-h-(12|14|16|\[(4[89]|[5-9]\d|\d{3,})px\])$/;
  const tall = (el: Element) =>
    [...el.classList].some((c) => MIN_HEIGHT.test(c));
  /** 修飾子なし（＝600px 未満でも効く）の複数列の指定 */
  const multiColumn = (el: Element) =>
    [...el.classList].some(
      (c) =>
        /^(grid-cols-([2-9]|1\d)|columns-([2-9]|1\d))/.test(c) &&
        !c.includes(":"),
    );

  test("一覧: 「追加する」と各行は押す所の最小の高さ（48px 以上）を持ち、行を並べる枠は 1 列を崩す指定を持たない", async () => {
    await openPhrasesTab();
    await screen.findByText("お礼");
    expect(tall(screen.getByRole("button", { name: "追加する" }))).toBe(true);
    for (const row of screen.getAllByRole("button", {
      name: /お礼|持ち物|次回の案内/,
    })) {
      expect(tall(row)).toBe(true);
      for (
        let el: Element | null = row;
        el && el.closest("[role=tabpanel]");
        el = el.parentElement
      ) {
        expect(multiColumn(el), `${el.tagName}.${el.className}`).toBe(false);
      }
    }
  });

  test("フォーム: 題・本文・保存する・やめる・消すは 48px 以上で、欄を横に並べる指定を持たない", async () => {
    const { user } = await openPhrasesTab();
    await openEdit(user, "持ち物");
    for (const name of ["保存する", "やめる", "消す"]) {
      expect(tall(screen.getByRole("button", { name })), name).toBe(true);
    }
    expect(tall(field("題"))).toBe(true);
    for (const el of [field("題"), field("本文")]) {
      for (
        let node: Element | null = el;
        node && !node.matches("[role=tabpanel]");
        node = node.parentElement
      ) {
        expect(multiColumn(node), `${node.tagName}.${node.className}`).toBe(
          false,
        );
      }
    }
  });
});
