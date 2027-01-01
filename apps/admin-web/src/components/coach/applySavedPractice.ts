import type { Schemas } from "@/api/client";

type CoachBooking = Schemas["CoachBooking"];

/**
 * 「次までの練習」を残した（直した）あと、一覧を読み直さずに画面の持っている予約の並びへ反映する（tk-150）。
 * 残した予約の行の `practice` と、その予約を前回に持つ行（`previous_practice.booking_id` が同じ）の `previous_practice.practice` を、
 * 保存の応答の練習で置き換える。どの行が前回を持つかはサーバーが決めたまま（アプリで前回を探し直さない）。
 * 並びと件数は変えず、元の配列と要素は書き換えない（変わらない行は同じ要素を返す）。
 */
export function applySavedPractice(
  bookings: CoachBooking[],
  bookingId: string,
  practice: Schemas["BookingPractice"],
): CoachBooking[] {
  return bookings.map((item) => {
    if (item.booking.booking_id === bookingId) return { ...item, practice };
    if (item.previous_practice?.booking_id === bookingId) {
      return { ...item, previous_practice: { ...item.previous_practice, practice } };
    }
    return item;
  });
}
