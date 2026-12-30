import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { CoachChat } from "@/components/coach/CoachChat";
import { formatDateTime } from "@/components/labels";

import { COACH_REPLY_PHRASES } from "../screenshots/fixtures";

const COACH_ID = "22222222-2222-4222-8222-222222222222";
const STUDENT_ID = "33333333-3333-4333-8333-333333333333";
const OTHER_STUDENT_ID = "33333333-3333-4333-8333-333333333334";
const THREAD_ID = "88888888-8888-4888-8888-888888888881";
const OTHER_THREAD_ID = "88888888-8888-4888-8888-888888888882";
const VIDEO_ID = "66666666-6666-4666-8666-666666666661";
const RETURNED_VIDEO_ID = "66666666-6666-4666-8666-666666666662";
const REVIEW_ID = "77777777-7777-4777-8777-777777777777";
const SYSTEM_ID = "00000000-0000-0000-0000-000000000000";

type ChatApi = Parameters<typeof CoachChat>[0]["api"];

let sequence = 0;
function message(
  fields: Partial<Schemas["Message"]> &
    Pick<Schemas["Message"], "kind" | "sender_role" | "body" | "sent_at">,
): Schemas["Message"] {
  sequence += 1;
  return {
    message_id: `99999999-9999-4999-8999-${String(sequence).padStart(12, "0")}`,
    thread_id: THREAD_ID,
    sender_id:
      fields.sender_role === "coach"
        ? COACH_ID
        : fields.sender_role === "student"
          ? STUDENT_ID
          : SYSTEM_ID,
    read_at: null,
    ...fields,
  };
}

function thread(
  threadId: string,
  studentId: string,
  unread: number,
  last: Schemas["Message"] | null,
): Schemas["MessageThread"] {
  return {
    thread_id: threadId,
    student_id: studentId,
    coach_id: COACH_ID,
    opened_at: "2026-10-01T01:00:00Z",
    last_message: last,
    unread_count: unread,
    unanswered: false,
  };
}

/** 生徒（STUDENT_ID）が「佐藤さん」のスレッド。 */
function satoThread(unread: number, last: Schemas["Message"] | null) {
  return { ...thread(THREAD_ID, STUDENT_ID, unread, last), student_display_name: "佐藤さん" };
}

function booking(studentId: string, name?: string): Schemas["CoachBooking"] {
  return {
    booking: {
      booking_id: `44444444-4444-4444-8444-${studentId.slice(-12)}`,
      slot_id: "55555555-5555-4555-8555-555555555555",
      student_id: studentId,
      coach_id: COACH_ID,
      is_trial: true,
      status: "confirmed",
      starts_at: "2026-10-02T01:00:00Z",
      created_at: "2026-10-01T01:00:00Z",
    },
    slot: {
      slot_id: "55555555-5555-4555-8555-555555555555",
      coach_id: COACH_ID,
      sport: "tennis",
      starts_at: "2026-10-02T01:00:00Z",
      ends_at: "2026-10-02T02:00:00Z",
      status: "booked",
      capacity: 1,
      remaining_seats: 0,
    },
    ...(name ? { student_display_name: name } : {}),
  };
}

const AI_COMMENT = "フォームの安定性に注目して、コーチの添削をお待ちください。";

const NOTE = "サーブのトスが安定しません。見てもらえますか？";
const RETURNED_NOTE = "バックハンドの握りを見てください";

const WAITING_VIDEO: Schemas["CoachVideo"] = {
  video_id: VIDEO_ID,
  note: NOTE,
  submitted_at: "2026-10-20T01:00:00Z",
  review_status: "in_progress",
  student_display_name: "佐藤さん",
  ai_feedback: { comment: AI_COMMENT, created_at: "2026-10-20T01:00:05Z" },
};
const RETURNED_VIDEO: Schemas["CoachVideo"] = {
  video_id: RETURNED_VIDEO_ID,
  note: RETURNED_NOTE,
  submitted_at: "2026-10-10T01:00:00Z",
  review_status: "returned",
  returned_at: "2026-10-12T01:00:00Z",
  student_display_name: "佐藤さん",
};

// 送った順。1 回目の依頼は返却済み、2 回目はまだ返していない。
const FIRST_REQUEST = message({
  kind: "video_review_request",
  sender_role: "student",
  body: "動画の添削を依頼しました",
  video_id: RETURNED_VIDEO_ID,
  sent_at: "2026-10-10T01:00:00Z",
});
const FIRST_RETURNED = message({
  kind: "video_review_returned",
  sender_role: "coach",
  body: "動画の添削を返しました",
  video_id: RETURNED_VIDEO_ID,
  review_id: REVIEW_ID,
  sent_at: "2026-10-12T01:00:00Z",
});
const STUDENT_TEXT = message({
  kind: "text",
  sender_role: "student",
  body: "ありがとうございます！",
  sent_at: "2026-10-13T01:00:00Z",
});
const COACH_TEXT = message({
  kind: "text",
  sender_role: "coach",
  body: "次も送ってください",
  sent_at: "2026-10-14T01:00:00Z",
  read_at: "2026-10-15T01:00:00Z",
});
const SECOND_REQUEST = message({
  kind: "video_review_request",
  sender_role: "student",
  body: "動画の添削を依頼しました",
  video_id: VIDEO_ID,
  sent_at: "2026-10-20T01:00:00Z",
});
const MESSAGES = [FIRST_REQUEST, FIRST_RETURNED, STUDENT_TEXT, COACH_TEXT, SECOND_REQUEST];

const THREADS = [
  satoThread(2, SECOND_REQUEST),
  thread(OTHER_THREAD_ID, OTHER_STUDENT_ID, 0, null),
];

function setup(overrides: Partial<ChatApi> = {}) {
  const api = {
    listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({
      ok: true,
      data: { threads: THREADS },
    })),
    listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({
      ok: true,
      data: { bookings: [booking(STUDENT_ID, "佐藤さん"), booking(OTHER_STUDENT_ID)] },
    })),
    listMessages: vi.fn<CoachApi["listMessages"]>(async (threadId) => ({
      ok: true,
      data: { thread_id: threadId, messages: threadId === THREAD_ID ? MESSAGES : [] },
    })),
    markMessageThreadRead: vi.fn<CoachApi["markMessageThreadRead"]>(async (threadId) => ({
      ok: true,
      data: {
        ...(THREADS.find((item) => item.thread_id === threadId) ?? THREADS[0]!),
        unread_count: 0,
      },
    })),
    sendMessage: vi.fn<CoachApi["sendMessage"]>(),
    listMyReplyPhrases: vi.fn<CoachApi["listMyReplyPhrases"]>(async () => ({
      ok: true,
      data: COACH_REPLY_PHRASES,
    })),
    listMyCoachVideos: vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({
      ok: true,
      data: { videos: [WAITING_VIDEO, RETURNED_VIDEO] },
    })),
    returnVideoReview: vi.fn<CoachApi["returnVideoReview"]>(),
    ...overrides,
  };
  render(<CoachChat api={api} />);
  return { api, user: userEvent.setup() };
}

async function openThread(user: ReturnType<typeof userEvent.setup>, name: RegExp) {
  const list = await screen.findByRole("list", { name: "生徒とのチャット" });
  await user.click(within(list).getByRole("button", { name }));
  return screen.findByRole("list", { name: "メッセージ" });
}

describe("コーチのチャット", () => {
  test("スレッドを API の順に、生徒の名前・未読の数・最後のメッセージとともに出す", async () => {
    setup();

    const list = await screen.findByRole("list", { name: "生徒とのチャット" });
    const items = within(list).getAllByRole("button");
    expect(items.map((item) => item.textContent)).toEqual([
      expect.stringContaining("佐藤さん"),
      expect.stringContaining("（名前を表示できません）"),
    ]);
    expect(items[0]).toHaveTextContent("未読 2 件");
    expect(items[0]).toHaveTextContent("動画の添削の依頼が届きました");
    expect(items[0]).toHaveTextContent(formatDateTime(SECOND_REQUEST.sent_at));
    expect(items[1]).not.toHaveTextContent("未読");
    expect(items[1]).toHaveTextContent("まだメッセージはありません");
    // 未返信のスレッドがなければ、印は出さない（今までと同じ見え方）。
    expect(list).not.toHaveTextContent("未返信");
    expect(within(list).queryByTestId("badge-dot")).not.toBeInTheDocument();
    // 選ぶまではメッセージを読まない。
    expect(screen.queryByRole("list", { name: "メッセージ" })).not.toBeInTheDocument();
  });

  describe("スレッドを選んだあとの画面送り", () => {
    afterEach(() => {
      delete (Element.prototype as Partial<Element>).scrollIntoView;
    });

    function deferredMessages() {
      let resolve!: (value: Awaited<ReturnType<CoachApi["listMessages"]>>) => void;
      const promise = new Promise<Awaited<ReturnType<CoachApi["listMessages"]>>>((done) => {
        resolve = done;
      });
      const listMessages = vi.fn<CoachApi["listMessages"]>(() => promise);
      return { listMessages, resolve };
    }

    async function pickThread(user: ReturnType<typeof userEvent.setup>) {
      const list = await screen.findByRole("list", { name: "生徒とのチャット" });
      await user.click(within(list).getByRole("button", { name: /佐藤さん/ }));
    }

    function threadBox() {
      return screen.getByRole("region", { name: "佐藤さんとのチャット" }).closest("div.scroll-mt-2");
    }

    test("会話を読み込み終えて、メッセージと返事の欄が出てから、選んだスレッドの欄まで画面を送る", async () => {
      const scrollIntoView = vi.fn();
      Element.prototype.scrollIntoView = scrollIntoView;
      const { listMessages, resolve } = deferredMessages();
      const { user } = setup({ listMessages });

      await pickThread(user);
      await waitFor(() => expect(listMessages).toHaveBeenCalledWith(THREAD_ID));
      expect(await screen.findByText("読み込み中…")).toBeInTheDocument();
      // 読み込みの前は、まだ送らない
      expect(scrollIntoView).not.toHaveBeenCalled();

      resolve({ ok: true, data: { thread_id: THREAD_ID, messages: MESSAGES } });
      expect(await screen.findByRole("list", { name: "メッセージ" })).toBeInTheDocument();
      const form = await screen.findByRole("form", { name: "メッセージを送る" });
      await waitFor(() => expect(scrollIntoView).toHaveBeenCalledWith({ block: "end" }));
      expect(scrollIntoView).not.toHaveBeenCalledWith({ block: "start" });
      const box = threadBox();
      expect(box).not.toBeNull();
      expect(box).toContainElement(form);
      expect(scrollIntoView.mock.contexts.at(-1)).toBe(box);
    });

    test("会話を読み込めなかったときも、失敗の文が出てから同じ欄まで画面を送る", async () => {
      const scrollIntoView = vi.fn();
      Element.prototype.scrollIntoView = scrollIntoView;
      const { listMessages, resolve } = deferredMessages();
      const { user } = setup({ listMessages });

      await pickThread(user);
      await waitFor(() => expect(listMessages).toHaveBeenCalledWith(THREAD_ID));
      expect(scrollIntoView).not.toHaveBeenCalled();

      resolve({ ok: false, message: "サーバーに接続できません。" });
      expect(await screen.findByText("サーバーに接続できません。")).toBeInTheDocument();
      await waitFor(() => expect(scrollIntoView).toHaveBeenCalledWith({ block: "end" }));
      expect(scrollIntoView.mock.contexts.at(-1)).toBe(threadBox());
    });

    test("「新しいメッセージを確かめる」での取り直しと、メッセージの送信のあとには送り直さない", async () => {
      const scrollIntoView = vi.fn();
      Element.prototype.scrollIntoView = scrollIntoView;
      const sendMessage = vi.fn<CoachApi["sendMessage"]>(async (threadId, body) => ({
        ok: true,
        data: message({
          kind: "text",
          sender_role: "coach",
          body: body.body ?? "",
          thread_id: threadId,
          sent_at: "2026-11-01T02:00:00Z",
        }),
      }));
      const { api, user } = setup({ sendMessage });
      const messages = await openThread(user, /佐藤さん/);
      await waitFor(() => expect(scrollIntoView).toHaveBeenCalledWith({ block: "end" }));
      const settled = scrollIntoView.mock.calls.length;

      await user.click(screen.getByRole("button", { name: "新しいメッセージを確かめる" }));
      await waitFor(() => expect(api.listMessages).toHaveBeenCalledTimes(2));
      await within(messages).findAllByRole("listitem");
      expect(screen.queryByText("読み込み中…")).not.toBeInTheDocument();
      expect(scrollIntoView).toHaveBeenCalledTimes(settled);

      await user.type(screen.getByLabelText("送るメッセージ"), "明日もよろしくお願いします");
      await user.click(screen.getByRole("button", { name: "送る" }));
      expect(await screen.findByText("明日もよろしくお願いします")).toBeInTheDocument();
      // 一覧の取り直しは、開いたとき・「新しいメッセージを確かめる」・送信のあとの 3 回
      await waitFor(() => expect(api.listMessageThreads).toHaveBeenCalledTimes(3));
      expect(scrollIntoView).toHaveBeenCalledTimes(settled);
    });
  });

  test("スレッドを開くとメッセージを送った順に出し、既読にして未読の数を消す", async () => {
    const { api, user } = setup();

    const messages = await openThread(user, /佐藤さん/);
    expect(api.listMessages).toHaveBeenCalledWith(THREAD_ID);
    expect(api.markMessageThreadRead).toHaveBeenCalledWith(THREAD_ID);
    const items = within(messages).getAllByRole("listitem");
    expect(items).toHaveLength(5);
    expect(items[2]).toHaveTextContent("佐藤さん");
    expect(items[2]).toHaveTextContent("ありがとうございます！");
    expect(items[3]).toHaveTextContent("あなた");
    expect(items[3]).toHaveTextContent("次も送ってください");
    expect(items[3]).toHaveTextContent("既読");
    expect(items[2]).not.toHaveTextContent("既読");

    const list = screen.getByRole("list", { name: "生徒とのチャット" });
    expect(within(list).getByRole("button", { name: /佐藤さん/ })).not.toHaveTextContent("未読");
  });

  test("添削の依頼と返却をカードで出し、返却済みの依頼には「添削する」を出さない", async () => {
    const { user } = setup();
    await openThread(user, /佐藤さん/);

    const first = screen.getByRole("article", { name: "添削の依頼（1 回目）" });
    expect(first).toHaveTextContent("佐藤さんが動画を送って、添削を依頼しました。");
    expect(first).toHaveTextContent(`返却済み（${formatDateTime("2026-10-12T01:00:00Z")}）`);
    expect(within(first).queryByRole("button")).not.toBeInTheDocument();

    const returned = screen.getByRole("article", { name: "添削の返却（1 回目の依頼）" });
    expect(returned).toHaveTextContent("あなたが動画の添削を返しました。");

    const second = screen.getByRole("article", { name: "添削の依頼（2 回目）" });
    expect(second).toHaveTextContent("まだ添削を返していません。");
    expect(within(second).getByRole("button", { name: "添削する" })).toBeEnabled();
    // 種類の説明の文（body）はカードに出さない。
    expect(screen.queryByText("動画の添削を依頼しました")).not.toBeInTheDocument();
  });

  test("依頼のカードの「添削する」で添削の欄を開き、返却したらメッセージと動画を取り直す", async () => {
    const returnedMessage = message({
      kind: "video_review_returned",
      sender_role: "coach",
      body: "動画の添削を返しました",
      video_id: VIDEO_ID,
      review_id: REVIEW_ID,
      sent_at: "2026-11-01T01:00:00Z",
    });
    const listMessages = vi
      .fn<CoachApi["listMessages"]>()
      .mockResolvedValueOnce({ ok: true, data: { thread_id: THREAD_ID, messages: MESSAGES } })
      .mockResolvedValueOnce({
        ok: true,
        data: { thread_id: THREAD_ID, messages: [...MESSAGES, returnedMessage] },
      });
    const listMyCoachVideos = vi
      .fn<CoachApi["listMyCoachVideos"]>()
      .mockResolvedValueOnce({ ok: true, data: { videos: [WAITING_VIDEO, RETURNED_VIDEO] } })
      .mockResolvedValueOnce({
        ok: true,
        data: {
          videos: [
            { ...WAITING_VIDEO, review_status: "returned", returned_at: "2026-11-01T01:00:00Z" },
            RETURNED_VIDEO,
          ],
        },
      });
    const returnVideoReview = vi.fn<CoachApi["returnVideoReview"]>(async (videoId, body) => ({
      ok: true,
      data: {
        review_id: REVIEW_ID,
        video_id: videoId,
        student_id: STUDENT_ID,
        coach_id: COACH_ID,
        status: "returned",
        comment: body.comment,
        returned_at: "2026-11-01T01:00:00Z",
      },
    }));
    const { api, user } = setup({ listMessages, listMyCoachVideos, returnVideoReview });
    await openThread(user, /佐藤さん/);

    const card = screen.getByRole("article", { name: "添削の依頼（2 回目）" });
    // 相談内容はカードに出る。返却済みの 1 回目のカードでも読める。
    expect(within(card).getByRole("region", { name: "生徒の相談内容" })).toHaveTextContent(NOTE);
    expect(
      within(screen.getByRole("article", { name: "添削の依頼（1 回目）" })).getByRole("region", {
        name: "生徒の相談内容",
      }),
    ).toHaveTextContent(RETURNED_NOTE);
    await user.click(within(card).getByRole("button", { name: "添削する" }));
    const form = within(card).getByRole("form", { name: "添削を書く" });
    // 欄を開いている間は欄の中に 1 つだけ出る。
    expect(within(card).getAllByRole("region", { name: "生徒の相談内容" })).toHaveLength(1);
    expect(within(form).getByRole("region", { name: "生徒の相談内容" })).toHaveTextContent(NOTE);
    expect(form).toHaveTextContent("佐藤さんの動画");
    // 「動画の添削」と同じく、AI の一次フィードバックを参考として欄の上に出し、コメントには入れない。
    const ai = within(form).getByRole("region", { name: "AI の一次フィードバック（参考）" });
    expect(ai).toHaveTextContent(AI_COMMENT);
    expect(within(form).getByLabelText("添削コメント")).toHaveValue("");

    await user.type(within(form).getByLabelText("添削コメント"), "腰の回転を早めましょう");
    await user.click(within(form).getByRole("button", { name: "添削を返却" }));

    expect(returnVideoReview).toHaveBeenCalledWith(VIDEO_ID, { comment: "腰の回転を早めましょう" });
    await waitFor(() =>
      expect(
        screen.getAllByRole("status").filter((node) => node.textContent?.includes("佐藤さんに添削を返却しました")),
      ).toHaveLength(1),
    );
    expect(listMessages).toHaveBeenCalledTimes(2);
    expect(listMyCoachVideos).toHaveBeenCalledTimes(2);
    expect(api.listMessageThreads).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("form", { name: "添削を書く" })).not.toBeInTheDocument();
    expect(screen.getByRole("article", { name: "添削の依頼（2 回目）" })).toHaveTextContent(
      "返却済み",
    );
    expect(screen.getByRole("article", { name: "添削の返却（2 回目の依頼）" })).toBeInTheDocument();
  });

  test("返却できなければ文言を出し、添削の欄を残す", async () => {
    const returnVideoReview = vi.fn<CoachApi["returnVideoReview"]>(async () => ({
      ok: false,
      message: "この動画の添削はすでに返却済みです。",
    }));
    const { api, user } = setup({ returnVideoReview });
    await openThread(user, /佐藤さん/);

    const card = screen.getByRole("article", { name: "添削の依頼（2 回目）" });
    await user.click(within(card).getByRole("button", { name: "添削する" }));
    await user.type(within(card).getByLabelText("添削コメント"), "腰の回転を早めましょう");
    await user.click(within(card).getByRole("button", { name: "添削を返却" }));

    expect(await within(card).findByRole("alert")).toHaveTextContent("すでに返却済みです。");
    expect(within(card).getByLabelText("添削コメント")).toHaveValue("腰の回転を早めましょう");
    expect(api.listMessages).toHaveBeenCalledTimes(1);
  });

  test("動画の一覧を読めなければ、依頼のカードに「添削する」を出さずその旨を出す", async () => {
    const listMyCoachVideos = vi.fn<CoachApi["listMyCoachVideos"]>(async () => ({
      ok: false,
      message: "サーバーに接続できません。",
    }));
    const { user } = setup({ listMyCoachVideos });
    await openThread(user, /佐藤さん/);

    const card = screen.getByRole("article", { name: "添削の依頼（2 回目）" });
    expect(card).toHaveTextContent("添削の状態を確かめられませんでした。");
    expect(within(card).queryByRole("button")).not.toBeInTheDocument();
  });

  test("メッセージを送ると、送ったメッセージを足して欄を空にし、スレッドの一覧を取り直す", async () => {
    const sendMessage = vi.fn<CoachApi["sendMessage"]>(async (threadId, body) => ({
      ok: true,
      data: message({
        kind: "text",
        sender_role: "coach",
        body: body.body ?? "",
        thread_id: threadId,
        sent_at: "2026-11-01T02:00:00Z",
      }),
    }));
    const { api, user } = setup({ sendMessage });
    const messages = await openThread(user, /佐藤さん/);

    await user.type(screen.getByLabelText("送るメッセージ"), "  明日もよろしくお願いします ");
    await user.click(screen.getByRole("button", { name: "送る" }));

    expect(sendMessage).toHaveBeenCalledWith(THREAD_ID, { body: "明日もよろしくお願いします" });
    const items = await within(messages).findAllByRole("listitem");
    expect(items).toHaveLength(6);
    expect(items[5]).toHaveTextContent("あなた");
    expect(items[5]).toHaveTextContent("明日もよろしくお願いします");
    expect(screen.getByLabelText("送るメッセージ")).toHaveValue("");
    expect(api.listMessageThreads).toHaveBeenCalledTimes(2);
  });

  test("未返信のスレッドだけに「未返信」の印を出し、API の順のまま並べる", async () => {
    // API は未返信を上に並べて返す。画面は並べ替えない（未返信でない佐藤さんを上にしても、そのまま出す）。
    const threads = [
      satoThread(0, COACH_TEXT),
      { ...thread(OTHER_THREAD_ID, OTHER_STUDENT_ID, 1, STUDENT_TEXT), unanswered: true },
    ];
    setup({
      listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({ ok: true, data: { threads } })),
    });

    const list = await screen.findByRole("list", { name: "生徒とのチャット" });
    const items = within(list).getAllByRole("button");
    expect(items[0]).toHaveTextContent("佐藤さん");
    expect(items[0]).not.toHaveTextContent("未返信");
    expect(items[1]).toHaveTextContent("（名前を表示できません）");
    expect(items[1]).toHaveTextContent("未返信");
    // 印は既存の badge（点）と「未返信」の文字で出す。
    expect(within(items[1]!).getByTestId("badge-dot")).toBeInTheDocument();
    expect(within(items[0]!).queryByTestId("badge-dot")).not.toBeInTheDocument();
  });

  test("既読にしても未返信の印は残り、返事を送って一覧を取り直すと印が消える", async () => {
    const unanswered = { ...satoThread(2, SECOND_REQUEST), unanswered: true };
    const reply = message({
      kind: "text",
      sender_role: "coach",
      body: "見ておきます",
      sent_at: "2026-11-01T02:00:00Z",
    });
    const listMessageThreads = vi
      .fn<CoachApi["listMessageThreads"]>()
      .mockResolvedValueOnce({ ok: true, data: { threads: [unanswered] } })
      .mockResolvedValueOnce({
        ok: true,
        data: { threads: [{ ...unanswered, unread_count: 0, last_message: reply, unanswered: false }] },
      });
    const markMessageThreadRead = vi.fn<CoachApi["markMessageThreadRead"]>(async () => ({
      ok: true,
      data: { ...unanswered, unread_count: 0 },
    }));
    const sendMessage = vi.fn<CoachApi["sendMessage"]>(async () => ({ ok: true, data: reply }));
    const { user } = setup({ listMessageThreads, markMessageThreadRead, sendMessage });

    const list = await screen.findByRole("list", { name: "生徒とのチャット" });
    expect(within(list).getByRole("button", { name: /佐藤さん/ })).toHaveTextContent("未返信");

    await openThread(user, /佐藤さん/);
    const row = within(list).getByRole("button", { name: /佐藤さん/ });
    expect(row).not.toHaveTextContent("未読");
    expect(row).toHaveTextContent("未返信");

    await user.type(screen.getByLabelText("送るメッセージ"), "見ておきます");
    await user.click(screen.getByRole("button", { name: "送る" }));

    expect(listMessageThreads).toHaveBeenCalledTimes(2);
    await waitFor(() =>
      expect(within(list).getByRole("button", { name: /佐藤さん/ })).not.toHaveTextContent("未返信"),
    );
    expect(within(list).getByRole("button", { name: /佐藤さん/ })).toHaveTextContent("見ておきます");
  });

  test("空白だけのメッセージは送らず、送れなければ文言を出して欄を残す", async () => {
    const sendMessage = vi.fn<CoachApi["sendMessage"]>(async () => ({
      ok: false,
      message: "入力の内容が正しくありません。",
    }));
    const { user } = setup({ sendMessage });
    await openThread(user, /佐藤さん/);

    await user.type(screen.getByLabelText("送るメッセージ"), "   ");
    await user.click(screen.getByRole("button", { name: "送る" }));
    expect(sendMessage).not.toHaveBeenCalled();
    expect(screen.getByRole("alert")).toHaveTextContent("メッセージを入力してください。");

    await user.clear(screen.getByLabelText("送るメッセージ"));
    await user.type(screen.getByLabelText("送るメッセージ"), "こんにちは");
    await user.click(screen.getByRole("button", { name: "送る" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("入力の内容が正しくありません。");
    expect(screen.getByLabelText("送るメッセージ")).toHaveValue("こんにちは");
  });

  test("お知らせと知らない種類のメッセージは、本文（短い説明）として出す", async () => {
    const notice = message({
      kind: "text",
      sender_role: "system",
      body: "メンテナンスのお知らせ",
      sent_at: "2026-10-21T01:00:00Z",
    });
    // 契約は種類が後方互換に増えるとしている（AI コンシェルジュの発言など）。
    const unknown = {
      ...message({
        kind: "text",
        sender_role: "student",
        body: "スタンプを送りました",
        sent_at: "2026-10-22T01:00:00Z",
      }),
      kind: "sticker",
    } as unknown as Schemas["Message"];
    const listMessages = vi.fn<CoachApi["listMessages"]>(async () => ({
      ok: true,
      data: { thread_id: THREAD_ID, messages: [notice, unknown] },
    }));
    const { user } = setup({ listMessages });
    const messages = await openThread(user, /佐藤さん/);

    const items = within(messages).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("お知らせ");
    expect(items[0]).toHaveTextContent("メンテナンスのお知らせ");
    expect(items[1]).toHaveTextContent("佐藤さん");
    expect(items[1]).toHaveTextContent("スタンプを送りました");
  });

  test("スタンプは絵柄と言葉を大きめに、送り手と既読とともに出す。知らないスタンプは本文（短い説明）として出す", async () => {
    const studentStamp = message({
      kind: "stamp",
      sender_role: "student",
      body: "スタンプ: ありがとう",
      stamp_id: "thanks",
      sent_at: "2026-10-21T01:00:00Z",
    });
    const coachStamp = message({
      kind: "stamp",
      sender_role: "coach",
      body: "スタンプ: ナイスショット",
      stamp_id: "nice_shot",
      sent_at: "2026-10-21T02:00:00Z",
      read_at: "2026-10-21T03:00:00Z",
    });
    // 契約より新しい版で増えたスタンプ。
    const unknownStamp = {
      ...message({
        kind: "stamp",
        sender_role: "student",
        body: "スタンプ: またね",
        sent_at: "2026-10-21T04:00:00Z",
      }),
      stamp_id: "see_you",
    } as unknown as Schemas["Message"];
    const listMessages = vi.fn<CoachApi["listMessages"]>(async () => ({
      ok: true,
      data: {
        thread_id: THREAD_ID,
        messages: [studentStamp, coachStamp, unknownStamp],
      },
    }));
    const { user } = setup({ listMessages });
    const messages = await openThread(user, /佐藤さん/);

    const items = within(messages).getAllByRole("listitem");
    const thanks = within(items[0]!).getByRole("img", {
      name: "スタンプ: ありがとう",
    });
    expect(thanks).toHaveTextContent("🙏");
    expect(thanks).toHaveTextContent("ありがとう");
    expect(within(thanks).getByText("🙏")).toHaveClass("text-5xl");
    expect(items[0]).toHaveTextContent("佐藤さん");
    expect(items[0]).not.toHaveTextContent("既読");
    // 知っているスタンプは説明の文（body）に頼らない。
    expect(screen.queryByText("スタンプ: ありがとう")).not.toBeInTheDocument();

    expect(
      within(items[1]!).getByRole("img", { name: "スタンプ: ナイスショット" }),
    ).toHaveTextContent("🎯");
    expect(items[1]).toHaveTextContent("あなた");
    expect(items[1]).toHaveTextContent("既読");

    expect(within(items[2]!).queryByRole("img")).not.toBeInTheDocument();
    expect(items[2]).toHaveTextContent("佐藤さん");
    expect(items[2]).toHaveTextContent("スタンプ: またね");
  });

  test("スレッドの一覧の最後のメッセージがスタンプなら、絵柄と言葉で出す", async () => {
    const stamp = message({
      kind: "stamp",
      sender_role: "student",
      body: "スタンプ: ありがとう",
      stamp_id: "thanks",
      sent_at: "2026-10-21T01:00:00Z",
    });
    setup({
      listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({
        ok: true,
        data: { threads: [satoThread(1, stamp)] },
      })),
    });

    const list = await screen.findByRole("list", { name: "生徒とのチャット" });
    expect(within(list).getByRole("button", { name: /佐藤さん/ })).toHaveTextContent(
      "スタンプ: 🙏 ありがとう",
    );
  });

  test("「スタンプ」で 8 種類を出し、選んだスタンプを送ってスレッドに足し、選ぶ欄を閉じる", async () => {
    const sendMessage = vi.fn<CoachApi["sendMessage"]>(async (threadId, request) => ({
      ok: true,
      data: message({
        kind: "stamp",
        sender_role: "coach",
        body: "スタンプ: がんばろう",
        stamp_id: request.stamp_id,
        thread_id: threadId,
        sent_at: "2026-11-01T02:00:00Z",
      }),
    }));
    const { api, user } = setup({ sendMessage });
    const messages = await openThread(user, /佐藤さん/);
    await user.type(screen.getByLabelText("送るメッセージ"), "下書き");

    const toggle = screen.getByRole("button", { name: "スタンプ" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    await user.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    const picker = screen.getByRole("group", {
      name: "送るスタンプを選んでください",
    });
    expect(
      within(picker)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual([
      "🙏ありがとう",
      "👍いいね",
      "👌了解",
      "💪がんばろう",
      "🎯ナイスショット",
      "🍵おつかれさま",
      "❓質問",
      "🙆OK",
    ]);

    await user.click(
      within(picker).getByRole("button", {
        name: "スタンプ「がんばろう」を送る",
      }),
    );

    expect(sendMessage).toHaveBeenCalledWith(THREAD_ID, {
      stamp_id: "lets_go",
    });
    const items = await within(messages).findAllByRole("listitem");
    expect(items).toHaveLength(6);
    expect(within(items[5]!).getByRole("img", { name: "スタンプ: がんばろう" })).toHaveTextContent(
      "💪",
    );
    expect(items[5]).toHaveTextContent("あなた");
    expect(
      screen.queryByRole("group", { name: "送るスタンプを選んでください" }),
    ).not.toBeInTheDocument();
    // 本文の下書きは残す。
    expect(screen.getByLabelText("送るメッセージ")).toHaveValue("下書き");
    expect(api.listMessageThreads).toHaveBeenCalledTimes(2);
  });

  test("スタンプを送れなければ文言を出し、選ぶ欄を残す", async () => {
    const sendMessage = vi.fn<CoachApi["sendMessage"]>(async () => ({
      ok: false,
      message: "入力の内容が正しくありません。",
    }));
    const { user } = setup({ sendMessage });
    const messages = await openThread(user, /佐藤さん/);

    await user.click(screen.getByRole("button", { name: "スタンプ" }));
    await user.click(screen.getByRole("button", { name: "スタンプ「了解」を送る" }));

    expect(sendMessage).toHaveBeenCalledWith(THREAD_ID, { stamp_id: "got_it" });
    expect(await screen.findByRole("alert")).toHaveTextContent("入力の内容が正しくありません。");
    expect(screen.getByRole("group", { name: "送るスタンプを選んでください" })).toBeInTheDocument();
    expect(within(messages).getAllByRole("listitem")).toHaveLength(5);
  });

  describe("定型文の呼び出し（coach-replies-with-saved-phrase）", () => {
    const BODY_LABEL = "送るメッセージ";
    const SIMPLE_SEND = vi.fn<CoachApi["sendMessage"]>(async (threadId, request) => ({
      ok: true,
      data: message({
        kind: "text",
        sender_role: "coach",
        body: request.body ?? "",
        thread_id: threadId,
        sent_at: "2026-11-01T02:00:00Z",
      }),
    }));

    async function openPhrases(user: ReturnType<typeof userEvent.setup>) {
      await user.click(screen.getByRole("button", { name: "定型文" }));
      return screen.findByRole("group", { name: "入れる定型文を選んでください" });
    }

    test("ボタンの並びは 送る・スタンプ・定型文。選ぶと入力欄に入るだけで sendMessage は呼ばれない", async () => {
      const sendMessage = vi.fn<CoachApi["sendMessage"]>();
      const { user } = setup({ sendMessage });
      await openThread(user, /佐藤さん/);
      const form = screen.getByRole("form", { name: "メッセージを送る" });
      expect(within(form).getAllByRole("button").map((b) => b.textContent)).toEqual([
        "送る",
        "スタンプ",
        "定型文",
      ]);

      await openPhrases(user);
      await user.click(screen.getByRole("button", { name: "定型文「持ち物」を入れる" }));

      expect(screen.getByLabelText(BODY_LABEL)).toHaveValue(
        "次回はラケットとタオル、飲み物をお持ちください。",
      );
      expect(sendMessage).not.toHaveBeenCalled();
    });

    test("入れた文を直して「送る」を押すと、直した本文が送られる", async () => {
      const sendMessage = SIMPLE_SEND;
      sendMessage.mockClear();
      const { user } = setup({ sendMessage });
      await openThread(user, /佐藤さん/);
      await openPhrases(user);
      await user.click(screen.getByRole("button", { name: "定型文「お礼」を入れる" }));
      expect(sendMessage).not.toHaveBeenCalled();

      await user.type(screen.getByLabelText(BODY_LABEL), "【直した】");
      await user.click(screen.getByRole("button", { name: "送る" }));

      expect(sendMessage).toHaveBeenCalledTimes(1);
      expect(sendMessage).toHaveBeenCalledWith(THREAD_ID, {
        body: "本日はありがとうございました。次回もよろしくお願いします。【直した】",
      });
    });

    test("入力欄に文があるときは改行 1 つを挟んで足し、末尾が改行ならそのまま足す", async () => {
      const { user } = setup();
      await openThread(user, /佐藤さん/);
      await user.type(screen.getByLabelText(BODY_LABEL), "こんにちは");
      await openPhrases(user);
      await user.click(screen.getByRole("button", { name: "定型文「お礼」を入れる" }));
      expect(screen.getByLabelText(BODY_LABEL)).toHaveValue(
        "こんにちは\n本日はありがとうございました。次回もよろしくお願いします。",
      );

      await user.clear(screen.getByLabelText(BODY_LABEL));
      await user.type(screen.getByLabelText(BODY_LABEL), "こんにちは{Enter}");
      await openPhrases(user);
      await user.click(screen.getByRole("button", { name: "定型文「持ち物」を入れる" }));
      expect(screen.getByLabelText(BODY_LABEL)).toHaveValue(
        "こんにちは\n次回はラケットとタオル、飲み物をお持ちください。",
      );
    });

    test("「スタンプ」と「定型文」の欄は、片方を開くともう片方が閉じる", async () => {
      const { user } = setup();
      await openThread(user, /佐藤さん/);
      const stamp = screen.getByRole("button", { name: "スタンプ" });
      const phrase = screen.getByRole("button", { name: "定型文" });

      await user.click(stamp);
      expect(screen.getByRole("group", { name: "送るスタンプを選んでください" })).toBeInTheDocument();
      await user.click(phrase);
      await screen.findByRole("group", { name: "入れる定型文を選んでください" });
      expect(screen.queryByRole("group", { name: "送るスタンプを選んでください" })).not.toBeInTheDocument();
      expect(stamp).toHaveAttribute("aria-expanded", "false");
      expect(phrase).toHaveAttribute("aria-expanded", "true");

      await user.click(stamp);
      expect(screen.getByRole("group", { name: "送るスタンプを選んでください" })).toBeInTheDocument();
      expect(screen.queryByRole("group", { name: "入れる定型文を選んでください" })).not.toBeInTheDocument();
      expect(stamp).toHaveAttribute("aria-expanded", "true");
      expect(phrase).toHaveAttribute("aria-expanded", "false");
    });

    test("送信中は「定型文」が無効（送れたら戻る）", async () => {
      let finish: (value: Awaited<ReturnType<CoachApi["sendMessage"]>>) => void = () => {};
      const sendMessage = vi.fn<CoachApi["sendMessage"]>(
        () => new Promise((resolve) => (finish = resolve)),
      );
      const { user } = setup({ sendMessage });
      await openThread(user, /佐藤さん/);
      await user.type(screen.getByLabelText(BODY_LABEL), "送ります");
      expect(screen.getByRole("button", { name: "定型文" })).toBeEnabled();

      await user.click(screen.getByRole("button", { name: "送る" }));
      await waitFor(() => expect(screen.getByRole("button", { name: "定型文" })).toBeDisabled());

      finish({
        ok: true,
        data: message({
          kind: "text",
          sender_role: "coach",
          body: "送ります",
          thread_id: THREAD_ID,
          sent_at: "2026-11-01T02:00:00Z",
        }),
      });
      await waitFor(() => expect(screen.getByRole("button", { name: "定型文" })).toBeEnabled());
    });

    test("入力欄の下に「あと ○ 文字」を出す（空で 2000、50 文字で 1950。桁区切りのカンマは付けない）", async () => {
      const { user } = setup();
      await openThread(user, /佐藤さん/);
      const form = screen.getByRole("form", { name: "メッセージを送る" });
      expect(form).toHaveTextContent("あと 2000 文字");

      fireEvent.change(screen.getByLabelText(BODY_LABEL), { target: { value: "あ".repeat(50) } });

      expect(form).toHaveTextContent("あと 1950 文字");
      expect(form).not.toHaveTextContent("1,950");
      expect(form).not.toHaveTextContent("超えています");
      fireEvent.change(screen.getByLabelText(BODY_LABEL), { target: { value: "あ".repeat(2000) } });
      expect(form).toHaveTextContent("あと 0 文字");
    });

    test("文字数は .length（UTF-16）で数える（絵文字 1 つで 2 減る）", async () => {
      const { user } = setup();
      await openThread(user, /佐藤さん/);
      fireEvent.change(screen.getByLabelText(BODY_LABEL), { target: { value: "🎾".repeat(10) } });
      expect(screen.getByRole("form", { name: "メッセージを送る" })).toHaveTextContent("あと 1980 文字");
    });

    test("入れると 2000 を超えるときは入れず、欄を開いたまま欄の中に理由を出す（切り捨てない・送らない）", async () => {
      const long = { ...COACH_REPLY_PHRASES.phrases[0]!, body: "い".repeat(200) };
      const sendMessage = vi.fn<CoachApi["sendMessage"]>();
      const { user } = setup({
        sendMessage,
        listMyReplyPhrases: vi.fn<CoachApi["listMyReplyPhrases"]>(async () => ({
          ok: true,
          data: { phrases: [long], max_phrases: 30 },
        })),
      });
      await openThread(user, /佐藤さん/);
      const current = "あ".repeat(1850);
      fireEvent.change(screen.getByLabelText(BODY_LABEL), { target: { value: current } });
      const group = await openPhrases(user);

      await user.click(within(group).getByRole("button", { name: "定型文「お礼」を入れる" }));

      expect(screen.getByLabelText(BODY_LABEL)).toHaveValue(current);
      const still = screen.getByRole("group", { name: "入れる定型文を選んでください" });
      expect(
        within(still).getByText(
          "入れると 2000 文字を超えるため、入れませんでした。送る文を短くしてから、もう一度選んでください。",
        ),
      ).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "定型文" })).toHaveAttribute("aria-expanded", "true");
      expect(sendMessage).not.toHaveBeenCalled();
      expect(screen.queryByText("「お礼」を入れました。")).not.toBeInTheDocument();
    });

    test("ちょうど 2000 になるときは入る", async () => {
      const exact = { ...COACH_REPLY_PHRASES.phrases[0]!, body: "い".repeat(149) };
      const { user } = setup({
        listMyReplyPhrases: vi.fn<CoachApi["listMyReplyPhrases"]>(async () => ({
          ok: true,
          data: { phrases: [exact], max_phrases: 30 },
        })),
      });
      await openThread(user, /佐藤さん/);
      const current = "あ".repeat(1850); // 1850 + 改行 1 + 149 = 2000
      fireEvent.change(screen.getByLabelText(BODY_LABEL), { target: { value: current } });
      await openPhrases(user);
      await user.click(screen.getByRole("button", { name: "定型文「お礼」を入れる" }));

      expect((screen.getByLabelText(BODY_LABEL) as HTMLTextAreaElement).value).toHaveLength(2000);
      expect(screen.getByRole("form", { name: "メッセージを送る" })).toHaveTextContent("あと 0 文字");
    });
  });

  test("メッセージがないスレッドはその旨を出す", async () => {
    const { user } = setup();
    const list = await screen.findByRole("list", { name: "生徒とのチャット" });
    await user.click(within(list).getByRole("button", { name: /名前を表示できません/ }));

    expect(await screen.findByText("まだメッセージはありません。")).toBeInTheDocument();
    expect(screen.getByLabelText("送るメッセージ")).toBeInTheDocument();
  });

  test("「新しいメッセージを確かめる」でメッセージを取り直す", async () => {
    const { api, user } = setup();
    await openThread(user, /佐藤さん/);

    await user.click(screen.getByRole("button", { name: "新しいメッセージを確かめる" }));
    expect(api.listMessages).toHaveBeenCalledTimes(2);
    // 確かめるだけでは既読にしない（開いたときの 1 回だけ）。
    expect(api.markMessageThreadRead).toHaveBeenCalledTimes(1);
  });

  test("「新しいメッセージを確かめる」でスレッドの一覧も取り直し、最後のメッセージを新しくする", async () => {
    // 開いたときは 0 件。そのあと生徒が本文とスタンプを送った。
    const studentText = message({
      kind: "text",
      sender_role: "student",
      body: "よろしくお願いします",
      sent_at: "2026-11-04T01:00:00Z",
    });
    const studentStamp = message({
      kind: "stamp",
      sender_role: "student",
      body: "スタンプ: ありがとう",
      stamp_id: "thanks",
      sent_at: "2026-11-04T01:01:00Z",
    });
    let arrived = false;
    const { api, user } = setup({
      listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({
        ok: true,
        data: {
          threads: [
            arrived
              ? { ...satoThread(2, studentStamp), unanswered: true }
              : satoThread(0, null),
          ],
        },
      })),
      listMessages: vi.fn<CoachApi["listMessages"]>(async (threadId) => ({
        ok: true,
        data: { thread_id: threadId, messages: arrived ? [studentText, studentStamp] : [] },
      })),
    });
    const list = await screen.findByRole("list", { name: "生徒とのチャット" });
    await user.click(within(list).getByRole("button", { name: /佐藤さん/ }));
    expect(await screen.findByText("まだメッセージはありません。")).toBeInTheDocument();
    expect(within(list).getByRole("button", { name: /佐藤さん/ })).toHaveTextContent(
      "まだメッセージはありません",
    );

    arrived = true;
    await user.click(screen.getByRole("button", { name: "新しいメッセージを確かめる" }));

    const messages = await screen.findByRole("list", { name: "メッセージ" });
    expect(within(messages).getAllByRole("listitem")).toHaveLength(2);
    expect(api.listMessageThreads).toHaveBeenCalledTimes(2);
    const item = within(screen.getByRole("list", { name: "生徒とのチャット" })).getByRole("button", {
      name: /佐藤さん/,
    });
    expect(item).toHaveTextContent("スタンプ: 🙏 ありがとう");
    expect(item).toHaveTextContent(formatDateTime(studentStamp.sent_at));
    expect(item).not.toHaveTextContent("まだメッセージはありません");
    expect(item).toHaveTextContent("未読 2 件");
    expect(item).toHaveTextContent("未返信");
    expect(api.markMessageThreadRead).toHaveBeenCalledTimes(1);
  });

  test("スレッドが 0 件ならその旨を出す", async () => {
    setup({
      listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({
        ok: true,
        data: { threads: [] },
      })),
    });

    expect(await screen.findByText(/まだチャットはありません。/)).toBeInTheDocument();
    expect(screen.queryByRole("list")).not.toBeInTheDocument();
  });

  test("スレッドの一覧の API が失敗したら、その文言だけを出す", async () => {
    setup({
      listMessageThreads: vi.fn<CoachApi["listMessageThreads"]>(async () => ({
        ok: false,
        message: "権限がないためアクセスできません。",
      })),
    });

    expect(await screen.findByRole("alert")).toHaveTextContent("権限がないためアクセスできません。");
    expect(screen.queryByRole("list")).not.toBeInTheDocument();
  });

  test("メッセージの一覧の API が失敗したら、その文言を出し送信の欄を出さない", async () => {
    const listMessages = vi.fn<CoachApi["listMessages"]>(async () => ({
      ok: false,
      message: "対象が見つかりません（ID を確かめてください）。",
    }));
    const { api, user } = setup({ listMessages });
    const list = await screen.findByRole("list", { name: "生徒とのチャット" });
    await user.click(within(list).getByRole("button", { name: /佐藤さん/ }));

    expect(await screen.findByRole("alert")).toHaveTextContent("対象が見つかりません");
    expect(screen.queryByLabelText("送るメッセージ")).not.toBeInTheDocument();
    expect(api.markMessageThreadRead).not.toHaveBeenCalled();
  });

  describe("生徒の名前の出どころはスレッド（student_display_name）", () => {
    const NAMED_ID = "88888888-8888-4888-8888-888888888883";
    const NO_NAME_ID = "88888888-8888-4888-8888-888888888884";
    const NAMED_STUDENT = "33333333-3333-4333-8333-333333333335";
    const NO_NAME_STUDENT = "33333333-3333-4333-8333-333333333336";

    function named(threadId: string, studentId: string, name: string | undefined, last: Schemas["Message"] | null = null) {
      return {
        ...thread(threadId, studentId, 1, last),
        ...(name ? { student_display_name: name } : {}),
      };
    }

    const listOf = (threads: Schemas["MessageThread"][]) =>
      vi.fn<CoachApi["listMessageThreads"]>(async () => ({ ok: true, data: { threads } }));

    test("予約一覧に居ない生徒でも、スレッドの一覧の各スレッドにその名前を出す", async () => {
      const threads = [
        named(NAMED_ID, NAMED_STUDENT, "高橋さん"),
        named(THREAD_ID, STUDENT_ID, "田中さん"),
      ];
      setup({
        listMessageThreads: listOf(threads),
        // 予約には別の生徒しか居ない（名前を食い違わせる）。
        listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({
          ok: true,
          data: { bookings: [booking(OTHER_STUDENT_ID, "予約だけの人")] },
        })),
      });

      const list = await screen.findByRole("list", { name: "生徒とのチャット" });
      const items = within(list).getAllByRole("button");
      expect(items[0]).toHaveTextContent("高橋さん");
      expect(items[1]).toHaveTextContent("田中さん");
      expect(list).not.toHaveTextContent("（名前を表示できません）");
      expect(list).not.toHaveTextContent("予約だけの人");
    });

    test("予約の名前とスレッドの名前が違えば、スレッドの名前を出す", async () => {
      setup({
        listMessageThreads: listOf([named(THREAD_ID, STUDENT_ID, "高橋さん")]),
      });

      const list = await screen.findByRole("list", { name: "生徒とのチャット" });
      expect(within(list).getByRole("button")).toHaveTextContent("高橋さん");
      expect(list).not.toHaveTextContent("佐藤さん");
    });

    test("選んだスレッドの見出しと生徒の発言者名にスレッドの名前を出す", async () => {
      const { user } = setup({
        listMessageThreads: listOf([named(THREAD_ID, STUDENT_ID, "高橋さん", SECOND_REQUEST)]),
        listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({
          ok: true,
          data: { bookings: [] },
        })),
      });

      const messages = await openThread(user, /高橋さん/);
      expect(screen.getByRole("heading", { name: "高橋さんとのチャット" })).toBeInTheDocument();
      expect(screen.getByRole("region", { name: "高橋さんとのチャット" })).toBeInTheDocument();
      const items = within(messages).getAllByRole("listitem");
      expect(items[2]).toHaveTextContent("高橋さん");
      expect(items[2]).toHaveTextContent("ありがとうございます！");
      expect(screen.queryByText("（名前を表示できません）")).not.toBeInTheDocument();
    });

    test("予約の一覧が失敗しても、スレッドの名前は出る", async () => {
      const { user } = setup({
        listMessageThreads: listOf([named(THREAD_ID, STUDENT_ID, "高橋さん", SECOND_REQUEST)]),
        listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({
          ok: false,
          message: "サーバーに接続できません。",
        })),
      });

      const list = await screen.findByRole("list", { name: "生徒とのチャット" });
      expect(within(list).getByRole("button")).toHaveTextContent("高橋さん");
      await openThread(user, /高橋さん/);
      expect(screen.getByRole("heading", { name: "高橋さんとのチャット" })).toBeInTheDocument();
    });

    test("名前の無いスレッドだけ「（名前を表示できません）」にし、同じ一覧のほかのスレッドは名前のまま", async () => {
      setup({
        listMessageThreads: listOf([
          named(NAMED_ID, NAMED_STUDENT, "高橋さん"),
          named(NO_NAME_ID, NO_NAME_STUDENT, undefined),
          named(THREAD_ID, STUDENT_ID, "田中さん"),
        ]),
        // 予約に名前が載っていても、スレッドに無ければ代替の文言（名前の出どころはスレッドだけ）。
        listMyCoachBookings: vi.fn<CoachApi["listMyCoachBookings"]>(async () => ({
          ok: true,
          data: { bookings: [booking(NO_NAME_STUDENT, "予約の名前")] },
        })),
      });

      const list = await screen.findByRole("list", { name: "生徒とのチャット" });
      const items = within(list).getAllByRole("button");
      expect(items).toHaveLength(3);
      expect(items[0]).toHaveTextContent("高橋さん");
      expect(items[0]).not.toHaveTextContent("（名前を表示できません）");
      expect(items[1]).toHaveTextContent("（名前を表示できません）");
      expect(items[2]).toHaveTextContent("田中さん");
      expect(items[2]).not.toHaveTextContent("（名前を表示できません）");
    });
  });
});
