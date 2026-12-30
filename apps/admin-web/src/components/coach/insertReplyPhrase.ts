// 返信欄に定型文を入れる規則（チャットの返信欄・評価への返信欄が共通で呼ぶ 1 か所）。

/** 契約の SendMessageRequest.body の maxLength。textarea の maxLength と同じく UTF-16 の .length で数える。 */
export const CHAT_BODY_MAX_LENGTH = 2000;

export type InsertTarget = "chat" | "review_reply";

export type InsertResult = { ok: true; value: string } | { ok: false; reason: "too_long" };

/**
 * 今の入力に定型文を入れた結果を返す。空・空白だけなら置き換え、文があれば末尾が改行でないときだけ改行 1 つを挟んで足す。
 * chat は結果が 2000 を超えるなら入れない（切り捨てない）。review_reply は超えても入れる（文字数の行と保存時の誤りで止める）。
 */
export function insertReplyPhrase(current: string, phrase: string, target: InsertTarget): InsertResult {
  const value =
    current.trim() === "" ? phrase : current.endsWith("\n") ? `${current}${phrase}` : `${current}\n${phrase}`;
  if (target === "chat" && value.length > CHAT_BODY_MAX_LENGTH) return { ok: false, reason: "too_long" };
  return { ok: true, value };
}
