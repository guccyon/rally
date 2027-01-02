import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/error_message.dart';
import '../api/http_student_api.dart';
import '../api/models.dart';
import '../api/server_clock.dart';
import '../api/student_api.dart';
import '../api/student_cancel_answer.dart';
import '../session/draft_store.dart';
import '../session/session_store.dart';
import 'chat.dart';
import 'coach_profile.dart';
import 'coach_search.dart';
import 'favorite_coaches.dart';
import 'lesson_completions.dart';
import 'lesson_review.dart';
import 'next_actions.dart';
import 'notifications.dart';
import 'prejoin_check.dart';
import 'apply_booking_lateness.dart';
import 'apply_booking_practice.dart';
import 'lateness_outcome.dart';
import 'subscription.dart';

/// 一周シナリオ（体験予約 → 初回レッスン → 完了記録 → 評価 → 月額契約）とホーム・自分の予約・自分の動画・チャット・通知の受け取り設定・お知らせ・プロフィールの画面の段。
enum FlowStep {
  register,

  /// ホーム（登録後に最初に開く。これからの予約・今月のビデオ通話の残り・コーチとのやり取り・返ってきた添削・添削の依頼の入口）
  home,

  /// 生徒のスポーツのコーチの一覧（ホームから開く。状態は [CoachSearchState]）
  coachSearch,

  /// コーチの紹介（コーチの一覧の行から開く。状態は [CoachProfileState]）
  coachProfile,
  slotSearch,
  bookingPending,

  /// 入室前チェック（予約の確定から開始 5 分前を過ぎて開く。端末のカメラ・マイク・スピーカーを確かめ、開始時刻から入室する。
  /// 状態は [PrejoinCheckState]）
  prejoinCheck,
  liveLesson,
  videoSubmit,
  videoReview,
  lessonCompletion,

  /// 完了したレッスンの評価（1〜5 の点と一言）
  lessonReview,
  subscription,

  /// 担当コーチとのスレッドの一覧（登録後のどの段からも開け、閉じると開いた段に戻る）
  messageThreads,

  /// 1 つのスレッドのメッセージ
  messages,

  /// 通知の受け取り設定（登録後のどの段からも開け、閉じると開いた段に戻る）
  notificationSettings,

  /// お知らせの一覧（登録後のどの段からも開け、閉じると開いた段に戻る。開いたらすべて既読にする。状態は [NotificationsState]）。
  /// 行からは種類に応じて自分の予約・自分の動画・チャットを開く（閉じるとここに戻る）
  notifications,

  /// 自分のプロフィール（表示名を見て変える。登録後のどの段からも開け、閉じると開いた段に戻る）
  profile,

  /// 自分の予約の一覧（登録後のどの段からも開け、閉じると開いた段に戻る）
  myBookings,

  /// 自分が送った動画の一覧（登録後のどの段からも開け、閉じると開いた段に戻る）
  myVideos,

  /// 自分の動画の一覧かホームの「返ってきた添削」か受けたレッスンの動画添削の行から開いた、動画の添削結果（閉じると開いた段に戻る）
  myVideoReview,

  /// 受けたレッスン（完了したレッスンの一覧。ホームから開く。状態は [LessonCompletionsState]）。
  /// 行からはまだ評価していないレッスンの評価と、動画添削の添削結果を開く
  lessonCompletions,

  /// 受けたレッスンのまだ評価していない行から開いた、そのレッスンの評価（評価するレッスンは [LessonCompletionsState.reviewing]）
  lessonCompletionReview,

  /// 自分の予約の 1 件の「やりたいこと」を書く画面（自分の予約から開き、保存か閉じるで自分の予約に戻る。
  /// 開いた予約は [StudentFlowState.lessonGoalBookingId]、書きかけは [StudentFlowState.lessonGoalDraft]）
  lessonGoal;

  bool get isChat => this == messageThreads || this == messages;

  /// 一周シナリオの脇に開く画面（チャット・通知の受け取り設定・お知らせ・プロフィール・自分の予約・自分の動画）。
  /// ここからはアプリバーでほかの脇の画面を開かない（お知らせの行からは開く）
  bool get isAside =>
      isChat ||
      this == notificationSettings ||
      this == notifications ||
      this == profile ||
      this == myBookings ||
      this == myVideos ||
      this == myVideoReview;
}

/// 「やりたいこと」の保存に失敗した理由（書く画面が出す文を分ける）。409 の 2 つは書けなくなった（入れた文は残して読むだけ）
enum LessonGoalFailure {
  /// 409 `booking_already_started`（レッスンが始まった）
  started,

  /// 409 `invalid_booking_state`（予約がキャンセルされた）
  cancelled,

  /// ほか（通信の失敗など。入れた文を残してもう一度保存できる）
  other;

  /// 書けなくなった（「保存する」を出さず、欄は読むだけ）
  bool get locked => this != other;
}

/// ホームの欄（API ごとに読み、どれかが失敗しても他の欄は出す）
enum HomeSection {
  /// これからの予約（`listMyBookings`）
  bookings,

  /// 今月のビデオ通話の残り（`getMyEntitlement`）
  entitlement,

  /// コーチとのやり取り（`listMessageThreads`）
  threads,

  /// 返ってきた添削（`listMyVideos`）
  videos,

  /// お気に入りのコーチ（`listFavoriteCoaches`）
  favoriteCoaches,
}

/// 予約の確定待ちの画面で、予約をサーバーの記録（`listMyBookings`）から読み直した結果（ADR 0010 の決定 3）
enum BookingLookup {
  /// [StudentFlowState.booking] がサーバーの記録（作った・確定した・キャンセルした応答か、読み直したもの）
  ready,

  /// 予約の ID で開き、読んでいるところ
  loading,

  /// 読めなかった（通信・5xx）
  failed,

  /// 自分の予約に見つからない（他人の予約・消えた）
  notFound,
}

/// 添削の依頼（チャットの [ChatNotifier.requestVideoReview] と一周シナリオの [StudentFlowNotifier.submitVideo]）の結果
enum VideoReviewRequestResult {
  /// 受け付けられた
  sent,

  /// 選んだレッスンメニューを付けて 422 で断られた（選んだ後にメニューが変わったものと読み、メニューを読み直してある）
  menuRejected,

  /// それ以外の失敗（文言は [StudentFlowState.errorMessage]）
  failed,
}

/// 生徒アプリの状態（チャットの状態は [ChatState]、完了したレッスンの評価の状態は [LessonReviewState]、
/// 月額契約と受講権の状態は [SubscriptionState]、コーチを探す画面の状態は [CoachSearchState]、コーチの紹介の状態は
/// [CoachProfileState] に分けた。画面の段と busy・失敗の文言はここで 1 つ）。
/// 一覧をコンストラクタで写して持つので const では作らない。
class StudentFlowState {
  StudentFlowState({
    this.step = FlowStep.register,
    this.busy = false,
    this.errorMessage,
    this.accessToken,
    this.student,
    this.searchSport,
    this.searchCoach,
    this.slots,
    this.slotsFailed = false,
    this.coachReviewSummaries = const {},
    this.coachReviewSummaryFailures = const {},
    this.coachReviews = const {},
    this.coachReviewsFailures = const {},
    this.coachLessonMenus = const {},
    this.coachLessonMenusFailures = const {},
    this.bookedSlot,
    this.booking,
    this.openBookingId,
    this.bookingLookup = BookingLookup.ready,
    this.session,
    this.video,
    this.review,
    this.lesson,
    this.completing,
    this.homeFailures = const {},
    this.myBookingsLoadFailed = false,
    this.settingsReturnStep,
    this.subscriptionFromChat = false,
    this.subscriptionFromSlotSearch = false,
    this.subscriptionReturnStep = FlowStep.home,
    this.notificationSettings,
    this.profileReturnStep,
    this.bookingsReturnStep,
    this.myBookings,
    this.myBookingsLoadedAt,
    this.latenessStartedRejected = const {},
    this.canBookTrial,
    this.videosReturnStep,
    List<MyVideo>? myVideos,
    this.myVideoReview,
    this.videoReviewReturnStep,
    this.lessonGoalBookingId,
    this.lessonGoalDraft = '',
    this.lessonGoalFailure,
    this.lessonGoalSaved = false,
    // 渡した元のリストを後で変えても状態が変わらないよう、読み取り専用の写しを持つ
  }) : myVideos = myVideos == null ? null : List.unmodifiable(myVideos);

  final FlowStep step;

  /// 「やりたいこと」を書く画面で開いている予約の ID（[FlowStep.lessonGoal] のとき）
  final String? lessonGoalBookingId;

  /// 書く画面の欄の今の文（保存していない書きかけを含む。端末の戻るで確認を出すか決めるのに使う）
  final String lessonGoalDraft;

  /// 直前の保存の失敗（なければ null。開き直す・保存し直すと消える）
  final LessonGoalFailure? lessonGoalFailure;

  /// 保存した直後か（自分の予約の先頭に成功の知らせを出す。次の操作＝更新・別の画面へ移るで消える）
  final bool lessonGoalSaved;

  /// API を呼んでいる間は true（ボタンを押せなくする）
  final bool busy;

  /// 直前の操作の失敗（画面の文言）。次の操作で消える
  final String? errorMessage;

  /// 契約の bearerAuth。中身は解釈しない
  final String? accessToken;

  /// 登録した生徒（`registerAccount`）。プロフィールを開いたら `getMyStudentProfile`、表示名を変えたら
  /// `updateMyStudentProfile` の応答で置き換える（ホームの挨拶などはここの表示名を出す）
  final Student? student;

  /// スロットを絞ったスポーツ（未検索なら null）
  final Sport? searchSport;

  /// スロットを絞ったコーチ（コーチの紹介の「このコーチの空き枠を見る」から来たとき。絞っていなければ null）
  final SelectedCoach? searchCoach;

  /// 検索結果（`searchSlots`）。未検索・検索中・読めなかったときは null
  final List<Slot>? slots;

  /// 直前の検索（`searchSlots`）を読めなかった（検索の欄にその旨と読み直しのボタンを出す。失敗の文言は出さない）
  final bool slotsFailed;

  /// 検索結果のコーチの評価の件数と平均（`getCoachReviewSummary`。コーチの ID ごと）。検索のたびに読み直す
  final Map<String, CoachReviewSummary> coachReviewSummaries;

  /// 評価の件数と平均を読めなかったコーチの ID（検索結果は出し、評価の欄にだけその旨を出す）
  final Set<String> coachReviewSummaryFailures;

  /// 開いたコーチの評価の一覧（`listCoachReviews`。コーチの ID ごと。送った時刻の新しい順）。検索のたびに捨てる
  final Map<String, List<CoachReview>> coachReviews;

  /// 評価の一覧を読めなかったコーチの ID
  final Set<String> coachReviewsFailures;

  /// 開いたコーチの公開中のレッスンメニューのうち、生徒のスポーツのもの（`listCoachLessonMenus`。コーチの ID ごと。
  /// 作った時刻の古い順）。検索のたびに捨てる
  final Map<String, List<LessonMenu>> coachLessonMenus;

  /// レッスンメニューを読めなかったコーチの ID
  final Set<String> coachLessonMenusFailures;

  /// 添削の依頼で選べる、コーチの公開中の非同期レッスンのメニューのうち生徒のスポーツのもの（[coachLessonMenus] を
  /// 非同期で絞る。[sport] を渡せばそのスポーツでも絞る。作った時刻の古い順）。まだ読んでいなければ null
  List<LessonMenu>? asyncLessonMenusOf(String coachId, {Sport? sport}) =>
      coachLessonMenus[coachId]
          ?.where(
            (menu) =>
                menu.lessonType == LessonType.asyncLesson &&
                (sport == null || menu.sport == sport),
          )
          .toList(growable: false);

  /// 予約したスロット（動画の送付でスポーツを使う）。予約の ID で開いたときは `listMyBookings` の該当の予約のもの
  final Slot? bookedSlot;

  /// 予約の確定待ちの画面の予約（体験予約の直後は作った予約、自分の予約から開いたときはサーバーから読み直したもの）
  final Booking? booking;

  /// 予約の確定待ちの画面で開いている予約の ID（予約の ID で開いたとき。読めるまで [booking] は null）。
  /// null なら [booking] の ID
  final String? openBookingId;

  /// [booking] をサーバーの記録から読み直した結果
  final BookingLookup bookingLookup;
  final LiveLessonSession? session;
  final Video? video;
  final VideoReview? review;

  /// 完了を記録したレッスン（評価する対象。評価の状態は [LessonReviewState]）
  final Lesson? lesson;

  /// レッスンの完了の画面で記録する対象（通話セッションか動画の ID）。通話の終了・添削結果・ホームの「次にやること」から渡す
  /// （アプリの段に持っている通話や動画からは決めない。ADR 0010）
  final RecordLessonCompletionRequest? completing;

  /// ホームで読めなかった欄（その欄にだけ旨を出す）。ホームを読むたびに読み直す
  final Set<HomeSection> homeFailures;

  /// 自分の予約の画面で、一覧（listMyBookings）を読めなかったか。読めたら下ろす。
  /// 前に読んだ一覧（myBookings）は消さない（読み直しの失敗でも予約を見失わないため）
  final bool myBookingsLoadFailed;

  /// 通知の受け取り設定を閉じたときに戻る段（設定を開いた段）
  final FlowStep? settingsReturnStep;

  /// 月額契約の画面をチャット（契約の前に送れなかったときの「月額契約へ進む」）から開いたか。
  /// true なら、契約を始めたあとに開いていたスレッドへ戻る入口を出す（[ChatNotifier.returnFromSubscription]）
  final bool subscriptionFromChat;

  /// 月額契約の画面をスロットを探す画面（「体験はすでに使っています。…」の下の「月額契約へ進む」）から開いたか。
  /// true なら、契約を始めたあとにスロットを探す画面へ戻る入口を出す（[StudentFlowNotifier.returnFromSubscriptionToSlotSearch]）。
  /// ブラウザーの「戻る」（[StudentFlowNotifier.closeSubscription]）はこの印によらずホームへ戻る
  final bool subscriptionFromSlotSearch;

  /// 月額契約の画面で「戻る」を押したときに戻る段。脇の画面（プロフィールなど）から開いたらその画面、
  /// 一周の段（ホーム・レッスンの完了・スロットを探す画面など）から開いたらホーム（[StudentFlowNotifier.closeSubscription]）
  final FlowStep subscriptionReturnStep;

  /// 通知の受け取り設定（`getMyNotificationSettings`。未取得なら null）。
  /// 切り替えたときは保存を待たずに変え、保存に失敗したら元に戻す
  final NotificationSettings? notificationSettings;

  /// プロフィールを閉じたときに戻る段（プロフィールを開いた段）
  final FlowStep? profileReturnStep;

  /// 自分の予約の一覧を閉じたときに戻る段（一覧を開いた段）
  final FlowStep? bookingsReturnStep;

  /// 自分の予約（`listMyBookings`。未取得なら null）。キャンセルしたらその予約を応答で置き換える
  final List<MyBooking>? myBookings;

  /// 自分の予約の一覧を読めた時点の、サーバーに合わせた今（[StudentFlowNotifier.canWithdrawLateness] が境目と比べる。
  /// 今の時刻では比べ直さない）。まだ読めていなければ null
  final DateTime? myBookingsLoadedAt;

  /// 知らせる・取り消すのどちらかが 409 `booking_already_started` で断られた予約の ID（サーバーが「開始を過ぎた」と答えた予約）。
  /// 一覧を読み直せたら空にする。読み直しに失敗したら保つ。時計の代わりではなく、断られたという事実だけを持つ
  final Set<String> latenessStartedRejected;

  /// スロットを体験予約として予約するか。サーバーの判定（`listMyBookings` の `trial_available`。`createBooking` の
  /// 409 `trial_already_used` と同じ条件の否定）をそのまま持ち、予約や完了したレッスンの件数からアプリで数え直さない（ADR 0006）。
  /// 応答に `trial_available` が載っていないときは通常の予約（false）。自分の予約をまだ読めていない間は null で、
  /// スロットの予約ボタンは押せない（どちらの値でも推測では予約を作らない）
  final bool? canBookTrial;

  /// 自分の動画の一覧を閉じたときに戻る段（一覧を開いた段）
  final FlowStep? videosReturnStep;

  /// 自分が送った動画（`listMyVideos`。未取得なら null。送った時刻の新しい順）。
  /// コンストラクタでも copyWith でも、渡したリストの読み取り専用の写しを持つ（Riverpod を通さずに状態を変えさせない）
  final List<MyVideo>? myVideos;

  /// 自分の動画の一覧から開いた動画の添削（`getVideoReview`）。一周シナリオの [review] とは別に持つ
  final VideoReview? myVideoReview;

  /// [myVideoReview] の画面を閉じたときに戻る段（自分の動画の一覧・ホーム・受けたレッスン）
  final FlowStep? videoReviewReturnStep;

  /// `errorMessage` は引き継がない（渡さなければ消える）。[searchCoach] は [clearSearchCoach]、[slots] は [clearSlots]、
  /// [lesson] は [clearLesson]、[booking] は [clearBooking] で外す。
  StudentFlowState copyWith({
    FlowStep? step,
    bool? busy,
    String? errorMessage,
    String? accessToken,
    Student? student,
    Sport? searchSport,
    SelectedCoach? searchCoach,
    bool clearSearchCoach = false,
    List<Slot>? slots,
    bool clearSlots = false,
    bool? slotsFailed,
    Map<String, CoachReviewSummary>? coachReviewSummaries,
    Set<String>? coachReviewSummaryFailures,
    Map<String, List<CoachReview>>? coachReviews,
    Set<String>? coachReviewsFailures,
    Map<String, List<LessonMenu>>? coachLessonMenus,
    Set<String>? coachLessonMenusFailures,
    Slot? bookedSlot,
    Booking? booking,
    bool clearBooking = false,
    String? openBookingId,
    BookingLookup? bookingLookup,
    LiveLessonSession? session,
    Video? video,
    VideoReview? review,
    Lesson? lesson,
    bool clearLesson = false,
    RecordLessonCompletionRequest? completing,
    Set<HomeSection>? homeFailures,
    bool? myBookingsLoadFailed,
    FlowStep? settingsReturnStep,
    bool? subscriptionFromChat,
    bool? subscriptionFromSlotSearch,
    FlowStep? subscriptionReturnStep,
    NotificationSettings? notificationSettings,
    FlowStep? profileReturnStep,
    FlowStep? bookingsReturnStep,
    List<MyBooking>? myBookings,
    DateTime? myBookingsLoadedAt,
    Set<String>? latenessStartedRejected,
    bool? canBookTrial,
    FlowStep? videosReturnStep,
    List<MyVideo>? myVideos,
    VideoReview? myVideoReview,
    FlowStep? videoReviewReturnStep,
    String? lessonGoalBookingId,
    String? lessonGoalDraft,
    LessonGoalFailure? lessonGoalFailure,
    bool clearLessonGoalFailure = false,
    bool? lessonGoalSaved,
  }) => StudentFlowState(
    step: step ?? this.step,
    lessonGoalBookingId: lessonGoalBookingId ?? this.lessonGoalBookingId,
    lessonGoalDraft: lessonGoalDraft ?? this.lessonGoalDraft,
    lessonGoalFailure: clearLessonGoalFailure
        ? null
        : lessonGoalFailure ?? this.lessonGoalFailure,
    // 知らせは次の操作（別の画面へ移る・一覧を読み直す）まで残す
    lessonGoalSaved:
        lessonGoalSaved ??
        (step != null && step != FlowStep.myBookings
            ? false
            : this.lessonGoalSaved),
    busy: busy ?? this.busy,
    errorMessage: errorMessage,
    accessToken: accessToken ?? this.accessToken,
    student: student ?? this.student,
    searchSport: searchSport ?? this.searchSport,
    searchCoach: clearSearchCoach ? null : searchCoach ?? this.searchCoach,
    slots: clearSlots ? null : slots ?? this.slots,
    slotsFailed: slotsFailed ?? this.slotsFailed,
    coachReviewSummaries: coachReviewSummaries ?? this.coachReviewSummaries,
    coachReviewSummaryFailures:
        coachReviewSummaryFailures ?? this.coachReviewSummaryFailures,
    coachReviews: coachReviews ?? this.coachReviews,
    coachReviewsFailures: coachReviewsFailures ?? this.coachReviewsFailures,
    coachLessonMenus: coachLessonMenus ?? this.coachLessonMenus,
    coachLessonMenusFailures:
        coachLessonMenusFailures ?? this.coachLessonMenusFailures,
    bookedSlot: bookedSlot ?? this.bookedSlot,
    booking: clearBooking ? null : booking ?? this.booking,
    openBookingId: openBookingId ?? this.openBookingId,
    bookingLookup: bookingLookup ?? this.bookingLookup,
    session: session ?? this.session,
    video: video ?? this.video,
    review: review ?? this.review,
    lesson: clearLesson ? null : lesson ?? this.lesson,
    completing: completing ?? this.completing,
    homeFailures: homeFailures ?? this.homeFailures,
    myBookingsLoadFailed: myBookingsLoadFailed ?? this.myBookingsLoadFailed,
    settingsReturnStep: settingsReturnStep ?? this.settingsReturnStep,
    subscriptionFromChat: subscriptionFromChat ?? this.subscriptionFromChat,
    subscriptionFromSlotSearch:
        subscriptionFromSlotSearch ?? this.subscriptionFromSlotSearch,
    subscriptionReturnStep:
        subscriptionReturnStep ?? this.subscriptionReturnStep,
    notificationSettings: notificationSettings ?? this.notificationSettings,
    profileReturnStep: profileReturnStep ?? this.profileReturnStep,
    bookingsReturnStep: bookingsReturnStep ?? this.bookingsReturnStep,
    // 外から書き換えて state = を通さずに状態を変えられないよう、読み取り専用で持つ（const のコンストラクタでは包めないので copyWith で包む）
    myBookings: myBookings != null
        ? List.unmodifiable(myBookings)
        : this.myBookings,
    myBookingsLoadedAt: myBookingsLoadedAt ?? this.myBookingsLoadedAt,
    latenessStartedRejected:
        latenessStartedRejected ?? this.latenessStartedRejected,
    canBookTrial: canBookTrial ?? this.canBookTrial,
    videosReturnStep: videosReturnStep ?? this.videosReturnStep,
    myVideos: myVideos ?? this.myVideos,
    myVideoReview: myVideoReview ?? this.myVideoReview,
    videoReviewReturnStep: videoReviewReturnStep ?? this.videoReviewReturnStep,
  );
}

/// 接続先。`flutter run --dart-define=RALLY_API_URL=...` で変える（既定はバックエンドの既定の待ち受け）。
/// `/api` のような相対の値は、開いたページのオリジンからの相対として解く（Web 版の出荷用イメージは
/// 同じオリジンの `/api/*` をバックエンドへ中継する。`Dockerfile`）。
const _apiBaseUrl = String.fromEnvironment(
  'RALLY_API_URL',
  defaultValue: 'http://127.0.0.1:8080',
);

/// 画面が使う API。テストではモックに差し替える。
final studentApiProvider = Provider<StudentApi>(
  (ref) => HttpStudentApi(
    baseUrl: Uri.base.resolve(_apiBaseUrl),
    accessToken: () => ref.read(studentFlowProvider).accessToken,
  ),
);

/// サーバーに合わせた時計（端末の時計と、応答の Date ヘッダーから出したずれ）。ずれはここ 1 か所で持ち、
/// 自分の予約の一覧（`listMyBookings`）を読んだときと、入室（`startLiveLessonSession`）が 409 `slot_not_started` だったときに合わせ直す。
/// テストでは端末の時計を差し替えた [ServerClock] を渡す。
final serverClockProvider = NotifierProvider<ServerClockNotifier, ServerClock>(
  ServerClockNotifier.new,
);

class ServerClockNotifier extends Notifier<ServerClock> {
  ServerClockNotifier([this._initial]);

  final ServerClock? _initial;

  @override
  ServerClock build() => _initial ?? const ServerClock(DateTime.now);

  /// ずれを応答の Date から出した [offset] に合わせ直す。null（Date がない・読めない）なら今のまま
  void adjust(Duration? offset) => state = state.adjustedTo(offset);
}

/// 今の時刻（サーバーに合わせた時計 [serverClockProvider]）。予約が始まったか・入室前チェックを開けるか・入室できるか・
/// キャンセルで回数を使うかの表示に使う。テストでは固定の時刻に差し替える。
final clockProvider = Provider<DateTime Function()>(
  (ref) => ref.watch(serverClockProvider).now,
);

/// コーチの入室を待つあいだ（[LiveLessonSession.awaitingCoach]）に通話セッションを取り直す間隔（`getLiveLessonSession`）。
/// 待機から通話中への切り替えはこの間隔ぶん遅れる。値はここ 1 か所で持つ（ADR 0015）
const liveLessonAwaitingCoachRefetchInterval = Duration(seconds: 5);

final studentFlowProvider =
    NotifierProvider<StudentFlowNotifier, StudentFlowState>(
      StudentFlowNotifier.new,
    );

/// 画面の操作。チャットと評価と契約・受講権のほかの API を呼ぶのはここだけで、画面は state を表示してこのメソッドを呼ぶ
/// （チャットの操作は [ChatNotifier]、完了したレッスンの評価の操作は [LessonReviewNotifier]、月額契約と受講権の操作は [SubscriptionNotifier]。
/// 段の移動と busy・失敗の文言はここの [moveTo] と [run] を使う）。
class StudentFlowNotifier extends Notifier<StudentFlowState> {
  /// [initial] はテストで途中の画面から始めるときに渡す。
  StudentFlowNotifier([StudentFlowState? initial])
    : _initial = initial ?? StudentFlowState();

  final StudentFlowState _initial;

  @override
  StudentFlowState build() {
    // 同じブラウザーのほかのタブでログアウトした・別の生徒が登録したら、このタブも前の生徒の状態を捨て、残った登録の結果があればその人のホームにする（#1669・#1805）
    final changes = ref
        .read(sessionStoreProvider)
        .changesElsewhere
        .listen((_) => _followSessionElsewhere());
    ref.onDispose(changes.cancel);
    ref.onDispose(() => _awaitingCoachRefetch?.cancel());
    return _initial;
  }

  /// コーチの入室待ちのあいだの次の取り直し（[_followCoachJoin]）
  Timer? _awaitingCoachRefetch;

  /// 持っている通話セッションがコーチの入室待ちなら、[liveLessonAwaitingCoachRefetchInterval] のあとに取り直す。
  /// 応答を受けてから次を決めるので、取り直しは重ならない。待機でなくなったら（コーチの入室・通話の終了・別のセッション・
  /// 状態を捨てた）止める。取り直しに失敗しても文言は出さず、待機のまま次の間隔で取り直す
  void _followCoachJoin() {
    _awaitingCoachRefetch?.cancel();
    final waiting = state.session;
    if (waiting == null || !waiting.awaitingCoach) return;
    _awaitingCoachRefetch = Timer(
      liveLessonAwaitingCoachRefetchInterval,
      () async {
        bool stillWaiting() =>
            ref.mounted &&
            state.session?.sessionId == waiting.sessionId &&
            state.session!.awaitingCoach;
        if (!stillWaiting()) return;
        try {
          final session = await _api.getLiveLessonSession(waiting.sessionId);
          if (!stillWaiting()) return;
          // 取り直しは画面の操作ではないので、出ている失敗の文言は消さない
          state = state.copyWith(
            session: session,
            errorMessage: state.errorMessage,
          );
        } on StudentApiException {
          // 待機のまま次の間隔で取り直す
        }
        if (stillWaiting()) _followCoachJoin();
      },
    );
  }

  StudentApi get _api => ref.read(studentApiProvider);

  /// `registerAccount`。登録したらホームへ（ホームの欄を読んでおく）。
  Future<void> register({
    required String email,
    required String displayName,
    required Sport sport,
  }) => run(() async {
    final response = await _api.registerAccount(
      RegisterAccountRequest(
        email: email,
        displayName: displayName,
        sport: sport,
      ),
    );
    state = state.copyWith(
      accessToken: response.accessToken,
      student: response.student,
      step: FlowStep.home,
    );
    _rememberSession();
    await _loadHome();
  });

  /// 起動したときに、端末に残した登録の結果（[sessionStoreProvider]）があれば同じ生徒でホームから始める。
  /// 残していなければ登録の画面のまま。段・予約・通話セッションは残していないので、ホームの欄（と次にやること）は
  /// サーバーから読む（ADR 0010）。最初に `getMyStudentProfile` でトークンを確かめて生徒を読み直し、401 なら残したものを消して
  /// 登録の画面にし、「ログインの有効期限が切れました。登録からやり直してください。」を出す。通信の失敗などそれ以外は、残した生徒のままホームの欄を読む（読めない欄はホームが出す）
  Future<void> resumeSavedSession() async {
    final saved = ref.read(sessionStoreProvider).read();
    if (saved == null) return;
    state = state.copyWith(
      accessToken: saved.accessToken,
      student: saved.student,
      step: FlowStep.home,
    );
    await run(() async {
      try {
        final student = await _api.getMyStudentProfile();
        if (!ref.mounted) return;
        state = state.copyWith(student: student);
        _rememberSession();
      } on StudentApiException catch (e) {
        if (e.statusCode == 401) {
          ref.read(sessionStoreProvider).clear();
          ref.read(draftStoreProvider).clear();
          // 投げ直して、run が busy を外し、登録の画面に理由の文言（[errorMessageOf] の unauthorized）を出す。
          // 文言がないと、登録が消えたと思って新しいアカウントを作り直すおそれがある
          state = StudentFlowState(busy: true);
          rethrow;
        }
      }
      // 端末に残した送る前の相談を、ホームの欄を読む前に戻す（401 のときはここに来ない）
      ref
          .read(chatProvider.notifier)
          .restoreDrafts(
            ref.read(draftStoreProvider).read(saved.student.studentId),
          );
      await _loadHome();
    });
  }

  /// 今のトークンと生徒を端末に残す（開き直したときに [resumeSavedSession] が読む）。段などほかの状態は残さない
  void _rememberSession() {
    final accessToken = state.accessToken;
    final student = state.student;
    if (accessToken == null || student == null) return;
    ref
        .read(sessionStoreProvider)
        .save(SavedSession(accessToken: accessToken, student: student));
  }

  /// ホームへ戻る（欄を読み直す）
  Future<void> goHome() {
    state = state.copyWith(step: FlowStep.home);
    return run(_loadHome);
  }

  /// ホームの欄を読み直す
  Future<void> refreshHome() => run(_loadHome);

  /// アプリやタブが前面に戻ったときに、月額契約への入口を出す元と、ホームでは「これからの予約」を読み直す
  /// （別のタブや端末で契約・予約の確定・キャンセルをしたかもしれない。ADR 0010。#1729）。
  /// 受講権（`getMyEntitlement`）と「次にやること」（[NextActionsNotifier.load]。「月額契約へ進む」も出す）を並べて読み、
  /// ホームでは自分の予約（`listMyBookings`）も並べて読む（「次にやること」「今月のビデオ通話」「これからの予約」を同じ記録に揃える）。
  /// busy にせず、失敗の文言も出さない。ホームでは、読めなかった欄（今月のビデオ通話・これからの予約）にだけ旨を出し（[StudentFlowState.homeFailures]）、
  /// 読めたら下ろす。ほかの段では [SubscriptionNotifier.refreshEntitlement] だけ。登録の前は何もしない
  Future<void> refreshOnResume() async {
    if (state.student == null) return;
    await Future.wait([
      _refreshHomeOnResume(),
      ref.read(nextActionsProvider.notifier).load(),
    ]);
  }

  Future<void> _refreshHomeOnResume() async {
    final subscription = ref.read(subscriptionProvider.notifier);
    if (state.step != FlowStep.home) return subscription.refreshEntitlement();
    final failures = <HomeSection>{};
    Future<void> load(HomeSection section, Future<void> Function() read) async {
      try {
        await read();
      } on StudentApiException {
        failures.add(section);
      }
    }

    await Future.wait([
      load(HomeSection.entitlement, subscription.loadEntitlement),
      load(HomeSection.bookings, _loadMyBookings),
    ]);
    if (!ref.mounted) return;
    state = state.copyWith(
      homeFailures: Set.unmodifiable({
        for (final section in state.homeFailures)
          if (section != HomeSection.entitlement &&
              section != HomeSection.bookings)
            section,
        ...failures,
      }),
    );
  }

  /// ホームの欄（自分の予約・受講権（[SubscriptionNotifier.loadEntitlement]）・スレッド（[ChatNotifier.loadThreads]）・自分の動画・
  /// お気に入りのコーチ（[FavoriteCoachesNotifier.loadForHome]））と、
  /// アプリバーのお知らせのしるし（[NotificationsNotifier.loadForHome]。読めなければしるしを出さないだけ）と、
  /// 「次にやること」（[NextActionsNotifier.load]。読めなければその欄にだけ旨を出す）と、
  /// 「次のレッスンを予約する」の入口のための受けたレッスン（[LessonCompletionsNotifier.loadForHome]。読めなければ入口を出さないだけ）を
  /// 並べて読む。どれかが失敗しても他の欄は出す（失敗した欄を [StudentFlowState.homeFailures] に入れるだけで、失敗の文言は出さない）。
  /// 受講権の 404 は失敗ではなく、月額契約の前（[SubscriptionState.noEntitlement]）
  Future<void> _loadHome() async {
    final failures = <HomeSection>{};
    Future<void> load(HomeSection section, Future<void> Function() read) async {
      try {
        await read();
      } on StudentApiException {
        failures.add(section);
      }
    }

    await Future.wait([
      load(HomeSection.bookings, _loadMyBookings),
      load(
        HomeSection.entitlement,
        ref.read(subscriptionProvider.notifier).loadEntitlement,
      ),
      load(HomeSection.threads, ref.read(chatProvider.notifier).loadThreads),
      load(HomeSection.videos, _loadMyVideos),
      load(
        HomeSection.favoriteCoaches,
        ref.read(favoriteCoachesProvider.notifier).loadForHome,
      ),
      ref.read(notificationsProvider.notifier).loadForHome(),
      ref.read(lessonCompletionsProvider.notifier).loadForHome(),
      ref.read(nextActionsProvider.notifier).load(),
    ]);
    if (!ref.mounted) return;
    state = state.copyWith(homeFailures: Set.unmodifiable(failures));
  }

  /// 自分の予約を「これから」と「これまで」に分ける（ホームと自分の予約の画面が使う、分け方と並べ方の 1 か所）。
  /// upcoming: [canCancel] が真（キャンセル済みでなく、まだ始まっていない）の予約を開始の近い順に。
  ///           同じ開始は API の並びの逆（= 予約の作成の古い順）。先頭が次のレッスン。
  /// past: それ以外（キャンセル済み・開始を過ぎたもの。確定待ちのまま始まったものも含む）を API が返した順のまま（開始の新しい順）。
  /// まだ読んでいない（null）なら両方とも空
  ({List<MyBooking> upcoming, List<MyBooking> past}) myBookingSections() {
    final all = state.myBookings ?? const <MyBooking>[];
    // List.sort は安定を約束しないので、API の並びの添字を添えて比べる
    final upcoming = <(int, MyBooking)>[];
    final past = <MyBooking>[];
    for (final (index, item) in all.indexed) {
      if (canCancel(item.booking)) {
        upcoming.add((index, item));
      } else {
        past.add(item);
      }
    }
    upcoming.sort((a, b) {
      final byStart = a.$2.booking.startsAt.compareTo(b.$2.booking.startsAt);
      return byStart != 0 ? byStart : b.$1.compareTo(a.$1);
    });
    return (upcoming: [for (final (_, item) in upcoming) item], past: past);
  }

  /// これからの予約（キャンセル済みでなく、まだ始まっていないもの）を開始の近い順に [limit] 件まで
  List<MyBooking> upcomingBookings({int limit = 3}) =>
      myBookingSections().upcoming.take(limit).toList();

  /// 返却済み（添削が返ってきた）かの判定。ホームと自分の動画の一覧で共通
  bool _isReturnedVideo(MyVideo v) =>
      v.reviewStatus == VideoReviewStatus.returned;

  /// ホームに出す返ってきた添削: 返却済みの動画を、返却の新しい順に [limit] 件まで
  List<MyVideo> returnedVideos({int limit = 3}) {
    DateTime returnedAt(MyVideo video) => video.returnedAt ?? video.submittedAt;
    final returned = [
      for (final video in state.myVideos ?? const <MyVideo>[])
        if (_isReturnedVideo(video)) video,
    ]..sort((a, b) => returnedAt(b).compareTo(returnedAt(a)));
    return returned.take(limit).toList();
  }

  /// 自分の動画の一覧の 2 つの欄。返却済み（[returnedVideos] と同じ条件: reviewStatus が returned）と、それ以外（添削待ち）に分ける。
  /// 欄の中は `listMyVideos` の順（送った新しい順）のまま並べ替えない
  ({List<MyVideo> returned, List<MyVideo> waiting}) myVideoSections() {
    final videos = state.myVideos ?? const <MyVideo>[];
    return (
      returned: [
        for (final v in videos)
          if (_isReturnedVideo(v)) v,
      ],
      waiting: [
        for (final v in videos)
          if (!_isReturnedVideo(v)) v,
      ],
    );
  }

  /// スロット検索へ（生徒のスポーツで絞って検索しておく）。[coach] を渡せばそのコーチの枠に絞り、
  /// スポーツはコーチの紹介を開いたスポーツ（[SelectedCoach.sport]）にする。渡さなければコーチの絞り込みを外す
  Future<void> goToSlotSearch({SelectedCoach? coach}) {
    state = state.copyWith(
      step: FlowStep.slotSearch,
      searchCoach: coach,
      clearSearchCoach: coach == null,
    );
    return run(
      () => Future.wait([
        _search(coach?.sport ?? state.searchSport ?? state.student!.sport),
        _refreshMyBookingsQuietly(),
      ]),
    );
  }

  /// 予約のボタンを体験予約にするか（[StudentFlowState.canBookTrial]）を今のサーバーの記録で決めるため、自分の予約を読み直す。
  /// 読めなければ前に読んだ予約のまま（失敗の文言は出さない）
  Future<void> _refreshMyBookingsQuietly() async {
    try {
      await _loadMyBookings();
    } on StudentApiException {
      return;
    }
  }

  /// `searchSlots`。スポーツで絞る（コーチで絞っていればそのまま絞る）。
  /// 体験予約できるか（[StudentFlowState.canBookTrial]）をまだ読めていなければ、自分の予約も読んで決める
  Future<void> searchSlots(Sport sport) => run(
    () => Future.wait([
      _search(sport),
      if (state.canBookTrial == null) _refreshMyBookingsQuietly(),
    ]),
  );

  /// コーチの絞り込みを外して、今のスポーツで探し直す
  Future<void> clearSearchCoach() {
    state = state.copyWith(clearSearchCoach: true);
    return run(() => _search(state.searchSport ?? state.student!.sport));
  }

  /// 読めなかった検索を、同じスポーツとコーチの絞り込みで探し直す
  Future<void> retrySlotSearch() =>
      run(() => _search(state.searchSport ?? state.student!.sport));

  /// スロットを探し、出てきたコーチの評価の件数と平均（`getCoachReviewSummary`）を読む。
  /// 探している間は前の検索結果を外す（別のスポーツ・コーチの枠を出したままにしない）。検索を読めなければ
  /// [StudentFlowState.slotsFailed] にするだけで、失敗の文言は出さない。
  /// 評価を読めなくても検索結果は出す（そのコーチを [StudentFlowState.coachReviewSummaryFailures] に入れるだけで、失敗の文言は出さない）
  Future<void> _search(Sport sport) async {
    state = state.copyWith(
      searchSport: sport,
      clearSlots: true,
      slotsFailed: false,
    );
    final SlotPage page;
    try {
      page = await _api.searchSlots(
        sport: sport,
        coachId: state.searchCoach?.coachId,
      );
    } on StudentApiException {
      if (ref.mounted) state = state.copyWith(slotsFailed: true);
      return;
    }
    if (!ref.mounted) return;
    state = state.copyWith(
      slots: page.items,
      coachReviewSummaries: const {},
      coachReviewSummaryFailures: const {},
      coachReviews: const {},
      coachReviewsFailures: const {},
      coachLessonMenus: const {},
      coachLessonMenusFailures: const {},
    );
    final coachIds = {for (final slot in page.items) slot.coachId};
    final summaries = <String, CoachReviewSummary>{};
    final failures = <String>{};
    Future<void> load(String coachId) async {
      try {
        summaries[coachId] = await _api.getCoachReviewSummary(coachId);
      } on StudentApiException {
        failures.add(coachId);
      }
    }

    await Future.wait(coachIds.map(load));
    if (!ref.mounted) return;
    state = state.copyWith(
      coachReviewSummaries: Map.unmodifiable(summaries),
      coachReviewSummaryFailures: Set.unmodifiable(failures),
    );
  }

  /// コーチの評価の一覧（`listCoachReviews`）を読む。検索結果の操作を止めないよう、busy にせず失敗の文言も出さない
  /// （読めなければそのコーチを [StudentFlowState.coachReviewsFailures] に入れ、評価の欄にだけその旨を出す）。
  Future<void> loadCoachReviews(String coachId) async {
    state = state.copyWith(
      errorMessage: state.errorMessage,
      coachReviewsFailures: Set.unmodifiable(
        state.coachReviewsFailures.difference({coachId}),
      ),
    );
    try {
      final list = await _api.listCoachReviews(coachId);
      if (!ref.mounted) return;
      state = state.copyWith(
        errorMessage: state.errorMessage,
        coachReviews: Map.unmodifiable({
          ...state.coachReviews,
          coachId: list.reviews,
        }),
      );
    } on StudentApiException {
      if (!ref.mounted) return;
      state = state.copyWith(
        errorMessage: state.errorMessage,
        coachReviewsFailures: Set.unmodifiable({
          ...state.coachReviewsFailures,
          coachId,
        }),
      );
    }
  }

  /// コーチの公開中のレッスンメニュー（`listCoachLessonMenus`）を、生徒のスポーツで絞って読む。[loadCoachReviews] と同じく
  /// busy にせず失敗の文言も出さない（読めなければそのコーチを [StudentFlowState.coachLessonMenusFailures] に入れ、
  /// メニューの欄にだけその旨を出す）。
  Future<void> loadCoachLessonMenus(String coachId) async {
    state = state.copyWith(
      errorMessage: state.errorMessage,
      coachLessonMenusFailures: Set.unmodifiable(
        state.coachLessonMenusFailures.difference({coachId}),
      ),
    );
    try {
      final list = await _api.listCoachLessonMenus(
        coachId,
        sport: state.student!.sport,
      );
      if (!ref.mounted) return;
      state = state.copyWith(
        errorMessage: state.errorMessage,
        coachLessonMenus: Map.unmodifiable({
          ...state.coachLessonMenus,
          coachId: list.lessonMenus,
        }),
      );
    } on StudentApiException {
      if (!ref.mounted) return;
      state = state.copyWith(
        errorMessage: state.errorMessage,
        coachLessonMenusFailures: Set.unmodifiable({
          ...state.coachLessonMenusFailures,
          coachId,
        }),
      );
    }
  }

  /// `createBooking`。サーバーの判定で体験予約できれば体験予約（[StudentFlowState.canBookTrial]）、できなければ通常の予約。
  /// 作成直後は pending なので確定待ちへ。409 `trial_already_used`（読んだ予約が古かった）なら、失敗の文言を出したうえで
  /// 自分の予約を読み直し、ボタンを通常の予約に切り替える。
  /// 409 `slot_already_booked`（先に取られた）なら、失敗の文言を出したうえで検索を読み直し、その枠を一覧から外す
  /// 自分の予約をまだ読めていない（[StudentFlowState.canBookTrial] が null）ときは、先に自分の予約を読んでから決める
  /// （読めなければ失敗の文言を出して予約を作らない。予約の件数からは数え直さない）
  Future<void> bookSlot(Slot slot) => run(() async {
    if (state.canBookTrial == null) await _loadMyBookings();
    final trial = state.canBookTrial ?? false;
    final Booking booking;
    try {
      booking = await _api.createBooking(
        CreateBookingRequest(slotId: slot.slotId, isTrial: trial),
      );
    } on StudentApiException catch (e) {
      if (e.error?.code == ErrorCode.trialAlreadyUsed) {
        await _refreshMyBookingsQuietly();
      } else if (e.error?.code == ErrorCode.slotAlreadyBooked) {
        // 先に取られた枠を一覧から外すため、今のスポーツ・コーチで検索を読み直す（文言は run が残す）
        await _search(state.searchSport ?? state.student!.sport);
      }
      rethrow;
    }
    state = state.copyWith(
      bookedSlot: slot,
      booking: booking,
      openBookingId: booking.bookingId,
      bookingLookup: BookingLookup.ready,
      step: FlowStep.bookingPending,
    );
  });

  /// 予約の確定待ちの画面を予約の ID で開き、`listMyBookings` からその予約を読み直す（自分の予約の「内容を確かめて確定する」。
  /// ADR 0010 の決定 3）。確定は呼ばない（中身を見せた画面で押す）。読めるまで別の予約の中身は出さない
  Future<void> openBooking(String bookingId) {
    if (state.busy) return Future.value();
    state = state.copyWith(
      step: FlowStep.bookingPending,
      clearBooking: state.booking?.bookingId != bookingId,
      openBookingId: bookingId,
      bookingLookup: BookingLookup.loading,
    );
    return run(() => _reloadBooking(bookingId));
  }

  /// 予約の確定待ちの画面の予約を、サーバーの記録から読み直す（脇の画面でキャンセル・確定していても合うように）
  Future<void> refreshBooking() {
    final bookingId = state.openBookingId ?? state.booking?.bookingId;
    if (bookingId == null) return Future.value();
    return run(() => _reloadBooking(bookingId));
  }

  /// `listMyBookings` を読み、[bookingId] の予約で [StudentFlowState.booking] と予約したスロットを置き換える。
  /// 読めなければ [BookingLookup.failed]、見つからなければ [BookingLookup.notFound] にする（失敗の文言は出さず、画面にその旨を出す）
  Future<void> _reloadBooking(String bookingId) async {
    try {
      await _loadMyBookings();
    } on StudentApiException {
      if (ref.mounted) {
        state = state.copyWith(bookingLookup: BookingLookup.failed);
      }
      return;
    }
    if (!ref.mounted) return;
    final item = (state.myBookings ?? const <MyBooking>[])
        .where((item) => item.booking.bookingId == bookingId)
        .firstOrNull;
    state = item == null
        ? state.copyWith(bookingLookup: BookingLookup.notFound)
        : state.copyWith(
            booking: item.booking,
            bookedSlot: item.slot,
            bookingLookup: BookingLookup.ready,
          );
  }

  /// `confirmBooking`。409 `invalid_booking_state`（ほかの画面や端末でキャンセル・確定していた）なら、失敗の文言は出さずに
  /// 予約を読み直し、画面をサーバーの今の状態にする
  Future<void> confirmBooking() => run(() async {
    final bookingId = state.booking!.bookingId;
    final Booking booking;
    try {
      booking = await _api.confirmBooking(bookingId);
    } on StudentApiException catch (e) {
      if (e.error?.code != ErrorCode.invalidBookingState) rethrow;
      await _reloadBooking(bookingId);
      return;
    }
    state = state.copyWith(booking: booking);
  });

  /// 予約の確定待ちの画面の「この予約をキャンセルする」（`cancelBooking`）。キャンセルできたらホームへ戻って true を返す。
  /// 409 `invalid_booking_state` なら、サーバーの文言を出したうえで予約を読み直す
  Future<bool> cancelOpenBooking({StudentCancelAnswer? answer}) async {
    var cancelled = false;
    await run(() async {
      final bookingId = state.booking!.bookingId;
      final Booking booking;
      try {
        booking = await _api.cancelBooking(bookingId, answer: answer);
      } on StudentApiException catch (e) {
        if (e.error?.code == ErrorCode.invalidBookingState) {
          await _reloadBooking(bookingId);
        }
        rethrow;
      }
      cancelled = true;
      state = state.copyWith(booking: booking, step: FlowStep.home);
      await _loadHome();
    });
    return cancelled;
  }

  /// 予約の ID で予約を読み直してから、確定済みならビデオ通話の入室前チェックを開く（ホームの「次にやること」の「ビデオ通話で受ける」）。
  /// 開始 5 分前より前・もう確定済みでないときは、予約の画面にその予約の今の状態を出す
  Future<void> openPrejoinCheckFor(String bookingId) async {
    if (await _resumeConfirmedBooking(bookingId)) {
      ref.read(prejoinCheckProvider.notifier).open();
    }
  }

  /// 予約の ID で予約を読み直してから、確定済みなら初回レッスンを動画の送付で受ける（ホームの「次にやること」の「動画を送って添削を受ける」）
  Future<void> chooseVideoFor(String bookingId) async {
    if (await _resumeConfirmedBooking(bookingId)) chooseVideo();
  }

  /// 予約の画面を開いて予約を読み直し、確定済みなら true
  Future<bool> _resumeConfirmedBooking(String bookingId) async {
    if (state.busy) return false;
    await openBooking(bookingId);
    if (!ref.mounted) return false;
    return state.step == FlowStep.bookingPending &&
        state.bookingLookup == BookingLookup.ready &&
        state.booking?.bookingId == bookingId &&
        state.booking?.status == BookingStatus.confirmed;
  }

  /// 確定待ちの予約を確定できるか（自分の予約の「内容を確かめて確定する」を出すか）。確定待ちで、まだ始まっていない予約だけ
  bool canConfirm(Booking booking) =>
      booking.status == BookingStatus.pending && canCancel(booking);

  /// 受け方を選べるか（サーバーから読み直した予約が確定済みのときだけ。キャンセル済みの予約のレッスンには進めない。#1364）
  bool get canChooseLesson =>
      state.bookingLookup == BookingLookup.ready &&
      state.booking?.status == BookingStatus.confirmed;

  /// 初回レッスンを動画の送付で受ける（確定済みの予約だけ。キャンセルした予約からは送らない。#1364）
  void chooseVideo() {
    if (!canChooseLesson) return;
    state = state.copyWith(step: FlowStep.videoSubmit);
  }

  /// `startLiveLessonSession`（映像はモックなので接続はしない）。コーチの入室待ちなら取り直しを始める（[_followCoachJoin]）
  Future<void> startCall() => run(() async {
    final session = await _api.startLiveLessonSession(
      StartLiveLessonSessionRequest(bookingId: state.booking!.bookingId),
    );
    state = state.copyWith(session: session);
    _followCoachJoin();
  });

  /// 入室前チェックの「入室する」（`startLiveLessonSession`）。通ったらビデオ通話へ移って true を返す。
  /// コーチの入室待ちなら取り直しを始める（[_followCoachJoin]）。
  /// 応答の前に入室前チェックから戻っていたら応答を捨てる（段を移さない）。失敗の文言は [StudentFlowState.errorMessage]
  /// 409 `slot_not_started`（サーバーの時刻ではまだ開始前）なら、その応答の Date で時計のずれを合わせ直す（入室は繰り返し送らない）。
  Future<bool> joinLiveLesson() async {
    var joined = false;
    await run(() async {
      final LiveLessonSession session;
      try {
        session = await _api.startLiveLessonSession(
          StartLiveLessonSessionRequest(bookingId: state.booking!.bookingId),
        );
      } on StudentApiException catch (e) {
        if (e.error?.code == ErrorCode.slotNotStarted) {
          ref.read(serverClockProvider.notifier).adjust(e.clockOffset);
        }
        rethrow;
      }
      if (!ref.mounted || state.step != FlowStep.prejoinCheck) return;
      state = state.copyWith(session: session, step: FlowStep.liveLesson);
      _followCoachJoin();
      joined = true;
    });
    return joined;
  }

  /// `endLiveLessonSession`。終了したらその通話セッションの完了記録へ。
  Future<void> endCall() => run(() async {
    final session = await _api.endLiveLessonSession(state.session!.sessionId);
    state = state.copyWith(
      session: session,
      completing: LiveLessonCompletion(sessionId: session.sessionId),
      clearLesson: true,
      step: FlowStep.lessonCompletion,
    );
  });

  /// `submitVideo`。送り先は体験予約のコーチで、スポーツはそのスロットのもの。動画本体のアップロードは Gen1 ではモックなので行わない。
  /// [lessonMenuId] は体験予約のコーチの非同期のメニューで、省けばメニューなし。メニューを付けて 422 が返ったときの扱いは
  /// [ChatNotifier.requestVideoReview] と同じ（失敗の文言は出さずにメニューを読み直し、この段に留まる）。
  Future<VideoReviewRequestResult> submitVideo({
    required VideoContentType contentType,
    String? note,
    String? lessonMenuId,
  }) async {
    var result = VideoReviewRequestResult.failed;
    if (!canChooseLesson) {
      // 送付の画面を開いたあとに自分の予約でキャンセルした（送らずに確定待ちの画面へ戻し、キャンセル済みを出す）
      state = state.copyWith(step: FlowStep.bookingPending);
      return result;
    }
    await run(() async {
      final booking = state.booking!;
      final video = await submitVideoForReview(
        SubmitVideoRequest(
          coachId: booking.coachId,
          sport: state.bookedSlot!.sport,
          contentType: contentType,
          note: note,
          lessonMenuId: lessonMenuId,
        ),
      );
      if (video == null) {
        result = VideoReviewRequestResult.menuRejected;
        return;
      }
      result = VideoReviewRequestResult.sent;
      state = state.copyWith(video: video, step: FlowStep.videoReview);
      final review = await _api.getVideoReview(video.videoId);
      state = state.copyWith(review: review);
    });
    return result;
  }

  /// 添削の依頼の `submitVideo`（一周シナリオの [submitVideo] とチャットの [ChatNotifier.requestVideoReview]）。
  /// 選択肢はコーチ・公開中・非同期・動画のスポーツで絞ってあるので、メニューを付けて 422 が
  /// 返ったら読んだ後にメニューが変わった（非公開にした・直した）ものと読み、送り先のコーチのメニューを読み直して null を返す。
  /// busy にはしないので、呼ぶ側の [run] の中で呼ぶ。
  Future<Video?> submitVideoForReview(SubmitVideoRequest request) async {
    try {
      return await _api.submitVideo(request);
    } on StudentApiException catch (e) {
      if (request.lessonMenuId == null ||
          e.error?.code != ErrorCode.validationFailed) {
        rethrow;
      }
      await loadCoachLessonMenus(request.coachId);
      return null;
    }
  }

  /// `getVideoReview`（コーチが返却したかを確かめ直す）。返却されていれば、完了の記録へ進めるかを次の操作（`getMyNextActions`）で確かめ直す
  Future<void> refreshReview() => run(() async {
    final review = await _api.getVideoReview(state.video!.videoId);
    state = state.copyWith(review: review);
    if (review.status == VideoReviewStatus.returned) {
      await ref.read(nextActionsProvider.notifier).load();
    }
  });

  /// [target]（通話セッションか動画の ID）の完了記録へ（添削結果とホームの「次にやること」の「完了の記録へ進む」）
  void goToCompletion(RecordLessonCompletionRequest target) {
    if (state.busy) return;
    state = state.copyWith(
      completing: target,
      clearLesson: true,
      step: FlowStep.lessonCompletion,
    );
  }

  /// `recordLessonCompletion`。記録するのは渡された [StudentFlowState.completing]（通話なら live_lesson、動画なら async_lesson）
  Future<void> recordCompletion() => run(() async {
    final lesson = await _api.recordLessonCompletion(state.completing!);
    state = state.copyWith(lesson: lesson);
  });

  /// 完了したレッスンを評価する画面へ（評価の操作は [LessonReviewNotifier]）
  void goToReview() => state = state.copyWith(step: FlowStep.lessonReview);

  /// 月額契約の画面へ（契約と受講権の操作は [SubscriptionNotifier]）。チャットから開くときは [fromChat] を、
  /// スロットを探す画面から開くときは [fromSlotSearch] を true にする
  /// （契約を始めたあとにチャット・スロットを探す画面へ戻る入口を出す。ほかの入口から開いたら出さない）。
  /// 「戻る」で戻る段（[StudentFlowState.subscriptionReturnStep]）は、脇の画面から開いたらその画面、ほかはホーム
  void goToSubscription({bool fromChat = false, bool fromSlotSearch = false}) =>
      state = state.copyWith(
        step: FlowStep.subscription,
        subscriptionFromChat: fromChat,
        subscriptionFromSlotSearch: fromSlotSearch,
        subscriptionReturnStep: state.step.isAside ? state.step : FlowStep.home,
      );

  /// 月額契約の画面を閉じて、開いた脇の画面に戻る（一周の段から開いたらホームへ。ホームは欄を読み直す）。
  /// 脇の画面に戻るときは、契約を始めていても月額契約の欄が合うよう受講権を読み直す（プロフィールを開いたときと同じ）。
  /// チャットから開いたときは [ChatNotifier.returnFromSubscription]（スレッドを読み直して戻る）を使う
  Future<void> closeSubscription() {
    if (state.subscriptionFromChat) {
      return ref.read(chatProvider.notifier).returnFromSubscription();
    }
    final step = state.subscriptionReturnStep;
    if (step == FlowStep.home) return goHome();
    returnTo(step);
    return ref.read(subscriptionProvider.notifier).refreshEntitlement();
  }

  /// 月額契約の画面（スロットを探す画面から開いた）から、スロットを探す画面へ戻る。開く前のスポーツとコーチの絞り込みのまま、
  /// スロットと自分の予約を読み直す（[goToSlotSearch]）。「体験はすでに使っています。…」の失敗の文言は段を移すときに消える
  Future<void> returnFromSubscriptionToSlotSearch() =>
      goToSlotSearch(coach: state.searchCoach);

  /// 通知の受け取り設定を開く（`getMyNotificationSettings`）。閉じたら今の段に戻る。
  Future<void> openNotificationSettings() {
    if (state.step != FlowStep.notificationSettings) {
      state = state.copyWith(
        settingsReturnStep: state.step,
        step: FlowStep.notificationSettings,
      );
    }
    return run(_loadNotificationSettings);
  }

  /// 通知の受け取り設定を読み直す（読み込みに失敗したとき）
  Future<void> refreshNotificationSettings() => run(_loadNotificationSettings);

  /// 通知の受け取り設定を閉じて、開いた段に戻る
  void closeNotificationSettings() =>
      returnTo(state.settingsReturnStep ?? FlowStep.slotSearch);

  /// `updateMyNotificationSettings`。[kind] の種類だけを変えて保存する。画面はすぐに切り替え、
  /// 保存に失敗したら切り替える前に戻して失敗を知らせる（成功したらサーバーが返した設定にそろえる）。
  Future<void> setNotification(NotificationKind kind, bool receives) =>
      run(() async {
        final before = state.notificationSettings!;
        state = state.copyWith(
          notificationSettings: before.withKind(kind, receives),
        );
        try {
          final saved = await _api.updateMyNotificationSettings(
            UpdateNotificationSettingsRequest.only(kind, receives),
          );
          state = state.copyWith(notificationSettings: saved);
        } on StudentApiException {
          if (ref.mounted) state = state.copyWith(notificationSettings: before);
          rethrow;
        }
      });

  Future<void> _loadNotificationSettings() async {
    final settings = await _api.getMyNotificationSettings();
    state = state.copyWith(notificationSettings: settings);
  }

  /// 自分のプロフィールを開く（`getMyStudentProfile` と、月額契約の欄の `getMyEntitlement`（[SubscriptionNotifier.refreshEntitlement]）を並べて読む）。
  /// 閉じたら今の段に戻る。読めなくても登録で受け取った表示名はそのまま出す（受講権を読めなくても失敗の文言は出さず、月額契約の欄にだけ旨を出す）
  Future<void> openProfile() {
    if (state.step != FlowStep.profile) {
      state = state.copyWith(
        profileReturnStep: state.step,
        step: FlowStep.profile,
      );
    }
    return run(
      () => Future.wait([
        _loadProfile(),
        ref.read(subscriptionProvider.notifier).refreshEntitlement(),
      ]),
    );
  }

  /// プロフィールを閉じて、開いた段に戻る
  void closeProfile() => returnTo(state.profileReturnStep ?? FlowStep.home);

  /// ログアウト（プロフィールの「ログアウトする」）。端末に残した登録の結果（[sessionStoreProvider]）を消し、
  /// 前の生徒の状態（トークン・生徒・予約・チャット・契約・お知らせなど）を捨てて登録の画面にする。
  /// サーバーには何も送らない（トークンを失効させる API はない。確定待ちの予約があれば、先に [cancelPendingAndLogout] でキャンセルする）。
  /// 次の生徒のホームはサーバーから読み直す（ADR 0010）
  void logout() {
    ref.read(sessionStoreProvider).clear();
    ref.read(draftStoreProvider).clear();
    _discardSession();
  }

  /// ログアウトの確かめの前に、キャンセルしてからログアウトする確定待ちの予約を読む（`listMyBookings`）。
  /// 予約の有無は端末の状態でなくサーバーの状態から読む（ADR 0010）。ログアウトすると確定もキャンセルもできなくなり、
  /// スロットを開始まで押さえ続けるため（#1718）。対象は [canConfirm] の予約（確定待ちで、まだ始まっていない）。
  /// 読めなければ失敗の文言を出して null（ログアウトの確かめは出さない）
  Future<List<MyBooking>?> loadPendingBookingsBeforeLogout() async {
    List<MyBooking>? pending;
    await run(() async {
      await _loadMyBookings();
      pending = [
        for (final item in state.myBookings ?? const <MyBooking>[])
          if (canConfirm(item.booking)) item,
      ];
    }, messageOf: logoutBookingsErrorMessageOf);
    return pending;
  }

  /// 確定待ちの予約 [pending] を順にキャンセルしてから（`cancelBooking`）ログアウトする（[logout]）。
  /// 1 件でもキャンセルできなければログアウトせず、失敗の文言を出す（キャンセルできた予約はそのまま。
  /// もう一度「ログアウトする」を押すと読み直して残りだけをキャンセルする）
  Future<void> cancelPendingAndLogout(List<MyBooking> pending) => run(() async {
    for (final item in pending) {
      await _api.cancelBooking(item.booking.bookingId);
    }
    if (ref.mounted) logout();
  }, messageOf: logoutCancelErrorMessageOf);

  /// ほかのタブ（[SessionStore.changesElsewhere]）が残した登録の結果を変えた・消したとき。残したものが、このタブのトークンと
  /// 同じなら（表示名を変えたなど）何もしない。違えば（ログアウトした・次の人が登録した）、残したものには触らずに（次の人のものなので
  /// 消さない）前の生徒の状態とトークンを捨てる（このタブから前の生徒として送れない）。そのうえで残したものがあれば、その人の
  /// ホームにする（[resumeSavedSession]）。無ければ登録の画面のまま、サーバーには何も送らない。
  /// 登録の画面のタブ（トークンなし）も同じ。残したものがあればその人のホームにし、そこで登録して先の人を消さない（#1805）
  void _followSessionElsewhere() {
    final saved = ref.read(sessionStoreProvider).read();
    if (saved != null && saved.accessToken == state.accessToken) return;
    if (state.accessToken == null && saved == null) return;
    // このタブが持っている（書いた・戻した）送る前の相談は、次の人の欄に出さないよう端末からも消す。
    // 残したものが次の人の相談なら（ほかのタブで書いた）、持ち主が違うので消さない
    final next = saved?.student.studentId;
    final store = ref.read(draftStoreProvider);
    if (ref.read(chatProvider).drafts.isNotEmpty &&
        (next == null || store.read(next).isEmpty)) {
      store.clear();
    }
    _discardSession();
    if (saved != null) resumeSavedSession();
  }

  /// 前の生徒の状態（トークン・生徒・予約・チャット・契約・お知らせなど）を捨てて登録の画面にする
  void _discardSession() {
    ref
      ..invalidate(chatProvider)
      ..invalidate(subscriptionProvider)
      ..invalidate(favoriteCoachesProvider)
      ..invalidate(nextActionsProvider)
      ..invalidate(notificationsProvider)
      ..invalidate(lessonCompletionsProvider)
      ..invalidate(coachSearchProvider)
      ..invalidate(coachProfileProvider)
      ..invalidate(lessonReviewProvider)
      ..invalidate(prejoinCheckProvider);
    state = StudentFlowState();
  }

  /// `updateMyStudentProfile`。表示名を [displayName] に変え、応答の生徒で [StudentFlowState.student] を置き換える
  /// （ホームなどの表示もこれで変わる）。保存できたら true。422 はサーバーの文言を出す（[profileErrorMessageOf]）
  Future<bool> saveDisplayName(String displayName) async {
    var saved = false;
    await run(() async {
      final student = await _api.updateMyStudentProfile(
        UpdateStudentProfileRequest(displayName: displayName),
      );
      state = state.copyWith(student: student);
      _rememberSession();
      saved = true;
    }, messageOf: profileErrorMessageOf);
    return saved;
  }

  Future<void> _loadProfile() async {
    final student = await _api.getMyStudentProfile();
    state = state.copyWith(student: student);
    _rememberSession();
  }

  /// 自分の予約の一覧を開く（`listMyBookings`）。閉じたら今の段に戻る。
  Future<void> openMyBookings() {
    if (state.step != FlowStep.myBookings) {
      state = state.copyWith(
        bookingsReturnStep: state.step,
        step: FlowStep.myBookings,
        myBookingsLoadFailed: false,
      );
    }
    return run(_loadMyBookingsForScreen);
  }

  /// 自分の予約の一覧を読み直す。失敗の印は結果が出るまで今のまま
  Future<void> refreshMyBookings() => run(_loadMyBookingsForScreen);

  /// 自分の予約の画面から読むときの包み。読めなかったら（401 以外）[StudentFlowState.myBookingsLoadFailed] を立てて例外を飲む
  /// （共通の帯 `errorMessage` には出さず、画面が notice を出す）。401 は印を立てずに投げ直し、帯のログイン期限切れの案内に任せる。
  /// 前の一覧 `myBookings` はどの場合も消さない
  Future<void> _loadMyBookingsForScreen() async {
    try {
      await _loadMyBookings();
    } on StudentApiException catch (e) {
      if (e.statusCode == 401 || !ref.mounted) rethrow;
      state = state.copyWith(myBookingsLoadFailed: true);
    }
  }

  /// 自分の予約の一覧を閉じて、開いた段に戻る。動画の送付から開いてその予約をキャンセルしていたら、
  /// 予約の確定待ちの画面に戻す（読み直してキャンセル済みを出す。キャンセルした予約のレッスンには進めない）
  void closeMyBookings() {
    final back = state.bookingsReturnStep ?? FlowStep.slotSearch;
    final leftLesson =
        back == FlowStep.videoSubmit &&
        state.booking?.status == BookingStatus.cancelled;
    returnTo(leftLesson ? FlowStep.bookingPending : back);
  }

  /// キャンセルのボタンを出すか。キャンセル済みでなく、まだ始まっていない予約だけ
  bool canCancel(Booking booking) =>
      booking.status != BookingStatus.cancelled &&
      booking.startsAt.isAfter(_now());

  /// 「やりたいこと」の入口を出すか。サーバーが決めた境目 `lesson_goal_editable_until` より、補正済みの時計が前のときだけ
  /// （境目ちょうどは書けない。境目がない・古い backend の応答は書けない。状態・開始時刻から数え直さない。ADR 0023）
  bool canWriteLessonGoal(MyBooking item) =>
      switch (item.lessonGoalEditableUntil) {
        final until? => _now().isBefore(until),
        null => false,
      };

  /// 自分の予約の [item] の「やりたいこと」を書く画面を開く（API は呼ばない。書き直しは保存済みの文を欄に入れて開く）
  void openLessonGoal(MyBooking item) => state = state.copyWith(
    step: FlowStep.lessonGoal,
    lessonGoalBookingId: item.booking.bookingId,
    lessonGoalDraft: item.lessonGoal?.body ?? '',
    clearLessonGoalFailure: true,
  );

  /// 書く画面の欄の今の文を覚える（[lessonGoalNeedsConfirm] のため）
  void editLessonGoal(String text) {
    if (text != state.lessonGoalDraft) {
      state = state.copyWith(lessonGoalDraft: text);
    }
  }

  /// 書く画面を閉じて自分の予約に戻る。書けなくなっていた（409）ときは、予約が動いているので一覧を読み直す
  void closeLessonGoal() {
    final reload = state.lessonGoalFailure?.locked ?? false;
    state = state.copyWith(
      step: FlowStep.myBookings,
      clearLessonGoalFailure: true,
    );
    if (reload) unawaited(refreshMyBookings());
  }

  /// 書く画面から離れるとき、確認を出すか。保存した文（未記入は空）から変わっていて、まだ書ける状態のときだけ
  bool get lessonGoalNeedsConfirm {
    if (state.lessonGoalFailure?.locked ?? false) return false;
    final saved = state.myBookings
        ?.where((b) => b.booking.bookingId == state.lessonGoalBookingId)
        .firstOrNull
        ?.lessonGoal
        ?.body;
    return state.lessonGoalDraft.trim() != (saved ?? '').trim();
  }

  /// `saveMyBookingLessonGoal`。前後の空白を除いた本文を送る（空・空白だけは送らない）。
  /// 保存できたら一覧のその予約を置き換えて自分の予約に戻る。失敗は段も一覧も動かさず、[StudentFlowState.lessonGoalFailure] に残す
  /// （401 だけは共通の帯に任せる）
  Future<void> saveLessonGoal(String text) async {
    final body = text.trim();
    final bookingId = state.lessonGoalBookingId;
    if (body.isEmpty || bookingId == null) return;
    await run(() async {
      state = state.copyWith(clearLessonGoalFailure: true);
      try {
        final goal = await _api.saveMyBookingLessonGoal(bookingId, body);
        state = state.copyWith(
          step: FlowStep.myBookings,
          lessonGoalSaved: true,
          myBookings: [
            for (final item in state.myBookings ?? const <MyBooking>[])
              item.booking.bookingId == bookingId
                  ? item.copyWith(lessonGoal: goal)
                  : item,
          ],
        );
      } on StudentApiException catch (e) {
        if (e.statusCode == 401) rethrow;
        state = state.copyWith(
          lessonGoalFailure: switch (e.error?.code) {
            ErrorCode.bookingAlreadyStarted => LessonGoalFailure.started,
            ErrorCode.invalidBookingState => LessonGoalFailure.cancelled,
            _ => LessonGoalFailure.other,
          },
        );
      }
    });
  }

  /// 「次までの練習」にやったと記録する（[done] が true）・記録を取り消す（false）。[bookingId] は練習を残した回の予約の ID
  /// （これからのカードからも `previous_practice.booking_id`）。応答は一覧の 2 か所へ [applyBookingPractice] で置く。
  /// 成功で true、失敗は一覧を動かさず false（401 だけは共通の帯に任せる）。busy の間は押せないので何もせず false
  Future<bool> setPracticeDone(String bookingId, {required bool done}) async {
    if (state.busy) return false;
    var ok = false;
    await run(() async {
      try {
        final practice = done
            ? await _api.markMyBookingPracticeDone(bookingId)
            : await _api.unmarkMyBookingPracticeDone(bookingId);
        state = state.copyWith(
          myBookings: applyBookingPractice(
            state.myBookings ?? const <MyBooking>[],
            bookingId,
            practice,
          ),
        );
        ok = true;
      } on StudentApiException catch (e) {
        if (e.statusCode == 401) rethrow;
      }
    });
    return ok;
  }

  /// 「遅れの知らせ」の入口を出すか。知らせていなくて、この予約が 409 `booking_already_started` で断られていなくて、
  /// サーバーが返した境目 `from <= [now] < until` の中のとき。[now] はサーバーに合わせた今（Timer で描き直すたびに比べ直す）。
  /// 境目が無い（確定待ち・古いサーバー）なら出さない。境目は数え直さない（ADR 0026）
  bool canNotifyLateness(MyBooking item, DateTime now) {
    final from = item.latenessNotifiableFrom;
    final until = item.latenessNotifiableUntil;
    if (from == null || until == null) return false;
    return item.lateness == null &&
        !state.latenessStartedRejected.contains(item.booking.bookingId) &&
        !now.isBefore(from) &&
        now.isBefore(until);
  }

  /// 「遅れの知らせを取り消す」を出すか。知らせていて、一覧を読めた時点 [StudentFlowState.myBookingsLoadedAt] が境目 `until`
  /// より前で、この予約が断られていないとき。**今の時刻では比べ直さない**（開いたまま開始を過ぎても、一覧を読み直すまで残す。
  /// 押して 409 で断られてから消す）
  bool canWithdrawLateness(MyBooking item) {
    final until = item.latenessNotifiableUntil;
    final loadedAt = state.myBookingsLoadedAt;
    if (until == null || loadedAt == null) return false;
    return item.lateness != null &&
        loadedAt.isBefore(until) &&
        !state.latenessStartedRejected.contains(item.booking.bookingId);
  }

  /// 遅れを [minutes] 分と知らせる（`notifyMyBookingLateness`）。成功したら一覧のその予約だけを応答で置き換える。
  /// 失敗は設計書 §6 の表のとおり [LatenessOutcome] で返す: 409 `booking_already_started` は時計のずれを直して断られた印を付け、
  /// 409 `lateness_not_yet_notifiable` は時計のずれを直し、409 `invalid_booking_state`・404 は一覧を読み直す。401 は共通の帯に任せる
  Future<LatenessOutcome> notifyLateness(String bookingId, int minutes) =>
      _changeLateness(bookingId, () async {
        final lateness = await _api.notifyMyBookingLateness(bookingId, minutes);
        state = state.copyWith(
          myBookings: applyBookingLateness(
            state.myBookings ?? const <MyBooking>[],
            bookingId,
            lateness,
          ),
        );
      }, notify: true);

  /// 遅れの知らせを取り消す（`withdrawMyBookingLateness`）。成功したらその予約の `lateness` を外す。失敗は [notifyLateness] と同じ形
  Future<LatenessOutcome> withdrawLateness(String bookingId) =>
      _changeLateness(bookingId, () async {
        await _api.withdrawMyBookingLateness(bookingId);
        state = state.copyWith(
          myBookings: applyBookingLateness(
            state.myBookings ?? const <MyBooking>[],
            bookingId,
            null,
          ),
        );
      }, notify: false);

  Future<LatenessOutcome> _changeLateness(
    String bookingId,
    Future<void> Function() send, {
    required bool notify,
  }) async {
    if (state.busy) return LatenessOutcome.ignored;
    var outcome = LatenessOutcome.failed;
    await run(() async {
      try {
        await send();
        outcome = LatenessOutcome.done;
      } on StudentApiException catch (e) {
        if (e.statusCode == 401) {
          outcome = LatenessOutcome.ignored;
          rethrow;
        }
        final code = e.error?.code;
        if (e.statusCode == 409 && code == ErrorCode.bookingAlreadyStarted) {
          if (notify) {
            ref.read(serverClockProvider.notifier).adjust(e.clockOffset);
          }
          state = state.copyWith(
            latenessStartedRejected: {
              ...state.latenessStartedRejected,
              bookingId,
            },
          );
          outcome = LatenessOutcome.alreadyStarted;
        } else if (notify &&
            e.statusCode == 409 &&
            code == ErrorCode.latenessNotYetNotifiable) {
          ref.read(serverClockProvider.notifier).adjust(e.clockOffset);
          outcome = LatenessOutcome.notYetNotifiable;
        } else if (e.statusCode == 404 ||
            (e.statusCode == 409 && code == ErrorCode.invalidBookingState)) {
          await _loadMyBookingsForScreen();
          outcome = LatenessOutcome.stateChanged;
        }
      }
    });
    return outcome;
  }

  /// 今キャンセルすると今月のビデオ通話の枠を使うか（行の案内と確認の文言を添えるかの目安）。
  /// 決めるのはサーバー（scheduling のキャンセル規定）で、ここは `listMyBookings` の見込みを読むだけ。
  /// 境目 `free_cancel_until` があれば今の時刻と比べ（一覧を読んだあとで境目を過ぎても合うように。境目ちょうどからを含む）、
  /// なければ `cancel_consumes_quota` のまま（null は使わないとみなす）
  bool cancellationUsesQuota(MyBooking item) => switch (item.freeCancelUntil) {
    final until? => !_now().isBefore(until),
    null => item.cancelConsumesQuota ?? false,
  };

  /// `cancelBooking`。キャンセルできたら一覧のその予約を応答で置き換える（予約の確定待ちの画面の予約なら、それも置き換える）。
  Future<void> cancelBooking(Booking booking, {StudentCancelAnswer? answer}) =>
      run(() async {
        final cancelled = await _api.cancelBooking(
          booking.bookingId,
          answer: answer,
        );
        state = state.copyWith(
          booking: state.booking?.bookingId == cancelled.bookingId
              ? cancelled
              : null,
          myBookings: [
            for (final item in state.myBookings ?? const <MyBooking>[])
              item.booking.bookingId == cancelled.bookingId
                  ? item.copyWith(booking: cancelled)
                  : item,
          ],
        );
      });

  /// 読んだら、応答の Date で時計のずれを合わせ直し（予約の確定と入室前チェックの時刻の判断に使う）、
  /// 体験予約できるかをサーバーの判定 `trial_available` で置き換える（載っていなければ false）
  Future<void> _loadMyBookings() async {
    final list = await _api.listMyBookings();
    ref.read(serverClockProvider.notifier).adjust(list.clockOffset);
    state = state.copyWith(
      myBookings: list.bookings,
      myBookingsLoadedAt: _now(),
      latenessStartedRejected: const {},
      canBookTrial: list.trialAvailable ?? false,
      myBookingsLoadFailed: false,
      lessonGoalSaved: false,
    );
  }

  /// 自分の動画の一覧を開く（`listMyVideos`）。閉じたら今の段に戻る。
  Future<void> openMyVideos() {
    if (state.step != FlowStep.myVideos) {
      state = state.copyWith(
        videosReturnStep: state.step,
        step: FlowStep.myVideos,
      );
    }
    return run(_loadMyVideos);
  }

  /// 自分の動画の一覧を読み直す
  Future<void> refreshMyVideos() => run(_loadMyVideos);

  /// 自分の動画の一覧を閉じて、開いた段に戻る
  void closeMyVideos() => returnTo(state.videosReturnStep ?? FlowStep.home);

  /// 自分の動画の一覧かホームの「返ってきた添削」・「次にやること」か受けたレッスンの動画添削の行から、[videoId] の動画の添削結果を開く
  /// （`getVideoReview`）。読めたら添削結果の画面へ移り、読めなければ開いた画面に留まって失敗の文言を出す。
  /// 返却されていれば、完了の記録へ進めるか（[NextActionsState.completesVideo]）を次の操作（`getMyNextActions`）で確かめ直す
  /// （アプリの段の状態では決めない。#1423・ADR 0010）
  Future<void> openMyVideoReview(String videoId) => run(() async {
    final review = await _api.getVideoReview(videoId);
    state = state.copyWith(
      myVideoReview: review,
      videoReviewReturnStep: state.step,
      step: FlowStep.myVideoReview,
    );
    if (review.status == VideoReviewStatus.returned) {
      await ref.read(nextActionsProvider.notifier).load();
    }
  });

  /// 開いた添削結果を閉じて、開いた画面（自分の動画の一覧・ホーム・受けたレッスン）に戻る
  void closeMyVideoReview() => state = state.copyWith(
    step: state.videoReviewReturnStep ?? FlowStep.myVideos,
  );

  Future<void> _loadMyVideos() async {
    final list = await _api.listMyVideos();
    state = state.copyWith(myVideos: list.videos);
  }

  DateTime _now() => ref.read(clockProvider)();

  /// 段を [step] に移す（直前の失敗の文言は消える）。チャット（[ChatNotifier]）が段を移すのに使う
  void moveTo(FlowStep step) => state = state.copyWith(step: step);

  /// 脇の画面（自分の予約・自分の動画・チャット・お知らせ・通知の受け取り設定・プロフィール）を閉じて、開いた段 [step] に戻る。
  /// 予約の確定待ちの画面に戻るときは、脇の画面でキャンセル・確定していても合うよう予約を読み直す（読み直すあいだはボタンを押せない）。
  /// ホームに戻るときは、脇の画面で契約などをしていても合うよう「次にやること」を読み直す
  /// （busy にせず、失敗の文言も出さない。[refreshOnResume] と同じ扱い。ADR 0010・#1738）
  void returnTo(FlowStep step) {
    state = state.copyWith(step: step);
    if (step == FlowStep.bookingPending) refreshBooking();
    if (step == FlowStep.home) ref.read(nextActionsProvider.notifier).load();
  }

  /// [action] を busy にして走らせ、API の失敗を [StudentFlowState.errorMessage] にする。busy の間は何もしない。
  /// busy と失敗の文言はアプリで 1 つなので、チャット（[ChatNotifier]）と評価（[LessonReviewNotifier]）と
  /// 契約（[SubscriptionNotifier]）の操作もここを通す。失敗の文言は [messageOf]（既定は [errorMessageOf]）で作る
  Future<void> run(
    Future<void> Function() action, {
    String Function(Object error) messageOf = errorMessageOf,
  }) async {
    if (state.busy) return;
    state = state.copyWith(busy: true);
    try {
      await action();
      if (ref.mounted) state = state.copyWith(busy: false);
    } on StudentApiException catch (e) {
      if (ref.mounted) {
        state = state.copyWith(busy: false, errorMessage: messageOf(e));
      }
    }
  }
}
