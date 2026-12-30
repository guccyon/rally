"use client";

import { useEffect, useRef, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { formatDateTime, formatTime } from "@/components/labels";
import { Button } from "@/components/ui/Button";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { DescriptionList } from "@/components/ui/DescriptionList";
import { ResultMessage } from "@/components/ui/ResultMessage";
import { TextArea } from "@/components/ui/TextField";

import { noteLengthOf, STUDENT_NOTE_MAX_LENGTH } from "./studentNoteLimit";
import { UNKNOWN_NAME } from "./studentNames";

type Detail = Schemas["CoachStudentNoteDetail"];

type State =
  | { kind: "loading" }
  | { kind: "loaded"; detail: Detail }
  | { kind: "failed"; message: string };

const NOT_OPEN = "この生徒のメモは開けません。";
const OVER = `${STUDENT_NOTE_MAX_LENGTH.toLocaleString("en-US")} 字までです。超えた分を削ってください。`;
const SAVE_FAILED =
  "保存できませんでした。入力した内容は残っています。もう一度「保存する」を押してください。";

function lessonText(
  lesson: Schemas["CoachStudentNoteLesson"] | undefined,
): string {
  return lesson
    ? `${formatDateTime(lesson.starts_at)}〜${formatTime(lesson.ends_at)}`
    : "—";
}

/**
 * 生徒 1 人のメモ（画面 2）。開いたときに読み、本文を書く・直す（保存）・消す（確認つき）。
 * 保存・削除は読んだ（直前に保存した）版を expected_revision で送る。409 は知らせを出して欄の文字を残し、上書きしない。
 * 空白だけで保存するとメモなしになる。変更があるかは `onDirtyChange` で親に知らせる（保存せずに移る確認は親が出す）。
 * 404 は「開けません」と戻るボタンだけ。
 */
export function StudentNote({
  api,
  studentId,
  backLabel,
  onBack,
  onDirtyChange,
}: {
  api: Pick<
    CoachApi,
    "getMyStudentNote" | "saveMyStudentNote" | "deleteMyStudentNote"
  >;
  studentId: string;
  backLabel: string;
  onBack: () => void;
  onDirtyChange: (dirty: boolean) => void;
}) {
  const [state, setState] = useState<State>({ kind: "loading" });
  const [text, setText] = useState("");
  const [result, setResult] = useState<{ ok: boolean; message: string } | null>(
    null,
  );
  const [busy, setBusy] = useState(false);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const sending = useRef(false);

  useEffect(() => {
    let active = true;
    void api.getMyStudentNote(studentId).then((response) => {
      if (!active) return;
      if (response.ok) {
        setText(response.data.note?.body ?? "");
        setState({ kind: "loaded", detail: response.data });
      } else {
        setState({
          kind: "failed",
          message: response.code === "not_found" ? NOT_OPEN : response.message,
        });
      }
    });
    return () => {
      active = false;
    };
  }, [api, studentId]);

  const detail = state.kind === "loaded" ? state.detail : null;
  const note = detail?.note ?? null;
  const dirty = detail !== null && text !== (note?.body ?? "");
  const length = noteLengthOf(text);
  const over = length > STUDENT_NOTE_MAX_LENGTH;

  useEffect(() => {
    onDirtyChange(dirty);
  }, [dirty, onDirtyChange]);
  useEffect(() => () => onDirtyChange(false), [onDirtyChange]);

  function applySaved(next: Detail) {
    setState({ kind: "loaded", detail: next });
    setText(next.note?.body ?? "");
  }

  async function onSave() {
    if (!detail || sending.current || over || !dirty) return;
    sending.current = true;
    setBusy(true);
    setResult(null);
    const response = await api.saveMyStudentNote(studentId, {
      body: text,
      expected_revision: note?.revision ?? null,
    });
    sending.current = false;
    setBusy(false);
    if (response.ok) {
      applySaved(response.data);
      setResult({ ok: true, message: "保存しました" });
    } else {
      setResult({
        ok: false,
        message:
          response.code === "note_revision_conflict"
            ? response.message
            : SAVE_FAILED,
      });
    }
  }

  async function onDelete() {
    if (!note || sending.current) return;
    sending.current = true;
    setBusy(true);
    setResult(null);
    const response = await api.deleteMyStudentNote(studentId, note.revision);
    sending.current = false;
    setBusy(false);
    setConfirmingDelete(false);
    if (response.ok) {
      applySaved(response.data);
      setResult({ ok: true, message: "メモを削除しました" });
    } else {
      setResult({ ok: false, message: response.message });
    }
  }

  return (
    <div className="space-y-4">
      <div>
        <Button variant="secondary" onClick={onBack}>
          {backLabel}
        </Button>
      </div>
      {state.kind === "loading" && (
        <p className="text-sm text-text-muted">メモを読み込んでいます…</p>
      )}
      {state.kind === "failed" && (
        <ResultMessage result={{ ok: false, message: state.message }} />
      )}
      {detail && (
        <div className="space-y-4">
          <h3 className="text-xl font-bold">
            {detail.student_display_name ?? UNKNOWN_NAME}
          </h3>
          <DescriptionList
            label="生徒のメモの補足"
            items={[
              { term: "次のレッスン", value: lessonText(detail.next_lesson) },
              {
                term: "前回のレッスン",
                value: lessonText(detail.previous_lesson),
              },
              {
                term: "メモの更新",
                value: note ? formatDateTime(note.updated_at) : null,
              },
            ]}
          />
          <p className="text-sm">
            このメモは自分だけが見られます。生徒には表示されません。
          </p>
          <TextArea
            label="メモ"
            rows={8}
            helper={`前回のつまずき・次に試すことなど。${STUDENT_NOTE_MAX_LENGTH.toLocaleString("ja-JP")} 字まで`}
            value={text}
            counter={`${length.toLocaleString("en-US")} / ${STUDENT_NOTE_MAX_LENGTH.toLocaleString("en-US")}`}
            error={over ? OVER : undefined}
            onChange={(event) => {
              setText(event.target.value);
              setResult(null);
            }}
          />
          <div className="flex gap-2">
            <Button disabled={busy || !dirty || over} onClick={onSave}>
              保存する
            </Button>
            {note && (
              <Button
                variant="secondary"
                disabled={busy}
                onClick={() => setConfirmingDelete(true)}
              >
                メモを削除する
              </Button>
            )}
          </div>
          <ResultMessage result={result} />
        </div>
      )}
      <ConfirmDialog
        open={confirmingDelete}
        title="メモを削除しますか"
        body={`${detail?.student_display_name ?? "この生徒"}${detail?.student_display_name ? "さん" : ""}のメモを削除します。削除したメモは元に戻せません。`}
        confirmLabel="削除する"
        danger
        busy={busy}
        onConfirm={onDelete}
        onCancel={() => setConfirmingDelete(false)}
      />
    </div>
  );
}
