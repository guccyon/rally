import type { Schemas } from "@/api/client";

// 契約の enum の値 → 画面の日本語。

export const SPORT_LABELS: Record<Schemas["Sport"], string> = {
  tennis: "テニス",
  golf: "ゴルフ",
  baseball: "野球",
  soccer: "サッカー",
  basketball: "バスケットボール",
  swimming: "水泳",
};

/** glossary の announcement（本部からのお知らせ）の対象。スポーツがなければ生徒全員（ゴルフの生徒も含む）。 */
export function announcementTargetLabel(sport: Schemas["Sport"] | null): string {
  return sport === null ? "生徒全員" : `${SPORT_LABELS[sport]}の生徒`;
}

export const SLOT_STATUS_LABELS: Record<Schemas["SlotStatus"], string> = {
  open: "公開中",
  booked: "予約済み",
  closed: "終了",
};

export const BOOKING_STATUS_LABELS: Record<Schemas["BookingStatus"], string> = {
  pending: "確定待ち",
  confirmed: "確定済み",
  cancelled: "キャンセル済み",
};

/** 予約をキャンセルした人の役割（契約の BookingCanceller）。 */
export const BOOKING_CANCELLER_LABELS: Record<Schemas["BookingCanceller"], string> = {
  student: "生徒",
  coach: "コーチ",
  headquarters: "本部",
};

export const SESSION_STATUS_LABELS: Record<Schemas["LiveLessonSessionStatus"], string> = {
  in_progress: "通話中",
  ended: "終了",
};

/** glossary の coach_acceptance（コーチの受付）の `states`。 */
export const COACH_ACCEPTANCE_STATUS_LABELS: Record<Schemas["CoachAcceptanceStatus"], string> = {
  accepting: "受付中",
  suspended: "停止中",
};

/** コーチのプロフィールの項目のうち、空のままにできる（本部が足りないとみなす）もの。 */
export const COACH_PROFILE_FIELD_LABELS: Record<Schemas["CoachProfileField"], string> = {
  bio: "自己紹介文",
};

/** glossary の live_lesson（同期レッスン）と async_lesson（非同期レッスン）。 */
export const LESSON_TYPE_LABELS: Record<Schemas["LessonType"], string> = {
  live_lesson: "同期（ビデオ通話）",
  async_lesson: "非同期（動画の添削）",
};

export const SLOT_SUPPLY_STATUS_LABELS: Record<Schemas["SlotSupplyStatus"], string> = {
  sufficient: "足りている",
  insufficient: "足りていない",
  no_activity: "枠も予約もない",
  not_applicable: "対象外",
};

/** 契約種別（受講権）。subscription は月額、one_shot はワンショット（ゴルフだけ）。 */
export const CONTRACT_TYPE_LABELS: Record<Schemas["ContractType"], string> = {
  subscription: "月額",
  one_shot: "ワンショット",
};

/** glossary の subscription_plan（月額契約のプラン。呼び名は student-app と同じ）。 */
export const SUBSCRIPTION_PLAN_LABELS: Record<Schemas["SubscriptionPlan"], string> = {
  standard: "スタンダード",
  plus: "プラス",
};

/**
 * スタンプの絵柄（絵文字）と添える短い言葉。契約の `StampId` の画像と文言はクライアントが持つ（言葉は契約の説明の呼び名、
 * 絵文字は student-app と同じ）。選ぶ欄はこの順に並べる。
 */
export const STAMPS: Record<Schemas["StampId"], { emoji: string; label: string }> = {
  thanks: { emoji: "🙏", label: "ありがとう" },
  good: { emoji: "👍", label: "いいね" },
  got_it: { emoji: "👌", label: "了解" },
  lets_go: { emoji: "💪", label: "がんばろう" },
  nice_shot: { emoji: "🎯", label: "ナイスショット" },
  tired: { emoji: "🍵", label: "おつかれさま" },
  question: { emoji: "❓", label: "質問" },
  ok: { emoji: "🙆", label: "OK" },
};

/** このアプリが知っているスタンプの絵柄と言葉。ID がない・知らない ID（契約より新しい版のスタンプ）なら undefined。 */
export function knownStamp(stampId: string | undefined) {
  return stampId !== undefined && Object.hasOwn(STAMPS, stampId)
    ? STAMPS[stampId as Schemas["StampId"]]
    : undefined;
}

/** 契約の date-time を日本時間で表示する。 */
export function formatDateTime(value: string): string {
  return new Date(value).toLocaleString("ja-JP", { timeZone: "Asia/Tokyo" });
}

const JST_DATE_PARTS = new Intl.DateTimeFormat("en-US", {
  timeZone: "Asia/Tokyo",
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
});

/** 時刻（契約の date-time か epoch ミリ秒）の日本時間の日付を、契約の date の形（YYYY-MM-DD）にする。 */
export function toJstDate(value: string | number): string {
  const parts = JST_DATE_PARTS.formatToParts(new Date(value));
  const part = (type: Intl.DateTimeFormatPartTypes) => parts.find((p) => p.type === type)?.value ?? "";
  return `${part("year")}-${part("month")}-${part("day")}`;
}

/** 契約の date-time の時刻だけを日本時間で表示する（例: 10:30）。 */
export function formatTime(value: string): string {
  return new Date(value).toLocaleTimeString("ja-JP", {
    timeZone: "Asia/Tokyo",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** 契約の date-time の日付だけを日本時間で表示する（例: 2026/10/26）。 */
export function formatDate(value: string): string {
  return new Date(value).toLocaleDateString("ja-JP", { timeZone: "Asia/Tokyo" });
}

/** 契約の暦月（YYYY-MM。日本時間）を「2026年10月」の形で表示する。形が違えばそのまま出す。 */
export function formatMonth(value: string): string {
  const match = /^(\d{4})-(\d{2})$/.exec(value);
  return match ? `${match[1]}年${Number(match[2])}月` : value;
}

/** 経過時間（秒）を「N 時間 M 分」の形で表示する（分未満は切り捨て）。 */
export function formatElapsed(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  return `${Math.floor(minutes / 60)} 時間 ${minutes % 60} 分`;
}

const WEEKDAYS = ["日", "月", "火", "水", "木", "金", "土"];

/** 契約の日付（YYYY-MM-DD）を「2026年10月26日（月）」の形で表示する。形が違えばそのまま出す。 */
export function formatDay(value: string): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!match) return value;
  const [year, month, day] = [Number(match[1]), Number(match[2]), Number(match[3])];
  const weekday = WEEKDAYS[new Date(Date.UTC(year, month - 1, day)).getUTCDay()];
  return `${year}年${month}月${day}日（${weekday}）`;
}

/** 契約の date-time の日本時間の日付を「10/28（水）」の形で表示する（年は出さない）。 */
export function formatMonthDay(value: string): string {
  return formatMonthDayOfDate(toJstDate(value));
}

/** 契約の日付（YYYY-MM-DD）を「10/28（水）」の形で表示する（年は出さない。日付はそのまま読み、時刻の変換はしない）。 */
export function formatMonthDayOfDate(value: string): string {
  const [year, month, day] = value.split("-").map(Number) as [number, number, number];
  const weekday = WEEKDAYS[new Date(Date.UTC(year, month - 1, day)).getUTCDay()];
  return `${month}/${day}（${weekday}）`;
}

const JST_DATE_TIME_PARTS = new Intl.DateTimeFormat("en-US", {
  timeZone: "Asia/Tokyo",
  year: "numeric",
  month: "numeric",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
  hourCycle: "h23",
});

/**
 * 契約の date-time を specs/design/content.yaml の datetime の形（「11/5（木）18:40」。日本時間）で表示する。
 * 今年（`now` の日本時間の年）でなければ「2025/12/1（月）9:00」と年を足す。`now` は epoch ミリ秒。
 */
export function formatShortDateTime(value: string, now: number = Date.now()): string {
  const parts = JST_DATE_TIME_PARTS.formatToParts(new Date(value));
  const part = (type: Intl.DateTimeFormatPartTypes) => Number(parts.find((p) => p.type === type)?.value ?? 0);
  const [year, month, day] = [part("year"), part("month"), part("day")];
  const weekday = WEEKDAYS[new Date(Date.UTC(year, month - 1, day)).getUTCDay()];
  const minute = String(part("minute")).padStart(2, "0");
  const date = `${month}/${day}（${weekday}）${part("hour")}:${minute}`;
  return toJstDate(now).startsWith(`${year}-`) ? date : `${year}/${date}`;
}
