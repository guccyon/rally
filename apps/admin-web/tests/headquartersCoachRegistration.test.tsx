import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test, vi } from "vitest";

import type { Schemas } from "@/api/client";
import type { HeadquartersApi } from "@/api/headquarters";
import { CoachAcceptanceHome } from "@/components/headquarters/CoachAcceptanceHome";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn(), replace: vi.fn() }) }));

// CoachAcceptanceHome が作る API を差し替える（手本: headquartersCoachAcceptance.test.tsx）。
const { headquartersApiMock } = vi.hoisted(() => ({ headquartersApiMock: vi.fn() }));
vi.mock("@/api/headquarters", () => ({ headquartersApi: headquartersApiMock }));

const SUZUKI: Schemas["Coach"] = {
  coach_id: "22222222-2222-4222-8222-000000000001",
  display_name: "鈴木 コーチ",
  acceptance_status: "accepting",
  recent_lesson_count: 12,
};
const NITTA: Schemas["Coach"] = {
  coach_id: "22222222-2222-4222-8222-000000000009",
  display_name: "新田 コーチ",
  acceptance_status: "accepting",
  recent_lesson_count: 0,
};

const CONFLICT_TEXT = "このメールアドレスはすでに登録されています。別のメールアドレスを入れてください。";
const INVALID_TEXT = "入力の内容が正しくありません。メールアドレス・表示名・提供スポーツを確かめてください。";
const EMAIL_ERROR = "メールアドレスの形で入れてください（例: name@example.com）";
const NAME_ERROR = "表示名は 1〜50 文字で入れてください";
const SPORTS_ERROR = "提供スポーツを 1 つ以上選んでください";

type Register = HeadquartersApi["registerCoach"];

function setup(options: { registerCoach?: Register; lists?: Schemas["Coach"][][] } = {}) {
  const lists = options.lists ?? [[SUZUKI], [SUZUKI, NITTA]];
  const listCoaches = vi.fn<HeadquartersApi["listCoaches"]>();
  for (const coaches of lists) listCoaches.mockResolvedValueOnce({ ok: true, data: { coaches } });
  listCoaches.mockResolvedValue({ ok: true, data: { coaches: lists[lists.length - 1]! } });
  const registerCoach = options.registerCoach ?? vi.fn<Register>();
  headquartersApiMock.mockReturnValue({ listCoaches, registerCoach, suspendCoach: vi.fn(), resumeCoach: vi.fn() });
  render(<CoachAcceptanceHome token="mock.headquarters.x" />);
  return { listCoaches, registerCoach };
}

async function openForm(user: ReturnType<typeof userEvent.setup>) {
  await screen.findByRole("table", { name: "コーチの一覧" });
  await user.click(screen.getByRole("button", { name: "コーチを登録する" }));
}

const emailField = () => screen.getByLabelText(/メールアドレス/);
// 一覧の絞り込みの欄「表示名」と区別するため、登録フォームの欄は「（必須）」まで含めて探す。
const nameField = () => screen.getByLabelText(/表示名（必須）/);

async function fill(
  user: ReturnType<typeof userEvent.setup>,
  values: { email?: string; name?: string; sports?: string[] },
) {
  if (values.email !== undefined) await user.type(emailField(), values.email);
  if (values.name !== undefined) await user.type(nameField(), values.name);
  for (const sport of values.sports ?? []) await user.click(screen.getByRole("checkbox", { name: sport }));
}

const submit = (user: ReturnType<typeof userEvent.setup>) => user.click(screen.getByRole("button", { name: "登録する" }));

beforeEach(() => {
  headquartersApiMock.mockReset();
});

describe("コーチの登録フォーム", () => {
  test("閉じているときは説明と「コーチを登録する」だけで、押すと同じ画面でフォームが開く", async () => {
    const user = userEvent.setup();
    setup();
    await screen.findByRole("table", { name: "コーチの一覧" });
    expect(screen.getByText("コーチのアカウントを作ります。招待のメールは送りません。登録したコーチは、入れたメールアドレスでログインします。")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "登録する" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "コーチを登録する" }));
    expect(emailField()).toHaveValue("");
    expect(nameField()).toHaveValue("");
    for (const sport of ["テニス", "ゴルフ", "野球", "サッカー", "バスケットボール", "水泳"]) {
      expect(screen.getByRole("checkbox", { name: sport })).not.toBeChecked();
    }
    expect(screen.getByRole("button", { name: "登録する" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "取り消す" })).toBeInTheDocument();
  });

  test("正しく入れて送ると {email, display_name, sports} を送り、一覧を読み直して新しい表示名を出し、フォームを閉じる", async () => {
    const user = userEvent.setup();
    const registerCoach = vi.fn<Register>(async () => ({ ok: true, data: { coach_id: NITTA.coach_id } as never }));
    const { listCoaches } = setup({ registerCoach });
    await openForm(user);
    expect(listCoaches).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("新田 コーチ")).not.toBeInTheDocument();

    await fill(user, { email: "new.coach@example.com", name: "新田 コーチ", sports: ["テニス", "ゴルフ"] });
    await submit(user);

    await waitFor(() => expect(registerCoach).toHaveBeenCalledTimes(1));
    expect(registerCoach).toHaveBeenCalledWith({
      email: "new.coach@example.com",
      display_name: "新田 コーチ",
      sports: ["tennis", "golf"],
    });
    const table = await screen.findByRole("table", { name: "コーチの一覧" });
    await waitFor(() => expect(within(table).getByText("新田 コーチ")).toBeInTheDocument());
    expect(listCoaches).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("status")).toHaveTextContent("コーチ「新田 コーチ」を登録しました。一覧を読み直しました。");
    expect(screen.queryByRole("button", { name: "登録する" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "コーチを登録する" })).toBeInTheDocument();
  });

  test("表示名がちょうど 50 文字（絵文字 1 字は 1 と数える）なら送れる", async () => {
    const user = userEvent.setup();
    const registerCoach = vi.fn<Register>(async () => ({ ok: true, data: { coach_id: NITTA.coach_id } as never }));
    setup({ registerCoach });
    await openForm(user);
    const name = "あ".repeat(49) + "😀";
    await fill(user, { email: "a@example.com", name, sports: ["水泳"] });
    expect(screen.getByText("50 / 50")).toBeInTheDocument();
    await submit(user);
    await waitFor(() => expect(registerCoach).toHaveBeenCalledTimes(1));
    expect(registerCoach.mock.calls[0]![0]).toEqual({ email: "a@example.com", display_name: name, sports: ["swimming"] });
  });

  test("409 email_already_registered は決めた文言をメールの欄と画面の上に出し、入れた値を残してフォームを開いたままにする", async () => {
    const user = userEvent.setup();
    const registerCoach = vi.fn<Register>(async () => ({
      ok: false,
      code: "email_already_registered",
      message: CONFLICT_TEXT,
    }));
    const { listCoaches } = setup({ registerCoach });
    await openForm(user);
    await fill(user, { email: "dup@example.com", name: "重複 コーチ", sports: ["野球", "サッカー"] });
    await submit(user);

    await waitFor(() => expect(screen.getAllByText(CONFLICT_TEXT).length).toBeGreaterThanOrEqual(2));
    expect(screen.getByRole("alert")).toHaveTextContent(CONFLICT_TEXT);
    expect(emailField()).toHaveValue("dup@example.com");
    expect(nameField()).toHaveValue("重複 コーチ");
    expect(screen.getByRole("checkbox", { name: "野球" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "サッカー" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "テニス" })).not.toBeChecked();
    expect(screen.getByRole("button", { name: "登録する" })).toBeEnabled();
    expect(listCoaches).toHaveBeenCalledTimes(1);
  });

  test("422 validation_failed は何を直すか分かる文言を出し、入れた値を残して一覧は読み直さない", async () => {
    const user = userEvent.setup();
    const registerCoach = vi.fn<Register>(async () => ({
      ok: false,
      code: "validation_failed",
      message: "入力の内容が正しくありません。",
    }));
    const { listCoaches } = setup({ registerCoach });
    await openForm(user);
    await fill(user, { email: "a@example.com", name: "鈴木", sports: ["テニス"] });
    await submit(user);

    expect(await screen.findByRole("alert")).toHaveTextContent(INVALID_TEXT);
    expect(emailField()).toHaveValue("a@example.com");
    expect(nameField()).toHaveValue("鈴木");
    expect(screen.getByRole("checkbox", { name: "テニス" })).toBeChecked();
    expect(listCoaches).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  test("409 のあと、押せる状態に戻ったメールの欄にフォーカスが移る", async () => {
    const user = userEvent.setup();
    const registerCoach = vi.fn<Register>(async () => ({
      ok: false,
      code: "email_already_registered",
      message: CONFLICT_TEXT,
    }));
    setup({ registerCoach });
    await openForm(user);
    await fill(user, { email: "dup@example.com", name: "重複 コーチ", sports: ["野球"] });
    await submit(user);
    await waitFor(() => expect(screen.getByLabelText(/メールアドレス（必須）/)).toHaveFocus());
  });

  test("422 のあと、入力が正しく見えるときはメールの欄にフォーカスが移る", async () => {
    const user = userEvent.setup();
    const registerCoach = vi.fn<Register>(async () => ({
      ok: false,
      code: "validation_failed",
      message: "入力の内容が正しくありません。",
    }));
    setup({ registerCoach });
    await openForm(user);
    await fill(user, { email: "a@example.com", name: "鈴木", sports: ["テニス"] });
    await submit(user);
    await waitFor(() => expect(screen.getByLabelText(/メールアドレス（必須）/)).toHaveFocus());
  });

  test("通信の失敗などは返ってきた文言を画面に出し、値を残す", async () => {
    const user = userEvent.setup();
    const registerCoach = vi.fn<Register>(async () => ({ ok: false, code: "network_error", message: "通信できませんでした。" }) as never);
    setup({ registerCoach });
    await openForm(user);
    await fill(user, { email: "a@example.com", name: "鈴木", sports: ["テニス"] });
    await submit(user);
    expect(await screen.findByRole("alert")).toHaveTextContent("通信できませんでした。");
    expect(emailField()).toHaveValue("a@example.com");
  });

  test("何も入れずに送ると送らず、3 件の誤りの件数と各欄の直し方を出す", async () => {
    const user = userEvent.setup();
    const { registerCoach } = setup();
    await openForm(user);
    await submit(user);

    expect(screen.getByRole("alert")).toHaveTextContent("入力に 3 件の誤りがあります。下の欄を直してください。");
    expect(screen.getByText(EMAIL_ERROR)).toBeInTheDocument();
    expect(screen.getByText(NAME_ERROR)).toBeInTheDocument();
    expect(screen.getByText(SPORTS_ERROR)).toBeInTheDocument();
    expect(registerCoach).not.toHaveBeenCalled();
  });

  test("表示名が 51 文字だと送らず、表示名の直し方を出す（スポーツ・メールが正しくても）", async () => {
    const user = userEvent.setup();
    const { registerCoach } = setup();
    await openForm(user);
    await fill(user, { email: "a@example.com", name: "あ".repeat(51), sports: ["テニス"] });
    await submit(user);

    expect(screen.getByText(NAME_ERROR)).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("入力に 1 件の誤りがあります。下の欄を直してください。");
    expect(screen.queryByText(EMAIL_ERROR)).not.toBeInTheDocument();
    expect(screen.queryByText(SPORTS_ERROR)).not.toBeInTheDocument();
    expect(nameField()).toHaveValue("あ".repeat(51));
    expect(registerCoach).not.toHaveBeenCalled();
  });

  test("スポーツを選んで外すと未選択として送らず、直し方を出す", async () => {
    const user = userEvent.setup();
    const { registerCoach } = setup();
    await openForm(user);
    await fill(user, { email: "a@example.com", name: "鈴木", sports: ["ゴルフ"] });
    await user.click(screen.getByRole("checkbox", { name: "ゴルフ" }));
    await submit(user);

    expect(screen.getByText(SPORTS_ERROR)).toBeInTheDocument();
    expect(registerCoach).not.toHaveBeenCalled();
  });

  test("メールアドレスの形でない値は送らず、直し方を出す", async () => {
    const user = userEvent.setup();
    const { registerCoach } = setup();
    await openForm(user);
    await fill(user, { email: "not-an-email", name: "鈴木", sports: ["テニス"] });
    await submit(user);

    expect(screen.getByText(EMAIL_ERROR)).toBeInTheDocument();
    expect(emailField()).toHaveValue("not-an-email");
    expect(registerCoach).not.toHaveBeenCalled();
  });

  test("取り消し: 入力がなければそのまま閉じ、あれば確認を出して「やめる」で入力に戻り、「捨てる」で閉じる", async () => {
    const user = userEvent.setup();
    const { registerCoach } = setup();
    await openForm(user);
    await user.click(screen.getByRole("button", { name: "取り消す" }));
    expect(screen.queryByRole("button", { name: "登録する" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "コーチを登録する" }));
    await fill(user, { name: "鈴木" });
    await user.click(screen.getByRole("button", { name: "取り消す" }));
    expect(screen.getByText("入力中の内容を捨てますか？")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "やめる" }));
    expect(nameField()).toHaveValue("鈴木");

    await user.click(screen.getByRole("button", { name: "取り消す" }));
    await user.click(screen.getByRole("button", { name: "捨てる" }));
    expect(screen.queryByRole("button", { name: "登録する" })).not.toBeInTheDocument();
    expect(registerCoach).not.toHaveBeenCalled();
  });
});

describe("守る: 既存の一覧", () => {
  test("登録の入口を足しても、一覧の列・操作は今までどおり出る", async () => {
    setup({ lists: [[SUZUKI]] });
    const table = await screen.findByRole("table", { name: "コーチの一覧" });
    expect(within(table).getByRole("button", { name: "受付を止める" })).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: "鈴木 コーチ" })).toBeInTheDocument();
  });
});
