"use client";

import { type FormEvent, useEffect, useRef, useState } from "react";

import type { HeadquartersApi } from "@/api/headquarters";
import { lengthOf } from "@/components/coach/lessonMenuInput";
import { SPORT_LABELS } from "@/components/labels";
import { Button } from "@/components/ui/Button";
import { Notice } from "@/components/ui/Notice";
import { Section } from "@/components/ui/Section";
import { TextField } from "@/components/ui/TextField";

import {
  type CoachRegistrationErrors,
  type CoachRegistrationInput,
  DISPLAY_NAME_MAX_LENGTH,
  EMPTY_REGISTRATION,
  REGISTER_INVALID,
  emailError,
  nameError,
  validateRegistration,
} from "./coachRegistrationInput";
import { SPORTS } from "./CoachAcceptanceList";

type FocusTarget = "email" | "name" | "sports";

/**
 * 本部がコーチを登録する入口とフォーム（メール・表示名・提供スポーツ）。閉じているときは説明と開くボタンだけ。
 * 送る前に欄を確かめ、409（メールの重複）・422・通信の失敗は画面の上の知らせと（分かる欄には）欄の下に出して、入れた値は残す。
 * 成功したらフォームを閉じ、`onRegistered` で呼ぶ側に知らせる（一覧の読み直しは呼ぶ側）。
 */
export function CoachRegistration({
  api,
  onRegistered,
}: {
  api: Pick<HeadquartersApi, "registerCoach">;
  onRegistered: (coach: { coachId: string; displayName: string }) => void;
}) {
  const [open, setOpen] = useState(false);
  const [input, setInput] = useState<CoachRegistrationInput>(EMPTY_REGISTRATION);
  const [errors, setErrors] = useState<CoachRegistrationErrors>({});
  const [notice, setNotice] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [confirmingDiscard, setConfirmingDiscard] = useState(false);
  const [pendingFocus, setPendingFocus] = useState<FocusTarget | null>(null);
  const form = useRef<HTMLFormElement>(null);

  const hasInput = input.email !== "" || input.name !== "" || input.sports.length > 0;

  function close() {
    setOpen(false);
    setInput(EMPTY_REGISTRATION);
    setErrors({});
    setNotice(null);
    setConfirmingDiscard(false);
  }

  function firstInvalid(next: CoachRegistrationErrors): FocusTarget | null {
    return next.email ? "email" : next.name ? "name" : next.sports ? "sports" : null;
  }

  function focusField(first: FocusTarget) {
    const target = form.current?.elements.namedItem(first);
    const element = target instanceof RadioNodeList ? target[0] : target;
    if (element instanceof HTMLElement) element.focus();
  }


  // 送信中は欄が押せない（disabled）ので、フォーカスは押せる状態に戻って描き直したあとに移す。
  useEffect(() => {
    if (submitting || pendingFocus === null) return;
    focusField(pendingFocus);
  }, [submitting, pendingFocus]);

  function showErrors(next: CoachRegistrationErrors, deferFocus = false) {
    setErrors(next);
    setNotice(`入力に ${Object.keys(next).length} 件の誤りがあります。下の欄を直してください。`);
    const first = firstInvalid(next);
    if (first === null) return;
    if (deferFocus) setPendingFocus(first);
    else focusField(first);
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    const found = validateRegistration(input);
    if (Object.keys(found).length > 0) {
      showErrors(found);
      return;
    }
    setErrors({});
    setNotice(null);
    setPendingFocus(null);
    setSubmitting(true);
    const response = await api.registerCoach({
      email: input.email,
      display_name: input.name,
      sports: input.sports,
    });
    setSubmitting(false);
    if (response.ok) {
      const displayName = input.name;
      close();
      onRegistered({ coachId: response.data.coach_id, displayName });
      return;
    }
    if (response.code === "email_already_registered") {
      // 文言は ErrorCode の対応（api/errorMessage.ts）の 1 か所。メールの欄と画面の上の両方に出す。
      setErrors({ email: response.message });
      setNotice(response.message);
      setPendingFocus("email");
    } else if (response.code === "validation_failed") {
      // 送る前の確かめをすり抜けたとき。欄が特定できれば欄に、できなければ 3 欄の直し方を出す。
      const again = validateRegistration(input);
      if (Object.keys(again).length > 0) showErrors(again, true);
      else {
        setNotice(REGISTER_INVALID);
        setPendingFocus("email");
      }
    } else {
      setNotice(response.message);
    }
  }

  function toggleSport(sport: CoachRegistrationInput["sports"][number], checked: boolean) {
    setInput((current) => ({
      ...current,
      sports: checked ? [...current.sports, sport] : current.sports.filter((value) => value !== sport),
    }));
  }

  function cancel() {
    if (hasInput) setConfirmingDiscard(true);
    else close();
  }

  return (
    <Section title="コーチの登録">
      {!open ? (
        <div className="space-y-3">
          <p className="text-sm">
            コーチのアカウントを作ります。招待のメールは送りません。登録したコーチは、入れたメールアドレスでログインします。
          </p>
          <Button variant="secondary" onClick={() => setOpen(true)}>
            コーチを登録する
          </Button>
        </div>
      ) : (
        <form ref={form} noValidate onSubmit={(event) => void submit(event)} className="max-w-[32em] space-y-4">
          {notice && <Notice status="danger" message={notice} />}
          <TextField
            label="メールアドレス（必須）"
            name="email"
            type="email"
            autoComplete="off"
            helper="ログインに使います。すでに登録のあるメールアドレスは使えません。"
            error={errors.email}
            value={input.email}
            disabled={submitting}
            onChange={(event) => setInput({ ...input, email: event.target.value })}
            onBlur={() =>
              setErrors((current) => ({ ...current, email: input.email === "" ? undefined : emailError(input.email) }))
            }
          />
          <TextField
            label="表示名（必須）"
            name="name"
            helper="生徒の画面にも出る名前です。"
            counter={`${lengthOf(input.name)} / ${DISPLAY_NAME_MAX_LENGTH}`}
            error={errors.name}
            value={input.name}
            disabled={submitting}
            onChange={(event) => setInput({ ...input, name: event.target.value })}
            onBlur={() =>
              setErrors((current) => ({ ...current, name: input.name === "" ? undefined : nameError(input.name) }))
            }
          />
          <fieldset className="space-y-1" disabled={submitting}>
            <legend className="text-sm font-bold text-text">提供スポーツ（必須）</legend>
            <div className="flex flex-wrap gap-x-4 gap-y-1">
              {SPORTS.map((sport) => (
                <label key={sport} className="flex min-h-12 items-center gap-2">
                  <input
                    type="checkbox"
                    name="sports"
                    checked={input.sports.includes(sport)}
                    onChange={(event) => toggleSport(sport, event.target.checked)}
                  />
                  {SPORT_LABELS[sport]}
                </label>
              ))}
            </div>
            <p className="text-sm text-text-muted">1 つ以上選んでください。複数選べます。</p>
            {errors.sports && <p className="text-sm text-danger">{errors.sports}</p>}
          </fieldset>
          {confirmingDiscard ? (
            <div role="group" aria-label="入力中の内容を捨てる前の確認" className="space-y-2 rounded-md border p-2">
              <p className="text-sm">入力中の内容を捨てますか？</p>
              <div className="flex flex-wrap gap-2">
                <Button variant="danger" onClick={close}>
                  捨てる
                </Button>
                <Button variant="secondary" onClick={() => setConfirmingDiscard(false)}>
                  やめる
                </Button>
              </div>
            </div>
          ) : (
            <div className="flex flex-col gap-2 sm:flex-row">
              <Button type="submit" loading={submitting}>
                {submitting ? "登録しています…" : "登録する"}
              </Button>
              <Button variant="secondary" disabled={submitting} onClick={cancel}>
                取り消す
              </Button>
            </div>
          )}
        </form>
      )}
    </Section>
  );
}
