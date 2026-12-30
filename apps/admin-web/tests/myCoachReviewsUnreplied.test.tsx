import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, test, vi } from "vitest";

import type { CoachApi } from "@/api/coach";
import { MyCoachReviews } from "@/components/coach/MyCoachReviews";
import { formatDateTime } from "@/components/labels";

import { COACH_REPLY_PHRASES } from "../screenshots/fixtures";

// 「自分の評価」の「返信していない評価」の絞り込み（tk-114 / ui_design）。
// 入力はこのファイルの固定の値だけ（リポ外の設定は読まない。K-0186）。
// 確かめるのは単体の範囲（手元の絞りと文言）。実ブラウザでの見た目・折り返しは確かめていない（K-0190）。

const COACH_ID = "22222222-2222-4222-8222-222222222222";
const ACCOUNT = { account_id: COACH_ID, role: "coach" as const, display_name: "山田コーチ" };

const MENU = { lesson_menu_id: "77777777-7777-4777-8777-777777777777", name: "サーブ特訓" };
const REPLY = { comment: "ご意見ありがとうございます。次回は長めに取ります。", replied_at: "2026-10-02T01:00:00Z" };

// API が返す並び（新しい順）。返信なし（reply: null）・あり・なしが混ざる。
const UNREPLIED_NEW = {
  review_id: "33333333-3333-4333-8333-333333333333",
  lesson_id: "44444444-4444-4444-8444-444444444444",
  rating: 5,
  comment: "フォームがよく分かりました",
  submitted_at: "2026-10-20T03:00:00Z",
  lesson_menu: MENU,
  reply: null,
};
const REPLIED = {
  review_id: "55555555-5555-4555-8555-555555555555",
  lesson_id: "66666666-6666-4666-8666-666666666666",
  rating: 3,
  comment: "もう少し時間がほしかった",
  submitted_at: "2026-10-10T09:30:00Z",
  lesson_menu: null,
  reply: REPLY,
};
const UNREPLIED_OLD = {
  review_id: "88888888-8888-4888-8888-888888888888",
  lesson_id: "99999999-9999-4999-8999-999999999999",
  rating: 4,
  comment: "また受けたいです",
  submitted_at: "2026-10-01T09:30:00Z",
  lesson_menu: null,
  reply: null,
};
const MIXED = [UNREPLIED_NEW, REPLIED, UNREPLIED_OLD];

function mockApi(reviews: typeof MIXED = MIXED, overrides: Partial<Pick<CoachApi, "replyToLessonReview">> = {}) {
  return {
    getMyAccount: vi.fn<CoachApi["getMyAccount"]>(async () => ({ ok: true, data: ACCOUNT })),
    getCoachReviewSummary: vi.fn<CoachApi["getCoachReviewSummary"]>(async (coachId) => ({
      ok: true,
      data: { coach_id: coachId, review_count: reviews.length, average_rating: 4 },
    })),
    listCoachReviews: vi.fn<CoachApi["listCoachReviews"]>(async (coachId) => ({
      ok: true,
      data: { coach_id: coachId, reviews },
    })),
    listMyReplyPhrases: vi.fn<CoachApi["listMyReplyPhrases"]>(async () => ({
      ok: true,
      data: COACH_REPLY_PHRASES,
    })),
    replyToLessonReview: vi.fn<CoachApi["replyToLessonReview"]>(async (_id, body) => ({
      ok: true,
      data: { comment: body.comment, replied_at: "2026-10-26T03:00:00Z" },
    })),
    ...overrides,
  };
}

async function open(api: ReturnType<typeof mockApi>) {
  render(<MyCoachReviews api={api} />);
  await screen.findByLabelText("評価の件数と平均");
}

const select = () => screen.getByRole("combobox", { name: "表示する評価" });
const rows = () =>
  within(screen.getByRole("list", { name: "評価の一覧" }))
    .getAllByRole("listitem")
    .map((item) => item.textContent ?? "");
const summaryValue = (label: string) =>
  Array.from(screen.getByLabelText("評価の件数と平均").querySelectorAll("dt"))
    .find((dt) => dt.textContent === label)?.nextElementSibling?.textContent;
const pickUnreplied = () => userEvent.selectOptions(select(), "返信していない評価");

describe("自分の評価: 返信していない評価だけを見る", () => {
  test("選択欄は「すべて」から始まり、選択肢は「すべて」「返信していない評価」の 2 つで、全件を返した順に出す", async () => {
    await open(mockApi());

    expect(select()).toHaveValue(screen.getByRole("option", { name: "すべて" }).getAttribute("value"));
    expect(within(select()).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "すべて",
      "返信していない評価",
    ]);
    expect(screen.getByText("受けた評価（新しい順）")).toBeInTheDocument();
    const shown = rows();
    expect(shown).toHaveLength(3);
    expect(shown[0]).toContain("フォームがよく分かりました");
    expect(shown[1]).toContain("もう少し時間がほしかった");
    expect(shown[2]).toContain("また受けたいです");
    // 選択欄は件数と平均の下・一覧の上。
    const summary = screen.getByLabelText("評価の件数と平均");
    const list = screen.getByRole("list", { name: "評価の一覧" });
    expect(summary.compareDocumentPosition(select()) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(select().compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  test("「返信していない評価」にすると reply が無い評価だけが、返った順のまま出る", async () => {
    await open(mockApi());
    await pickUnreplied();

    const shown = rows();
    expect(shown).toHaveLength(2);
    expect(shown[0]).toContain("フォームがよく分かりました");
    expect(shown[1]).toContain("また受けたいです");
    expect(screen.queryByText("もう少し時間がほしかった")).not.toBeInTheDocument();
    for (const item of within(screen.getByRole("list", { name: "評価の一覧" })).getAllByRole("listitem")) {
      expect(within(item).getByRole("button", { name: "返信する" })).toBeInTheDocument();
    }
    expect(screen.getByText("受けた評価（返信していない評価・新しい順）")).toBeInTheDocument();
  });

  test("reply キーが無い評価（契約の省略）も返信していないものとして出す", async () => {
    const { reply: _a, ...noReplyKey } = UNREPLIED_NEW;
    await open(mockApi([noReplyKey as unknown as typeof UNREPLIED_NEW, REPLIED]));
    await pickUnreplied();

    expect(rows()).toHaveLength(1);
    expect(rows()[0]).toContain("フォームがよく分かりました");
  });

  test("「すべて」に戻すと全件が返った順に戻る", async () => {
    await open(mockApi());
    await pickUnreplied();
    await userEvent.selectOptions(select(), "すべて");

    const shown = rows();
    expect(shown).toHaveLength(3);
    expect(shown[1]).toContain("もう少し時間がほしかった");
    expect(screen.getByText("受けた評価（新しい順）")).toBeInTheDocument();
  });

  test("件数と平均は絞っても変わらず、件数の値に「（絞る前の数）」を添える", async () => {
    await open(mockApi());
    expect(summaryValue("評価の件数")).toBe("3 件");
    expect(summaryValue("点の平均（1〜5）")).toBe("4.00");

    await pickUnreplied();
    expect(summaryValue("評価の件数")).toContain("3 件");
    expect(summaryValue("評価の件数")).toContain("（絞る前の数）");
    expect(summaryValue("点の平均（1〜5）")).toBe("4.00");

    await userEvent.selectOptions(select(), "すべて");
    expect(summaryValue("評価の件数")).toBe("3 件");
  });

  test("切り替えで API を呼び直さない（一覧は本人の ID だけで 1 回、件数と平均も 1 回）", async () => {
    const api = mockApi();
    await open(api);
    await pickUnreplied();
    await userEvent.selectOptions(select(), "すべて");
    await pickUnreplied();

    expect(api.listCoachReviews).toHaveBeenCalledTimes(1);
    expect(api.listCoachReviews).toHaveBeenCalledWith(COACH_ID);
    expect(api.getCoachReviewSummary).toHaveBeenCalledTimes(1);
    expect(api.getMyAccount).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("読み込み中…")).not.toBeInTheDocument();
  });

  test("絞った中で 0 件（全部返信済み）なら、一覧の代わりに次の操作つきの文言を出す", async () => {
    await open(mockApi([REPLIED]));
    await pickUnreplied();

    expect(
      screen.getByText("返信していない評価はありません。「すべて」に戻すと、返信済みの評価も見られます。"),
    ).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "評価の一覧" })).not.toBeInTheDocument();
    expect(screen.queryByText("まだ評価はありません")).not.toBeInTheDocument();
    expect(screen.getByText("受けた評価（返信していない評価・新しい順）")).toBeInTheDocument();
    expect(summaryValue("評価の件数")).toContain("1 件");

    await userEvent.selectOptions(select(), "すべて");
    expect(rows()).toHaveLength(1);
  });

  test("評価が全体で 0 件なら「まだ評価はありません」だけで、選択欄は出さない", async () => {
    await open(mockApi([]));

    expect(screen.getByText("まだ評価はありません")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "表示する評価" })).not.toBeInTheDocument();
  });

  test("読み込み中は選択欄を出さない", async () => {
    const api = mockApi();
    render(<MyCoachReviews api={api} />);
    expect(screen.getByText("読み込み中…")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "表示する評価" })).not.toBeInTheDocument();
    await screen.findByLabelText("評価の件数と平均");
  });

  test("失敗のときは誤りの知らせだけで選択欄を出さない", async () => {
    const api = mockApi();
    api.listCoachReviews.mockResolvedValue({ ok: false, message: "サーバーに接続できません。" });
    render(<MyCoachReviews api={api} />);

    expect(await screen.findByRole("alert")).toHaveTextContent("サーバーに接続できません。");
    expect(screen.queryByRole("combobox", { name: "表示する評価" })).not.toBeInTheDocument();
  });

  test("絞っている間に返信を保存した行は、その場で消えず「返信済み」の表示で残り、切り替えると外れる", async () => {
    const api = mockApi();
    await open(api);
    await pickUnreplied();
    const row = within(screen.getByRole("list", { name: "評価の一覧" })).getAllByRole("listitem")[0]!;

    await userEvent.click(within(row).getByRole("button", { name: "返信する" }));
    await userEvent.type(within(row).getByLabelText("返信"), "ありがとうございます！");
    await userEvent.click(within(row).getByRole("button", { name: "保存する" }));

    expect(api.replyToLessonReview).toHaveBeenCalledWith(UNREPLIED_NEW.review_id, {
      comment: "ありがとうございます！",
    });
    expect(await within(row).findByRole("status")).toHaveTextContent("返信を保存しました。");
    const saved = within(row).getByRole("region", { name: "あなたの返信" });
    expect(saved).toHaveTextContent("ありがとうございます！");
    expect(saved).toHaveTextContent(formatDateTime("2026-10-26T03:00:00Z"));
    expect(within(row).getByRole("button", { name: "返信を書き直す" })).toBeInTheDocument();
    // 絞ったまま、行は残る（もう 1 件の返信なしの行も）。
    expect(rows()).toHaveLength(2);
    expect(rows()[0]).toContain("フォームがよく分かりました");
    expect(api.listCoachReviews).toHaveBeenCalledTimes(1);

    // 「すべて」へ戻すと全件、もう一度絞ると保存した行は外れる。
    await userEvent.selectOptions(select(), "すべて");
    expect(rows()).toHaveLength(3);
    await pickUnreplied();
    expect(rows()).toHaveLength(1);
    expect(rows()[0]).toContain("また受けたいです");
  });

  test("絞っている間の保存に失敗したら、行に誤りの文を出し、入れた文を残す", async () => {
    const api = mockApi(MIXED, {
      replyToLessonReview: vi.fn<CoachApi["replyToLessonReview"]>(async () => ({
        ok: false,
        code: "forbidden",
        message: "権限がないためアクセスできません。",
      })),
    });
    await open(api);
    await pickUnreplied();
    const row = within(screen.getByRole("list", { name: "評価の一覧" })).getAllByRole("listitem")[0]!;

    await userEvent.click(within(row).getByRole("button", { name: "返信する" }));
    await userEvent.type(within(row).getByLabelText("返信"), "ありがとうございます");
    await userEvent.click(within(row).getByRole("button", { name: "保存する" }));

    expect(await within(row).findByRole("alert")).toHaveTextContent("権限がないためアクセスできません。");
    expect(within(row).getByLabelText("返信")).toHaveValue("ありがとうございます");
    expect(rows()).toHaveLength(2);
  });

  test("最後の返信なしの行に返信しても、絞ったまま 0 件の文言には切り替わらず、行が残る", async () => {
    await open(mockApi([UNREPLIED_NEW, REPLIED]));
    await pickUnreplied();
    const row = within(screen.getByRole("list", { name: "評価の一覧" })).getAllByRole("listitem")[0]!;

    await userEvent.click(within(row).getByRole("button", { name: "返信する" }));
    await userEvent.type(within(row).getByLabelText("返信"), "ありがとう");
    await userEvent.click(within(row).getByRole("button", { name: "保存する" }));

    expect(await within(row).findByRole("status")).toHaveTextContent("返信を保存しました。");
    expect(screen.queryByText(/返信していない評価はありません/)).not.toBeInTheDocument();
    expect(rows()).toHaveLength(1);
  });
});
