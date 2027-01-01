"use client";

import { useEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/Button";
import { ResultMessage } from "@/components/ui/ResultMessage";
import { TextArea } from "@/components/ui/TextField";

import { PRACTICE_MAX_LENGTH, practiceLengthOf } from "./practiceLimit";

const SAVE_FAILED = "練習を残せませんでした。もう一度「残す」を押してください。";

/**
 * 「次までの練習」の段の中で開く、練習を残す・直す入力（設計 S2）。段のラベルの行の代わりに開く。
 * 空（空白と改行だけ）と 300 文字超は「残す」を押せない。超えても入力は止めず切り捨てない。
 * 送信中は「残す」も「やめる」も押せず、欄は読むだけ（保存は途中で取り消せない）。失敗しても入れた文は残す。
 * 開いたら欄に焦点を移す（閉じたあとの焦点は段の「練習を残す／練習を直す」が受け持つ）。
 */
export function PracticeForm({
  label,
  initialBody,
  onSave,
  onCancel,
}: {
  /** 見えるラベル（「次までの練習（山田 花子さん・10/28（水））」） */
  label: string;
  /** 直すときは今の本文。残すときは空 */
  initialBody: string;
  /** 「残す」。成功なら true（入力は呼んだ側が閉じる）、失敗なら false */
  onSave: (body: string) => Promise<boolean>;
  /** 「やめる」。書きかけは捨てる */
  onCancel: () => void;
}) {
  const [text, setText] = useState(initialBody);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const sending = useRef(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    wrapRef.current?.querySelector("textarea")?.focus();
  }, []);

  const length = practiceLengthOf(text);
  const over = length > PRACTICE_MAX_LENGTH;
  const empty = text.trim() === "";

  async function onSubmit() {
    if (sending.current || over || empty) return;
    sending.current = true;
    setBusy(true);
    setFailed(false);
    const ok = await onSave(text);
    sending.current = false;
    setBusy(false);
    if (!ok) setFailed(true);
  }

  return (
    <div ref={wrapRef} className="flex w-full max-w-[768px] flex-col gap-2">
      <TextArea
        label={label}
        rows={4}
        // 初めは 4 行の高さ（rows と同じ）。入力に合わせて伸びる（field-sizing の無いブラウザーは rows の高さのまま）
        className="min-h-28 field-sizing-content"
        helper={`生徒は自分の予約で読めます。${PRACTICE_MAX_LENGTH} 文字まで`}
        counter={`${length} / ${PRACTICE_MAX_LENGTH}`}
        counterInvalid={over}
        error={over ? `${PRACTICE_MAX_LENGTH} 文字を超えています。あと ${length - PRACTICE_MAX_LENGTH} 文字減らすと残せます。` : undefined}
        value={text}
        readOnly={busy}
        onChange={(event) => {
          setText(event.target.value);
          setFailed(false);
        }}
      />
      <div className="flex flex-wrap items-center gap-2">
        <Button loading={busy} disabled={over || empty} onClick={onSubmit}>
          残す
        </Button>
        <Button variant="text" disabled={busy} onClick={onCancel}>
          やめる
        </Button>
      </div>
      <ResultMessage result={failed ? { ok: false, message: SAVE_FAILED } : null} />
    </div>
  );
}
