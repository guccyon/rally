import type { ReactNode } from "react";

import { Button } from "./Button";
import { StatusTag } from "./StatusTag";
import type { Status } from "./status";

// 日ごとの確認の行（specs/design/components.yaml の admin_schedule_preview_row）。
// 1 行 = 1 回分（日時・状態・外す／戻す）。phone 幅（600px 未満）は 2 段（日時／状態と操作）、600px 以上は 1 行に 3 列で並べる。
// 横に動かす包みも固定幅も持たない（長い状態の文言・理由は折り返す）。

const ROW_GRID =
  "grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-4 gap-y-1 min-[600px]:grid-cols-[minmax(0,1fr)_minmax(0,2fr)_6rem]";

/** 行の操作（外す・戻す）。見た目の字は label、読み上げの名前は accessibleLabel（日付を含める）。null なら操作はなく「—」を出す。 */
export type SchedulePreviewAction = { label: string; accessibleLabel: string; onClick: () => void };

/** 行を並べる包み。600px 以上は列の見出し（読み上げには出さない。行の文が自分で読める）を付ける。 */
export function SchedulePreviewRows({ columns, children }: { columns: string[]; children: ReactNode }) {
  return (
    <div>
      <div
        aria-hidden="true"
        className="hidden gap-x-4 border-t border-border pt-2 text-sm font-bold text-text-muted min-[600px]:grid min-[600px]:grid-cols-[minmax(0,1fr)_minmax(0,2fr)_6rem]"
      >
        {columns.map((column) => (
          <span key={column}>{column}</span>
        ))}
      </div>
      <ul className="m-0 list-none p-0">{children}</ul>
    </div>
  );
}

/** 日ごとの確認の 1 行。action を渡さなければ操作の列は出さない（結果の段）。 */
export function SchedulePreviewRow({
  when,
  status,
  reason,
  action,
}: {
  /** 「10/28（水）10:00〜11:00」 */
  when: string;
  status: { label: string; status: Status };
  /** 公開できなかった理由（折り返して出す） */
  reason?: string;
  action?: SchedulePreviewAction | null;
}) {
  return (
    <li className={`${ROW_GRID} border-t border-border py-2 last:border-b`}>
      <span className="col-span-full font-bold tabular-nums min-[600px]:col-span-1">{when}</span>
      <div className="min-w-0 [&_span]:whitespace-normal">
        <StatusTag label={status.label} status={status.status} />
      </div>
      {action === undefined ? null : action === null ? (
        <span className="justify-self-end text-text-muted">—</span>
      ) : (
        <Button
          variant="text"
          className="justify-self-end"
          aria-label={action.accessibleLabel}
          onClick={action.onClick}
        >
          {action.label}
        </Button>
      )}
      {reason && <p className="col-span-full text-sm text-text-muted">{reason}</p>}
    </li>
  );
}
