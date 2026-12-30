// 毎週のまとめ公開（ADR 0021・tk-125）の、日時の組み立ての純粋な関数。
// 日本時間（+09:00）の文字列は、ブラウザの時間帯（TZ）に依らず同じになること（toISOString に頼らない）。
// 実装は src/components/coach/weeklySlotSeries.ts（このファイルが先に書いた接合点）:
//   firstOccurrenceDay(day: "YYYY-MM-DD", weekday: 0..6 /* 0=日 */): string   最初の日が曜日に合わなければ次のその曜日
//   jstDateTime(day: "YYYY-MM-DD", time: "HH:mm"): string                      YYYY-MM-DDTHH:mm:00+09:00
//   selectableWeeks(firstStartsAt: string, now: number): number[]              2〜12 のうち、最後の回の開始が now+366 日を超えない週数
//   MIN_WEEKS = 2 / MAX_WEEKS = 12
import { afterEach, describe, expect, test } from "vitest";

import {
  MAX_WEEKS,
  MIN_WEEKS,
  firstOccurrenceDay,
  jstDateTime,
  selectableWeeks,
} from "@/components/coach/weeklySlotSeries";

const DAY_MS = 24 * 60 * 60 * 1000;

// 試験が実際にその時間帯で動いていることを、2026-10-28 10:00 JST（= 01:00Z）の UTC からのずれで確かめる。
const ZONES = [
  { tz: "UTC", offsetMinutes: 0 },
  { tz: "America/Los_Angeles", offsetMinutes: 420 }, // 夏時間の終わり（2026-11-01）の前
  { tz: "Asia/Tokyo", offsetMinutes: -540 },
  { tz: "Pacific/Kiritimati", offsetMinutes: -840 }, // 日本より 5 時間進む（日付が 1 日ずれやすい）
] as const;

const originalTz = process.env.TZ;
afterEach(() => {
  if (originalTz === undefined) delete process.env.TZ;
  else process.env.TZ = originalTz;
});

describe("日本時間の組み立て", () => {
  test.each(ZONES)("ブラウザの時間帯が $tz でも YYYY-MM-DDTHH:mm:00+09:00 になる", ({ tz, offsetMinutes }) => {
    process.env.TZ = tz;
    // 時間帯が本当に切り替わったこと（切り替わっていなければ、この試験は何も確かめていない）。
    expect(new Date("2026-10-28T01:00:00Z").getTimezoneOffset()).toBe(offsetMinutes);

    expect(jstDateTime("2026-10-28", "10:00")).toBe("2026-10-28T10:00:00+09:00");
    // 日本時間で 0 時台は、UTC では前の日。日付がずれないこと。
    expect(jstDateTime("2026-10-28", "00:30")).toBe("2026-10-28T00:30:00+09:00");
    expect(jstDateTime("2026-12-31", "23:45")).toBe("2026-12-31T23:45:00+09:00");
    expect(jstDateTime("2026-01-05", "09:05")).toBe("2026-01-05T09:05:00+09:00");
  });

  test("文字列は RFC 3339 として読め、日本時間の時刻の瞬間を指す", () => {
    expect(new Date(jstDateTime("2026-10-28", "10:00")).toISOString()).toBe("2026-10-28T01:00:00.000Z");
    expect(new Date(jstDateTime("2026-10-28", "00:30")).toISOString()).toBe("2026-10-27T15:30:00.000Z");
  });
});

describe("最初の日（曜日に合わなければ次のその曜日）", () => {
  // 2026-10-28 は水曜。
  test.each([
    ["曜日に合う日はそのまま", "2026-10-28", 3, "2026-10-28"],
    ["前の日（火）なら翌日", "2026-10-27", 3, "2026-10-28"],
    ["週の初め（月）から 2 日後", "2026-10-26", 3, "2026-10-28"],
    ["1 日過ぎた日（木）なら次の週", "2026-10-29", 3, "2026-11-04"],
    ["日曜を指す。土曜から翌日", "2026-10-31", 0, "2026-11-01"],
    ["月をまたぐ（12/31 木 → 水）", "2026-12-31", 3, "2027-01-06"],
    ["うるう日をまたぐ（2028-02-28 月 → 水）", "2028-02-28", 3, "2028-03-01"],
  ])("%s: %s・曜日 %i → %s", (_name, day, weekday, expected) => {
    expect(firstOccurrenceDay(day, weekday)).toBe(expected);
  });

  test.each(ZONES)("ブラウザの時間帯が $tz でも同じ日になる", ({ tz }) => {
    process.env.TZ = tz;
    expect(firstOccurrenceDay("2026-10-26", 3)).toBe("2026-10-28");
    expect(firstOccurrenceDay("2026-10-29", 3)).toBe("2026-11-04");
    expect(firstOccurrenceDay("2026-12-31", 3)).toBe("2027-01-06");
  });
});

describe("週数の選び方", () => {
  const now = Date.parse("2026-10-20T03:00:00Z");
  const limit = now + 366 * DAY_MS;
  const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => from + i);

  test("週数は 2〜12", () => {
    expect([MIN_WEEKS, MAX_WEEKS]).toEqual([2, 12]);
    expect(selectableWeeks("2026-10-28T10:00:00+09:00", now)).toEqual(range(2, 12));
  });

  test("最後の回の開始が今から 366 日ちょうどなら選べ、1 分でも超えたら選べない", () => {
    // 第 k 回の開始 = 第 1 回 + (k-1)×7 日。週数 8 の最後が limit ちょうどになる第 1 回。
    const exactly = new Date(limit - 7 * 7 * DAY_MS).toISOString();
    expect(selectableWeeks(exactly, now)).toEqual(range(2, 8));
    const oneMinuteLater = new Date(limit - 7 * 7 * DAY_MS + 60 * 1000).toISOString();
    expect(selectableWeeks(oneMinuteLater, now)).toEqual(range(2, 7));
  });

  test("366 日を超える週数は、12 週より前でも選べない（遠い日から始めるほど少ない）", () => {
    // 2027-09-22（水）10:00 JST。最後の回が 2027-10-20（第 5 回）までなら 366 日以内。
    expect(selectableWeeks("2027-09-22T10:00:00+09:00", now)).toEqual([2, 3, 4, 5]);
    // 2027-10-13 なら第 2 回（10/20）まで。
    expect(selectableWeeks("2027-10-13T10:00:00+09:00", now)).toEqual([2]);
  });
});
