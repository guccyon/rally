"use client";

import { useEffect, useRef, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { SPORT_LABELS } from "@/components/labels";
import { Button } from "@/components/ui/Button";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { DateField } from "@/components/ui/DateField";
import { EmptyState } from "@/components/ui/EmptyState";
import { SectionLoading } from "@/components/ui/Loading";
import { Notice } from "@/components/ui/Notice";
import { Section } from "@/components/ui/Section";
import { Select } from "@/components/ui/Select";
import {
  SchedulePreviewRow,
  SchedulePreviewRows,
  type SchedulePreviewAction,
} from "@/components/ui/SchedulePreviewRow";
import { TextField } from "@/components/ui/TextField";
import type { Status } from "@/components/ui/status";

import { selectableMenus } from "./slotLessonMenu";
import {
  MAX_WEEKS,
  MIN_WEEKS,
  firstOccurrenceDay,
  jstDateTime,
  jstDayLabel,
  jstIso,
  jstTimeLabel,
  jstWeekdayChar,
  selectableWeeks,
  weekdayChar,
} from "./weeklySlotSeries";

type Occurrence = Schemas["WeeklySlotOccurrence"];
type Outcome = Schemas["WeeklySlotOutcome"];
type Conditions = Schemas["WeeklySlotSeriesConditions"];
type Result = Schemas["WeeklySlotPublicationResult"];

const SPORTS = Object.keys(SPORT_LABELS) as Schemas["Sport"][];
const CAPACITIES = [1, 2, 3, 4, 5, 6] as const;
/** 曜日の選択肢（月〜日。値は 0=日〜6=土）。 */
const WEEKDAYS = [1, 2, 3, 4, 5, 6, 0] as const;
const ALL_WEEKS = Array.from({ length: MAX_WEEKS - MIN_WEEKS + 1 }, (_, i) => MIN_WEEKS + i);
const MINUTE_MS = 60 * 1000;

const CHECK_FAILED = "内容を確かめられませんでした。通信を確かめて、もう一度お試しください。";
const PUBLISH_FAILED = "スロットを公開できませんでした。通信を確かめて、もう一度公開してください。";
const NOTHING_TO_PUBLISH = "公開できる週がありません。条件を変えてください。";
const ONE_BY_ONE_HINT = "ほかの時間を選んで 1 件ずつ公開できます。";

function capacityLabel(capacity: number): string {
  return capacity === 1 ? "1 人（マンツーマン）" : `${capacity} 人`;
}

/** 確かめる段の行の状態（プレビューの outcome と 1 対 1）。 */
const PREVIEW_STATUS: Record<Outcome, { label: string; status: Status }> = {
  publishable: { label: "公開できます", status: "info" },
  overlaps: { label: "すでに枠があります（重なるため公開されません）", status: "danger" },
  starts_in_the_past: { label: "過去の日時です（公開されません）", status: "danger" },
  starts_too_far_ahead: { label: "1 年より先の日時です（公開されません）", status: "danger" },
  published: { label: "公開しました", status: "success" },
  excluded: { label: "公開しない", status: "neutral" },
};

/** 結果の段の、公開できなかった行の理由（行の下）と、知らせの文の言い方。 */
const FAILURE: Partial<Record<Outcome, { reason: string; phrase: string }>> = {
  overlaps: {
    reason: "別のスロットと重なり、公開されませんでした。確かめたあとに別の枠が入った可能性があります。",
    phrase: "別のスロットと重なり",
  },
  starts_in_the_past: { reason: "過去の日時のため、公開されませんでした。", phrase: "過去の日時のため" },
  starts_too_far_ahead: { reason: "1 年より先の日時のため、公開されませんでした。", phrase: "1 年より先の日時のため" },
};

function whenOf(occurrence: Occurrence): string {
  return `${jstDayLabel(occurrence.starts_at)}${jstTimeLabel(occurrence.starts_at)}〜${jstTimeLabel(occurrence.ends_at)}`;
}

/** 確かめた結果。request は送った条件（公開の依頼にもこれを使う）。 */
type Checked = { occurrences: Occurrence[]; request: Conditions };

type CheckState =
  | { kind: "none" }
  | { kind: "loading" }
  | { kind: "failed" }
  | ({ kind: "ready" } & Checked);

/** 公開した結果。expected は公開の対象にした（公開できる・外していない）回の開始（ms）。 */
type Done = { data: Result; request: Conditions; expected: number[] };

type Banner = { status: Status; message: string } | null;

/** 公開の結果の知らせ（設計書 t-633 §3 の表の 200 の 3 行）。 */
function resultBanner(done: Done): Banner {
  const { data, expected } = done;
  const count = data.published_count;
  if (count >= expected.length) return { status: "success", message: `${count} 件のスロットを公開しました。` };
  const failed = data.occurrences.filter(
    (occurrence) =>
      expected.includes(Date.parse(occurrence.starts_at)) && occurrence.outcome !== "published",
  );
  if (count === 0) {
    const allOverlaps = failed.every((occurrence) => occurrence.outcome === "overlaps");
    return {
      status: "danger",
      message: `公開できたスロットはありませんでした。${
        allOverlaps ? "どの週も別のスロットと重なっていました。" : "どの週も、別のスロットと重なっているか公開できない日時です。"
      }`,
    };
  }
  // 理由ごとに日をまとめる（「10/28（水）は別のスロットと重なり公開できませんでした。」）
  const byPhrase = new Map<string, string[]>();
  for (const occurrence of failed) {
    const phrase = FAILURE[occurrence.outcome]?.phrase ?? "";
    byPhrase.set(phrase, [...(byPhrase.get(phrase) ?? []), jstDayLabel(occurrence.starts_at)]);
  }
  const sentences = [...byPhrase].map(([phrase, days]) => `${days.join("、")}は${phrase}公開できませんでした。`);
  return {
    status: "danger",
    message: `${expected.length} 件のうち ${count} 件を公開しました。${sentences.join("")}`,
  };
}

/**
 * コーチの「毎週まとめて公開する」画面（ADR 0021。`/coach?tab=slots&view=bulk`）。
 * 条件 → 内容を確かめる（previewWeeklySlots）→ 外す・戻す → 確認のダイアログ → 公開（publishWeeklySlots）→ 結果、の順で 1 画面を下へ進む。
 * 日時は日本時間（+09:00）で作り、ブラウザの時間帯に頼らない。確かめた一覧に出ない回・外した回は公開しない
 * （外した週は開始の瞬間で指すので、条件を変えて確かめ直しても同じ開始の回は外したまま残る）。
 * 条件を変えたら確かめた一覧は消す。判定（重なり・過去・遠すぎ）はサーバーが 1 か所でするので、画面は重ねて判定しない。
 */
export function BulkPublishSlots({
  api,
  onBack,
}: {
  api: Pick<CoachApi, "listMyLessonMenus" | "previewWeeklySlots" | "publishWeeklySlots">;
  onBack: () => void;
}) {
  const [sport, setSport] = useState<Schemas["Sport"]>("tennis");
  const [lessonMenuId, setLessonMenuId] = useState("");
  const [weekday, setWeekday] = useState("");
  const [start, setStart] = useState("");
  const [end, setEnd] = useState("");
  const [capacity, setCapacity] = useState<number>(1);
  const [firstDay, setFirstDay] = useState("");
  const [weeks, setWeeks] = useState(4);
  const [menus, setMenus] = useState<
    { kind: "loading" } | { kind: "loaded"; menus: Schemas["LessonMenu"][] } | { kind: "failed" }
  >({ kind: "loading" });

  // 366 日先の線の基準。開いたときと、条件を変えるたびに取り直す（描画の中では時計を読まない）。
  const [now, setNow] = useState(() => Date.now());
  const [check, setCheck] = useState<CheckState>({ kind: "none" });
  /** 外した週（開始の瞬間 ms）。条件を変えても残す。 */
  const [excluded, setExcluded] = useState<ReadonlySet<number>>(new Set());
  const [done, setDone] = useState<Done | null>(null);
  const [banner, setBanner] = useState<Banner>(null);
  const [confirming, setConfirming] = useState(false);
  const [sending, setSending] = useState(false);
  const sendingRef = useRef(false);
  /** 条件を変えたあとに遅れて返った確かめの結果を捨てるための番号。 */
  const latestCheck = useRef(0);
  /** 「内容を確かめる」を押した回数。増えるたびに、欄「内容の確認」へフォーカスとスクロールを 1 回だけ移す。 */
  const [checkRequest, setCheckRequest] = useState(0);
  /** 欄「内容の確認」（読み込み中・失敗・一覧のどれでも同じ包みが残る）。 */
  const checkAreaRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (checkRequest === 0) return;
    checkAreaRef.current?.focus();
    checkAreaRef.current?.scrollIntoView?.({ block: "start" });
  }, [checkRequest]);

  useEffect(() => {
    let active = true;
    void api.listMyLessonMenus().then((response) => {
      if (!active) return;
      setMenus(response.ok ? { kind: "loaded", menus: response.data.lesson_menus } : { kind: "failed" });
    });
    return () => {
      active = false;
    };
  }, [api]);

  /** 条件を変えたとき: 確かめた一覧と結果を消し、確かめ直させる（古い一覧のまま公開させない）。 */
  function change<T>(setter: (value: T) => void) {
    return (value: T) => {
      latestCheck.current += 1;
      setNow(Date.now());
      setCheck({ kind: "none" });
      setDone(null);
      setBanner(null);
      setter(value);
    };
  }

  const options = menus.kind === "loaded" ? selectableMenus(menus.menus, sport) : [];
  const menu = options.find((item) => item.lesson_menu_id === lessonMenuId);

  const weekdayNumber = weekday === "" ? null : Number(weekday);
  const firstDayResolved = weekdayNumber !== null && firstDay !== "" ? firstOccurrenceDay(firstDay, weekdayNumber) : "";
  const startOk = /^\d{2}:\d{2}$/.test(start);
  const firstStartsAt = firstDayResolved !== "" && startOk ? jstDateTime(firstDayResolved, start) : "";
  const endOk = /^\d{2}:\d{2}$/.test(end) && end > start;
  const firstEndsAt = !firstStartsAt
    ? ""
    : menu
      ? jstIso(Date.parse(firstStartsAt) + menu.duration_minutes * MINUTE_MS)
      : endOk
        ? jstDateTime(firstDayResolved, end)
        : "";
  const weekChoices = firstStartsAt ? selectableWeeks(firstStartsAt, now) : ALL_WEEKS;
  const weeksValue = weekChoices.includes(weeks) ? weeks : (weekChoices[weekChoices.length - 1] ?? weeks);

  const notReady =
    weekdayNumber === null
      ? "曜日を選んでください。"
      : !startOk
        ? "開始時刻を 10:00 の形で入力してください。"
        : !menu && !endOk
          ? "終了時刻を、開始より後の時刻で入力してください。"
          : firstDay === ""
            ? "最初の日を選んでください。"
            : weekChoices.length === 0
              ? "最初の日が先すぎます。今から 366 日以内の日を選んでください。"
              : null;
  const conditions: Conditions | null =
    notReady === null && firstStartsAt && firstEndsAt
      ? {
          sport,
          first_starts_at: firstStartsAt,
          first_ends_at: firstEndsAt,
          weeks: weeksValue,
          capacity,
          ...(menu ? { lesson_menu_id: menu.lesson_menu_id } : {}),
        }
      : null;

  async function runCheck() {
    if (!conditions) return;
    const request = ++latestCheck.current;
    setCheck({ kind: "loading" });
    setCheckRequest((count) => count + 1);
    setDone(null);
    setBanner(null);
    // プレビューの本文は条件だけ（外した週は載せない。外すのは画面の中）。
    const response = await api.previewWeeklySlots(conditions);
    if (request !== latestCheck.current) return;
    setCheck(
      response.ok
        ? { kind: "ready", occurrences: response.data.occurrences, request: conditions }
        : { kind: "failed" },
    );
  }

  const ready = check.kind === "ready" ? check : null;
  const isExcluded = (occurrence: Occurrence) => excluded.has(Date.parse(occurrence.starts_at));
  const included = ready
    ? ready.occurrences.filter((occurrence) => occurrence.outcome === "publishable" && !isExcluded(occurrence))
    : [];

  function toggle(occurrence: Occurrence) {
    const key = Date.parse(occurrence.starts_at);
    const next = new Set(excluded);
    if (!next.delete(key)) next.add(key);
    setExcluded(next);
  }

  async function publish() {
    if (!ready || included.length === 0 || sendingRef.current) return;
    sendingRef.current = true;
    setSending(true);
    const excludedStarts = ready.occurrences
      .filter((occurrence) => occurrence.outcome === "publishable" && isExcluded(occurrence))
      .map((occurrence) => occurrence.starts_at);
    const response = await api.publishWeeklySlots({
      ...ready.request,
      ...(excludedStarts.length > 0 ? { excluded_starts_at: excludedStarts } : {}),
    });
    sendingRef.current = false;
    setSending(false);
    setConfirming(false);
    if (response.ok) {
      const next: Done = {
        data: response.data,
        request: ready.request,
        expected: included.map((occurrence) => Date.parse(occurrence.starts_at)),
      };
      setDone(next);
      setBanner(resultBanner(next));
    } else if (response.code === "validation_failed") {
      // 外した残りが 0 件の 422 は、全部外すと公開を押せないので画面からは起きない（すり抜けたとき）。
      setBanner({
        status: "danger",
        message:
          excludedStarts.length === ready.request.weeks
            ? "スロットを公開できませんでした。公開する週がありません。外した週を戻してください。"
            : `スロットを公開できませんでした。${response.message}`,
      });
    } else {
      setBanner({ status: "danger", message: PUBLISH_FAILED });
    }
  }

  const summaryOf = (request: Conditions) => {
    const weekdayLabel = jstWeekdayChar(request.first_starts_at);
    const range = `${jstTimeLabel(request.first_starts_at)}〜${jstTimeLabel(request.first_ends_at)}`;
    return { weekdayLabel, range };
  };

  function rowAction(occurrence: Occurrence): SchedulePreviewAction | null {
    if (occurrence.outcome !== "publishable") return null;
    const day = jstDayLabel(occurrence.starts_at);
    return isExcluded(occurrence)
      ? { label: "戻す", accessibleLabel: `${day}を戻す`, onClick: () => toggle(occurrence) }
      : { label: "外す", accessibleLabel: `${day}を外す`, onClick: () => toggle(occurrence) };
  }

  const showResult = done !== null;
  const confirmSummary = ready ? summaryOf(ready.request) : null;

  return (
    <div className="mx-auto max-w-[768px] space-y-10">
      <header className="flex flex-col items-start gap-2">
        {!showResult && (
          <Button variant="text" disabled={sending} onClick={onBack}>
            予約枠に戻る
          </Button>
        )}
        <h3 className="text-2xl font-black">毎週まとめて公開する</h3>
      </header>

      <Section title="条件">
        <div className="grid grid-cols-1 gap-4 min-[600px]:grid-cols-2">
          <Select
            label="スポーツ"
            fullWidth
            value={sport}
            disabled={sending}
            onChange={(event) => {
              change(setSport)(event.target.value as Schemas["Sport"]);
              setLessonMenuId("");
            }}
          >
            {SPORTS.map((value) => (
              <option key={value} value={value}>
                {SPORT_LABELS[value]}
              </option>
            ))}
          </Select>
          <Select
            label="レッスンメニュー"
            fullWidth
            value={menu ? lessonMenuId : ""}
            loading={menus.kind === "loading"}
            loadFailed={menus.kind === "failed"}
            disabled={sending || (menus.kind === "loaded" && options.length === 0)}
            helper={
              menus.kind !== "loaded"
                ? undefined
                : menu
                  ? `終了は開始からメニューの時間（${menu.duration_minutes} 分）で決まります。`
                  : options.length === 0
                    ? `${SPORT_LABELS[sport]}の公開中の同期のレッスンメニューはありません。メニューを指定せずに公開できます。`
                    : "レッスンメニューを選ぶと、終了はメニューの時間で決まります。"
            }
            onChange={(event) => change(setLessonMenuId)(event.target.value)}
          >
            <option value="">指定しない</option>
            {options.map((item) => (
              <option key={item.lesson_menu_id} value={item.lesson_menu_id}>
                {item.name}（{item.duration_minutes} 分）
              </option>
            ))}
          </Select>
          <Select
            label="曜日"
            fullWidth
            value={weekday}
            disabled={sending}
            onChange={(event) => change(setWeekday)(event.target.value)}
          >
            <option value="">選んでください</option>
            {WEEKDAYS.map((value) => (
              <option key={value} value={String(value)}>
                {weekdayChar(value)}
              </option>
            ))}
          </Select>
          <TextField
            label="開始時刻"
            type="time"
            helper="日本時間・24 時間"
            value={start}
            disabled={sending}
            onChange={(event) => change(setStart)(event.target.value)}
          />
          <TextField
            label="終了時刻"
            type="time"
            value={menu && firstEndsAt ? jstTimeLabel(firstEndsAt) : end}
            readOnly={menu !== undefined}
            disabled={sending}
            onChange={(event) => change(setEnd)(event.target.value)}
          />
          <Select
            label="定員"
            fullWidth
            value={capacity}
            disabled={sending}
            onChange={(event) => change(setCapacity)(Number(event.target.value))}
          >
            {CAPACITIES.map((value) => (
              <option key={value} value={value}>
                {capacityLabel(value)}
              </option>
            ))}
          </Select>
          <DateField
            label="最初の日"
            value={firstDay}
            disabled={sending}
            helper={
              firstDayResolved
                ? `最初に公開されるのは ${jstDayLabel(`${firstDayResolved}T00:00:00+09:00`)}です。`
                : "選んだ曜日に合う日が最初になります。"
            }
            onChange={(event) => change(setFirstDay)(event.target.value)}
          />
          <Select
            label="週数"
            fullWidth
            value={weeksValue}
            disabled={sending}
            onChange={(event) => change(setWeeks)(Number(event.target.value))}
          >
            {weekChoices.map((value) => (
              <option key={value} value={value}>
                {value} 週
              </option>
            ))}
          </Select>
        </div>
        <div className="mt-4 flex flex-col items-stretch gap-2 min-[600px]:items-start">
          <Button disabled={conditions === null || sending || check.kind === "loading"} onClick={() => void runCheck()}>
            内容を確かめる
          </Button>
          {conditions === null && notReady && <p className="text-sm text-text-muted">{notReady}</p>}
        </div>
      </Section>

      {check.kind !== "none" && (
        <div ref={checkAreaRef} tabIndex={-1} className="outline-none">
      {check.kind === "loading" && (
        <Section title="内容の確認">
          <SectionLoading message="内容を確かめています" />
        </Section>
      )}
      {check.kind === "failed" && (
        <Section title="内容の確認">
          <div className="space-y-4">
            <Notice status="danger" message={CHECK_FAILED} />
            <Button variant="secondary" onClick={() => void runCheck()}>
              もう一度確かめる
            </Button>
          </div>
        </Section>
      )}
      {ready && (
        <Section title={showResult ? "結果" : "内容の確認"}>
          <div className="space-y-4">
            {banner && <Notice status={banner.status} message={banner.message} />}
            {!showResult &&
              (included.length === 0 ? (
                <EmptyState variant="section" message={NOTHING_TO_PUBLISH} />
              ) : (
                <p>
                  {jstDayLabel(included[0]!.starts_at)}から {ready.request.weeks} 週、毎週
                  {confirmSummary!.weekdayLabel}曜 {confirmSummary!.range} のスロットを {included.length} 件公開します。
                </p>
              ))}
            <SchedulePreviewRows columns={showResult ? ["日時", "結果"] : ["日時", "状態", "この週"]}>
              {(done ? done.data.occurrences : ready.occurrences).map((occurrence) => {
                const failure = FAILURE[occurrence.outcome];
                if (done) {
                  const failed = occurrence.outcome !== "published" && occurrence.outcome !== "excluded";
                  return (
                    <SchedulePreviewRow
                      key={occurrence.starts_at}
                      when={whenOf(occurrence)}
                      status={
                        failed
                          ? { label: "公開できませんでした", status: "danger" }
                          : PREVIEW_STATUS[occurrence.outcome]
                      }
                      reason={failed ? failure?.reason : undefined}
                    />
                  );
                }
                const rowExcluded = occurrence.outcome === "publishable" && isExcluded(occurrence);
                return (
                  <SchedulePreviewRow
                    key={occurrence.starts_at}
                    when={whenOf(occurrence)}
                    status={rowExcluded ? PREVIEW_STATUS.excluded : PREVIEW_STATUS[occurrence.outcome]}
                    action={rowAction(occurrence)}
                  />
                );
              })}
            </SchedulePreviewRows>
            {showResult ? (
              <>
                {done.data.published_count < done.expected.length && <p className="text-sm">{ONE_BY_ONE_HINT}</p>}
                <div className="flex flex-col items-stretch gap-2 min-[600px]:flex-row min-[600px]:items-center">
                  <Button onClick={onBack}>予約枠に戻る</Button>
                  {done.data.published_count < done.expected.length && (
                    <Button
                      variant="text"
                      onClick={() => {
                        setDone(null);
                        setBanner(null);
                        setCheck({ kind: "none" });
                      }}
                    >
                      条件を直す
                    </Button>
                  )}
                </div>
              </>
            ) : (
              <div className="flex flex-col items-stretch gap-2 min-[600px]:flex-row min-[600px]:items-center">
                <Button disabled={included.length === 0 || sending} onClick={() => setConfirming(true)}>
                  {included.length === 0 ? "公開する" : `${included.length} 件を公開する`}
                </Button>
              </div>
            )}
          </div>
        </Section>
      )}
        </div>
      )}

      <ConfirmDialog
        open={confirming && ready !== null && included.length > 0}
        title={`${included.length} 件のスロットを公開する`}
        body={
          ready && confirmSummary && included.length > 0
            ? `毎週${confirmSummary.weekdayLabel}曜 ${confirmSummary.range} の${SPORT_LABELS[ready.request.sport]}のスロットを、${jstDayLabel(included[0]!.starts_at)}から ${jstDayLabel(included[included.length - 1]!.starts_at)}まで ${included.length} 件公開します。公開すると生徒が予約できるようになります。公開したスロットは、予約が入るまでは 1 件ずつ取り下げられます。`
            : ""
        }
        confirmLabel={`${included.length} 件を公開する`}
        busy={sending}
        onConfirm={() => void publish()}
        onCancel={() => setConfirming(false)}
      />
    </div>
  );
}
