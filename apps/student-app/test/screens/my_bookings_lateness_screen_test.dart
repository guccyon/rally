import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/server_clock.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/state/subscription.dart';
import 'package:rally_student_app/ui/components/notice.dart';
import 'package:rally_student_app/ui/components/rally_button.dart';
import 'package:rally_student_app/ui/components/rally_choice_chips.dart';
import 'package:rally_student_app/ui/components/status_tag.dart';
import 'package:rally_student_app/ui/theme/rally_tokens.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

/// 「自分の予約」の「遅れの知らせ」の段と、知らせる・取り消す（tk-155・t-823。設計書 t-781 第 3 版 §4・§6・§8、デザイン t-782 第 3 版 S1、ADR 0026）。
///
/// 終わりの条件との対応（t-781 の D 番号）:
/// - D1a 段の出る・出ない: 確定済みで from <= 今 < until の予約にだけ段と入口が出る。2 時間前より前・until 以降・確定待ち・
///   キャンセル済み・from/until が無い（古いサーバー）は出ない。開いたまま境目を迎えたら Timer で入口を出す・消す
/// - D1・D1b 知らせる: 5 つのチップ（5・10・15・20・30 分）。未選択の「知らせる」は誤りの文で送らない。知らせると
///   「遅れます・N 分ほど」と「HH:mm に知らせました」と「コーチに知らせました」。確認のダイアログは挟まない
/// - D2 取り消す: 204 で通常の段と「遅れの知らせを取り消しました」に戻る
/// - §6 の 2 つの表（知らせる・取り消す）の行ごとの段の状態と文
/// - D2a・§8: 開いたまま until を過ぎても「取り消す」が残り、409 booking_already_started でタグと時刻を残して消える
/// - D1a・§8（F5）: 端末の時計が until の 1 秒前のまま知らせるが 409 booking_already_started（clockOffset null）で断られたら、
///   Timer を進めても・ほかの段を押しても入口は出ず、一覧を読み直すと段が消える
///
/// 約束（実装が満たす名前）: 段は「次までの練習」と同じく、予約のまとまり（`ValueKey('my-booking-<bookingId>')`）の中に置く。
/// 開始を過ぎた予約が「これまでの予約」に移っても、同じキーのまとまりの中で見る（§8 の「一覧を読み直すまで残す」）。
/// 時間の選択は `RallyChoiceChips`（label「遅れそうな時間」）、タグは `StatusTag`（warning）、段の中の知らせは `Notice`。
void main() {
  final afterSubscription = StudentFlowState(
    step: FlowStep.subscription,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );
  final subscribed = SubscriptionState(
    subscription: Fixtures.subscriptionStarted.subscription,
    entitlement: Fixtures.subscriptionStarted.entitlement,
  );

  // 文言（デザイン S1 の項目の表と、設計書 §6 の失敗ごとの表示の表）
  const sectionLabel = '遅れの知らせ';
  const guideTail = 'レッスンの時間と料金は変わりません。';
  const entryLabel = '少し遅れると知らせる';
  const chipsLabel = '遅れそうな時間';
  const chipLabels = ['5 分', '10 分', '15 分', '20 分', '30 分'];
  const sendLabel = '知らせる';
  const closeLabel = 'やめる';
  const withdrawLabel = '遅れの知らせを取り消す';
  const notSelected = '遅れそうな時間が選ばれていません。1 つ選んでください。';
  const notifiedNotice = 'コーチに知らせました';
  const withdrawnNotice = '遅れの知らせを取り消しました';
  const notifyFailed = '知らせられませんでした。「知らせる」をもう一度押してください。';
  const withdrawFailed = '取り消せませんでした。「遅れの知らせを取り消す」をもう一度押してください。';
  const notifyStarted = '開始時刻を過ぎたため、知らせられません。';
  const withdrawStarted = '開始時刻を過ぎたため、取り消せません。';
  const notifyChanged = '予約の状態が変わったため、遅れを知らせられませんでした。';
  const withdrawChanged = '予約の状態が変わったため、遅れの知らせを取り消せませんでした。';
  const loadFailed = '予約を読み込めませんでした。「一覧を更新する」でもう一度読み込めます。';
  const expiredBanner = 'ログインの有効期限が切れました。登録からやり直してください。';
  const refreshLabel = '一覧を更新する';
  const cancelLabel = 'この予約をキャンセルする';
  const markPracticeLabel = 'やったと記録する';

  String two(int v) => v.toString().padLeft(2, '0');

  /// 端末のタイムゾーンで 24 時間・分 2 桁の `HH:mm`
  String hhmm(DateTime v) {
    final local = v.toLocal();
    return '${two(local.hour)}:${two(local.minute)}';
  }

  String tagOf(int minutes) => '遅れます・$minutes 分ほど';
  String notifiedAtOf(DateTime at) => '${hhmm(at)} に知らせました';
  String notYetOf(DateTime from) => 'まだ知らせられません。${hhmm(from)} から知らせられます。';

  Finder blockOf(String id) => find.byKey(ValueKey('my-booking-$id'));
  Finder inBlock(String id, Finder f) =>
      find.descendant(of: blockOf(id), matching: f);
  Finder buttonIn(String id, String label) =>
      inBlock(id, find.widgetWithText(RallyButton, label));
  Finder chipsIn(String id) => inBlock(
    id,
    find.byWidgetPredicate(
      (w) => w is RallyChoiceChips && w.label == chipsLabel,
    ),
  );
  RallyChoiceChips<Object?> chipsOf(WidgetTester tester, String id) =>
      tester.widget<RallyChoiceChips<Object?>>(chipsIn(id));
  RallyStatus noticeStatus(WidgetTester tester, Finder text) => tester
      .widget<Notice>(find.ancestor(of: text, matching: find.byType(Notice)))
      .status;
  double topOf(WidgetTester tester, Finder f) => tester.getTopLeft(f).dy;

  const id = 'late-1';

  /// 端末の時計（テストで進める）。サーバーの時計はこれに [FakeStudentApi.clockOffset] を足したもの
  late DateTime device;
  late ProviderContainer container;

  setUp(() => device = Fixtures.now);

  /// 知らせられる時間の中の確定済みの予約（開始は [startsIn] 後。既定は 1 時間後で、from は 1 時間前・until は 1 時間後）。
  /// 同じカードに「次までの練習」の段も出す（段の並びと「ほかの段を押す」のため）
  MyBooking lateBooking({
    Duration startsIn = const Duration(hours: 1),
    BookingStatus status = BookingStatus.confirmed,
    BookingLateness? lateness,
  }) => Fixtures.myBooking(
    bookingId: id,
    startsIn: startsIn,
    status: status,
    latenessWindow: true,
    lateness: lateness,
    previousPractice: Fixtures.previousPractice(bookingId: 'practice-past'),
  );

  final from = Fixtures.now
      .add(const Duration(hours: 1))
      .subtract(Fixtures.latenessNotifiableLead);
  final until = Fixtures.now.add(const Duration(hours: 1));

  /// 12 分前に 10 分の遅れを知らせた
  final notifiedAt = Fixtures.now.subtract(const Duration(minutes: 12));
  final notified10 = BookingLateness(minutes: 10, notifiedAt: notifiedAt);

  Future<FakeStudentApi> open(
    WidgetTester tester,
    List<MyBooking> bookings, {
    FakeStudentApi? api,
  }) async {
    final fake = api ?? FakeStudentApi(myBookings: bookings);
    // サーバーの今は、端末の時計にずれを足したもの（ずれの無いテストでは端末の時計と同じ）
    fake.latenessNow = () => device.add(fake.clockOffset ?? Duration.zero);
    container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: fake,
      initial: afterSubscription,
      subscription: subscribed,
      serverClock: ServerClock(() => device),
    );
    await tester.binding.setSurfaceSize(const Size(800, 2400));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await tester.tap(find.byTooltip('自分の予約'));
    await tester.pumpAndSettle();
    return fake;
  }

  Future<void> tapIn(WidgetTester tester, String blockId, String label) async {
    final button = buttonIn(blockId, label);
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();
  }

  Future<void> tapChip(WidgetTester tester, String label) async {
    final chip = inBlock(id, find.text(label));
    await tester.ensureVisible(chip);
    await tester.tap(chip);
    await tester.pumpAndSettle();
  }

  /// 入口を開き、[minutes] 分を選んで「知らせる」を押す
  Future<void> notifyWith(WidgetTester tester, int minutes) async {
    await tapIn(tester, id, entryLabel);
    await tapChip(tester, '$minutes 分');
    await tapIn(tester, id, sendLabel);
  }

  /// 端末の時計を [d] 進め、その分の時間（Timer）も進める
  Future<void> advance(WidgetTester tester, Duration d) async {
    device = device.add(d);
    await tester.pump(d);
    await tester.pumpAndSettle();
  }

  int listCalls(FakeStudentApi api) =>
      api.calls.where((c) => c == 'listMyBookings').length;

  /// 状態 1（通常）: ラベル・案内の文・入口があり、チップは閉じている
  void expectEntry() {
    expect(inBlock(id, find.text(sectionLabel)), findsOneWidget);
    expect(inBlock(id, find.textContaining(guideTail)), findsOneWidget);
    expect(buttonIn(id, entryLabel), findsOneWidget);
    expect(chipsIn(id), findsNothing);
    expect(buttonIn(id, withdrawLabel), findsNothing);
  }

  /// 状態 8: 段を出さない（ラベル・案内・入口・チップ・タグのどれも無い）
  void expectNoSection() {
    expect(find.text(sectionLabel), findsNothing);
    expect(find.textContaining(guideTail), findsNothing);
    expect(find.text(entryLabel), findsNothing);
    expect(find.text(chipsLabel), findsNothing);
    expect(find.text(withdrawLabel), findsNothing);
  }

  /// 状態 5: タグ「遅れます・N 分ほど」（warning の StatusTag）・「HH:mm に知らせました」。入口とチップは無い
  void expectNotified(WidgetTester tester, int minutes, DateTime at) {
    final tag = inBlock(id, find.text(tagOf(minutes)));
    expect(tag, findsOneWidget);
    expect(
      tester
          .widget<StatusTag>(
            find.ancestor(of: tag, matching: find.byType(StatusTag)),
          )
          .status,
      RallyStatus.warning,
    );
    expect(inBlock(id, find.text(notifiedAtOf(at))), findsOneWidget);
    expect(find.text(entryLabel), findsNothing);
    expect(chipsIn(id), findsNothing);
  }

  group('段の出る・出ない（D1a）', () {
    testWidgets('知らせられる時間の中の確定済みの予約に、ラベル・案内の文・入口が「次までの練習」の段の後、キャンセルより前に出る', (
      tester,
    ) async {
      await open(tester, [lateBooking()]);

      expectEntry();
      expect(
        tester.widget<RallyButton>(buttonIn(id, entryLabel)).variant,
        RallyButtonVariant.secondary,
      );
      final order = [
        topOf(tester, inBlock(id, find.textContaining('次までの練習'))),
        topOf(tester, inBlock(id, find.text(sectionLabel))),
        topOf(tester, buttonIn(id, entryLabel)),
        topOf(tester, inBlock(id, find.text(cancelLabel))),
      ];
      expect(order, [...order]..sort());
      expect(order.toSet(), hasLength(order.length));
    });

    for (final (title, startsIn, shown) in [
      ('from ちょうど（開始の 2 時間前）は出る', Fixtures.latenessNotifiableLead, true),
      (
        '2 時間前より 1 秒でも前は出ない',
        Fixtures.latenessNotifiableLead + const Duration(seconds: 1),
        false,
      ),
      ('開始の 1 秒前（until の直前）は出る', const Duration(seconds: 1), true),
      ('3 日後（境目の外）は出ない', const Duration(days: 3), false),
    ]) {
      testWidgets(title, (tester) async {
        await open(tester, [lateBooking(startsIn: startsIn)]);

        expect(blockOf(id), findsOneWidget);
        if (shown) {
          expectEntry();
        } else {
          expectNoSection();
        }
      });
    }

    testWidgets('until ちょうど（開始時刻）以降の予約には出ない', (tester) async {
      device = until;
      await open(tester, [lateBooking()]);

      expect(blockOf(id), findsOneWidget);
      expectNoSection();
    });

    testWidgets('確定待ち・キャンセル済みの予約には、開始の 1 時間前でも出ない（サーバーは境目を返さない）', (
      tester,
    ) async {
      await open(tester, [
        Fixtures.myBooking(
          bookingId: 'pending-1',
          startsIn: const Duration(hours: 1),
          status: BookingStatus.pending,
          latenessWindow: true,
        ),
        Fixtures.myBooking(
          bookingId: 'cancelled-1',
          startsIn: const Duration(hours: 1),
          status: BookingStatus.cancelled,
          latenessWindow: true,
        ),
      ]);

      expect(blockOf('pending-1'), findsOneWidget);
      expect(blockOf('cancelled-1'), findsOneWidget);
      expectNoSection();
    });

    testWidgets('古いサーバー（lateness・from・until のキーが無い応答）では、時間の中でも段が出ず、一覧は出る', (
      tester,
    ) async {
      final api = FakeStudentApi(myBookings: [lateBooking()])
        ..omitLateness = true;
      await open(tester, const [], api: api);

      expect(blockOf(id), findsOneWidget);
      expect(buttonIn(id, cancelLabel), findsOneWidget);
      expectNoSection();
    });

    testWidgets('開いたまま from を迎えると、読み直さずに入口が出る（Timer）', (tester) async {
      device = from.subtract(const Duration(seconds: 30));
      final api = await open(tester, [lateBooking()]);
      expectNoSection();
      final loads = listCalls(api);

      await advance(tester, const Duration(seconds: 30));

      expectEntry();
      expect(listCalls(api), loads);
    });

    testWidgets('開いたまま until を迎えると、入力を開いていても段ごと消える（Timer）', (tester) async {
      device = until.subtract(const Duration(seconds: 30));
      await open(tester, [lateBooking()]);
      await tapIn(tester, id, entryLabel);
      expect(chipsIn(id), findsOneWidget);

      await advance(tester, const Duration(seconds: 30));

      expectNoSection();
    });
  });

  group('知らせる（D1・D1b）', () {
    testWidgets(
      '入口を押すと、同じ段に 5 つのチップ（未選択）・「知らせる」（primary）・「やめる」（text）が開き、入口は消える',
      (tester) async {
        await open(tester, [lateBooking()]);

        await tapIn(tester, id, entryLabel);

        expect(chipsIn(id), findsOneWidget);
        final chips = chipsOf(tester, id);
        expect([for (final o in chips.options) o.label], chipLabels);
        expect(chips.selected, isNull);
        expect(chips.error, isNull);
        expect(
          tester.widget<RallyButton>(buttonIn(id, sendLabel)).variant,
          RallyButtonVariant.primary,
        );
        expect(
          tester.widget<RallyButton>(buttonIn(id, closeLabel)).variant,
          RallyButtonVariant.text,
        );
        expect(buttonIn(id, entryLabel), findsNothing);
      },
    );

    testWidgets('選ばずに「知らせる」を押すと、チップの下に誤りの文が出て送らない。入力は開いたまま', (tester) async {
      final api = await open(tester, [lateBooking()]);
      await tapIn(tester, id, entryLabel);

      await tapIn(tester, id, sendLabel);

      expect(api.latenessNotified, isEmpty);
      expect(chipsOf(tester, id).error, notSelected);
      expect(inBlock(id, find.text(notSelected)), findsOneWidget);
      expect(buttonIn(id, sendLabel), findsOneWidget);
      expect(find.text(notifiedNotice), findsNothing);
    });

    for (final minutes in [5, 10, 15, 20, 30]) {
      testWidgets(
        '$minutes 分を選んで知らせると、確認を挟まずに送り、「${tagOf(minutes)}」・知らせた時刻・「取り消す」・「コーチに知らせました」に変わる',
        (tester) async {
          device = Fixtures.now.add(const Duration(minutes: 8));
          final api = await open(tester, [lateBooking()]);

          await notifyWith(tester, minutes);

          expect(api.latenessNotified, [(bookingId: id, minutes: minutes)]);
          expect(find.byType(Dialog), findsNothing);
          expectNotified(tester, minutes, device);
          expect(buttonIn(id, withdrawLabel), findsOneWidget);
          final notice = inBlock(id, find.text(notifiedNotice));
          expect(notice, findsOneWidget);
          expect(noticeStatus(tester, notice), RallyStatus.success);
          expect(
            topOf(tester, notice),
            greaterThan(topOf(tester, inBlock(id, find.text(tagOf(minutes))))),
          );
          expect(listCalls(api), 1);
        },
      );
    }

    testWidgets('「やめる」で入口に戻り、選んだ時間は捨てる（開き直すと未選択で、押すと誤りの文）', (tester) async {
      final api = await open(tester, [lateBooking()]);
      await tapIn(tester, id, entryLabel);
      await tapChip(tester, '20 分');
      expect(chipsOf(tester, id).selected, 20);

      await tapIn(tester, id, closeLabel);
      expectEntry();

      await tapIn(tester, id, entryLabel);
      expect(chipsOf(tester, id).selected, isNull);
      await tapIn(tester, id, sendLabel);
      expect(api.latenessNotified, isEmpty);
      expect(chipsOf(tester, id).error, notSelected);
    });

    testWidgets(
      '送信中は「知らせる」が読み込み中で、チップは disabled・「やめる」は text のまま押せない。二度押しても 1 回だけ送る',
      (tester) async {
        final gate = Completer<void>();
        final api = FakeStudentApi(myBookings: [lateBooking()])
          ..latenessGate = gate;
        await open(tester, const [], api: api);
        await tapIn(tester, id, entryLabel);
        await tapChip(tester, '10 分');

        await tester.tap(buttonIn(id, sendLabel));
        await tester.pump();

        expect(
          tester.widget<RallyButton>(buttonIn(id, sendLabel)).loading,
          isTrue,
        );
        final chips = chipsOf(tester, id);
        expect(chips.disabled, isTrue);
        expect(chips.selected, 10);
        final close = tester.widget<RallyButton>(buttonIn(id, closeLabel));
        expect(close.variant, RallyButtonVariant.text);
        expect(close.onPressed == null || close.loading, isTrue);
        await tester.tap(buttonIn(id, sendLabel), warnIfMissed: false);
        await tester.pump();
        expect(api.latenessNotified, hasLength(1));

        gate.complete();
        await tester.pumpAndSettle();

        expect(api.latenessNotified, hasLength(1));
        expectNotified(tester, 10, device);
      },
    );

    testWidgets('成功の知らせは次の操作（一覧を更新する）で消え、タグと時刻は読み直した一覧でも残る', (tester) async {
      await open(tester, [lateBooking()]);
      await notifyWith(tester, 15);
      expect(find.text(notifiedNotice), findsOneWidget);

      await tapText(tester, refreshLabel);

      expect(find.text(notifiedNotice), findsNothing);
      expectNotified(tester, 15, device);
      expect(buttonIn(id, withdrawLabel), findsOneWidget);
    });
  });

  group('取り消す（D2）', () {
    testWidgets('知らせ済みの予約は、タグ・時刻・「取り消す」（text）を出し、入口は出さない', (tester) async {
      await open(tester, [lateBooking(lateness: notified10)]);

      expectNotified(tester, 10, notifiedAt);
      expect(
        tester.widget<RallyButton>(buttonIn(id, withdrawLabel)).variant,
        RallyButtonVariant.text,
      );
      expect(find.text(notifiedNotice), findsNothing);
    });

    testWidgets('取り消す（204）と、確認を挟まずに通常の段に戻り「遅れの知らせを取り消しました」が出る。もう一度知らせられる', (
      tester,
    ) async {
      final api = await open(tester, [lateBooking(lateness: notified10)]);

      await tapIn(tester, id, withdrawLabel);

      expect(api.latenessWithdrawnBookingIds, [id]);
      expect(find.byType(Dialog), findsNothing);
      expectEntry();
      expect(find.text(tagOf(10)), findsNothing);
      expect(find.text(notifiedAtOf(notifiedAt)), findsNothing);
      final notice = inBlock(id, find.text(withdrawnNotice));
      expect(notice, findsOneWidget);
      expect(noticeStatus(tester, notice), RallyStatus.success);
      expect(listCalls(api), 1);

      await notifyWith(tester, 30);
      expect(api.latenessNotified, [(bookingId: id, minutes: 30)]);
      expectNotified(tester, 30, device);
      expect(find.text(withdrawnNotice), findsNothing);
    });

    testWidgets('取り消し中は「取り消す」が読み込み中で、二度押しても 1 回だけ送る', (tester) async {
      final gate = Completer<void>();
      final api = FakeStudentApi(
        myBookings: [lateBooking(lateness: notified10)],
      )..latenessGate = gate;
      await open(tester, const [], api: api);

      await tester.tap(buttonIn(id, withdrawLabel));
      await tester.pump();

      expect(
        tester.widget<RallyButton>(buttonIn(id, withdrawLabel)).loading,
        isTrue,
      );
      await tester.tap(buttonIn(id, withdrawLabel), warnIfMissed: false);
      await tester.pump();
      expect(api.latenessWithdrawnBookingIds, [id]);

      gate.complete();
      await tester.pumpAndSettle();
      expect(api.latenessWithdrawnBookingIds, [id]);
      expectEntry();
    });
  });

  group('知らせるの失敗ごとの表示（§6 の表）', () {
    testWidgets(
      '409 booking_already_started: 入力を閉じ、入口を出さず案内の文だけ残し、段の中に danger の文。読み直さない',
      (tester) async {
        final api = FakeStudentApi(myBookings: [lateBooking()]);
        api.latenessFailures[id] = Fixtures.bookingAlreadyStarted;
        await open(tester, const [], api: api);
        final loads = listCalls(api);

        await notifyWith(tester, 10);

        expect(api.latenessNotified, [(bookingId: id, minutes: 10)]);
        expect(inBlock(id, find.textContaining(guideTail)), findsOneWidget);
        expect(find.text(entryLabel), findsNothing);
        expect(chipsIn(id), findsNothing);
        final notice = inBlock(id, find.text(notifyStarted));
        expect(notice, findsOneWidget);
        expect(noticeStatus(tester, notice), RallyStatus.danger);
        expect(find.text(notifyFailed), findsNothing);
        expect(listCalls(api), loads);
      },
    );

    testWidgets('409 booking_already_started に添う時計のずれで、サーバーに合わせた時計を直す', (
      tester,
    ) async {
      final api = FakeStudentApi(myBookings: [lateBooking()]);
      api.latenessFailures[id] = const StudentApiException(
        statusCode: 409,
        error: ApiError(
          code: ErrorCode.bookingAlreadyStarted,
          message: 'booking already started',
        ),
        clockOffset: Duration(hours: 2),
      );
      await open(tester, const [], api: api);
      expect(container.read(serverClockProvider).offset, Duration.zero);

      await notifyWith(tester, 10);

      expect(
        container.read(serverClockProvider).offset,
        const Duration(hours: 2),
      );
      expect(find.text(entryLabel), findsNothing);
      // 開始を過ぎて「これまで」に移っても、読み直すまで予約のまとまりの中に案内の文と danger の文を残す
      expect(inBlock(id, find.textContaining(guideTail)), findsOneWidget);
      expect(chipsIn(id), findsNothing);
      expect(buttonIn(id, entryLabel), findsNothing);
      final notice = inBlock(id, find.text(notifyStarted));
      expect(notice, findsOneWidget);
      expect(noticeStatus(tester, notice), RallyStatus.danger);

      // 一覧を読み直すと、文も段も消える
      await tapText(tester, refreshLabel);
      expect(find.text(notifyStarted), findsNothing);
      expectNoSection();
    });

    testWidgets(
      '409 lateness_not_yet_notifiable: 時計のずれで時計を直し、入口を消して「まだ知らせられません。HH:mm から…」（warning）。from を迎えると入口が戻り文は消える',
      (tester) async {
        // 端末の時計が 60 秒進んでいて、アプリは from を 30 秒過ぎたと思っているが、サーバーではまだ from の 30 秒前
        device = from.add(const Duration(seconds: 30));
        final api = FakeStudentApi(myBookings: [lateBooking()]);
        api.latenessFailures[id] = const StudentApiException(
          statusCode: 409,
          error: ApiError(
            code: ErrorCode.latenessNotYetNotifiable,
            message: 'lateness not yet notifiable',
          ),
          clockOffset: Duration(seconds: -60),
        );
        await open(tester, const [], api: api);
        expectEntry();
        final loads = listCalls(api);

        await notifyWith(tester, 5);

        expect(
          container.read(serverClockProvider).offset,
          const Duration(seconds: -60),
        );
        expect(find.text(entryLabel), findsNothing);
        expect(chipsIn(id), findsNothing);
        final notice = inBlock(id, find.text(notYetOf(from)));
        expect(notice, findsOneWidget);
        expect(noticeStatus(tester, notice), RallyStatus.warning);
        expect(listCalls(api), loads);

        // サーバーの時計で from を迎える（端末の時計で 30 秒後）
        api.latenessFailures.clear();
        await advance(tester, const Duration(seconds: 30));

        expectEntry();
        expect(find.text(notYetOf(from)), findsNothing);
        expect(listCalls(api), loads);
      },
    );

    for (final (title, failure) in [
      (
        '409 invalid_booking_state（ほかの端末でキャンセルした）',
        Fixtures.invalidBookingState,
      ),
      ('404（予約が無くなった）', Fixtures.entitlementNotFound),
    ]) {
      testWidgets('$title: 一覧を読み直してサーバーに合わせ、画面の上に warning の文を出す', (
        tester,
      ) async {
        final api = FakeStudentApi(myBookings: [lateBooking()]);
        await open(tester, const [], api: api);
        // サーバーではもうキャンセル済み（読み直すと「これまで」に移り、段は無い）
        api.myBookings[0] = Fixtures.myBooking(
          bookingId: id,
          startsIn: const Duration(hours: 1),
          status: BookingStatus.cancelled,
          latenessWindow: true,
        );
        api.latenessFailures[id] = failure;
        final loads = listCalls(api);

        await notifyWith(tester, 10);

        expect(listCalls(api), loads + 1);
        final notice = find.text(notifyChanged);
        expect(notice, findsOneWidget);
        expect(inBlock(id, notice), findsNothing);
        expect(noticeStatus(tester, notice), RallyStatus.warning);
        expect(topOf(tester, notice), lessThan(topOf(tester, blockOf(id))));
        expect(inBlock(id, find.text(cancelLabel)), findsNothing);
        expectNoSection();
        expect(find.text(notifyFailed), findsNothing);
      });
    }

    testWidgets(
      '409 invalid_booking_state の読み直しに失敗したら、読み込み失敗の文と並べ、前の一覧を残して入力を閉じ入口に戻す',
      (tester) async {
        final failures = <String, StudentApiException>{};
        final api = FakeStudentApi(
          myBookings: [lateBooking()],
          failures: failures,
        );
        await open(tester, const [], api: api);
        api.latenessFailures[id] = Fixtures.invalidBookingState;
        failures['listMyBookings'] = Fixtures.unreachable;

        await notifyWith(tester, 10);

        expect(find.text(notifyChanged), findsOneWidget);
        expect(find.text(loadFailed), findsOneWidget);
        expect(blockOf(id), findsOneWidget);
        expectEntry();
      },
    );

    for (final (title, failure) in [
      ('422 validation_failed（契約の食い違い）', Fixtures.validationFailed),
      ('通信の失敗', Fixtures.unreachable),
      ('5xx', const StudentApiException(statusCode: 500)),
    ]) {
      testWidgets('$title: 状態 7。入力は開いたまま選んだ時間を残し、段の中に danger の文。押し直すと通る', (
        tester,
      ) async {
        final api = FakeStudentApi(myBookings: [lateBooking()]);
        api.latenessFailures[id] = failure;
        await open(tester, const [], api: api);
        final loads = listCalls(api);

        await notifyWith(tester, 10);

        final notice = inBlock(id, find.text(notifyFailed));
        expect(notice, findsOneWidget);
        expect(noticeStatus(tester, notice), RallyStatus.danger);
        expect(chipsIn(id), findsOneWidget);
        expect(chipsOf(tester, id).selected, 10);
        expect(buttonIn(id, sendLabel), findsOneWidget);
        expect(find.text(tagOf(10)), findsNothing);
        expect(listCalls(api), loads);

        api.latenessFailures.clear();
        await tapIn(tester, id, sendLabel);

        expect(api.latenessNotified, [
          (bookingId: id, minutes: 10),
          (bookingId: id, minutes: 10),
        ]);
        expect(find.text(notifyFailed), findsNothing);
        expectNotified(tester, 10, device);
      });
    }

    testWidgets('401: 段は変えず（入力は開いたまま・送信中は解く）、今の帯のログイン期限切れの案内に任せる', (
      tester,
    ) async {
      final api = FakeStudentApi(myBookings: [lateBooking()]);
      api.latenessFailures[id] = const StudentApiException(
        statusCode: 401,
        error: ApiError(code: ErrorCode.unauthorized, message: 'unauthorized'),
      );
      await open(tester, const [], api: api);

      await notifyWith(tester, 10);

      expect(find.text(expiredBanner), findsOneWidget);
      expect(find.text(notifyFailed), findsNothing);
      expect(inBlock(id, find.byType(Notice)), findsNothing);
      expect(chipsIn(id), findsOneWidget);
      expect(
        tester.widget<RallyButton>(buttonIn(id, sendLabel)).loading,
        isFalse,
      );
    });
  });

  group('取り消すの失敗ごとの表示（§6 の表）', () {
    testWidgets(
      '409 booking_already_started: 状態 10。タグと時刻は残し「取り消す」を消して、段の中に danger の文。読み直さない',
      (tester) async {
        final api = FakeStudentApi(
          myBookings: [lateBooking(lateness: notified10)],
        );
        api.latenessFailures[id] = Fixtures.bookingAlreadyStarted;
        await open(tester, const [], api: api);
        final loads = listCalls(api);

        await tapIn(tester, id, withdrawLabel);

        expectNotified(tester, 10, notifiedAt);
        expect(find.text(withdrawLabel), findsNothing);
        final notice = inBlock(id, find.text(withdrawStarted));
        expect(notice, findsOneWidget);
        expect(noticeStatus(tester, notice), RallyStatus.danger);
        expect(find.text(withdrawFailed), findsNothing);
        expect(listCalls(api), loads);
      },
    );

    for (final (title, failure) in [
      ('409 invalid_booking_state', Fixtures.invalidBookingState),
      ('404', Fixtures.entitlementNotFound),
    ]) {
      testWidgets('$title: 一覧を読み直してサーバーに合わせ、画面の上に warning の文を出す', (
        tester,
      ) async {
        final api = FakeStudentApi(
          myBookings: [lateBooking(lateness: notified10)],
        );
        await open(tester, const [], api: api);
        api.myBookings[0] = Fixtures.myBooking(
          bookingId: id,
          startsIn: const Duration(hours: 1),
          status: BookingStatus.cancelled,
          latenessWindow: true,
        );
        api.latenessFailures[id] = failure;
        final loads = listCalls(api);

        await tapIn(tester, id, withdrawLabel);

        expect(listCalls(api), loads + 1);
        final notice = find.text(withdrawChanged);
        expect(notice, findsOneWidget);
        expect(inBlock(id, notice), findsNothing);
        expect(noticeStatus(tester, notice), RallyStatus.warning);
        expectNoSection();
        expect(find.text(tagOf(10)), findsNothing);
      });
    }

    testWidgets(
      '409 invalid_booking_state の読み直しに失敗したら、読み込み失敗の文と並べ、前の一覧と段はそのまま',
      (tester) async {
        final failures = <String, StudentApiException>{};
        final api = FakeStudentApi(
          myBookings: [lateBooking(lateness: notified10)],
          failures: failures,
        );
        await open(tester, const [], api: api);
        api.latenessFailures[id] = Fixtures.invalidBookingState;
        failures['listMyBookings'] = Fixtures.unreachable;

        await tapIn(tester, id, withdrawLabel);

        expect(find.text(withdrawChanged), findsOneWidget);
        expect(find.text(loadFailed), findsOneWidget);
        expectNotified(tester, 10, notifiedAt);
        expect(buttonIn(id, withdrawLabel), findsOneWidget);
      },
    );

    for (final (title, failure) in [
      ('通信の失敗', Fixtures.unreachable),
      ('5xx', const StudentApiException(statusCode: 503)),
    ]) {
      testWidgets('$title: 状態 7。タグ・時刻・「取り消す」は残し、段の中に danger の文。押し直すと通る', (
        tester,
      ) async {
        final api = FakeStudentApi(
          myBookings: [lateBooking(lateness: notified10)],
        );
        api.latenessFailures[id] = failure;
        await open(tester, const [], api: api);
        final loads = listCalls(api);

        await tapIn(tester, id, withdrawLabel);

        final notice = inBlock(id, find.text(withdrawFailed));
        expect(notice, findsOneWidget);
        expect(noticeStatus(tester, notice), RallyStatus.danger);
        expectNotified(tester, 10, notifiedAt);
        expect(buttonIn(id, withdrawLabel), findsOneWidget);
        expect(listCalls(api), loads);

        api.latenessFailures.clear();
        await tapIn(tester, id, withdrawLabel);

        expect(find.text(withdrawFailed), findsNothing);
        expectEntry();
        expect(find.text(withdrawnNotice), findsOneWidget);
      });
    }

    testWidgets('401: 段は変えず、今の帯のログイン期限切れの案内に任せる', (tester) async {
      final api = FakeStudentApi(
        myBookings: [lateBooking(lateness: notified10)],
      );
      api.latenessFailures[id] = const StudentApiException(
        statusCode: 401,
        error: ApiError(code: ErrorCode.unauthorized, message: 'unauthorized'),
      );
      await open(tester, const [], api: api);

      await tapIn(tester, id, withdrawLabel);

      expect(find.text(expiredBanner), findsOneWidget);
      expect(inBlock(id, find.byType(Notice)), findsNothing);
      expectNotified(tester, 10, notifiedAt);
      expect(buttonIn(id, withdrawLabel), findsOneWidget);
      expect(
        tester.widget<RallyButton>(buttonIn(id, withdrawLabel)).loading,
        isFalse,
      );
    });
  });

  group('開いたまま until を過ぎたとき（D2a・§8）', () {
    testWidgets(
      '時計を until 以降に進めても、ほかの段を押して描き直しても「取り消す」は残り、押して 409 booking_already_started の後にタグと時刻を残して消える',
      (tester) async {
        device = until.subtract(const Duration(minutes: 1));
        final api = await open(tester, [lateBooking(lateness: notified10)]);
        expect(buttonIn(id, withdrawLabel), findsOneWidget);

        await advance(tester, const Duration(minutes: 2));
        expect(buttonIn(id, withdrawLabel), findsOneWidget);
        // ほかの段（次までの練習）を押して描き直しても、今の時刻で比べ直さない
        await tapIn(tester, id, markPracticeLabel);
        await advance(tester, const Duration(minutes: 1));
        expectNotified(tester, 10, notifiedAt);
        expect(buttonIn(id, withdrawLabel), findsOneWidget);

        // サーバーの時刻は until を過ぎているので、Fake は 409 booking_already_started を返す
        await tapIn(tester, id, withdrawLabel);

        expect(api.latenessWithdrawnBookingIds, [id]);
        expectNotified(tester, 10, notifiedAt);
        expect(find.text(withdrawLabel), findsNothing);
        expect(inBlock(id, find.text(withdrawStarted)), findsOneWidget);
      },
    );

    testWidgets('until を過ぎてから一覧を読み直すと、「取り消す」は出ない（読めた時点が until 以降）', (
      tester,
    ) async {
      device = until.subtract(const Duration(minutes: 1));
      await open(tester, [lateBooking(lateness: notified10)]);

      await advance(tester, const Duration(minutes: 2));
      await tapText(tester, refreshLabel);

      expect(blockOf(id), findsOneWidget);
      expect(find.text(withdrawLabel), findsNothing);
      expect(find.text(entryLabel), findsNothing);
    });
  });

  group('端末の時計が until の 1 秒前のまま、知らせるが 409 booking_already_started（clockOffset null）で断られたとき（D1a・§8 F5）', () {
    testWidgets('Timer を進めても・ほかの段を押しても入口は出ず、一覧を読み直すと段が消える', (tester) async {
      device = until.subtract(const Duration(seconds: 1));
      // サーバーだけが開始を過ぎたと答え、応答に Date が無い（clockOffset は null で、時計は直らない）
      final api = FakeStudentApi(myBookings: [lateBooking()]);
      api.latenessFailures[id] = Fixtures.bookingAlreadyStarted;
      await open(tester, const [], api: api);
      expectEntry();

      await notifyWith(tester, 10);
      expect(container.read(serverClockProvider).offset, Duration.zero);
      expect(find.text(entryLabel), findsNothing);
      expect(inBlock(id, find.text(notifyStarted)), findsOneWidget);

      // Timer を進める（端末の時計は until の 1 秒前のまま。境目の Timer が鳴っても入口は戻らない）
      await tester.pump(const Duration(milliseconds: 900));
      await tester.pump(const Duration(seconds: 2));
      await tester.pumpAndSettle();
      expect(find.text(entryLabel), findsNothing);
      expect(chipsIn(id), findsNothing);

      // ほかの段（次までの練習）を押して描き直しても、入口は出ない
      await tapIn(tester, id, markPracticeLabel);
      expect(api.practiceMarkedBookingIds, ['practice-past']);
      expect(find.text(entryLabel), findsNothing);

      // 端末の時計が until を過ぎても出ない
      await advance(tester, const Duration(seconds: 2));
      expect(find.text(entryLabel), findsNothing);

      // 一覧を読み直す（サーバーの Date は until 以降を示す）と、段ごと消える
      api.clockOffset = const Duration(seconds: 1);
      device = until.subtract(const Duration(seconds: 1));
      await tapText(tester, refreshLabel);

      expectNoSection();
      expect(find.text(notifyStarted), findsNothing);
    });

    testWidgets('読み直しに失敗したら、断られた印は残り、入口は出ないまま', (tester) async {
      device = until.subtract(const Duration(seconds: 1));
      final failures = <String, StudentApiException>{};
      final api = FakeStudentApi(
        myBookings: [lateBooking()],
        failures: failures,
      );
      api.latenessFailures[id] = Fixtures.bookingAlreadyStarted;
      await open(tester, const [], api: api);
      await notifyWith(tester, 10);

      failures['listMyBookings'] = Fixtures.unreachable;
      await tapText(tester, refreshLabel);

      expect(find.text(loadFailed), findsOneWidget);
      expect(find.text(entryLabel), findsNothing);
    });

    testWidgets('断られた印はその予約だけ。同じ一覧のほかの予約の入口は出たまま', (tester) async {
      device = until.subtract(const Duration(seconds: 1));
      final api = FakeStudentApi(
        myBookings: [
          lateBooking(),
          Fixtures.myBooking(
            bookingId: 'late-2',
            startsIn: const Duration(minutes: 90),
            latenessWindow: true,
          ),
        ],
      );
      api.latenessFailures[id] = Fixtures.bookingAlreadyStarted;
      await open(tester, const [], api: api);

      await notifyWith(tester, 10);

      expect(buttonIn(id, entryLabel), findsNothing);
      expect(buttonIn('late-2', entryLabel), findsOneWidget);
    });
  });

  group('今の段と操作は変えない（守るストーリー）', () {
    testWidgets('知らせ済みでも、同じカードの「次までの練習」の記録とその知らせ、キャンセル規定の文・キャンセルは今までどおり', (
      tester,
    ) async {
      final api = await open(tester, [lateBooking(lateness: notified10)]);

      expect(buttonIn(id, cancelLabel), findsOneWidget);
      await tapIn(tester, id, markPracticeLabel);

      expect(api.practiceMarkedBookingIds, ['practice-past']);
      expect(inBlock(id, find.text('やったと記録しました')), findsOneWidget);
      expectNotified(tester, 10, notifiedAt);
      expect(buttonIn(id, cancelLabel), findsOneWidget);
    });

    testWidgets('知らせ済みの予約をキャンセルすると、今までどおりキャンセルでき、段ごと消える', (tester) async {
      final api = await open(tester, [lateBooking(lateness: notified10)]);

      await tapIn(tester, id, cancelLabel);
      await tapText(tester, 'キャンセルする');

      expect(api.calls, contains('cancelBooking'));
      expect(api.latenessWithdrawnBookingIds, isEmpty);
      expectNoSection();
      expect(find.text(tagOf(10)), findsNothing);
    });
  });
}
