"use client";

import { useRef, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { Button } from "@/components/ui/Button";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { ResultMessage } from "@/components/ui/ResultMessage";
import { TextArea, TextField } from "@/components/ui/TextField";

import {
  phraseLengthOf,
  REPLY_PHRASE_BODY_MAX_LENGTH,
  replyPhraseErrors,
} from "./replyPhraseLimit";

const CONFLICT = "別の画面で先に直されています。一覧へ戻って、もう一度開いてください。";
const SAVE_FAILED = "保存できませんでした。もう一度「保存する」を押してください。";
const DELETE_FAILED = "消せませんでした。もう一度「消す」を押してください。";

type Failure = { code?: string };

/** 版の食い違い（409）と、もう無い（404）。どちらも上書きせず、一覧へ戻って開き直してもらう。 */
function isStale(response: Failure): boolean {
  return response.code === "reply_phrase_revision_conflict" || response.code === "not_found";
}

/**
 * 定型文の追加・直す（画面 S2）。直すときは一覧の行のデータ（題・本文・版）で開く（1 件を読む操作は無い）。
 * 保存・消すは開いた版を expected_revision で送る。409・404 は文言を出して欄の値を残し、上書きしない。
 * 31 件目（reply_phrase_limit_reached）も欄の値を残す。「やめる」は確認なしで一覧へ戻る。
 */
export function ReplyPhraseForm({
  api,
  phrase,
  maxPhrases,
  onDone,
  onCancel,
}: {
  api: Pick<CoachApi, "createMyReplyPhrase" | "updateMyReplyPhrase" | "deleteMyReplyPhrase">;
  phrase?: Schemas["CoachReplyPhrase"];
  maxPhrases: number;
  onDone: (message: string) => void;
  onCancel: () => void;
}) {
  const [title, setTitle] = useState(phrase?.title ?? "");
  const [body, setBody] = useState(phrase?.body ?? "");
  const [touched, setTouched] = useState({ title: false, body: false });
  const [result, setResult] = useState<{ ok: boolean; message: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const sending = useRef(false);

  const errors = replyPhraseErrors(title, body);
  // 空の誤りは欄を離れたあと・送るときに出す。上限超えは入力中から出す
  const shown = {
    title: touched.title || phraseLengthOf(title) > 0 ? errors.title : undefined,
    body: touched.body || phraseLengthOf(body) > 0 ? errors.body : undefined,
  };
  const left = Math.max(0, REPLY_PHRASE_BODY_MAX_LENGTH - phraseLengthOf(body));

  async function onSave() {
    if (sending.current) return;
    setTouched({ title: true, body: true });
    if (errors.title || errors.body) return;
    sending.current = true;
    setBusy(true);
    setResult(null);
    const response = phrase
      ? await api.updateMyReplyPhrase(phrase.phrase_id, { title, body, expected_revision: phrase.revision })
      : await api.createMyReplyPhrase({ title, body });
    sending.current = false;
    setBusy(false);
    if (response.ok) {
      onDone("定型文を保存しました。");
      return;
    }
    let message = SAVE_FAILED;
    if (phrase && isStale(response)) message = CONFLICT;
    else if (!phrase && response.code === "reply_phrase_limit_reached")
      message = `定型文は ${maxPhrases} 件までです。使わない定型文を消してから追加してください。`;
    setResult({ ok: false, message });
  }

  async function onDelete() {
    if (!phrase || sending.current) return;
    sending.current = true;
    setBusy(true);
    setResult(null);
    const response = await api.deleteMyReplyPhrase(phrase.phrase_id, phrase.revision);
    sending.current = false;
    setBusy(false);
    setConfirmingDelete(false);
    if (response.ok) onDone("定型文を消しました。");
    else setResult({ ok: false, message: isStale(response) ? CONFLICT : DELETE_FAILED });
  }

  return (
    <div className="space-y-4">
      <h3 className="text-xl font-bold">{phrase ? "定型文を直す" : "定型文を追加する"}</h3>
      <TextField
        label="題"
        helper="一覧で探すときの名前です（例: 持ち物）"
        value={title}
        readOnly={busy}
        error={shown.title}
        onChange={(event) => {
          setTitle(event.target.value);
          setResult(null);
        }}
        onBlur={() => setTouched((current) => ({ ...current, title: true }))}
      />
      <TextArea
        label="本文"
        rows={4}
        helper={`あと ${left} 文字`}
        value={body}
        readOnly={busy}
        error={shown.body}
        onChange={(event) => {
          setBody(event.target.value);
          setResult(null);
        }}
        onBlur={() => setTouched((current) => ({ ...current, body: true }))}
      />
      <div className="flex flex-wrap gap-2">
        <Button loading={busy} onClick={onSave}>
          保存する
        </Button>
        <Button variant="secondary" disabled={busy} onClick={onCancel}>
          やめる
        </Button>
        {phrase && (
          <Button variant="danger" disabled={busy} onClick={() => setConfirmingDelete(true)}>
            消す
          </Button>
        )}
      </div>
      <ResultMessage result={result} />
      <ConfirmDialog
        open={confirmingDelete}
        title="定型文を消す"
        body={`「${phrase?.title ?? ""}」を消します。消すと元に戻せません。返信にすでに入れた文は変わりません。`}
        confirmLabel="消す"
        danger
        busy={busy}
        onConfirm={onDelete}
        onCancel={() => setConfirmingDelete(false)}
      />
    </div>
  );
}
