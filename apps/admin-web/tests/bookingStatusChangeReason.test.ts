import { describe, expect, test } from "vitest";

import type { Schemas } from "@/api/client";
import { cancelReasonCellText, cancelReasonLabel } from "@/components/headquarters/bookingStatusChange";

type Reason = Schemas["BookingCancelReason"];

// 語の正本は設計書（t-579）の「理由の語の一覧」。一覧のセル・絞り込み・詳細が同じ関数を使う。
const WORDS: [Reason, string][] = [
  ["schedule_conflict", "予定が合わなくなった"],
  ["illness_or_injury", "体調やけが"],
  ["coach_mismatch", "コーチと合わなかった"],
  ["app_trouble", "アプリが使いにくい・うまく動かない"],
  ["other", "そのほか"],
  ["coach_leave", "コーチのお休み"],
];

describe("キャンセルの理由の語", () => {
  test.each(WORDS)("%s は「%s」", (reason, word) => {
    expect(cancelReasonLabel(reason)).toBe(word);
  });

  test("理由が無い（null・未指定）と、契約に無い値は「—」になる（落ちない）", () => {
    expect(cancelReasonLabel(null)).toBe("—");
    expect(cancelReasonLabel(undefined)).toBe("—");
    expect(cancelReasonLabel("future_reason" as unknown as Reason)).toBe("—");
    expect(cancelReasonLabel("" as unknown as Reason)).toBe("—");
  });

  test("表のセルは、other の一言が 21 字以上なら先頭 20 字 + …、20 字以下なら切らず … も付けない", () => {
    const twenty = "0123456789ABCDEFGHIJ";
    expect(cancelReasonCellText("other", `${twenty}K`)).toContain(`${twenty}…`);
    expect(cancelReasonCellText("other", `${twenty}K`)).not.toContain("K");
    expect(cancelReasonCellText("other", twenty)).toContain(twenty);
    expect(cancelReasonCellText("other", twenty)).not.toContain("…");
    expect(cancelReasonCellText("other", "短い")).not.toContain("…");
    expect(cancelReasonCellText("other", `${twenty}K`)).toContain("そのほか");
  });

  test("一言が無い other は語だけ。other 以外は一言があっても語だけ。理由なしと未知の値は「—」", () => {
    expect(cancelReasonCellText("other", undefined)).toBe("そのほか");
    expect(cancelReasonCellText("schedule_conflict", "出さない一言")).toBe("予定が合わなくなった");
    expect(cancelReasonCellText(null, undefined)).toBe("—");
    expect(cancelReasonCellText("future_reason" as unknown as Reason, "一言")).toBe("—");
  });
});
