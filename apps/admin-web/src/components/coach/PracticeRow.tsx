"use client";

import { useEffect, useLayoutEffect, useRef, useState } from "react";

import type { Schemas } from "@/api/client";
import { Button } from "@/components/ui/Button";
import { ResultMessage } from "@/components/ui/ResultMessage";
import { StatusTag } from "@/components/ui/StatusTag";
import { formatMonthDay } from "@/components/labels";

import { PracticeForm } from "./PracticeForm";

type Practice = Schemas["BookingPractice"];

/** 段に出すもの。書ける行はその予約の練習、開始前の行は前回の練習（読むだけ） */
export type PracticeRowContent =
  | { kind: "own"; practice: Practice | undefined }
  | { kind: "previous"; previous: Schemas["PreviousBookingPractice"] };

/**
 * 「通話への参加」の予約の行の「やりたいこと」の段の、さらに直後に置く「次までの練習」の段（設計 S1）。全部の列にまたがる。
 * 並べ方は LessonGoalRow と同じ（上の線は引かない・中身は sticky left:0 で、幅は表の包みの見えている幅。入力を開いたときも同じ）。
 * 書ける行（own）は本文か「—」・やったかのタグ・「練習を残す／練習を直す」。押すと同じ段の中で PracticeForm（S2）が開く。
 * 開始前の行（previous）は前回の練習と「（10/28（水）のレッスンから）」・タグだけを出し、操作は出さない。
 * 本文は 2 行でたたみ、はみ出しているときだけ「全文を読む」を出す。
 * 入力を閉じたら（やめる・残せた）「練習を残す／練習を直す」に焦点を戻す。
 */
export function PracticeRow({
  content,
  columns,
  visibleWidth,
  highlighted,
  formLabel,
  editing,
  result,
  onOpen,
  onClose,
  onSave,
}: {
  content: PracticeRowContent;
  /** 表の列の数（全部の列にまたがる） */
  columns: number;
  /** 表の包みの見えている幅（px）。測れないとき（未測定）は null */
  visibleWidth: number | null;
  /** お知らせから来た行（予約の行と同じ淡い面にする） */
  highlighted: boolean;
  /** 入力の見えるラベル */
  formLabel: string;
  /** この段で入力を開いているか（開ける入力は画面に 1 つ。どれを開くかは呼んだ側が持つ） */
  editing: boolean;
  /** 残した・直したあとの 1 行（「練習を残しました」） */
  result: string | null;
  onOpen: () => void;
  onClose: () => void;
  /** 「残す」。成功なら true */
  onSave: (body: string) => Promise<boolean>;
}) {
  const [expanded, setExpanded] = useState(false);
  const [overflows, setOverflows] = useState(false);
  const bodyRef = useRef<HTMLParagraphElement>(null);
  const actionRef = useRef<HTMLButtonElement>(null);
  /** この段の入力を、この段の操作（やめる・残せた）で閉じたか。別の行で開いて閉じたときは焦点を奪わない */
  const returnFocus = useRef(false);

  const practice = content.kind === "own" ? content.practice : content.previous.practice;
  const body = practice?.body;

  // たたんだ状態のときだけ測る（広げている間は、たたんだときの結果を残す）
  useLayoutEffect(() => {
    const el = bodyRef.current;
    if (!el || expanded) return;
    const measure = () => setOverflows(el.scrollHeight > el.clientHeight);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [body, expanded, visibleWidth, editing]);

  useEffect(() => {
    if (editing || !returnFocus.current) return;
    returnFocus.current = false;
    const active = document.activeElement;
    if (active === null || active === document.body) actionRef.current?.focus();
  }, [editing]);

  async function save(text: string): Promise<boolean> {
    // 残せたら呼んだ側が入力を閉じる。閉じたあとの描き直しより先に印を付けておく
    returnFocus.current = true;
    const ok = await onSave(text);
    if (!ok) returnFocus.current = false;
    return ok;
  }

  function cancel() {
    returnFocus.current = true;
    onClose();
  }

  return (
    // 行の名前は段の呼び名にする（入力のラベルの生徒名で、予約の行と同じ名前の行にならないように）
    <tr aria-label="次までの練習" className={highlighted ? "bg-surface" : undefined}>
      <td colSpan={columns} className="pb-1">
        <div
          className={editing ? "sticky left-0 text-sm" : "sticky left-0 flex flex-wrap items-baseline gap-x-2 text-sm"}
          style={visibleWidth == null ? undefined : { width: visibleWidth }}
        >
          {editing && content.kind === "own" ? (
            <PracticeForm label={formLabel} initialBody={body ?? ""} onSave={save} onCancel={cancel} />
          ) : (
            <>
              <span className="font-bold">次までの練習: </span>
              {body ? (
                <>
                  <p
                    ref={bodyRef}
                    className={`min-w-0 flex-1 basis-64 break-words [overflow-wrap:anywhere] ${
                      expanded ? "whitespace-pre-wrap" : "line-clamp-2"
                    }`}
                  >
                    {body}
                  </p>
                  {content.kind === "previous" && (
                    <span className="text-text-muted">（{formatMonthDay(content.previous.starts_at)}のレッスンから）</span>
                  )}
                  {expanded ? (
                    <Button variant="text" onClick={() => setExpanded(false)}>
                      たたむ
                    </Button>
                  ) : (
                    overflows && (
                      <Button variant="text" onClick={() => setExpanded(true)}>
                        全文を読む
                      </Button>
                    )
                  )}
                  {practice?.done_at ? (
                    <StatusTag label={`やった ${formatMonthDay(practice.done_at)}`} status="success" />
                  ) : (
                    <StatusTag label="まだ" status="info" />
                  )}
                </>
              ) : (
                <span className="text-text-muted">—</span>
              )}
              {content.kind === "own" && (
                <Button ref={actionRef} variant="secondary" onClick={onOpen}>
                  {body ? "練習を直す" : "練習を残す"}
                </Button>
              )}
              {result && (
                <div className="basis-full">
                  <ResultMessage result={{ ok: true, message: result }} />
                </div>
              )}
            </>
          )}
        </div>
      </td>
    </tr>
  );
}
