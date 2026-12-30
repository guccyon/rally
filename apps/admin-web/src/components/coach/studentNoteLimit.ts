/** 契約の SaveCoachStudentNoteRequest.body の上限（Unicode のコードポイントの数）。 */
export const STUDENT_NOTE_MAX_LENGTH = 2000;

/** 契約と同じくコードポイントで数える（絵文字は 1 字。textarea の maxLength は UTF-16 の単位なので使わない）。 */
export function noteLengthOf(text: string): number {
  return Array.from(text).length;
}
