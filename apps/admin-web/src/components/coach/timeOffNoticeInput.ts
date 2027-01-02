import type { Schemas } from "@/api/client";

type Limits = Pick<
  Schemas["CoachTimeOffNoticeList"],
  "earliest_starts_on" | "latest_starts_on" | "max_days" | "max_message_length"
>;

export type TimeOffNoticeInput = { startsOn: string; endsOn: string; message: string };

export type TimeOffNoticeErrors = { startsOn?: string; endsOn?: string; message?: string };

/** 契約と同じくコードポイントで数える（絵文字は 1 字。UTF-16 の length や maxLength は使わない）。 */
export function messageLengthOf(text: string): number {
  return Array.from(text).length;
}

/** YYYY-MM-DD 2 つの日数の差（暦の日数。時刻・時差は扱わない）。 */
function daysBetween(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / 86_400_000);
}

/**
 * 送る前の欄ごとの誤り（設計書 5.1a・ストーリー coach-announces-time-off）。下限・上限・日数・字数は一覧の応答の値を使い、
 * 日付は YYYY-MM-DD の文字の比べと暦の日数の差だけで判定する（今日・お休み中かの判定は持たない）。
 * ongoing（お休み中の直し）は始まりの日を変えられないので、始まりの日の誤りは出さず、終わりの日は今日（earliest_starts_on）以降にする。
 * 日数は元の始まりの日から数える。誤りが無い欄は含めない。
 */
export function timeOffNoticeErrors(
  input: TimeOffNoticeInput,
  limits: Limits,
  ongoing: boolean,
): TimeOffNoticeErrors {
  const errors: TimeOffNoticeErrors = {};
  const { startsOn, endsOn } = input;
  if (startsOn === "") errors.startsOn = "始まりの日を入れてください。";
  else if (!ongoing && startsOn < limits.earliest_starts_on) errors.startsOn = "始まりの日は今日以降にしてください。";
  else if (!ongoing && startsOn > limits.latest_starts_on) errors.startsOn = "始まりの日は 1 年先までにしてください。";

  if (endsOn === "") errors.endsOn = "終わりの日を入れてください。";
  else if (startsOn !== "" && endsOn < startsOn)
    errors.endsOn = "終わりの日は、始まりの日と同じかそれより後にしてください。";
  else if (ongoing && endsOn < limits.earliest_starts_on) errors.endsOn = "終わりの日は今日以降にしてください。";
  else if (startsOn !== "" && daysBetween(startsOn, endsOn) + 1 > limits.max_days)
    errors.endsOn = `期間は ${limits.max_days} 日までにしてください。`;

  if (messageLengthOf(input.message) > limits.max_message_length)
    errors.message = `ひとことは ${limits.max_message_length} 字までにしてください。`;
  return errors;
}
