"use client";

import { type KeyboardEvent, type RefObject, useEffect, useRef, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { Button } from "@/components/ui/Button";
import { Notice } from "@/components/ui/Notice";
import { ResultMessage } from "@/components/ui/ResultMessage";

import { CHAT_BODY_MAX_LENGTH, type InsertTarget, insertReplyPhrase } from "./insertReplyPhrase";

type Phrase = Schemas["CoachReplyPhraseList"]["phrases"][number];

type ListState =
  | { kind: "loading" }
  | { kind: "loaded"; phrases: Phrase[] }
  | { kind: "failed" };

const TOO_LONG_MESSAGE = `入れると ${CHAT_BODY_MAX_LENGTH} 文字を超えるため、入れませんでした。送る文を短くしてから、もう一度選んでください。`;

/**
 * 返信欄のボタンの行に置く「定型文」のボタンと、開いたときの一覧の欄（行の中で全幅に折り返す）。
 * 開くたびに listMyReplyPhrases を呼び、行を押すと入力欄（`fieldRef`）に入れる（送る・保存するのは返信欄の操作）。
 * 入れる規則は insertReplyPhrase。入れたことは見えない live 領域で読み上げ、Esc で閉じて「定型文」にフォーカスを戻す。
 * 開閉は返信欄が持つ（スタンプの欄と排他にするため）。
 */
export function ReplyPhrasePicker({
  api,
  target,
  value,
  onInsert,
  fieldRef,
  open,
  onOpenChange,
  disabled,
}: {
  api: Pick<CoachApi, "listMyReplyPhrases">;
  target: InsertTarget;
  // 入力欄の今の文。
  value: string;
  onInsert: (next: string) => void;
  fieldRef: RefObject<HTMLTextAreaElement | null>;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  disabled?: boolean;
}) {
  const [list, setList] = useState<ListState>({ kind: "loading" });
  const [tooLong, setTooLong] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  const toggleRef = useRef<HTMLButtonElement>(null);
  // 開き直したあとに前の読み込みの結果が来ても、新しいほうだけを使う。
  const requestId = useRef(0);
  const announceTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // 部品が外れたときに、読み上げの予約を片付ける。
  useEffect(
    () => () => {
      if (announceTimer.current) clearTimeout(announceTimer.current);
    },
    [],
  );

  function announce(text: string) {
    if (announceTimer.current) clearTimeout(announceTimer.current);
    // 同じ文を続けて入れても中身が変わったものとして読まれるよう、一度空にしてから次のタスクで入れる。
    setAnnouncement("");
    announceTimer.current = setTimeout(() => {
      announceTimer.current = null;
      setAnnouncement(text);
    }, 0);
  }

  async function load() {
    const id = ++requestId.current;
    setList({ kind: "loading" });
    const response = await api.listMyReplyPhrases();
    if (id !== requestId.current) return;
    setList(response.ok ? { kind: "loaded", phrases: response.data.phrases } : { kind: "failed" });
  }

  function onToggle() {
    setTooLong(false);
    if (announceTimer.current) clearTimeout(announceTimer.current);
    setAnnouncement("");
    if (open) {
      requestId.current++;
      onOpenChange(false);
      return;
    }
    onOpenChange(true);
    void load();
  }

  function onPick(phrase: Phrase) {
    const result = insertReplyPhrase(value, phrase.body, target);
    if (!result.ok) {
      setTooLong(true);
      return;
    }
    onInsert(result.value);
    onOpenChange(false);
    announce(`「${phrase.title}」を入れました。`);
    fieldRef.current?.focus();
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !open) return;
    event.preventDefault();
    requestId.current++;
    setTooLong(false);
    onOpenChange(false);
    toggleRef.current?.focus();
  }

  return (
    <>
      <Button
        ref={toggleRef}
        variant="secondary"
        disabled={disabled}
        aria-expanded={open}
        onClick={onToggle}
        onKeyDown={onKeyDown}
      >
        定型文
      </Button>
      {/* 読み上げ用の live 領域は、部品がある間ずっと空のまま置き、入れたときに中身だけを差し替える
          （文と一緒に新しく足すと、スクリーンリーダーが読まないことがある）。欄の開閉の外に置く。 */}
      <span role="status" aria-live="polite" className="sr-only">
        {announcement}
      </span>
      {open && (
        <fieldset className="w-full space-y-2 rounded-md border p-2" onKeyDown={onKeyDown}>
          <legend className="px-1 text-sm">入れる定型文を選んでください</legend>
          {list.kind === "loading" && <p className="text-sm text-text-muted">定型文を読み込んでいます…</p>}
          {list.kind === "failed" && (
            <ResultMessage
              result={{ ok: false, message: "定型文を読み込めませんでした。もう一度「定型文」を押してください。" }}
            />
          )}
          {list.kind === "loaded" && list.phrases.length === 0 && (
            <p className="text-sm">まだ定型文はありません。</p>
          )}
          {list.kind === "loaded" && list.phrases.length > 0 && (
            <ul className="max-h-60 space-y-2 overflow-y-auto">
              {list.phrases.map((phrase) => (
                <li key={phrase.phrase_id}>
                  <button
                    type="button"
                    disabled={disabled}
                    aria-label={`定型文「${phrase.title}」を入れる`}
                    onClick={() => onPick(phrase)}
                    className="block min-h-14 w-full rounded-md border px-3 py-2 text-left text-sm disabled:opacity-50"
                  >
                    <span aria-hidden="true" className="block font-semibold">
                      {phrase.title}
                    </span>
                    <span aria-hidden="true" className="line-clamp-2 whitespace-pre-wrap text-text-muted">
                      {phrase.body}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          {tooLong && <Notice status="danger" message={TOO_LONG_MESSAGE} />}
          <a
            href="/coach?tab=phrases"
            target="_blank"
            rel="noopener"
            className="inline-flex min-h-12 items-center text-primary underline decoration-2 underline-offset-4"
          >
            定型文を管理する
          </a>
        </fieldset>
      )}
    </>
  );
}
