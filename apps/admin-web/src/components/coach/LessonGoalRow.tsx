"use client";

import { useLayoutEffect, useRef, useState } from "react";

import { Button } from "@/components/ui/Button";

/**
 * 「通話への参加」の予約の行の直後に置く「やりたいこと」の段（設計 S3）。全部の列にまたがる。
 * 上の線は引かず、予約の行と 1 組に見せる。中身は sticky left:0 で、幅を表の包みの見えている幅に合わせる
 * （phone 幅で表を横に動かしても、段は左に留まって折り返す）。
 * 「全文を読む」は、たたんだ（2 行）本文が実際にはみ出しているときだけ出す。幅が変わったら測り直す。
 */
export function LessonGoalRow({
  body,
  columns,
  visibleWidth,
  highlighted,
}: {
  /** 生徒が書いた「やりたいこと」。無ければ未記入 */
  body: string | undefined;
  /** 表の列の数（全部の列にまたがる） */
  columns: number;
  /** 表の包みの見えている幅（px）。測れないとき（未測定）は null */
  visibleWidth: number | null;
  /** お知らせから来た行（予約の行と同じ淡い面にする） */
  highlighted: boolean;
}) {
  const [expanded, setExpanded] = useState(false);
  const [overflows, setOverflows] = useState(false);
  const bodyRef = useRef<HTMLParagraphElement>(null);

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
  }, [body, expanded, visibleWidth]);

  return (
    <tr className={highlighted ? "bg-surface" : undefined}>
      <td colSpan={columns} className="pb-1">
        <div
          className="sticky left-0 flex flex-wrap items-baseline gap-x-2 text-sm"
          style={visibleWidth == null ? undefined : { width: visibleWidth }}
        >
          <span className="font-bold">やりたいこと: </span>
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
            </>
          ) : (
            <span className="text-text-muted">—</span>
          )}
        </div>
      </td>
    </tr>
  );
}
