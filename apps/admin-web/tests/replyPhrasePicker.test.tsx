import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { LessonReviewReplyForm } from "@/components/coach/LessonReviewReplyForm";
import { MessageThreadView } from "@/components/coach/MessageThreadView";

import { COACH_REPLY_PHRASES, COACH_REPLY_PHRASES_EMPTY } from "../screenshots/fixtures";

// 定型文の欄（ReplyPhrasePicker）の試験。欄は 2 つの返信欄（チャット・評価への返信）の中に出るので、
// 部品の内部の props に縛られないよう、2 つの欄を通して同じ期待で確かめる（画面の作り手が部品の形を決める）。
// 応答は screenshots/fixtures.ts の COACH_REPLY_PHRASES と同じ形（入力はリポジトリ内の固定の値だけ）。
// 確かめるのは単体の範囲。実ブラウザでの 600px 未満の見た目・押す所の大きさはキャプチャに任せる（K-0190）。

const THREAD_ID = "88888888-8888-4888-8888-888888888881";
const [OTSU, MOCHIMONO] = COACH_REPLY_PHRASES.phrases;

type ListResult = Awaited<ReturnType<CoachApi["listMyReplyPhrases"]>>;
type Listing = CoachApi["listMyReplyPhrases"];

const REVIEW: Schemas["CoachReview"] = {
  review_id: "33333333-3333-4333-8333-333333333333",
  lesson_id: "44444444-4444-4444-8444-444444444444",
  rating: 5,
  comment: "フォームがよく分かりました",
  submitted_at: "2026-10-20T03:00:00Z",
  lesson_menu: null,
  reply: null,
};

type Host = {
  name: string;
  /** 入力欄のラベル */
  field: string;
  /** 欄を描いて、入れる先の入力欄を返す（「定型文」はまだ押さない）。 */
  mount: (listMyReplyPhrases: Listing) => Promise<{ user: ReturnType<typeof userEvent.setup> }>;
};

const HOSTS: Host[] = [
  {
    name: "チャットの返信欄",
    field: "送るメッセージ",
    async mount(listMyReplyPhrases) {
      const api = {
        listMessages: vi.fn<CoachApi["listMessages"]>(async (threadId) => ({
          ok: true,
          data: { thread_id: threadId, messages: [] },
        })),
        sendMessage: vi.fn<CoachApi["sendMessage"]>(),
        markMessageThreadRead: vi.fn<CoachApi["markMessageThreadRead"]>(),
        listMyCoachVideos: vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({
          ok: true,
          data: { videos: [] },
        })),
        returnVideoReview: vi.fn<CoachApi["returnVideoReview"]>(),
        listMyReplyPhrases,
      };
      api.markMessageThreadRead.mockResolvedValue({ ok: false, message: "使わない" });
      render(
        <MessageThreadView
          api={api}
          threadId={THREAD_ID}
          studentName="佐藤さん"
          onRead={() => {}}
          onChanged={() => {}}
        />,
      );
      await screen.findByLabelText("送るメッセージ");
      return { user: userEvent.setup() };
    },
  },
  {
    name: "評価への返信欄",
    field: "返信",
    async mount(listMyReplyPhrases) {
      const api = {
        replyToLessonReview: vi.fn<CoachApi["replyToLessonReview"]>(),
        listMyReplyPhrases,
      };
      render(<LessonReviewReplyForm api={api} review={REVIEW} onSaved={() => {}} />);
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "返信する" }));
      await screen.findByLabelText("返信");
      return { user };
    },
  },
];

const ok = (data: Schemas["CoachReplyPhraseList"]): ListResult => ({ ok: true, data });

describe.each(HOSTS)("定型文の欄: $name", (host) => {
  test("「定型文」は aria-expanded で開閉し、開くたびに listMyReplyPhrases を呼ぶ（閉じて開き直すと 2 回目も呼ぶ）", async () => {
    const list = vi.fn<Listing>(async () => ok(COACH_REPLY_PHRASES));
    const { user } = await host.mount(list);
    const toggle = screen.getByRole("button", { name: "定型文" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(list).not.toHaveBeenCalled();

    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    await screen.findByRole("button", { name: "定型文「お礼」を入れる" });
    expect(list).toHaveBeenCalledTimes(1);

    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("group", { name: "入れる定型文を選んでください" })).not.toBeInTheDocument();

    await user.click(toggle);
    await screen.findByRole("button", { name: "定型文「お礼」を入れる" });
    expect(list).toHaveBeenCalledTimes(2);
  });

  test("2 回目に開いたときは取り直した一覧を出す（別のタブで直した題が古いまま出ない）", async () => {
    const list = vi
      .fn<Listing>()
      .mockResolvedValueOnce(ok(COACH_REPLY_PHRASES))
      .mockResolvedValueOnce(
        ok({ phrases: [{ ...OTSU!, title: "お礼（直した）" }], max_phrases: 30 }),
      );
    const { user } = await host.mount(list);
    const toggle = screen.getByRole("button", { name: "定型文" });
    await user.click(toggle);
    await screen.findByRole("button", { name: "定型文「お礼」を入れる" });
    await user.click(toggle);
    await user.click(toggle);

    expect(await screen.findByRole("button", { name: "定型文「お礼（直した）」を入れる" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "定型文「持ち物」を入れる" })).not.toBeInTheDocument();
  });

  test("欄は legend「入れる定型文を選んでください」の group で、行は button・aria-label「定型文「{題}」を入れる」", async () => {
    const { user } = await host.mount(vi.fn<Listing>(async () => ok(COACH_REPLY_PHRASES)));
    await user.click(screen.getByRole("button", { name: "定型文" }));

    const group = await screen.findByRole("group", { name: "入れる定型文を選んでください" });
    const rows = within(group).getAllByRole("button");
    expect(rows.map((row) => row.getAttribute("aria-label"))).toEqual(
      COACH_REPLY_PHRASES.phrases.map((phrase) => `定型文「${phrase.title}」を入れる`),
    );
  });

  test("行を押すと入力欄に入り、欄を閉じて入力欄にフォーカスを移し、role=status で「「{題}」を入れました。」と読み上げる", async () => {
    const { user } = await host.mount(vi.fn<Listing>(async () => ok(COACH_REPLY_PHRASES)));
    await user.click(screen.getByRole("button", { name: "定型文" }));
    await user.click(await screen.findByRole("button", { name: "定型文「持ち物」を入れる" }));

    const field = screen.getByLabelText(host.field);
    expect(field).toHaveValue(MOCHIMONO!.body);
    expect(field).toHaveFocus();
    expect(screen.queryByRole("group", { name: "入れる定型文を選んでください" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "定型文" })).toHaveAttribute("aria-expanded", "false");
    await waitFor(() =>
      expect(
        screen.getAllByRole("status").filter((node) => node.textContent === "「持ち物」を入れました。"),
      ).toHaveLength(1),
    );
  });

  test("読み上げ用の status は欄を開く前から空で DOM にあり、入れると同じ要素の中身だけが変わる（欄が閉じても残る・同じ定型文をもう一度入れても入る）", async () => {
    const { user } = await host.mount(vi.fn<Listing>(async () => ok(COACH_REPLY_PHRASES)));
    const toggle = screen.getByRole("button", { name: "定型文" });
    const live = screen.getAllByRole("status").find((node) => node.textContent === "");
    expect(live).toBeDefined();

    await user.click(toggle);
    await user.click(await screen.findByRole("button", { name: "定型文「お礼」を入れる" }));
    await waitFor(() => expect(live!.textContent).toBe("「お礼」を入れました。"));
    // 欄が閉じたあとも、同じ要素が DOM に残る。
    expect(live!.isConnected).toBe(true);
    expect(screen.queryByRole("group", { name: "入れる定型文を選んでください" })).not.toBeInTheDocument();

    await user.click(toggle);
    expect(live!.textContent).toBe("");
    await user.click(await screen.findByRole("button", { name: "定型文「お礼」を入れる" }));
    await waitFor(() => expect(live!.textContent).toBe("「お礼」を入れました。"));
    expect(live!.isConnected).toBe(true);
  });

  test("Esc で閉じて、フォーカスを「定型文」ボタンに戻す。入力欄の文は変わらない", async () => {
    const { user } = await host.mount(vi.fn<Listing>(async () => ok(COACH_REPLY_PHRASES)));
    await user.type(screen.getByLabelText(host.field), "書きかけ");
    const toggle = screen.getByRole("button", { name: "定型文" });
    await user.click(toggle);
    const row = await screen.findByRole("button", { name: "定型文「お礼」を入れる" });
    row.focus();
    expect(row).toHaveFocus();

    await user.keyboard("{Escape}");

    expect(screen.queryByRole("group", { name: "入れる定型文を選んでください" })).not.toBeInTheDocument();
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(toggle).toHaveFocus();
    expect(screen.getByLabelText(host.field)).toHaveValue("書きかけ");
  });

  test("読み込み中は「定型文を読み込んでいます…」を欄の中に出し、返信の入力は止めない", async () => {
    let resolve: (value: ListResult) => void = () => {};
    const list = vi.fn<Listing>(() => new Promise<ListResult>((r) => (resolve = r)));
    const { user } = await host.mount(list);
    await user.click(screen.getByRole("button", { name: "定型文" }));

    const group = await screen.findByRole("group", { name: "入れる定型文を選んでください" });
    expect(within(group).getByText("定型文を読み込んでいます…")).toBeInTheDocument();
    await user.type(screen.getByLabelText(host.field), "打てる");
    expect(screen.getByLabelText(host.field)).toHaveValue("打てる");

    resolve(ok(COACH_REPLY_PHRASES));
    await screen.findByRole("button", { name: "定型文「お礼」を入れる" });
    expect(within(group).queryByText("定型文を読み込んでいます…")).not.toBeInTheDocument();
  });

  test("1 件も無いときは「まだ定型文はありません。」と「定型文を管理する」のリンクを出す", async () => {
    const { user } = await host.mount(vi.fn<Listing>(async () => ok(COACH_REPLY_PHRASES_EMPTY)));
    await user.click(screen.getByRole("button", { name: "定型文" }));

    const group = await screen.findByRole("group", { name: "入れる定型文を選んでください" });
    expect(await within(group).findByText("まだ定型文はありません。")).toBeInTheDocument();
    expect(within(group).queryAllByRole("button")).toHaveLength(0);
    expect(screen.getByRole("link", { name: "定型文を管理する" })).toBeInTheDocument();
  });

  test("読み込みに失敗したら、欄の中に理由を出し、返信そのものは書ける", async () => {
    const list = vi.fn<Listing>(async () => ({ ok: false, message: "通信できませんでした。" }));
    const { user } = await host.mount(list);
    await user.click(screen.getByRole("button", { name: "定型文" }));

    const group = await screen.findByRole("group", { name: "入れる定型文を選んでください" });
    expect(
      await within(group).findByText("定型文を読み込めませんでした。もう一度「定型文」を押してください。"),
    ).toBeInTheDocument();
    expect(within(group).queryAllByRole("button")).toHaveLength(0);
    await user.type(screen.getByLabelText(host.field), "書ける");
    expect(screen.getByLabelText(host.field)).toHaveValue("書ける");
  });

  test("失敗のあと、閉じて開き直すともう一度呼び、読めれば一覧を出す", async () => {
    const list = vi
      .fn<Listing>()
      .mockResolvedValueOnce({ ok: false, message: "通信できませんでした。" })
      .mockResolvedValueOnce(ok(COACH_REPLY_PHRASES));
    const { user } = await host.mount(list);
    const toggle = screen.getByRole("button", { name: "定型文" });
    await user.click(toggle);
    await screen.findByText("定型文を読み込めませんでした。もう一度「定型文」を押してください。");
    await user.click(toggle);
    await user.click(toggle);

    expect(await screen.findByRole("button", { name: "定型文「お礼」を入れる" })).toBeInTheDocument();
    expect(
      screen.queryByText("定型文を読み込めませんでした。もう一度「定型文」を押してください。"),
    ).not.toBeInTheDocument();
  });

  test("「定型文を管理する」は a 要素で、href=/coach?tab=phrases・target=_blank・rel に noopener（書きかけを残して新しいタブで開く）", async () => {
    const { user } = await host.mount(vi.fn<Listing>(async () => ok(COACH_REPLY_PHRASES)));
    await user.type(screen.getByLabelText(host.field), "書きかけ");
    await user.click(screen.getByRole("button", { name: "定型文" }));
    await screen.findByRole("button", { name: "定型文「お礼」を入れる" });

    const link = screen.getByRole("link", { name: "定型文を管理する" });
    expect(link.tagName).toBe("A");
    expect(link).toHaveAttribute("href", "/coach?tab=phrases");
    expect(link).toHaveAttribute("target", "_blank");
    expect(link.getAttribute("rel")?.split(/\s+/)).toContain("noopener");
    // 押しても（同じタブで遷移しないので）書きかけは残る。
    expect(screen.getByLabelText(host.field)).toHaveValue("書きかけ");
  });

  test("入力欄に文があるときは、改行 1 つを挟んで末尾に足す", async () => {
    const { user } = await host.mount(vi.fn<Listing>(async () => ok(COACH_REPLY_PHRASES)));
    await user.type(screen.getByLabelText(host.field), "こんにちは");
    await user.click(screen.getByRole("button", { name: "定型文" }));
    await user.click(await screen.findByRole("button", { name: "定型文「お礼」を入れる" }));

    await waitFor(() =>
      expect(screen.getByLabelText(host.field)).toHaveValue(`こんにちは\n${OTSU!.body}`),
    );
  });
});
