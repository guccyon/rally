import '../api/models.dart';
import '../api/student_cancel_reason.dart';

/// 契約の値 → 画面の文言（表示の変換はここだけ）。
String sportLabel(Sport sport) => switch (sport) {
  Sport.tennis => 'テニス',
  Sport.baseball => '野球',
  Sport.soccer => 'サッカー',
  Sport.basketball => 'バスケットボール',
  Sport.swimming => '水泳',
};

String bookingStatusLabel(BookingStatus status) => switch (status) {
  BookingStatus.pending => '確定待ち',
  BookingStatus.confirmed => '確定済み',
  BookingStatus.cancelled => 'キャンセル済み',
};

/// 添削の状態（自分の動画の一覧の行）
String videoReviewStatusLabel(VideoReviewStatus status) => switch (status) {
  VideoReviewStatus.inProgress => '添削待ち',
  VideoReviewStatus.returned => '返却済み',
};

String lessonTypeLabel(LessonType type) => switch (type) {
  LessonType.liveLesson => '同期レッスン（ビデオ通話）',
  LessonType.asyncLesson => '非同期レッスン（動画添削）',
};

/// レッスンメニューの同期レッスン 1 回の時間（`LessonMenu.duration_minutes`）。例: `1 回 60 分`
String lessonMenuDurationLabel(int minutes) => '1 回 $minutes 分';

/// 枠に結びついたレッスンメニュー（`Slot.lesson_menu`）の名前と 1 回の時間。例: `メニュー: フォアハンドの基礎（1 回 60 分）`。
/// 時間が null（結びつけた後に非同期に直されたメニュー）なら名前だけ
String slotLessonMenuLabel(SlotLessonMenu menu) =>
    _lessonMenuLabel(menu.name, menu.durationMinutes);

/// 予約した時点のレッスンメニュー（`Booking.lesson_menu`）の名前と 1 回の時間。書き方は [slotLessonMenuLabel] と同じ。
/// 時間が null（予約した時点で非同期に直されていたメニュー）なら名前だけ
String bookingLessonMenuLabel(BookingLessonMenu menu) =>
    _lessonMenuLabel(menu.name, menu.durationMinutes);

String _lessonMenuLabel(String name, int? durationMinutes) =>
    switch (durationMinutes) {
      final minutes? => 'メニュー: $name（${lessonMenuDurationLabel(minutes)}）',
      null => 'メニュー: $name',
    };

/// 動画を送った時点で選んだレッスンメニュー（`Video.lesson_menu` / `VideoReview.lesson_menu`）。例: `メニュー: サーブの動画添削`
String videoLessonMenuLabel(VideoLessonMenu menu) => 'メニュー: ${menu.name}';

/// 評価したレッスンのレッスンメニュー（`CoachReview.lesson_menu`。admin-web の評価の一覧と同じ書き方）。例: `メニュー: フォアハンドの基礎`
String reviewLessonMenuLabel(ReviewLessonMenu menu) => 'メニュー: ${menu.name}';

/// 完了したレッスンの元が持つレッスンメニュー（`MyLessonCompletion.lesson_menu`）。例: `メニュー: フォアハンドの基礎`
String lessonCompletionMenuLabel(LessonCompletionMenu menu) =>
    'メニュー: ${menu.name}';

/// ホームの行の見出しのコーチの名前。例: `佐藤 コーチ`。名前がわからなければ `担当コーチ`
String coachNameLabel(String? displayName) =>
    displayName == null ? '担当コーチ' : '$displayName コーチ';

/// 受けたレッスンのコーチ絞り込みの chip。例: `佐藤 コーチ`。同じ呼び名のコーチが複数いるときは [number] を付ける（`担当コーチ 1`）
String coachFilterChipLabel(String? displayName, {int? number}) =>
    number == null
    ? coachNameLabel(displayName)
    : '${coachNameLabel(displayName)} $number';

/// 受けたレッスンを絞ったとき、上の欄（まだ評価していない）が 0 件のときの文言
String coachFilterAllReviewedLabel(String chipLabel) =>
    '$chipLabelのレッスンは、すべて評価済みです。下の「評価したレッスン」で振り返れます。';

/// コーチで絞ったスロット検索の見出し（`searchSlots` の `coach_id`）。例: `佐藤 コーチの空き枠`
String coachSlotsHeadingLabel(String displayName) =>
    '${coachNameLabel(displayName)}の空き枠';

/// 端末のタイムゾーンで `M/d HH:mm`
String formatDateTime(DateTime value) {
  final local = value.toLocal();
  String two(int n) => n.toString().padLeft(2, '0');
  return '${local.month}/${local.day} ${two(local.hour)}:${two(local.minute)}';
}

/// 端末のタイムゾーンで、開始から終了までを 1 行に。例: `10/28（水）3:00〜4:00`。
/// 終了が別の日なら終了にも日付を付ける。例: `10/28（水）23:30〜10/29（木）0:30`
String formatTimeRange(DateTime start, DateTime end) =>
    '${_dayLabel(start.toLocal())}${formatClockRange(start, end)}';

/// 自分の予約の説明の 1 文（次のレッスンの日時）。例: `次のレッスンは 10/28（水）12:00〜12:30`
String nextLessonLabel(DateTime start, DateTime end) =>
    '次のレッスンは ${formatTimeRange(start, end)}';

/// 端末のタイムゾーンで、開始から終了までの時刻（予約のカードの題。日付はカードの日付のコマに出す）。例: `3:00〜4:00`。
/// 終了が別の日なら終了には日付を付ける。例: `23:30〜10/29（木）0:30`
String formatClockRange(DateTime start, DateTime end) {
  final from = start.toLocal();
  final to = end.toLocal();
  final sameDay =
      from.year == to.year && from.month == to.month && from.day == to.day;
  return '${_clockLabel(from)}〜${sameDay ? '' : _dayLabel(to)}${_clockLabel(to)}';
}

/// 予約のカードの日付のコマ（端末のタイムゾーンで）。例: `10月`・`28`・`水`
({String month, String day, String weekday}) dateBlockLabels(DateTime start) {
  final local = start.toLocal();
  return (
    month: '${local.month}月',
    day: '${local.day}',
    weekday: _weekdays[local.weekday - 1],
  );
}

/// 端末のタイムゾーンで日付と時刻。例: `10/28（水）12:10`（ホームの「次にやること」の送った・返った日時）
String formatDayClock(DateTime value) {
  final local = value.toLocal();
  return '${_dayLabel(local)}${_clockLabel(local)}';
}

/// 端末のタイムゾーンで時刻だけ。例: `12:00`（入室の帯の開始時刻）
String formatClock(DateTime value) => _clockLabel(value.toLocal());

/// 端末のタイムゾーンで 24 時間・時も分も 2 桁の `HH:mm`。例: `03:08`（遅れの知らせの時刻。`formatClock` は時を 0 詰めしない）
String formatClockHHmm(DateTime value) {
  final local = value.toLocal();
  return '${local.hour.toString().padLeft(2, '0')}:'
      '${local.minute.toString().padLeft(2, '0')}';
}

/// 入室前チェックを開けるようになる時刻（端末のタイムゾーンで）。[now] と同じ日なら `11:55`、別の日なら `11/9（月）11:55`
String prejoinOpensAtLabel(DateTime opensAt, DateTime now) {
  final at = opensAt.toLocal();
  final today = now.toLocal();
  final sameDay =
      at.year == today.year && at.month == today.month && at.day == today.day;
  return '${sameDay ? '' : _dayLabel(at)}${_clockLabel(at)}';
}

String _dayLabel(DateTime d) =>
    '${d.month}/${d.day}（${_weekdays[d.weekday - 1]}）';

/// 端末のタイムゾーンで `M/D（曜）`。例: `10/30（金）`
String dayLabel(DateTime value) => _dayLabel(value.toLocal());

/// 暦の日付（タイムゾーンを持たない日付）を `M/D（曜）` にする。[dayLabel] と違い `toLocal` しない。例: `5/12（火）`
String calendarDayLabel(DateTime date) => _dayLabel(date);

String _clockLabel(DateTime d) =>
    '${d.hour}:${d.minute.toString().padLeft(2, '0')}';

const _weekdays = ['月', '火', '水', '木', '金', '土', '日'];

/// 枠を使わずにキャンセルできる境目の案内（端末のタイムゾーンで）。
/// 例: `10月28日 3時までなら、ビデオ通話の枠を使わずにキャンセルできます。`（分があれば `3時30分`）
String freeCancelUntilLabel(DateTime until) {
  final local = until.toLocal();
  final minute = local.minute == 0 ? '' : '${local.minute}分';
  return '${local.month}月${local.day}日 ${local.hour}時$minuteまでなら、'
      'ビデオ通話の枠を使わずにキャンセルできます。';
}

/// 今キャンセルすると枠を使う予約の案内（自分の予約の行とキャンセルの確認で同じ文）
const cancelConsumesQuotaNotice = '今キャンセルすると、今月のビデオ通話の枠を 1 回使います。';

/// 生徒から見た送り手
String messageSenderLabel(MessageSenderRole role) => switch (role) {
  MessageSenderRole.student => '自分',
  MessageSenderRole.coach => 'コーチ',
  MessageSenderRole.system => 'お知らせ',
};

/// ホームのコーチとのやり取りの 1 行（スレッドの最後のメッセージ）。添削の依頼と返却は本文ではなく出来事で書く。
/// 例: `コーチから添削が返ってきました（10/26 12:00）`・`コーチ: 体験レッスンでお待ちしています`
String messageSummaryLabel(Message message) => switch (message.kind) {
  MessageKind.videoReviewRequest =>
    '添削を依頼しました（${formatDateTime(message.sentAt)}）',
  MessageKind.videoReviewReturned =>
    'コーチから添削が返ってきました（${formatDateTime(message.sentAt)}）',
  // スタンプは body の短い説明（「スタンプ: ありがとう」）をそのまま出す（絵文字はチャットのスレッドの中だけで出す）
  MessageKind.text || MessageKind.stamp || MessageKind.other =>
    '${messageSenderLabel(message.senderRole)}: ${message.body}',
};

/// スタンプの絵柄（絵文字）。契約の `StampId` の画像はクライアントが持つ
String stampEmoji(StampId stamp) => switch (stamp) {
  StampId.thanks => '🙏',
  StampId.good => '👍',
  StampId.gotIt => '👌',
  StampId.letsGo => '💪',
  StampId.niceShot => '🎯',
  StampId.tired => '🍵',
  StampId.question => '❓',
  StampId.ok => '🙆',
};

/// スタンプに添える短い言葉（契約の `StampId` の説明の呼び名）
String stampLabel(StampId stamp) => switch (stamp) {
  StampId.thanks => 'ありがとう',
  StampId.good => 'いいね',
  StampId.gotIt => '了解',
  StampId.letsGo => 'がんばろう',
  StampId.niceShot => 'ナイスショット',
  StampId.tired => 'おつかれさま',
  StampId.question => '質問',
  StampId.ok => 'OK',
};

/// 自分が送ったメッセージを相手が読んだか（相手から届いたものには出さない）
String? readLabel(Message message) =>
    message.senderRole != MessageSenderRole.student
    ? null
    : message.readAt == null
    ? '未読'
    : '既読';

/// レッスンの評価の点（契約では 1〜5）に添える言葉の目安。生徒ごとの評価の基準をそろえるためのもので、
/// 文言を変えるときはここだけを変える。
String ratingLabel(int rating) => switch (rating) {
  1 => '不満だった',
  2 => '少し物足りなかった',
  3 => 'ふつう',
  4 => 'よかった',
  5 => 'とてもよかった',
  _ => throw RangeError.range(rating, 1, 5, 'rating'),
};

/// 点と言葉の目安を合わせた表示。例: `4（よかった）`
String ratingWithLabel(int rating) => '$rating（${ratingLabel(rating)}）';

/// 評価の選択肢の 1 行（点と言葉の目安を全角の空白で並べる）。例: `4　よかった`
String ratingChoiceLabel(int rating) => '$rating　${ratingLabel(rating)}';

/// 通知の種類の文言。生徒に伝わるよう、いつ届く通知かで書く
String notificationKindLabel(NotificationKind kind) => switch (kind) {
  NotificationKind.bookingConfirmed => '予約が確定したとき',
  NotificationKind.bookingCancelledByHeadquarters => 'コーチのお休みで予約がキャンセルされたとき',
  NotificationKind.videoReviewReturned => '動画の添削が返ってきたとき',
  NotificationKind.messageReceived => '担当コーチからメッセージが届いたとき',
  NotificationKind.announcement => '本部からのお知らせが届いたとき',
  NotificationKind.lessonReminder => 'レッスンの前日と開始 1 時間前',
  NotificationKind.firstLessonFollowup => 'レッスン後のフォロー',
};

/// 月額契約のプランの名前
String subscriptionPlanLabel(SubscriptionPlan plan) => switch (plan) {
  SubscriptionPlan.standard => 'スタンダード',
  SubscriptionPlan.plus => 'プラス',
};

/// プランの選択肢の 1 行（名前と、`listSubscriptionPlans` が返したビデオ通話の暦月の上限を全角の空白で並べる）。
/// 例: `プラス　ビデオ通話 月 4 回`。上限を読めなかったときは [subscriptionPlanLabel] だけを出す
String subscriptionPlanChoiceLabel(SubscriptionPlanDetail detail) =>
    '${subscriptionPlanLabel(detail.plan)}　ビデオ通話 月 ${detail.liveLessonsPerMonth} 回';

/// プロフィールの月額契約の行の subtitle（端末のタイムゾーンで）。例: `プラン: スタンダード・10/30（金）から`。
/// 開始の日がわからなければ（この端末で始めた契約でない）プランだけ。例: `プラン: スタンダード`
String subscriptionSummaryLabel(SubscriptionPlan plan, {DateTime? startedAt}) =>
    [
      'プラン: ${subscriptionPlanLabel(plan)}',
      if (startedAt != null) '${_dayLabel(startedAt.toLocal())}から',
    ].join('・');

/// 今月のビデオ通話の残り回数（上限は契約プランで決まる）。例: `月 4 回のうち残り 3 回`
String liveLessonQuotaLabel(LiveLessonQuota quota) =>
    '月 ${quota.limit} 回のうち残り ${quota.remaining} 回';

/// グループレッスンの枠（定員 2 以上）の定員と残りの席。例: `グループ（定員 4 人・残り 2 席）`。
/// 定員 1（マンツーマン）の枠には出さないので null
String? slotSeatsLabel(Slot slot) => slot.capacity < 2
    ? null
    : 'グループ（定員 ${slot.capacity} 人・残り ${slot.remainingSeats} 席）';

/// コーチの評価の件数と平均（コーチを選ぶ手がかり）。例: `★ 4.2（12 件）`。平均はサーバーが小数第 2 位まで丸めた値を、
/// 小数第 1 位に四捨五入して出す。評価が 0 件なら `評価はまだありません`
String coachReviewSummaryLabel(CoachReviewSummary summary) =>
    _ratingLabel(summary.reviewCount, summary.averageRating) ?? '評価はまだありません';

/// コーチを探す一覧の行の評価の件数と平均。書き方は [coachReviewSummaryLabel] と同じ（例: `★ 4.2（12 件）`）で、
/// 評価が 0 件なら `評価なし`
String coachListingRatingLabel(CoachListing coach) =>
    _ratingLabel(coach.reviewCount, coach.averageRating) ?? '評価なし';

/// ホームのお気に入りのコーチの行の、提供スポーツと評価の件数と平均。スポーツは「、」でつなぎ、評価は [coachListingRatingLabel] と
/// 同じ書き方（0 件なら `評価なし`）。例: `テニス、野球・★ 4.2（12 件）`
String favoriteCoachSummaryLabel(FavoriteCoach coach) => [
  coach.sports.map(sportLabel).join('、'),
  _ratingLabel(coach.reviewCount, coach.averageRating) ?? '評価なし',
].join('・');

/// コーチの紹介のお気に入りの切り替えのボタン（押すとどうなるかで書く）
String favoriteToggleLabel(bool isFavorite) =>
    isFavorite ? 'お気に入りから外す' : 'お気に入りに入れる';

/// 評価の件数と平均（平均は小数第 1 位に四捨五入）。評価が 0 件なら null
String? _ratingLabel(int count, double? average) {
  if (count == 0 || average == null) return null;
  final rounded = (average * 10).round() / 10;
  return '★ ${rounded.toStringAsFixed(1)}（$count 件）';
}

/// コーチを探す一覧の行の、そのスポーツの公開中のレッスンメニューの数。例: `レッスンメニュー 3 件`
String coachListingLessonMenuCountLabel(CoachListing coach) =>
    'レッスンメニュー ${coach.publishedLessonMenuCount} 件';

/// コーチが受けた評価 1 件の点（admin-web の評価の一覧と同じ書き方）。例: `4 点（5 点満点）`
String coachReviewRatingLabel(int rating) => '$rating 点（5 点満点）';

/// コーチが受けた評価 1 件の下に出す、評価されたコーチの返信（`CoachReview.reply`）の見出し
const coachReviewReplyHeading = 'コーチからの返信';

/// 文字数の上限がある入力欄の、読み上げの文字数の残り。例: `残り 2000 文字`
String remainingCharactersLabel(int remaining) => '残り $remaining 文字';

/// キャンセルの確認で出す理由のチップの語（契約の値との対応はここ 1 か所。出す順は [StudentCancelReason.values] のまま）
String studentCancelReasonLabel(StudentCancelReason reason) => switch (reason) {
  StudentCancelReason.scheduleConflict => '予定が合わなくなった',
  StudentCancelReason.illnessOrInjury => '体調やけが',
  StudentCancelReason.coachMismatch => 'コーチと合わなかった',
  StudentCancelReason.appTrouble => 'アプリが使いにくい・うまく動かない',
  StudentCancelReason.other => 'そのほか',
};
