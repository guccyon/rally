"use client";

import { useRef, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { Button } from "@/components/ui/Button";
import { DateField } from "@/components/ui/DateField";
import { Notice } from "@/components/ui/Notice";
import { TextArea } from "@/components/ui/TextField";

import { timeOffNoticeErrors } from "./timeOffNoticeInput";

type TimeOffNotice = Schemas["CoachTimeOffNotice"];
type Limits = Pick<
  Schemas["CoachTimeOffNoticeList"],
  "earliest_starts_on" | "latest_starts_on" | "max_days" | "max_message_length"
>;

const SAVE_FAILED = "予告を残せませんでした。入れた内容はそのままです。もう一度「予告を残す」を押してください。";
const EDIT_SAVE_FAILED = "予告を直せませんでした。入れた内容はそのままです。もう一度「直した内容を残す」を押してください。";
const ONGOING_NOTE = "お休みが始まっているので、直せるのは終わりの日とひとことだけです。";

/**
 * 休みの予告を残す・直すフォーム（設計書 5.1a）。notice があれば直す。ongoing（開いた時点でお休み中）なら始まりの日は押せず、
 * 値だけ見せて説明の文を添える（終わりの日とひとことだけ直せる。案 A）。ongoing は開いた時点で決め、開いている間は変えない。
 * 誤りは欄ごと（始まり・終わり・ひとこと）に、離れたあと・送るときに出す。重なり（409）は日付の欄の下、始まった・終わった（409）と
 * 失敗は入れた値を残したまま知らせる。後者の 409 は onStale で一覧を読み直してもらう。
 */
export function TimeOffNoticeForm({
  api,
  notice,
  ongoing,
  limits,
  onSaved,
  onStale,
  onCancel,
}: {
  api: Pick<CoachApi, "createMyCoachTimeOffNotice" | "updateMyCoachTimeOffNotice">;
  notice?: TimeOffNotice;
  ongoing: boolean;
  limits: Limits;
  onSaved: (saved: TimeOffNotice, message: string) => void;
  onStale: (code: string, message: string) => void;
  onCancel: () => void;
}) {
  const [startsOn, setStartsOn] = useState(notice?.starts_on ?? "");
  const [endsOn, setEndsOn] = useState(notice?.ends_on ?? "");
  const [message, setMessage] = useState(notice?.message ?? "");
  const [touched, setTouched] = useState({ startsOn: false, endsOn: false });
  const [submitted, setSubmitted] = useState(false);
  const [overlap, setOverlap] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const sending = useRef(false);

  const errors = timeOffNoticeErrors({ startsOn, endsOn, message }, limits, ongoing);
  // 日付の誤りは離れたあと・送るときに、ひとことの上限超えは入力中から出す
  const shown = {
    startsOn: submitted || touched.startsOn ? errors.startsOn : undefined,
    endsOn: submitted || touched.endsOn ? (errors.endsOn ?? overlap ?? undefined) : (overlap ?? undefined),
    message: errors.message,
  };

  function edited() {
    setOverlap(null);
    setFailure(null);
  }

  async function onSave() {
    if (sending.current) return;
    setSubmitted(true);
    if (errors.startsOn || errors.endsOn || errors.message) return;
    sending.current = true;
    setBusy(true);
    setOverlap(null);
    setFailure(null);
    const body = { starts_on: startsOn, ends_on: endsOn, message: message === "" ? null : message };
    const response = notice
      ? await api.updateMyCoachTimeOffNotice(notice.notice_id, body)
      : await api.createMyCoachTimeOffNotice(body);
    sending.current = false;
    setBusy(false);
    if (response.ok) {
      onSaved(response.data, notice ? "予告を直しました。" : "予告を残しました。生徒のコーチの紹介に出ています。");
      return;
    }
    if (response.code === "time_off_notice_overlaps") setOverlap(response.message);
    else if (response.code === "time_off_notice_started" || response.code === "time_off_notice_ended") {
      setFailure(response.message);
      onStale(response.code, response.message);
    } else setFailure(notice ? EDIT_SAVE_FAILED : SAVE_FAILED);
  }

  const title = !notice ? "休みを予告する" : ongoing ? "休みの予告を直す（お休み中）" : "休みの予告を直す";
  return (
    <div className="space-y-4 border border-border p-4">
      <h4 className="text-base font-bold">{title}</h4>
      <div className="flex flex-col gap-4 min-[600px]:flex-row">
        <div className="min-w-0 flex-1">
          <DateField
            label="始まりの日"
            value={startsOn}
            disabled={ongoing}
            readOnly={busy}
            helper={ongoing ? ONGOING_NOTE : undefined}
            error={shown.startsOn}
            onChange={(event) => {
              setStartsOn(event.target.value);
              edited();
            }}
            onBlur={() => setTouched((current) => ({ ...current, startsOn: true }))}
          />
        </div>
        <div className="min-w-0 flex-1">
          <DateField
            label="終わりの日"
            value={endsOn}
            readOnly={busy}
            error={shown.endsOn}
            onChange={(event) => {
              setEndsOn(event.target.value);
              edited();
            }}
            onBlur={() => setTouched((current) => ({ ...current, endsOn: true }))}
          />
        </div>
      </div>
      <TextArea
        label="生徒へのひとこと（任意）"
        helper={`${limits.max_message_length} 字まで。生徒のコーチの紹介に出ます。`}
        value={message}
        readOnly={busy}
        error={shown.message}
        onChange={(event) => {
          setMessage(event.target.value);
          edited();
        }}
      />
      <div className="flex flex-col gap-2 min-[600px]:flex-row">
        <Button loading={busy} onClick={onSave}>
          {notice ? "直した内容を残す" : "予告を残す"}
        </Button>
        <Button variant="text" disabled={busy} onClick={onCancel}>
          やめる
        </Button>
      </div>
      {failure && <Notice status="danger" message={failure} />}
    </div>
  );
}
