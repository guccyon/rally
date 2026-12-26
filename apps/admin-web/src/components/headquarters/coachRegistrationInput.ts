import { lengthOf } from "@/components/coach/lessonMenuInput";
import type { Schemas } from "@/api/client";

type Sport = Schemas["Sport"];

/** 表示名の上限（契約の display_name は 1〜50 文字）。 */
export const DISPLAY_NAME_MAX_LENGTH = 50;

export const EMAIL_ERROR = "メールアドレスの形で入れてください（例: name@example.com）";
export const NAME_ERROR = "表示名は 1〜50 文字で入れてください";
export const SPORTS_ERROR = "提供スポーツを 1 つ以上選んでください";
/** 422 で、送る前の確かめでは欄を特定できなかったとき。契約の文言は汎用なので、直す欄を添える。 */
export const REGISTER_INVALID = "入力の内容が正しくありません。メールアドレス・表示名・提供スポーツを確かめてください。";

export type CoachRegistrationInput = { email: string; name: string; sports: Sport[] };
export type CoachRegistrationErrors = { email?: string; name?: string; sports?: string };

export const EMPTY_REGISTRATION: CoachRegistrationInput = { email: "", name: "", sports: [] };

export function emailError(email: string): string | undefined {
  return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email) ? undefined : EMAIL_ERROR;
}

export function nameError(name: string): string | undefined {
  const length = lengthOf(name);
  return length >= 1 && length <= DISPLAY_NAME_MAX_LENGTH ? undefined : NAME_ERROR;
}

/** 送る前の確かめ。空白の扱いは契約に書かれていないので、値は加工せずそのまま確かめて送る。 */
export function validateRegistration(input: CoachRegistrationInput): CoachRegistrationErrors {
  const errors: CoachRegistrationErrors = {};
  const email = emailError(input.email);
  const name = nameError(input.name);
  if (email) errors.email = email;
  if (name) errors.name = name;
  if (input.sports.length === 0) errors.sports = SPORTS_ERROR;
  return errors;
}
