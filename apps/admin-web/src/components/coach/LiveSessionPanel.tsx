"use client";

import { Fragment, type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

import type { Schemas } from "@/api/client";
import type { CoachApi } from "@/api/coach";
import { Button } from "@/components/ui/Button";
import { ResultMessage } from "@/components/ui/ResultMessage";
import { StatusTag } from "@/components/ui/StatusTag";
import {
  BOOKING_STATUS_LABELS,
  formatDateTime,
  formatMonthDay,
  formatTime,
  SESSION_STATUS_LABELS,
} from "@/components/labels";

import { applySavedPractice } from "./applySavedPractice";
import { bookingLessonMenuLabel } from "./bookingLessonMenu";
import { LatenessRow } from "./LatenessRow";
import { LessonGoalRow } from "./LessonGoalRow";
import { browserLocalMedia, type LocalMedia } from "./localMedia";
import { PracticeRow, type PracticeRowContent } from "./PracticeRow";
import { PrejoinCheck, type PrejoinMediaState } from "./PrejoinCheck";
import { canOpenPrejoinCheck, formatPrejoinOpensAt, PREJOIN_CHECK_LEAD_MINUTES, useNow } from "./prejoinWindow";

type CoachBooking = Schemas["CoachBooking"];

type ListState =
  | { kind: "loading" }
  | { kind: "loaded"; upcoming: CoachBooking[]; past: CoachBooking[] }
  | { kind: "failed"; message: string };

/** 一覧の項目に通話中のセッション（live_lesson_session）が載っているか。載っていれば通話に戻れる */
/** 一覧を開いている間の取り直しの間隔（ミリ秒） */
const LIST_REFETCH_MS = 60_000;

function isInCall(item: CoachBooking): boolean {
  return item.live_lesson_session?.status === "in_progress";
}

/**
 * 通話中の予約を「これからの予約」に残す期限（通話の開始 live_lesson_session.started_at から）。
 * 本部の終わっていない通話の基準（backend の OverdueSessionCriteria::DEFAULT_HOURS = 3）と同じ値（#1737）。
 */
const IN_CALL_KEEP_HOURS = 3;
const IN_CALL_KEEP_MS = IN_CALL_KEEP_HOURS * 60 * 60 * 1000;

/** 通話中で、開始から期限（IN_CALL_KEEP_HOURS）を過ぎた予約。終わった予約の側に出し、通話に戻って終了できるようにする */
function isStaleInCall(item: CoachBooking, now: number): boolean {
  const session = item.live_lesson_session;
  return isInCall(item) && !!session && now >= new Date(session.started_at).getTime() + IN_CALL_KEEP_MS;
}

/**
 * API の並び（開始時刻の古い順）を、これからの予約と終わった予約に分ける。
 * 通話中の予約は、通話の開始から期限のあいだはこれからの予約の先頭に出し、期限を過ぎたら終わった予約の先頭に回す。
 * 通話中でない予約は、終了時刻が今より後ならこれからの予約。
 * 通話中の行以外は、これからの予約は API の順のまま、終わった予約は新しい順（API の逆順）にする。
 */
function splitBookings(bookings: CoachBooking[], now: number) {
  const inCallNow = bookings.filter((item) => isInCall(item) && !isStaleInCall(item, now));
  const stale = bookings.filter((item) => isStaleInCall(item, now));
  const others = bookings.filter((item) => !isInCall(item));
  const isUpcoming = (item: CoachBooking) => new Date(item.slot.ends_at).getTime() > now;
  const upcoming = [...inCallNow, ...others.filter(isUpcoming)];
  const past = [...stale, ...others.filter((item) => !isUpcoming(item)).reverse()];
  return { upcoming, past };
}

/**
 * 「次までの練習」の段に出すもの（設計の「どの予約の練習を、どこに出すか」）。書けるかはサーバーの practice_editable_from と
 * 補正済みの今（now）の比べだけで決め、予約の状態・開始時刻から数え直さない（項目が無い・null なら書けない）。
 * 書ける行はその予約の練習（未記入は「—」）、書けない行はサーバーが載せた前回の練習があればそれを読むだけで出す。どちらも無ければ段なし。
 */
function practiceContentOf(item: CoachBooking, now: number): PracticeRowContent | null {
  const editableFrom = item.practice_editable_from;
  if (editableFrom != null && new Date(editableFrom).getTime() <= now) return { kind: "own", practice: item.practice };
  if (item.previous_practice) return { kind: "previous", previous: item.previous_practice };
  return null;
}

/** 表の行ごとの「次までの練習」の段を描く（列の数・見えている幅・お知らせから来た行かは表が渡す） */
type RenderPractice = (
  item: CoachBooking,
  row: { columns: number; visibleWidth: number | null; highlighted: boolean },
) => ReactNode;

function scrollIntoViewOnce(row: HTMLTableRowElement | null) {
  row?.scrollIntoView?.({ block: "center" });
}

function BookingTable({
  label,
  bookings,
  renderAction,
  highlightId,
  statusExtra,
  onOpenNote,
  renderPractice,
  showLateness = false,
}: {
  label: string;
  bookings: CoachBooking[];
  /** お知らせから開いた予約（その行を目立たせて画面に見せる） */
  highlightId?: string;
  renderAction?: (item: CoachBooking) => ReactNode;
  /** 状態の cell の「確定済み」などの後ろに足すもの */
  statusExtra?: (item: CoachBooking) => ReactNode;
  /** 右端の列「メモ」の「メモを見る」（その予約の生徒のメモを開く） */
  onOpenNote?: (studentId: string) => void;
  /** 「やりたいこと」の段の直後の「次までの練習」の段（キャンセル済みの行には出さない） */
  renderPractice?: RenderPractice;
  /** 予約の行の直下の「遅れの知らせ」を出すか（「これからの予約」だけ。終わった予約には出さない） */
  showLateness?: boolean;
}) {
  // 表の包みの見えている幅（「やりたいこと」と「次までの練習」の段がこの幅で折り返す）
  const wrapRef = useRef<HTMLDivElement>(null);
  const [visibleWidth, setVisibleWidth] = useState<number | null>(null);
  useLayoutEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const measure = () => setVisibleWidth(el.clientWidth > 0 ? el.clientWidth : null);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const columns = renderAction ? 6 : 5;
  return (
    <div ref={wrapRef} className="overflow-x-auto">
      <table aria-label={label} className="w-full text-left text-sm">
        <thead>
          <tr>
            <th className="py-1">日時</th>
            <th className="py-1">生徒</th>
            <th className="py-1">メニュー</th>
            <th className="py-1">状態</th>
            {renderAction && <th className="py-1">操作</th>}
            <th className="py-1 whitespace-nowrap">メモ</th>
          </tr>
        </thead>
        <tbody>
          {bookings.map((item) => (
            <Fragment key={item.booking.booking_id}>
              <tr
                ref={item.booking.booking_id === highlightId ? scrollIntoViewOnce : undefined}
                aria-current={item.booking.booking_id === highlightId ? "true" : undefined}
                className={`border-t ${item.booking.booking_id === highlightId ? "bg-surface font-semibold" : ""}`}
              >
                <td className="py-1">
                  {formatDateTime(item.slot.starts_at)}〜{formatDateTime(item.slot.ends_at)}
                </td>
                <td className="py-1">{item.student_display_name ?? "（名前を表示できません）"}</td>
                <td className="py-1">{bookingLessonMenuLabel(item.booking.lesson_menu)}</td>
                <td className="py-1">
                  {BOOKING_STATUS_LABELS[item.booking.status]}
                  {statusExtra?.(item)}
                </td>
                {renderAction && <td className="py-1">{renderAction(item)}</td>}
                <td className="py-1 whitespace-nowrap">
                  <Button variant="secondary" className="whitespace-nowrap" onClick={() => onOpenNote?.(item.booking.student_id)}>
                    メモを見る
                  </Button>
                </td>
              </tr>
              {item.booking.status !== "cancelled" && (
                <>
                  {showLateness && item.lateness && (
                    <LatenessRow
                      lateness={item.lateness}
                      columns={columns}
                      visibleWidth={visibleWidth}
                      highlighted={item.booking.booking_id === highlightId}
                    />
                  )}
                  <LessonGoalRow
                    body={item.lesson_goal?.body}
                    columns={columns}
                    visibleWidth={visibleWidth}
                    highlighted={item.booking.booking_id === highlightId}
                  />
                  {renderPractice?.(item, { columns, visibleWidth, highlighted: item.booking.booking_id === highlightId })}
                </>
              )}
            </Fragment>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const onOff = (on: boolean) => (on ? "入" : "切");

/** セッションの状態・開始・終了・通話時間。joinedMedia があれば入室前チェックから引き継いだカメラとマイクの入切も出す。 */
function SessionSummary({
  session,
  joinedMedia,
}: {
  session: Schemas["LiveLessonSession"];
  joinedMedia: PrejoinMediaState | null;
}) {
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-4 text-sm">
      <dt>状態</dt>
      <dd>{SESSION_STATUS_LABELS[session.status]}</dd>
      <dt>開始</dt>
      <dd>{formatDateTime(session.started_at)}</dd>
      {session.ended_at && (
        <>
          <dt>終了</dt>
          <dd>{formatDateTime(session.ended_at)}</dd>
        </>
      )}
      {joinedMedia && (
        <>
          <dt>カメラ・マイク</dt>
          <dd>
            カメラ: {onOff(joinedMedia.camera)}・マイク: {onOff(joinedMedia.mic)}（入室前チェックのまま）
          </dd>
        </>
      )}
      {session.duration_sec != null && (
        <>
          <dt>通話時間</dt>
          <dd>{session.duration_sec} 秒</dd>
        </>
      )}
    </dl>
  );
}

/**
 * 通話への参加。開いたときに自分の予約の一覧（listMyCoachBookings）を、生徒が予約したときのレッスンメニューとともに出す。
 * 確定した予約の行は開始 5 分前から「入室前チェック」（PrejoinCheck）を開け、開始時刻から入室（セッションの開始）できる。
 * 開始 5 分前より早い行は開ける時刻を出し、開いたまま時刻をまたいだら読み込み直さずにボタンに切り替える。
 * 入室したら（セッションが in_progress の間）一覧を描かず、通話中の画面（開始の知らせ・状態・カメラとマイクの入切・「通話を終了」）に入れ替える。
 * 長い一覧の下に埋もれないよう、切り替わったら通話中の見出しに焦点を移して画面の先頭を見せる（#1609）。相手の映像はモックなので出さない。
 * 終了したら「通話を終了しました。」を出したまま一覧に戻り、焦点を一覧の先頭に移す。
 * 一覧の項目に通話中のセッション（live_lesson_session）が載っていれば（入室したあと画面を読み込み直した）、その行に「通話中」と
 * 「通話に戻る」を出す。押すと入室前チェックを通さずに startLiveLessonSession を呼び（通話中なら同じセッションが 201 で返る）、
 * 通話中の画面に戻って終了できる。通話中の予約は、通話の開始から 3 時間（IN_CALL_KEEP_HOURS）のあいだだけこれからの予約の先頭に出し、
 * 過ぎたら「終わった予約」の先頭に「終わっていない通話」として出して、そこから「通話に戻る」を押せる（#1737）。
 * 時刻の判断は端末の時計ではなくサーバーに合わせた時計で行う。一覧を読んだ応答の Date ヘッダーでずれを決め、入室で 409 slot_not_started が
 * 返ったらその応答の Date で合わせ直す（入室は繰り返し送らない）。Date が読めなければ端末の時計のまま。
 * `initialBookingId`（お知らせのリマインドの booking_id）があれば、一覧のその予約の行を目立たせて（aria-current）画面に見せる。
 * 予約の表の右端の列「メモ」の「メモを見る」は、その予約の生徒のメモを開く（`onOpenNote`。入室前チェック・通話中の画面には出さない）。表は横に長くなるので `overflow-x-auto` の包みに入れる。
 * キャンセル済みでない行は「やりたいこと」の段の直後に「次までの練習」の段（PracticeRow）を置く。書ける行（practice_editable_from が
 * 補正済みの今以前）は練習を残す・直せ、開始前の行はサーバーが載せた前回の練習を読むだけで出す。残した・直したら一覧を読み直さず
 * applySavedPractice で画面の並びを置き換える（同じ画面の次の回の行の前回の練習もすぐ新しくなる）。
 * media はブラウザーのカメラ・マイク・スピーカー（テストでは作り物に差し替える）。
 */
export function LiveSessionPanel({
  api,
  media = browserLocalMedia,
  initialBookingId,
  onOpenNote,
}: {
  /** saveMyCoachBookingPractice は練習の「残す」だけが呼ぶ（無い作り物では残すと失敗の表示になる） */
  api: Pick<CoachApi, "listMyCoachBookings" | "startLiveLessonSession" | "endLiveLessonSession"> &
    Partial<Pick<CoachApi, "saveMyCoachBookingPractice">>;
  media?: LocalMedia;
  /** お知らせから開いた予約。一覧のその行を目立たせる（終わった予約なら折りたたみを開く） */
  initialBookingId?: string;
  /** 予約の表の「メモを見る」。その予約の生徒のメモを開く（コーチの画面がタブ「生徒のメモ」で開く） */
  onOpenNote?: (studentId: string) => void;
}) {
  const [list, setList] = useState<ListState>({ kind: "loading" });
  const [session, setSession] = useState<Schemas["LiveLessonSession"] | null>(null);
  const [result, setResult] = useState<{ ok: boolean; message: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [prejoin, setPrejoin] = useState<CoachBooking | null>(null);
  const [joinedMedia, setJoinedMedia] = useState<PrejoinMediaState | null>(null);
  /** 「次までの練習」の入力を開いている予約（開ける入力は画面に 1 つ） */
  const [editingPractice, setEditingPractice] = useState<string | null>(null);
  /** 練習を残した・直したあとの 1 行と、その予約。ほかの行で入力を開くか、画面を読み直すまで出しておく */
  const [practiceResult, setPracticeResult] = useState<{ bookingId: string; message: string } | null>(null);
  /** サーバーの時計と端末の時計のずれ（ミリ秒。serverClock.ts）。分かるまでは 0（端末の時計） */
  const [clockOffset, setClockOffset] = useState(0);
  const now = useNow() + clockOffset;
  const inCall = session?.status === "in_progress";
  const inCallHeadingRef = useRef<HTMLHeadingElement>(null);
  const listTopRef = useRef<HTMLDivElement>(null);
  /** 通話中の画面と一覧が入れ替わったか（開いた直後の一覧では焦点を動かさない） */
  const switched = useRef(false);
  /** 保存・入室のたびに進める番号。これより前に出した読み直しの結果は捨てる */
  const epoch = useRef(0);
  /** 入室前チェック・通話中で止めたあと、戻ったら 1 回読み直すか */
  const needsReload = useRef(false);
  const listKind = list.kind;

  // 入れ替わったら、通話中は見出しへ、終了して一覧に戻ったら一覧の先頭へ焦点を移し、その位置を画面の先頭に見せる
  useEffect(() => {
    if (!inCall && !switched.current) return;
    switched.current = true;
    const target = inCall ? inCallHeadingRef.current : listTopRef.current;
    target?.scrollIntoView?.({ block: "start" });
    target?.focus({ preventScroll: true });
  }, [inCall]);

  const fetchBookings = useCallback(async (): Promise<{ list: ListState; clockOffset?: number }> => {
    const response = await api.listMyCoachBookings();
    if (!response.ok) return { list: { kind: "failed", message: response.message } };
    const offset = response.clockOffsetMs ?? 0;
    return {
      list: { kind: "loaded", ...splitBookings(response.data.bookings, Date.now() + offset) },
      clockOffset: response.clockOffsetMs,
    };
  }, [api]);

  // 開いたときの読み込み。初期の状態が loading なので、ここでは結果だけを入れる。
  useEffect(() => {
    let active = true;
    void fetchBookings().then((next) => {
      if (!active) return;
      setList(next.list);
      if (next.clockOffset !== undefined) setClockOffset(next.clockOffset);
    });
    return () => {
      active = false;
    };
  }, [fetchBookings]);

  // 一覧を開いている間（入室前チェックも通話中も無いとき）だけ、60 秒ごとに裏で読み直す。
  // 読み込み中にはせず、失敗では何も変えない。保存・入室より前に出した読み直しの結果は epoch で捨てる。
  // 入室前チェックを閉じたとき・通話を終えたときは、1 回読み直してから 60 秒を数え直す。
  useEffect(() => {
    if (prejoin || inCall) {
      needsReload.current = true;
      return;
    }
    if (listKind !== "loaded") return;
    let active = true;
    const refetch = async () => {
      const started = epoch.current;
      const next = await fetchBookings();
      if (!active || started !== epoch.current || next.list.kind !== "loaded") return;
      setList(next.list);
      if (next.clockOffset !== undefined) setClockOffset(next.clockOffset);
    };
    if (needsReload.current) {
      needsReload.current = false;
      void refetch();
    }
    const timer = setInterval(() => void refetch(), LIST_REFETCH_MS);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [prejoin, inCall, listKind, fetchBookings]);

  /** 入室前チェックの「入室する」。成功したらチェックを閉じ（カメラとマイクは止まる）、通話中の表示にする。 */
  async function onJoin(bookingId: string, state: PrejoinMediaState): Promise<string | null> {
    const response = await api.startLiveLessonSession({ booking_id: bookingId });
    if (!response.ok) {
      // 開始時刻の前だとサーバーが言うなら、こちらの時計が進んでいる。応答の時刻に合わせ直して残り時間の表示に戻す
      if (response.code === "slot_not_started" && response.clockOffsetMs !== undefined) {
        setClockOffset(response.clockOffsetMs);
      }
      return response.message;
    }
    epoch.current += 1;
    setSession(response.data);
    setJoinedMedia(state);
    setResult({ ok: true, message: "通話を開始しました。" });
    setPrejoin(null);
    return null;
  }

  function openPrejoin(item: CoachBooking) {
    setResult(null);
    setPrejoin(item);
  }

  /** 通話中の行の「通話に戻る」。同じセッションが返るので、入室と同じに通話中の画面にする（カメラ・マイクの入切は引き継がない）。 */
  async function onResume(bookingId: string) {
    setResult(null);
    setBusy(true);
    const response = await api.startLiveLessonSession({ booking_id: bookingId });
    setBusy(false);
    if (!response.ok) {
      setResult(response);
      return;
    }
    setSession(response.data);
    setJoinedMedia(null);
    setResult({ ok: true, message: "通話に戻りました。" });
  }

  function isCurrentSession(item: CoachBooking): boolean {
    return (
      session?.booking_id === item.booking.booking_id ||
      (!!session && session.session_id === item.live_lesson_session?.session_id)
    );
  }

  function renderResume(item: CoachBooking): ReactNode {
    return (
      <span className="inline-flex items-center gap-3">
        <span className="font-bold">通話中</span>
        <Button variant="secondary" disabled={busy} onClick={() => onResume(item.booking.booking_id)}>
          通話に戻る
        </Button>
      </span>
    );
  }

  /** 終わった予約の表の操作。期限を過ぎた通話中の行だけ「通話に戻る」、ほかは「—」 */
  function renderPastAction(item: CoachBooking): ReactNode {
    if (isCurrentSession(item) || !isInCall(item)) return "—";
    return renderResume(item);
  }

  function renderAction(item: CoachBooking): ReactNode {
    if (isCurrentSession(item)) return "—";
    if (isInCall(item)) return renderResume(item);
    if (item.booking.status !== "confirmed") return "—";
    if (!canOpenPrejoinCheck(item.slot.starts_at, now)) {
      return (
        <span className="text-sm text-text-muted">
          開始 {PREJOIN_CHECK_LEAD_MINUTES} 分前から入室前チェックができます（{formatPrejoinOpensAt(item.slot.starts_at, now)} から）
        </span>
      );
    }
    return (
      <Button
        variant="secondary"
        disabled={busy || session?.status === "in_progress"}
        onClick={() => openPrejoin(item)}
      >
        入室前チェック
      </Button>
    );
  }

  /** 練習の「残す」。成功したら一覧を読み直さず、その予約の練習と、それを前回に持つ行の前回の練習を置き換えて入力を閉じる */
  async function onSavePractice(item: CoachBooking, body: string): Promise<boolean> {
    const bookingId = item.booking.booking_id;
    if (!api.saveMyCoachBookingPractice) return false;
    const response = await api.saveMyCoachBookingPractice(bookingId, { body });
    if (!response.ok) return false;
    epoch.current += 1;
    setList((current) =>
      current.kind === "loaded"
        ? {
            ...current,
            upcoming: applySavedPractice(current.upcoming, bookingId, response.data),
            past: applySavedPractice(current.past, bookingId, response.data),
          }
        : current,
    );
    setEditingPractice((current) => (current === bookingId ? null : current));
    setPracticeResult({ bookingId, message: item.practice ? "練習を直しました" : "練習を残しました" });
    return true;
  }

  const renderPractice: RenderPractice = (item, row) => {
    const content = practiceContentOf(item, now);
    if (!content) return null;
    const bookingId = item.booking.booking_id;
    const name = item.student_display_name;
    return (
      <PracticeRow
        content={content}
        {...row}
        formLabel={`次までの練習（${name ? `${name}さん・` : ""}${formatMonthDay(item.slot.starts_at)}）`}
        editing={editingPractice === bookingId}
        result={practiceResult?.bookingId === bookingId ? practiceResult.message : null}
        onOpen={() => {
          setPracticeResult(null);
          setEditingPractice(bookingId);
        }}
        onClose={() => setEditingPractice(null)}
        onSave={(body) => onSavePractice(item, body)}
      />
    );
  };

  const hasStale = list.kind === "loaded" && list.past.some(isInCall);

  if (prejoin) {
    return (
      <PrejoinCheck
        booking={prejoin}
        media={media}
        now={now}
        onJoin={(state) => onJoin(prejoin.booking.booking_id, state)}
        onClose={() => setPrejoin(null)}
      />
    );
  }

  async function onEnd() {
    if (!session) return;
    setBusy(true);
    const response = await api.endLiveLessonSession(session.session_id);
    setBusy(false);
    if (response.ok) {
      setSession(response.data);
      setResult({ ok: true, message: "通話を終了しました。" });
    } else {
      setResult(response);
    }
  }

  if (session && inCall) {
    const booking = list.kind === "loaded" ? list.upcoming.find((item) => item.booking.booking_id === session.booking_id) : undefined;
    const menu = booking?.booking.lesson_menu ? bookingLessonMenuLabel(booking.booking.lesson_menu) : null;
    return (
      <section aria-labelledby="live-session-in-call-heading" className="space-y-4">
        <div className="space-y-1">
          <h3
            id="live-session-in-call-heading"
            ref={inCallHeadingRef}
            tabIndex={-1}
            className="text-xl font-black focus:outline-none"
          >
            ビデオ通話中
          </h3>
          {booking && (
            <p>
              {formatDateTime(booking.slot.starts_at)}〜{formatTime(booking.slot.ends_at)}・生徒:{" "}
              {booking.student_display_name ?? "（名前を表示できません）"}
              {menu && `・メニュー: ${menu}`}
            </p>
          )}
        </div>
        <ResultMessage result={result} />
        <SessionSummary session={session} joinedMedia={joinedMedia} />
        <p className="text-sm text-text-muted">映像が表示されなくても、故障ではありません。</p>
        <Button variant="danger" disabled={busy} onClick={onEnd}>
          通話を終了
        </Button>
      </section>
    );
  }

  return (
    <div ref={listTopRef} tabIndex={-1} className="space-y-4 focus:outline-none">
      <ResultMessage result={result} />
      {session && <SessionSummary session={session} joinedMedia={null} />}
      <p className="text-sm">
        あなたの枠に入った予約です。確定した予約は、開始 {PREJOIN_CHECK_LEAD_MINUTES} 分前から「入室前チェック」でカメラとマイクを確かめ、開始時刻から入室できます。
      </p>
      {list.kind === "loading" && <p className="text-sm text-text-muted">読み込み中…</p>}
      {list.kind === "failed" && <ResultMessage result={{ ok: false, message: list.message }} />}
      {list.kind === "loaded" && list.upcoming.length === 0 && list.past.length === 0 && (
        <p className="text-sm">まだ予約はありません。</p>
      )}
      {list.kind === "loaded" && (list.upcoming.length > 0 || list.past.length > 0) && (
        <>
          <div className="space-y-2">
            <h3 className="font-semibold">これからの予約</h3>
            {list.upcoming.length === 0 ? (
              <p className="text-sm">これからの予約はありません。</p>
            ) : (
              <BookingTable
                label="これからの予約"
                bookings={list.upcoming}
                renderAction={renderAction}
                highlightId={initialBookingId}
                onOpenNote={onOpenNote}
                renderPractice={renderPractice}
                showLateness
              />
            )}
          </div>
          {list.past.length > 0 && (
            <details open={hasStale || list.past.some((item) => item.booking.booking_id === initialBookingId) || undefined}>
              <summary className="cursor-pointer font-semibold">
                終わった予約（{list.past.length} 件）
              </summary>
              <BookingTable
                label="終わった予約"
                bookings={list.past}
                highlightId={initialBookingId}
                onOpenNote={onOpenNote}
                renderPractice={renderPractice}
                renderAction={hasStale ? renderPastAction : undefined}
                statusExtra={
                  hasStale
                    ? (item) =>
                        isInCall(item) && (
                          <>
                            {" "}
                            <StatusTag label="終わっていない通話" status="warning" />
                          </>
                        )
                    : undefined
                }
              />
            </details>
          )}
        </>
      )}
    </div>
  );
}
