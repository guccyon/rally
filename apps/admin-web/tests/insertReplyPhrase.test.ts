import { describe, expect, test } from "vitest";

import { insertReplyPhrase } from "@/components/coach/insertReplyPhrase";

// 返信欄に定型文を入れる規則（1 か所）。入力はこのファイルの固定の値だけ。
// chat は契約の SendMessageRequest.body の上限 2000（textarea の maxLength と同じ UTF-16 の .length で数える）。
// review_reply は 200 を超えても入れる（文字数の行と保存時の誤りで止める）。

const CHAT_MAX = 2000;
const PHRASE = "次回はラケットとタオルをお持ちください。";

describe("insertReplyPhrase: 入れ方", () => {
  test.each(["chat", "review_reply"] as const)("%s: 空なら定型文に置き換える", (target) => {
    expect(insertReplyPhrase("", PHRASE, target)).toEqual({ ok: true, value: PHRASE });
  });

  test.each([" ", "   ", "\n", " \n\t "])("空白だけ（%j）なら置き換え、空白も改行も残さない", (current) => {
    expect(insertReplyPhrase(current, PHRASE, "chat")).toEqual({ ok: true, value: PHRASE });
    expect(insertReplyPhrase(current, PHRASE, "review_reply")).toEqual({ ok: true, value: PHRASE });
  });

  test.each(["chat", "review_reply"] as const)("%s: 文があり末尾が改行でなければ、改行 1 つを挟んで足す", (target) => {
    expect(insertReplyPhrase("こんにちは", PHRASE, target)).toEqual({
      ok: true,
      value: `こんにちは\n${PHRASE}`,
    });
  });

  test.each(["chat", "review_reply"] as const)("%s: 末尾が改行なら改行を足さずにそのまま足す", (target) => {
    expect(insertReplyPhrase("こんにちは\n", PHRASE, target)).toEqual({
      ok: true,
      value: `こんにちは\n${PHRASE}`,
    });
  });

  test("末尾の改行が 2 つでも、さらには足さない（利用者の空行を尊重する）", () => {
    expect(insertReplyPhrase("こんにちは\n\n", PHRASE, "chat")).toEqual({
      ok: true,
      value: `こんにちは\n\n${PHRASE}`,
    });
  });

  test("文の末尾が空白（改行でない）なら、空白を残して改行 1 つを挟む", () => {
    expect(insertReplyPhrase("こんにちは ", PHRASE, "chat")).toEqual({
      ok: true,
      value: `こんにちは \n${PHRASE}`,
    });
  });
});

describe("insertReplyPhrase: chat の 2000 の境目（UTF-16 の .length）", () => {
  test("結果がちょうど 2000 なら入る（空の欄）", () => {
    const phrase = "あ".repeat(CHAT_MAX);
    const result = insertReplyPhrase("", phrase, "chat");
    expect(result).toEqual({ ok: true, value: phrase });
    if (result.ok) expect(result.value.length).toBe(CHAT_MAX);
  });

  test("結果が 2001 なら too_long（空の欄でも）", () => {
    expect(insertReplyPhrase("", "あ".repeat(CHAT_MAX + 1), "chat")).toEqual({
      ok: false,
      reason: "too_long",
    });
  });

  test("改行を挟んだ結果がちょうど 2000 なら入る", () => {
    const current = "い".repeat(1800);
    const phrase = "あ".repeat(CHAT_MAX - 1800 - 1);
    const result = insertReplyPhrase(current, phrase, "chat");
    expect(result).toEqual({ ok: true, value: `${current}\n${phrase}` });
    if (result.ok) expect(result.value.length).toBe(CHAT_MAX);
  });

  test("改行を挟んだ結果が 2001 なら too_long（挟む改行 1 字も数える）", () => {
    const current = "い".repeat(1800);
    const phrase = "あ".repeat(CHAT_MAX - 1800);
    expect(insertReplyPhrase(current, phrase, "chat")).toEqual({ ok: false, reason: "too_long" });
  });

  test("末尾が改行なら改行を足さないので、その 1 字ぶん余裕がある", () => {
    const current = `${"い".repeat(1799)}\n`;
    const phrase = "あ".repeat(CHAT_MAX - 1800);
    const result = insertReplyPhrase(current, phrase, "chat");
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.value.length).toBe(CHAT_MAX);
    expect(insertReplyPhrase(current, `${phrase}あ`, "chat")).toEqual({ ok: false, reason: "too_long" });
  });

  test("空白だけの欄は置き換わるので、その空白は 2000 に数えない", () => {
    const phrase = "あ".repeat(CHAT_MAX);
    expect(insertReplyPhrase(" ".repeat(50), phrase, "chat")).toEqual({ ok: true, value: phrase });
  });

  test("入れられないとき（too_long）は value を返さない（一部だけ入れない・切り捨てない）", () => {
    const result = insertReplyPhrase("い".repeat(1900), "あ".repeat(200), "chat");
    expect(result).toEqual({ ok: false, reason: "too_long" });
    expect(result).not.toHaveProperty("value");
  });
});

describe("insertReplyPhrase: 絵文字などのサロゲートペアは UTF-16 の .length で数える", () => {
  test("絵文字 1 つは 2 と数える（コードポイントの 1 ではない）: 1000 個でちょうど 2000 で入る", () => {
    const phrase = "🎾".repeat(1000);
    expect(phrase.length).toBe(2000);
    expect(Array.from(phrase)).toHaveLength(1000);
    expect(insertReplyPhrase("", phrase, "chat")).toEqual({ ok: true, value: phrase });
  });

  test("絵文字 1001 個（.length 2002、コードポイントでは 1001）は too_long", () => {
    expect(insertReplyPhrase("", "🎾".repeat(1001), "chat")).toEqual({ ok: false, reason: "too_long" });
  });

  test("文に絵文字が混ざって .length が 2001 になれば too_long（コードポイントなら 2000 以内）", () => {
    const current = "あ".repeat(1000);
    const phrase = `${"い".repeat(997)}🎾`; // .length 999、挟む改行 1 で 1000 + 1 + 999 = 2000
    expect(insertReplyPhrase(current, phrase, "chat")).toMatchObject({ ok: true });
    const longer = `${"い".repeat(998)}🎾`; // 1000 + 1 + 1000 = 2001
    expect(Array.from(`${current}\n${longer}`).length).toBeLessThanOrEqual(CHAT_MAX);
    expect(insertReplyPhrase(current, longer, "chat")).toEqual({ ok: false, reason: "too_long" });
  });
});

describe("insertReplyPhrase: review_reply は 200 を超えても入れる（止めるのは欄の側）", () => {
  test("足して 200 を超えても入れる（切り捨てない）", () => {
    const current = "あ".repeat(150);
    const phrase = "い".repeat(100);
    expect(insertReplyPhrase(current, phrase, "review_reply")).toEqual({
      ok: true,
      value: `${current}\n${phrase}`,
    });
  });

  test("2000 を超えても入る（chat の上限は適用しない）", () => {
    const current = "あ".repeat(1999);
    const result = insertReplyPhrase(current, "い".repeat(500), "review_reply");
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.value.length).toBe(1999 + 1 + 500);
  });
});
