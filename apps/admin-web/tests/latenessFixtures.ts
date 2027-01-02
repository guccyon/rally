import type { Schemas } from "@/api/client";

// 遅れの知らせ（tk-156 / t-824）の試験で使う、固定の入力。値はこのファイルだけ（K-0186）。
// 時刻は Date.now() からの差で決める（呼ぶ側が vi.setSystemTime で固定してから作る）。
// 知らせた時刻（notified_at）は UTC の絶対時刻で作る。画面の「HH:mm」は日本時間（K-0060）なので、
// 端末のタイムゾーンによらず同じ値になる。

const COACH_ID = "22222222-2222-4222-8222-222222222222";
const HOUR = 60 * 60 * 1000;

export type Lateness = NonNullable<Schemas["CoachBooking"]["lateness"]>;

/** 日本時間の 2026-11-08 hour:minute に知らせた、という遅れの知らせ（UTC の絶対時刻で持つ） */
export function lateness(minutes: Lateness["minutes"], local: { hour: number; minute: number } = { hour: 9, minute: 5 }): Lateness {
  return { minutes, notified_at: new Date(Date.UTC(2026, 10, 8, local.hour - 9, local.minute)).toISOString() };
}

export type BookingOpts = {
  status?: Schemas["BookingStatus"];
  lateness?: Lateness | null;
  /** 項目ごと省く（古い応答・後から足した項目の無い応答）なら "absent" */
  latenessField?: "absent";
  practice?: Schemas["BookingPractice"];
  /** 練習を書ける行にするか（開始後・キャンセル済みでない行の既定は書ける） */
  editable?: boolean;
  /** 開始から枠の終わりまで（分）。既定 30 */
  durationMin?: number;
};

/** n 番目の予約。startsInHours が負なら開始後。lateness は opts.lateness（null も送る）。 */
export function booking(n: number, name: string, startsInHours: number, opts: BookingOpts = {}): Schemas["CoachBooking"] {
  const id = `a0000000-0000-4000-8000-0000000000${String(n).padStart(2, "0")}`;
  const starts = new Date(Date.now() + startsInHours * HOUR);
  const ends = new Date(starts.getTime() + (opts.durationMin ?? 30) * 60_000);
  const cancelled = opts.status === "cancelled";
  return {
    booking: {
      booking_id: id,
      slot_id: `1${id.slice(1)}`,
      student_id: `33333333-3333-4333-8333-3333333333${String(n).padStart(2, "0")}`,
      coach_id: COACH_ID,
      is_trial: false,
      status: opts.status ?? "confirmed",
      starts_at: starts.toISOString(),
      created_at: "2026-10-01T00:00:00Z",
      confirmed_at: "2026-10-01T01:00:00Z",
      cancelled_at: cancelled ? "2026-10-02T00:00:00Z" : null,
      lesson_menu: null,
    },
    slot: {
      slot_id: `1${id.slice(1)}`,
      coach_id: COACH_ID,
      sport: "tennis",
      starts_at: starts.toISOString(),
      ends_at: ends.toISOString(),
      status: "booked",
      capacity: 1,
      remaining_seats: 0,
    },
    student_display_name: name,
    ...(opts.practice ? { practice: opts.practice } : {}),
    practice_editable_from: cancelled || opts.editable === false ? null : starts.toISOString(),
    ...(opts.latenessField === "absent" || opts.lateness === undefined ? {} : { lateness: opts.lateness }),
  };
}
