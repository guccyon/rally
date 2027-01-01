import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/state/subscription.dart';
import 'package:rally_student_app/ui/components/rally_button.dart';
import 'package:rally_student_app/ui/labels.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

/// 「やりたいこと」を書く画面（S2）を、自分の予約（S1）の入口から開いて確かめる（t-702・tk-144）。
///
/// 受け入れ条件の番号（チケットの「終わりの条件」を前から数えたもの。my_bookings_screen_test.dart・lesson_goal_test.dart も同じ番号）:
///  1 書いて保存すると、一覧の抜粋が変わる
///  2 保存すると、成功の知らせが出る
///  3 書き直せる
///  4 空・空白だけは保存できない
///  5 409 booking_already_started と 409 invalid_booking_state で、別の文が出る
///  6 lesson_goal_editable_until が無い（古い backend の応答）と、入口が出ず未記入は「—」
///  7 lesson_goal_editable_until を過ぎた予約は、入口が出ず未記入は「—」
///  8 キャンセルの後も、ほかの予約の lessonGoal が残る
///  9 書かなくても、確定・キャンセル・入室の流れが今のまま
/// 10 capture_test.dart に S2 と記入済みの S1 がある
///
/// 画面の部品の型ではなく、入口の押下から文言で確かめる（新しい画面のクラス名に依らない）。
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

  const startsIn = Duration(days: 3);

  /// 書ける予約（サーバーは開始時刻を境目にする）
  MyBooking writable({
    String id = 'booking-goal',
    String? goal,
    Duration startsIn = startsIn,
  }) => Fixtures.myBooking(
    bookingId: id,
    startsIn: startsIn,
    lessonGoalEditableUntil: Fixtures.now.add(startsIn),
    lessonGoal: goal == null
        ? null
        : BookingLessonGoal(body: goal, updatedAt: Fixtures.now),
  );

  const writeLabel = 'やりたいことを書く';
  const rewriteLabel = '書き直す';
  const saveLabel = '保存する';
  const emptyReason = '1 字以上書くと保存できます。';
  const savedNotice = 'やりたいことを保存しました。コーチはレッスンの前に読めます。';
  const startedNotice =
      'レッスンが始まったため、やりたいことを保存できませんでした。伝えたいことは、レッスンの中でコーチに話してください。';
  const cancelledNotice =
      'この予約はキャンセルされたため、やりたいことを保存できませんでした。「自分の予約」に戻って、予約を確かめてください。';
  const failedNotice = '保存できませんでした。通信を確かめて、もう一度「保存する」を押してください。';
  const discardTitle = '書いた内容を捨てますか？';
  const backTooltip = '自分の予約に戻る';

  Finder block(String id) => find.byKey(ValueKey('my-booking-$id'));
  Finder inBlock(String id, Finder f) =>
      find.descendant(of: block(id), matching: f);
  Finder entryOf(String id, String label) =>
      inBlock(id, find.widgetWithText(RallyButton, label));
  Finder save() => find.widgetWithText(RallyButton, saveLabel);
  Finder field() => find.byType(TextField);
  String fieldText(WidgetTester t) =>
      t.widget<TextField>(field()).controller!.text;
  bool saveEnabled(WidgetTester t) =>
      t.widget<RallyButton>(save()).onPressed != null;

  Future<ProviderContainer> openBookings(
    WidgetTester tester,
    FakeStudentApi api,
  ) async {
    await tester.binding.setSurfaceSize(const Size(800, 1600));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await tester.tap(find.byTooltip('自分の予約'));
    await tester.pumpAndSettle();
    return container;
  }

  /// 自分の予約の [id] の入口（[label]）を押して、書く画面を開く
  Future<void> openWriter(
    WidgetTester tester,
    String id, {
    String label = writeLabel,
  }) async {
    final button = entryOf(id, label);
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();
  }

  Future<void> type(WidgetTester tester, String text) async {
    await tester.enterText(field(), text);
    await tester.pump();
  }

  Future<void> back(WidgetTester tester) async {
    await tester.tap(find.byTooltip(backTooltip));
    await tester.pumpAndSettle();
  }

  Future<(FakeStudentApi, ProviderContainer)> openedWriter(
    WidgetTester tester, {
    List<MyBooking>? bookings,
    Map<String, StudentApiException> failures = const {},
    String label = writeLabel,
  }) async {
    final list = bookings ?? [writable()];
    final api = FakeStudentApi(myBookings: list, failures: {...failures});
    final container = await openBookings(tester, api);
    await openWriter(tester, list.first.booking.bookingId, label: label);
    return (api, container);
  }

  testWidgets('条件 4・1・2: 空・空白だけでは「保存する」が無効で理由を出し、書くと有効になる', (tester) async {
    final (api, container) = await openedWriter(tester);

    expect(container.read(studentFlowProvider).step, FlowStep.lessonGoal);
    expect(find.text('やりたいことを書く'), findsOneWidget); // 上の帯の題
    expect(find.byTooltip(backTooltip), findsOneWidget);
    expect(find.text('やりたいこと・困っていること'), findsOneWidget);
    expect(find.text('書かなくてもレッスンは受けられます。コーチがレッスンの前に読みます。'), findsOneWidget);
    expect(find.text('0/300'), findsOneWidget);
    // 対象の予約（日時とコーチ）
    final item = writable();
    expect(
      find.textContaining(
        formatTimeRange(item.slot.startsAt, item.slot.endsAt),
      ),
      findsOneWidget,
    );
    expect(find.textContaining('佐藤'), findsOneWidget);

    expect(saveEnabled(tester), isFalse);
    expect(find.text(emptyReason), findsOneWidget);

    await type(tester, '   ');
    expect(saveEnabled(tester), isFalse);
    expect(find.text(emptyReason), findsOneWidget);
    await type(tester, ' \n　 ');
    expect(saveEnabled(tester), isFalse);

    await type(tester, 'サ');
    expect(saveEnabled(tester), isTrue);
    expect(find.text(emptyReason), findsNothing);
    expect(find.text('1/300'), findsOneWidget);

    await type(tester, '');
    expect(saveEnabled(tester), isFalse);
    expect(find.text(emptyReason), findsOneWidget);
    // 無効のあいだに押しても送らない
    await tester.tap(save(), warnIfMissed: false);
    await tester.pumpAndSettle();
    expect(api.lessonGoalBodies, isEmpty);
    expect(api.calls, isNot(contains('saveMyBookingLessonGoal')));
  });

  testWidgets('条件 1・2: 保存すると前後の空白を除いた本文を送り、一覧に戻って成功の知らせと抜粋を出す', (tester) async {
    final (api, container) = await openedWriter(tester);

    await type(tester, '  サーブのトスが安定しない  ');
    await tester.tap(save());
    await tester.pumpAndSettle();

    expect(api.lessonGoalBodies, ['サーブのトスが安定しない']);
    expect(api.requests, contains('booking-goal'));
    final state = container.read(studentFlowProvider);
    expect(state.step, FlowStep.myBookings);
    expect(state.busy, isFalse);
    expect(find.text(savedNotice), findsOneWidget);
    expect(find.text('サーブのトスが安定しない'), findsOneWidget);
    expect(entryOf('booking-goal', rewriteLabel), findsOneWidget);
    expect(entryOf('booking-goal', writeLabel), findsNothing);
    expect(find.text('書いた内容を捨てますか？'), findsNothing);
    // 知らせは、次の操作（一覧の更新）まで残る
    expect(find.text(savedNotice), findsOneWidget);
    await tester.tap(find.text('一覧を更新する'));
    await tester.pumpAndSettle();
    expect(find.text(savedNotice), findsNothing);
    // 更新しても抜粋は残る（サーバーの値）
    expect(find.text('サーブのトスが安定しない'), findsOneWidget);
  });

  testWidgets('条件 1: 抜粋は改行を 1 つの空白に詰めて、2 行で省略する', (tester) async {
    final (_, _) = await openedWriter(tester);
    await type(tester, 'フォームを見てほしい\n\nサーブが入らない');
    await tester.tap(save());
    await tester.pumpAndSettle();

    final excerpt = find.text('フォームを見てほしい サーブが入らない');
    expect(excerpt, findsOneWidget);
    final text = tester.widget<Text>(excerpt);
    expect(text.maxLines, 2);
    expect(text.overflow, TextOverflow.ellipsis);
  });

  testWidgets('条件 3: 書き直しは前の文を入れて開き、変えて保存すると抜粋が新しい文になる', (tester) async {
    final (api, container) = await openedWriter(
      tester,
      bookings: [writable(goal: 'バックハンドが苦手')],
      label: rewriteLabel,
    );

    expect(find.text('やりたいことを書く'), findsOneWidget); // 書き直しでも題は同じ
    expect(fieldText(tester), 'バックハンドが苦手');
    expect(saveEnabled(tester), isTrue);
    expect(find.text(emptyReason), findsNothing);

    await type(tester, 'バックハンドとボレー');
    await tester.tap(save());
    await tester.pumpAndSettle();

    expect(api.lessonGoalBodies, ['バックハンドとボレー']);
    expect(container.read(studentFlowProvider).step, FlowStep.myBookings);
    expect(find.text('バックハンドとボレー'), findsOneWidget);
    expect(find.text('バックハンドが苦手'), findsNothing);
    expect(find.text(savedNotice), findsOneWidget);
    expect(entryOf('booking-goal', rewriteLabel), findsOneWidget);
  });

  testWidgets('条件 3・4: 書き直しで全部消すと保存できず、消して保存する道はない', (tester) async {
    final (api, _) = await openedWriter(
      tester,
      bookings: [writable(goal: 'バックハンドが苦手')],
      label: rewriteLabel,
    );

    await type(tester, '');
    expect(saveEnabled(tester), isFalse);
    expect(find.text(emptyReason), findsOneWidget);
    await type(tester, '   ');
    expect(saveEnabled(tester), isFalse);
    expect(api.lessonGoalBodies, isEmpty);
  });

  testWidgets('上限 300 文字: 301 字目は入らず、文字数は 300/300、300 字はそのまま保存できる', (
    tester,
  ) async {
    final (api, _) = await openedWriter(tester);
    final long = List.filled(301, 'あ').join();

    await type(tester, long);

    expect(fieldText(tester).characters.length, 300);
    expect(find.text('300/300'), findsOneWidget);
    expect(saveEnabled(tester), isTrue);
    await tester.tap(save());
    await tester.pumpAndSettle();
    expect(api.lessonGoalBodies.single, List.filled(300, 'あ').join());
  });

  testWidgets('保存を素早く二度押しても、送るのは 1 回', (tester) async {
    final (api, _) = await openedWriter(tester);
    await type(tester, '二度押し');

    await doubleTapInOneFrame(tester, save());

    expect(api.lessonGoalBodies, ['二度押し']);
  });

  group('書きかけで戻る', () {
    testWidgets('何も書いていなければ、確認なしで自分の予約に戻り、送らない', (tester) async {
      final (api, container) = await openedWriter(tester);

      await back(tester);

      expect(find.text(discardTitle), findsNothing);
      expect(container.read(studentFlowProvider).step, FlowStep.myBookings);
      expect(api.lessonGoalBodies, isEmpty);
      expect(entryOf('booking-goal', writeLabel), findsOneWidget);
    });

    testWidgets('書き直しで保存済みの文から変えていなければ確認なし、変えたら確認を出す', (tester) async {
      final (_, container) = await openedWriter(
        tester,
        bookings: [writable(goal: 'バックハンドが苦手')],
        label: rewriteLabel,
      );

      await type(tester, 'バックハンドが苦手！');
      await type(tester, 'バックハンドが苦手'); // 元に戻した
      await back(tester);
      expect(find.text(discardTitle), findsNothing);
      expect(container.read(studentFlowProvider).step, FlowStep.myBookings);

      await openWriter(tester, 'booking-goal', label: rewriteLabel);
      await type(tester, 'ボレーも');
      await back(tester);
      expect(find.text(discardTitle), findsOneWidget);
      expect(container.read(studentFlowProvider).step, FlowStep.lessonGoal);
    });

    testWidgets('確認の「やめる」で書き続けられ、「書いた内容を捨てる」で書いた内容を送らずに戻る', (tester) async {
      final (api, container) = await openedWriter(tester);
      await type(tester, '書きかけ');

      await back(tester);

      expect(find.text(discardTitle), findsOneWidget);
      expect(find.text('保存していない内容は消えます。予約はそのまま残ります。'), findsOneWidget);
      await tester.tap(find.text('やめる'));
      await tester.pumpAndSettle();
      expect(find.text(discardTitle), findsNothing);
      expect(container.read(studentFlowProvider).step, FlowStep.lessonGoal);
      expect(fieldText(tester), '書きかけ');

      await back(tester);
      await tester.tap(find.text('書いた内容を捨てる'));
      await tester.pumpAndSettle();

      expect(container.read(studentFlowProvider).step, FlowStep.myBookings);
      expect(api.lessonGoalBodies, isEmpty);
      // 予約はそのまま、未記入のまま
      expect(entryOf('booking-goal', writeLabel), findsOneWidget);
      expect(find.text('書きかけ'), findsNothing);
      // 開き直すと、捨てた文は残っていない
      await openWriter(tester, 'booking-goal');
      expect(fieldText(tester), isEmpty);
    });
  });

  group('条件 5: 書けなくなったときの 2 つの 409 は、別の文を出す', () {
    testWidgets(
      '409 booking_already_started は「レッスンが始まった」の文。入れた文は残り、保存は出さず、戻るは確認なし',
      (tester) async {
        final (api, container) = await openedWriter(
          tester,
          failures: {'saveMyBookingLessonGoal': Fixtures.bookingAlreadyStarted},
        );
        await type(tester, '書いたのに始まっていた');

        await tester.tap(save());
        await tester.pumpAndSettle();

        expect(api.lessonGoalBodies, ['書いたのに始まっていた']);
        expect(find.text(startedNotice), findsOneWidget);
        expect(find.text(cancelledNotice), findsNothing);
        expect(find.text('書いたのに始まっていた'), findsOneWidget); // 写せるように残す
        expect(save(), findsNothing);
        expect(container.read(studentFlowProvider).step, FlowStep.lessonGoal);

        api.calls.clear();
        await back(tester);
        expect(find.text(discardTitle), findsNothing);
        expect(container.read(studentFlowProvider).step, FlowStep.myBookings);
        expect(api.calls, contains('listMyBookings')); // 一覧を読み直す
      },
    );

    testWidgets('409 invalid_booking_state は「キャンセルされた」の文。始まった文は出さない', (
      tester,
    ) async {
      final (api, container) = await openedWriter(
        tester,
        failures: {'saveMyBookingLessonGoal': Fixtures.invalidBookingState},
      );
      await type(tester, 'キャンセルされていた');

      await tester.tap(save());
      await tester.pumpAndSettle();

      expect(api.lessonGoalBodies, ['キャンセルされていた']);
      expect(find.text(cancelledNotice), findsOneWidget);
      expect(find.text(startedNotice), findsNothing);
      expect(find.text('キャンセルされていた'), findsOneWidget);
      expect(save(), findsNothing);

      await back(tester);
      expect(find.text(discardTitle), findsNothing);
      expect(container.read(studentFlowProvider).step, FlowStep.myBookings);
    });

    test('2 つの文は別の文（取り違えを見逃さない）', () {
      expect(startedNotice, isNot(cancelledNotice));
    });

    testWidgets('読み直した一覧で、書けなくなった予約は入口が無く「これまでの予約」に移る', (tester) async {
      final api = FakeStudentApi(myBookings: [writable()], failures: {});
      await openBookings(tester, api);
      await openWriter(tester, 'booking-goal');
      await type(tester, '間に合わなかった');
      // 開いているあいだに、サーバーでは始まった（一覧の予約は始まったものになる）
      api.myBookings[0] = Fixtures.myBooking(
        bookingId: 'booking-goal',
        startsIn: const Duration(days: -1),
      );
      api.failures['saveMyBookingLessonGoal'] = Fixtures.bookingAlreadyStarted;

      await tester.tap(save());
      await tester.pumpAndSettle();
      await back(tester);

      expect(find.text(writeLabel), findsNothing);
      expect(find.text(rewriteLabel), findsNothing);
      expect(
        tester.getTopLeft(block('booking-goal')).dy,
        greaterThan(tester.getTopLeft(find.text('これまでの予約')).dy),
      );
    });
  });

  testWidgets('通信の失敗は入れた文を残して知らせ、直したあとの「保存する」で保存できる', (tester) async {
    final (api, container) = await openedWriter(
      tester,
      failures: {'saveMyBookingLessonGoal': Fixtures.unreachable},
    );
    await type(tester, '通信が切れた');

    await tester.tap(save());
    await tester.pumpAndSettle();

    expect(find.text(failedNotice), findsOneWidget);
    expect(find.text(startedNotice), findsNothing);
    expect(find.text(cancelledNotice), findsNothing);
    expect(fieldText(tester), '通信が切れた');
    expect(saveEnabled(tester), isTrue);
    expect(container.read(studentFlowProvider).step, FlowStep.lessonGoal);

    api.failures.remove('saveMyBookingLessonGoal');
    await tester.tap(save());
    await tester.pumpAndSettle();

    expect(api.lessonGoalBodies, ['通信が切れた', '通信が切れた']);
    expect(container.read(studentFlowProvider).step, FlowStep.myBookings);
    expect(find.text(savedNotice), findsOneWidget);
    expect(find.text('通信が切れた'), findsOneWidget);
  });
}
