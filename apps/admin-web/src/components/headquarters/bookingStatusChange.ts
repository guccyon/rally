// 本部の「予約の詳細」の「状態が変わった記録」のキャンセルの経緯を、CS が生徒に説明できる文にする
// （specs/ux/issue-1030.yaml の hqBookingDetail の elements）。状態のコード・ID・true/false は画面に出さない。

import type { Schemas } from "@/api/client";
import { BOOKING_CANCELLER_LABELS } from "@/components/labels";

type BookingStatusChange = Schemas["BookingStatusChange"];

/** 経緯の値の記録がないときの表記。推測で埋めない。 */
export const NO_RECORD = "記録がありません";

/** 理由がコーチのお休みか。未知の理由は理由の記録なしと同じに扱う（契約の BookingCancelReason）。 */
export function isCoachLeaveCancel(change: BookingStatusChange): boolean {
  return change.cancel_reason === "coach_leave";
}

/** 経緯を残し始める前のキャンセル（キャンセルした人と枠の判定がどちらもない）。 */
export function isLegacyCancel(change: BookingStatusChange): boolean {
  return change.cancelled_by == null && change.consumes_quota == null;
}

/** キャンセルした人。 */
export function cancellerLabel(change: BookingStatusChange): string {
  switch (change.cancelled_by) {
    case "student":
      return `${BOOKING_CANCELLER_LABELS.student}（自分でキャンセル）`;
    case "coach":
      return BOOKING_CANCELLER_LABELS.coach;
    case "headquarters":
      return isCoachLeaveCancel(change)
        ? `${BOOKING_CANCELLER_LABELS.headquarters}（コーチのお休み）`
        : BOOKING_CANCELLER_LABELS.headquarters;
    default:
      return NO_RECORD;
  }
}

/**
 * 契約の hours_before_start が載っていないとき、枠の開始とキャンセルした日時から同じ規則（端数は 0 に向けて切り捨て、
 * 開始より後は負）で出す。どちらかが読めなければ undefined。
 */
export function hoursBeforeStart(change: BookingStatusChange, slotStartsAt: string): number | undefined {
  if (change.hours_before_start != null) return change.hours_before_start;
  const diffMs = Date.parse(slotStartsAt) - Date.parse(change.changed_at);
  if (Number.isNaN(diffMs)) return undefined;
  const hours = Math.trunc(diffMs / 3_600_000);
  return hours === 0 ? 0 : hours;
}

/** 開始の何時間前か（契約の hours_before_start。端数は 0 に向けて切り捨て、開始より後は負）。 */
export function hoursBeforeStartLabel(hours: number | null | undefined): string {
  if (hours == null) return NO_RECORD;
  if (hours < 0) return `開始の ${-hours} 時間後`;
  if (hours === 0) return "開始の 1 時間以内";
  if (hours < 24) return `開始の ${hours} 時間前`;
  const [days, rest] = [Math.floor(hours / 24), hours % 24];
  return `開始の ${hours} 時間前（${days} 日${rest === 0 ? "" : ` ${rest} 時間`}前）`;
}

/** ビデオ通話の枠を使ったか。consumes_quota を正とし、開始の何時間前かから推さない。 */
export function quotaLabel(change: BookingStatusChange, hours?: number): string {
  if (change.consumes_quota == null) return NO_RECORD;
  if (change.consumes_quota) return "1 回使いました（キャンセル規定: 開始 24 時間前より後のキャンセル）";
  if (isCoachLeaveCancel(change)) return "使っていません（コーチのお休みのキャンセルは回数に数えません）";
  if (change.cancelled_by === "student") {
    // 24 の閾値は文の出し分けにだけ使う。枠を使ったかは consumes_quota で決まっている。
    if (hours === undefined) return "使っていません";
    if (hours < 24) return "使っていません（月額契約で取った予約ではないため、回数に数えません）";
    return "使っていません（開始 24 時間前までのキャンセル）";
  }
  return "使っていません";
}

type CancelReason = Schemas["BookingCancelReason"];

/** 理由がないとき（null・未指定・契約に無い値）の表記。 */
export const NO_REASON = "—";

/** 一覧のセルで「そのほか」の一言を切る字数（これを超えたら先頭からこの字数 + …）。 */
export const CANCEL_REASON_NOTE_CELL_LENGTH = 20;

/** 理由の語の正本（設計書 t-579「理由の語の一覧」）。生徒アプリのチップの語と同じ。一覧のセル・絞り込み・詳細はこれを使う。 */
export const CANCEL_REASON_LABELS: Record<CancelReason, string> = {
  schedule_conflict: "予定が合わなくなった",
  illness_or_injury: "体調やけが",
  coach_mismatch: "コーチと合わなかった",
  app_trouble: "アプリが使いにくい・うまく動かない",
  other: "そのほか",
  coach_leave: "コーチのお休み",
};

/** 絞り込みの選択肢の順（すべての次から。「理由なし」は `none`、最後がコーチのお休み）。 */
export const CANCEL_REASON_FILTER_OPTIONS: (CancelReason | "none")[] = [
  "schedule_conflict",
  "illness_or_injury",
  "coach_mismatch",
  "app_trouble",
  "other",
  "none",
  "coach_leave",
];

/** 絞り込みの「理由なし」の語。 */
export const NO_REASON_FILTER_LABEL = "理由なし";

/** 理由の語。理由が無い・契約に無い値（新しい版の値）は理由なしと同じ「—」（落とさない）。 */
export function cancelReasonLabel(reason: CancelReason | null | undefined): string {
  if (reason != null && Object.hasOwn(CANCEL_REASON_LABELS, reason)) return CANCEL_REASON_LABELS[reason];
  return NO_REASON;
}

/** 絞り込みの値（`none` を含む）の語。 */
export function cancelReasonFilterLabel(value: CancelReason | "none"): string {
  return value === "none" ? NO_REASON_FILTER_LABEL : cancelReasonLabel(value);
}

/** 一覧のセル。「そのほか」に一言があれば、語のあとに先頭 20 字（超えたら …）を続ける。 */
export function cancelReasonCellText(reason: CancelReason | null | undefined, note: string | null | undefined): string {
  const label = cancelReasonLabel(reason);
  if (reason !== "other" || label === NO_REASON || !note) return label;
  const chars = Array.from(note);
  const short =
    chars.length > CANCEL_REASON_NOTE_CELL_LENGTH ? `${chars.slice(0, CANCEL_REASON_NOTE_CELL_LENGTH).join("")}…` : note;
  return `${label}　${short}`;
}
