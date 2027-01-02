import type { Schemas } from "@/api/client";
import { StatusTag } from "@/components/ui/StatusTag";

type Lateness = NonNullable<Schemas["CoachBooking"]["lateness"]>;

/** 知らせた時刻を端末の時刻の HH:mm（24 時間・分 2 桁）で出す */
function formatNotifiedAt(value: string): string {
  return new Date(value).toLocaleTimeString("ja-JP", { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

/**
 * 「通話への参加」の予約の行の直下に置く「遅れの知らせ」の段（設計 S2）。全部の列にまたがる読むだけの 1 行。
 * 並べ方は PracticeRow・LessonGoalRow と同じ（上の線は引かない・中身は sticky left:0 で、幅は表の包みの見えている幅。狭いと折り返す）。
 */
export function LatenessRow({
  lateness,
  columns,
  visibleWidth,
  highlighted,
}: {
  lateness: Lateness;
  /** 表の列の数（全部の列にまたがる） */
  columns: number;
  /** 表の包みの見えている幅（px）。測れないとき（未測定）は null */
  visibleWidth: number | null;
  /** お知らせから来た行（予約の行と同じ淡い面にする） */
  highlighted: boolean;
}) {
  return (
    <tr aria-label="遅れの知らせ" className={highlighted ? "bg-surface" : undefined}>
      <td colSpan={columns} className="pb-1">
        <div
          className="sticky left-0 flex flex-wrap items-baseline gap-x-2 text-sm"
          style={visibleWidth == null ? undefined : { width: visibleWidth }}
        >
          <span className="font-bold">遅れの知らせ: </span>
          <StatusTag label="遅れます" status="warning" />
          <span>{lateness.minutes} 分ほど遅れます</span>
          <span className="text-text-muted">（{formatNotifiedAt(lateness.notified_at)} に知らせがありました）</span>
        </div>
      </td>
    </tr>
  );
}
