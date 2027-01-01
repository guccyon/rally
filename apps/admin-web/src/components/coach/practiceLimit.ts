/** 契約の SaveBookingPracticeRequest.body の上限（サーバーは前後の空白を除いてから Unicode のスカラー値で数える）。 */
export const PRACTICE_MAX_LENGTH = 300;

/** 契約と同じくコードポイントで数える（絵文字は 1 字。textarea の maxLength は UTF-16 の単位なので使わない）。 */
export function practiceLengthOf(text: string): number {
  return Array.from(text).length;
}
