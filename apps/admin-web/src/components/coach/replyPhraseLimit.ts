/** 契約の CreateCoachReplyPhraseRequest.title の上限（Unicode のコードポイントの数）。 */
export const REPLY_PHRASE_TITLE_MAX_LENGTH = 50;

/** 契約の CreateCoachReplyPhraseRequest.body の上限（Unicode のコードポイントの数）。 */
export const REPLY_PHRASE_BODY_MAX_LENGTH = 200;

/** 契約と同じくコードポイントで数える（絵文字は 1 字。UTF-16 の length や maxLength は使わない）。 */
export function phraseLengthOf(text: string): number {
  return Array.from(text).length;
}

export type ReplyPhraseErrors = { title?: string; body?: string };

/** 題・本文の誤り（設計書 §5.1）。空白だけは空と同じ。誤りが無い欄は含めない。 */
export function replyPhraseErrors(title: string, body: string): ReplyPhraseErrors {
  const errors: ReplyPhraseErrors = {};
  const titleOver = phraseLengthOf(title) - REPLY_PHRASE_TITLE_MAX_LENGTH;
  if (title.trim() === "") errors.title = "題を入力してください。";
  else if (titleOver > 0)
    errors.title = `題は ${REPLY_PHRASE_TITLE_MAX_LENGTH} 文字までです。${titleOver} 文字減らしてください。`;
  const bodyOver = phraseLengthOf(body) - REPLY_PHRASE_BODY_MAX_LENGTH;
  if (body.trim() === "") errors.body = "本文を入力してください。";
  else if (bodyOver > 0)
    errors.body = `本文は ${REPLY_PHRASE_BODY_MAX_LENGTH} 文字までです。${bodyOver} 文字減らしてください。`;
  return errors;
}
