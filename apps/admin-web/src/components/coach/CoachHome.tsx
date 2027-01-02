"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { createApiClient, type Schemas } from "@/api/client";
import { coachApi } from "@/api/coach";
import { Button } from "@/components/ui/Button";
import { ConfirmDialog } from "@/components/ui/ConfirmDialog";
import { Section } from "@/components/ui/Section";

import { BulkPublishSlots } from "./BulkPublishSlots";
import { CoachChat } from "./CoachChat";
import { CoachNotifications, countUnreadNotifications } from "./CoachNotifications";
import { CoachProfileForm } from "./CoachProfileForm";
import { CoachTasks } from "./CoachTasks";
import { LessonMenus } from "./LessonMenus";
import { LessonStats } from "./LessonStats";
import { LiveSessionPanel } from "./LiveSessionPanel";
import { MyCoachReviews } from "./MyCoachReviews";
import { countPendingTasks, loadPendingTasks, type PendingTasks } from "./pendingTasks";
import { PublishSlotForm } from "./PublishSlotForm";
import { ReplyPhrases } from "./ReplyPhrases";
import { ReturnVideoReviewForm } from "./ReturnVideoReviewForm";
import { StudentNotes } from "./StudentNotes";
import { TimeOffNoticeSection } from "./TimeOffNoticeSection";

type Tab = "tasks" | "slots" | "menus" | "videos" | "chat" | "live" | "notes" | "reviews" | "phrases" | "profile";

/**
 * タブのほかに開ける画面。お知らせ（見出しから開く）と、予約枠タブの中の「毎週まとめて公開する」（slots_bulk。
 * URL は `?tab=slots&view=bulk`）。どちらもメニューのタブには並べない。
 */
export type View = Tab | "notifications" | "slots_bulk";

/** URL に開いている画面を残すクエリの名前（`/coach?tab=slots`）。値は画面の id。 */
const TAB_QUERY = "tab";
/** 予約枠タブの中の画面を URL に残すクエリ（`view=bulk`）。 */
const VIEW_QUERY = "view";
const BULK_VIEW = "bulk";

const COACH_PATH = "/coach";

const TABS: { id: Tab; title: string }[] = [
  { id: "tasks", title: "対応待ち" },
  { id: "slots", title: "予約枠" },
  { id: "menus", title: "レッスンメニュー" },
  { id: "videos", title: "動画の添削" },
  { id: "chat", title: "チャット" },
  { id: "live", title: "通話への参加" },
  { id: "notes", title: "生徒のメモ" },
  { id: "reviews", title: "自分の評価" },
  { id: "phrases", title: "定型文" },
  { id: "profile", title: "自己紹介" },
];

/**
 * お知らせの種類 → 行を押したときに移るタブ（お知らせは行き先の ID を持たないので、その種類の一覧の画面）。
 * 新しい予約とレッスンのリマインドは「通話への参加」（自分の予約の一覧。booking_id があればその予約の行を開く）、添削の依頼は「動画の添削」、メッセージは「チャット」。
 */
const NOTIFICATION_TABS: Record<Schemas["NotificationKind"], Tab> = {
  booking_confirmed: "live",
  lesson_reminder: "live",
  video_review_requested: "videos",
  message_received: "chat",
};

const NOTIFICATION_DESTINATIONS: Record<string, string> = Object.fromEntries(
  Object.entries(NOTIFICATION_TABS).map(([kind, tab]) => [kind, TABS.find((item) => item.id === tab)!.title]),
);

/** その画面を開いた状態のコーチの画面の URL。開いたときの画面（対応待ち）ならクエリを付けない。 */
export function coachPath(view: View): string {
  if (view === "slots_bulk") return `${COACH_PATH}?${new URLSearchParams({ [TAB_QUERY]: "slots", [VIEW_QUERY]: BULK_VIEW })}`;
  return view === "tasks" ? COACH_PATH : `${COACH_PATH}?${new URLSearchParams({ [TAB_QUERY]: view })}`;
}

/** URL のクエリから開く画面を読む。メニューのタブかお知らせの id でなければ、開いたときの画面（対応待ち）にする。 */
export function initialViewFrom(params: Pick<URLSearchParams, "get">): View {
  const value = params.get(TAB_QUERY);
  if (value === "notifications") return value;
  if (value === "slots" && params.get(VIEW_QUERY) === BULK_VIEW) return "slots_bulk";
  return TABS.find((item) => item.id === value)?.id ?? "tasks";
}

/** 対応待ちから移るときに、移った先の画面で開いておくもの（添削する動画・チャットのスレッド・予約）。 */
type Focus = { videoId?: string; threadId?: string; bookingId?: string; studentId?: string };

/**
 * コーチの画面: メニュー（タブ）で、対応待ち・枠の公開・レッスンメニューの登録と編集・添削の返却・
 * 生徒とのチャット（添削の依頼をスレッドの中から返せる）・通話への参加（ADR 0002 Q3）・生徒のメモ（ADR 0020。通話への参加の「メモを見る」からも開く）・自分の評価・定型文（ADR 0022）・自己紹介の編集を切り替える。開いたときは対応待ち。
 * 対応待ちの上には、今月と先月のレッスンの実績（LessonStats）を出す。
 * メニューの「対応待ち」には未対応の件数のバッジを出し（0 件なら出さない）、タブを切り替えるたびに数え直す。
 * メニューの上の「お知らせ」には未読のお知らせの数のバッジを出し（0 件なら出さない）、押すとお知らせの一覧を開いて
 * すべて既読にする。未読の数も開いたときとタブを切り替えるたびに数え直す。
 * 開いている画面は `initialView`（URL の `?tab=`）で開き、切り替えるたびに `onViewChange` で知らせる（ページが URL に残し、再読み込み・共有で同じ画面を開く）。
 */
export function CoachHome({
  token,
  initialView = "tasks",
  urlView,
  onViewChange,
}: {
  token: string;
  initialView?: View;
  /** 今の URL が指す画面。ブラウザの戻る・進むで「毎週まとめて公開する」との行き来が起きたときだけ、画面を URL に合わせる。 */
  urlView?: View;
  onViewChange?: (view: View) => void;
}) {
  const api = useMemo(() => coachApi(createApiClient(token)), [token]);
  const [tab, setTab] = useState<View>(initialView);
  const [focus, setFocus] = useState<Focus>({});
  const [tasks, setTasks] = useState<PendingTasks | null>(null);
  const [unreadNotifications, setUnreadNotifications] = useState(0);

  // 戻る・進むで URL が変わったとき、まとめ公開の画面に出入りする変化だけ画面に反映する（ほかのタブの切り替えは今の状態のまま）。
  useEffect(() => {
    if (urlView === undefined) return;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- URL（外の状態）に合わせる
    setTab((current) => (urlView === "slots_bulk" || current === "slots_bulk" ? urlView : current));
  }, [urlView]);

  // 開いたときとタブを切り替えたときに対応待ちを取り直す（ほかの画面で添削を返したり既読にしたりした分を数え直す）。
  // 取り直している間は、前の結果を出したままにする。
  useEffect(() => {
    let active = true;
    void loadPendingTasks(api, Date.now()).then((next) => {
      if (active) setTasks(next);
    });
    return () => {
      active = false;
    };
  }, [api, tab]);

  // 見出しの未読の数。お知らせの一覧を開いている間は、一覧が既読にしたあとの数（onLoaded）を使う。
  // 読めなければ前の数のままにし、失敗の文言は出さない。
  useEffect(() => {
    if (tab === "notifications") return;
    let active = true;
    void api.listMyNotifications().then((next) => {
      if (active && next.ok) setUnreadNotifications(countUnreadNotifications(next.data.notifications));
    });
    return () => {
      active = false;
    };
  }, [api, tab]);

  // 生徒のメモに保存していない変更があるか（移る処理の中で読むので ref）。確認は guard が出す
  const dirtyRef = useRef(false);
  const [leaving, setLeaving] = useState<(() => void) | null>(null);

  const setDirty = useCallback((dirty: boolean) => {
    dirtyRef.current = dirty;
  }, []);

  /** 保存していない変更があれば確認を出し、「移る」で変更を捨てて action を行う。なければすぐ行う。 */
  function guard(action: () => void) {
    if (dirtyRef.current) setLeaving(() => action);
    else action();
  }

  function open(next: View, nextFocus: Focus = {}) {
    guard(() => {
      setTab(next);
      setFocus(nextFocus);
      onViewChange?.(next);
    });
  }

  const pendingCount = tasks ? countPendingTasks(tasks) : 0;
  // まとめ公開の画面は予約枠タブの中（タブの見出し・選択は予約枠のまま）。
  const tabId = tab === "slots_bulk" ? "slots" : tab;
  const current = TABS.find((item) => item.id === tabId);

  return (
    <>
      <div className="mb-2 flex justify-end">
        <Button
          variant="secondary"
          aria-pressed={tab === "notifications"}
          aria-label={unreadNotifications > 0 ? `お知らせ（未読 ${unreadNotifications} 件）` : undefined}
          onClick={() => open("notifications")}
        >
          お知らせ
          {unreadNotifications > 0 && (
            <span aria-hidden className="ml-1 rounded-sm bg-danger px-2 text-xs text-on-primary">
              {unreadNotifications}
            </span>
          )}
        </Button>
      </div>
      <div role="tablist" aria-label="コーチのメニュー" className="mb-6 flex flex-wrap gap-1 border-b">
        {TABS.map((item) => {
          const selected = item.id === tabId;
          const badge = item.id === "tasks" && pendingCount > 0 ? pendingCount : null;
          return (
            <button
              key={item.id}
              type="button"
              role="tab"
              id={`coach-tab-${item.id}`}
              aria-selected={selected}
              aria-controls="coach-tab-panel"
              aria-label={badge ? `${item.title}（未対応 ${badge} 件）` : undefined}
              onClick={() => open(item.id)}
              className={`rounded-t-md px-3 py-2 text-sm ${selected ? "border border-b-0 bg-background font-semibold" : "text-text-muted"}`}
            >
              {item.title}
              {badge && (
                <span aria-hidden className="ml-1 rounded-sm bg-danger px-2 text-xs text-on-primary">
                  {badge}
                </span>
              )}
            </button>
          );
        })}
      </div>
      {tab === "notifications" && (
        <Section title="お知らせ">
          <CoachNotifications
            api={api}
            destinations={NOTIFICATION_DESTINATIONS}
            onLoaded={(notifications) => setUnreadNotifications(countUnreadNotifications(notifications))}
            onOpen={(notification) =>
              open(
                NOTIFICATION_TABS[notification.kind],
                // リマインドなど予約を持つお知らせは、その予約を開く
                notification.booking_id ? { bookingId: notification.booking_id } : {},
              )
            }
          />
        </Section>
      )}
      {current && (
        <div role="tabpanel" id="coach-tab-panel" aria-labelledby={`coach-tab-${tabId}`}>
          <Section title={current.title}>
            {tab === "tasks" && (
              <div className="space-y-6">
                <LessonStats api={api} />
                <CoachTasks
                  tasks={tasks}
                  onOpenVideo={(videoId) => open("videos", { videoId })}
                  onOpenBookings={() => open("live")}
                  onOpenThread={(threadId) => open("chat", { threadId })}
                />
              </div>
            )}
            {tab === "slots" && (
              <div className="space-y-10">
                <div className="space-y-6">
                  <PublishSlotForm api={api} />
                  <Button variant="secondary" onClick={() => open("slots_bulk")}>
                    毎週まとめて公開する
                  </Button>
                </div>
                <TimeOffNoticeSection api={api} />
              </div>
            )}
            {tab === "slots_bulk" && <BulkPublishSlots api={api} onBack={() => open("slots")} />}
            {tab === "menus" && <LessonMenus api={api} />}
            {tab === "videos" && <ReturnVideoReviewForm api={api} initialVideoId={focus.videoId} />}
            {tab === "chat" && <CoachChat api={api} initialThreadId={focus.threadId} />}
            {tab === "live" && (
              <LiveSessionPanel
                api={api}
                initialBookingId={focus.bookingId}
                onOpenNote={(studentId) => open("notes", { studentId })}
              />
            )}
            {tab === "notes" && (
              <StudentNotes
                api={api}
                initialStudentId={focus.studentId}
                guard={guard}
                onBackToLive={() => open("live")}
                onDirtyChange={setDirty}
              />
            )}
            {tab === "reviews" && <MyCoachReviews api={api} />}
            {tab === "phrases" && <ReplyPhrases api={api} />}
            {tab === "profile" && <CoachProfileForm api={api} />}
          </Section>
        </div>
      )}
      <ConfirmDialog
        open={leaving !== null}
        title="保存せずに移りますか"
        body="保存していない変更があります。移ると変更は失われます。"
        confirmLabel="移る"
        cancelLabel="このまま編集する"
        onConfirm={() => {
          const action = leaving;
          dirtyRef.current = false;
          setLeaving(null);
          action?.();
        }}
        onCancel={() => setLeaving(null)}
      />
    </>
  );
}
