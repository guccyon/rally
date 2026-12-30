// 毎週のまとめ公開（ADR 0021）の、日時の組み立ての純粋な関数。
// 日時は日本時間（+09:00）で作る。ブラウザの時間帯（TZ）に依らず、toISOString・ローカルの Date の読み書きに頼らない。

export const MIN_WEEKS = 2;
export const MAX_WEEKS = 12;

const MINUTE_MS = 60 * 1000;
const DAY_MS = 24 * 60 * MINUTE_MS;
const WEEK_MS = 7 * DAY_MS;
/** 日本時間は UTC+9（夏時間なし）。 */
const JST_OFFSET_MS = 9 * 60 * MINUTE_MS;
/** 契約の「開始は 366 日先まで」。 */
const FAR_AHEAD_DAYS = 366;

const WEEKDAY_CHARS = ["日", "月", "火", "水", "木", "金", "土"] as const;

const pad = (value: number) => String(value).padStart(2, "0");

/** 日付 YYYY-MM-DD を、その日の 0 時（UTC）の ms にする。読めなければ NaN。 */
function dayToUtcMs(day: string): number {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (!match) return Number.NaN;
  return Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
}

function utcMsToDay(ms: number): string {
  const date = new Date(ms);
  return `${date.getUTCFullYear()}-${pad(date.getUTCMonth() + 1)}-${pad(date.getUTCDate())}`;
}

/** 曜日（0=日〜6=土）。 */
export function weekdayChar(weekday: number): string {
  return WEEKDAY_CHARS[weekday] ?? "";
}

/** 選んだ日が曜日に合えばその日、合わなければ次のその曜日（YYYY-MM-DD）。読めない日は空文字列。 */
export function firstOccurrenceDay(day: string, weekday: number): string {
  const base = dayToUtcMs(day);
  if (Number.isNaN(base)) return "";
  const ahead = (weekday - new Date(base).getUTCDay() + 7) % 7;
  return utcMsToDay(base + ahead * DAY_MS);
}

/** 日本時間の日付と時刻から、RFC 3339 の文字列（YYYY-MM-DDTHH:mm:00+09:00）を作る。 */
export function jstDateTime(day: string, time: string): string {
  return `${day}T${time}:00+09:00`;
}

/** 瞬間（ms）を、日本時間の RFC 3339（+09:00）にする。 */
export function jstIso(ms: number): string {
  const date = new Date(ms + JST_OFFSET_MS);
  const day = `${date.getUTCFullYear()}-${pad(date.getUTCMonth() + 1)}-${pad(date.getUTCDate())}`;
  return jstDateTime(day, `${pad(date.getUTCHours())}:${pad(date.getUTCMinutes())}`);
}

/** 日本時間の「10/28（水）」。 */
export function jstDayLabel(value: string | number): string {
  const date = new Date(new Date(value).getTime() + JST_OFFSET_MS);
  return `${date.getUTCMonth() + 1}/${date.getUTCDate()}（${weekdayChar(date.getUTCDay())}）`;
}

/** 日本時間の「10:00」。 */
export function jstTimeLabel(value: string | number): string {
  const date = new Date(new Date(value).getTime() + JST_OFFSET_MS);
  return `${pad(date.getUTCHours())}:${pad(date.getUTCMinutes())}`;
}

/** 選べる週数（2〜12 のうち、最後の回の開始が now から 366 日を超えないもの）。 */
export function selectableWeeks(firstStartsAt: string, now: number): number[] {
  const first = Date.parse(firstStartsAt);
  const weeks: number[] = [];
  for (let n = MIN_WEEKS; n <= MAX_WEEKS; n += 1) {
    if (first + (n - 1) * WEEK_MS <= now + FAR_AHEAD_DAYS * DAY_MS) weeks.push(n);
  }
  return weeks;
}

/** 日本時間の曜日（「水」）。 */
export function jstWeekdayChar(value: string | number): string {
  return weekdayChar(new Date(new Date(value).getTime() + JST_OFFSET_MS).getUTCDay());
}
