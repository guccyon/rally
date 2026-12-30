import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/chat.dart';
import 'package:rally_student_app/state/notifications.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/ui/components/list_row.dart';
import 'package:rally_student_app/ui/labels.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

void main() {
  final home = StudentFlowState(
    step: FlowStep.home,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );

  ApiNotification notification(
    String id, {
    required NotificationKind? kind,
    required String body,
    required int minutesAgo,
    bool isRead = false,
    String? bookingId,
  }) => ApiNotification(
    notificationId: id,
    kind: kind,
    body: body,
    createdAt: Fixtures.now.subtract(Duration(minutes: minutesAgo)),
    isRead: isRead,
    bookingId: bookingId,
  );

  final booking = notification(
    'n-booking',
    kind: NotificationKind.bookingConfirmed,
    body: '予約が確定しました',
    minutesAgo: 1,
  );
  final cancelled = notification(
    'n-cancelled',
    kind: NotificationKind.bookingCancelledByHeadquarters,
    body: 'コーチのお休みで予約をキャンセルしました',
    minutesAgo: 1,
  );
  final review = notification(
    'n-review',
    kind: NotificationKind.videoReviewReturned,
    body: '動画の添削が返ってきました',
    minutesAgo: 2,
  );
  final message = notification(
    'n-message',
    kind: NotificationKind.messageReceived,
    body: 'コーチからメッセージが届きました',
    minutesAgo: 3,
    isRead: true,
  );

  /// 開始 1 時間前のレッスンのリマインド（結び付く予約は [Fixtures.bookingId]）
  final reminder = notification(
    'n-reminder',
    kind: NotificationKind.lessonReminder,
    body: '予約したレッスンが 1 時間以内に始まります',
    minutesAgo: 1,
    bookingId: Fixtures.bookingId,
  );

  /// このアプリの版が知らない種類（`kind` が null）のお知らせ
  final unknown = notification(
    'n-unknown',
    kind: null,
    body: '新しい機能のお知らせです',
    minutesAgo: 4,
  );

  /// ホームを描いて欄を読む（登録の直後と同じ）
  Future<ProviderContainer> pumpHome(
    WidgetTester tester,
    FakeStudentApi api,
  ) async {
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: home,
    );
    await container.read(studentFlowProvider.notifier).refreshHome();
    await tester.pumpAndSettle();
    return container;
  }

  /// アプリバーの「お知らせ」の点のしるしが出ているか
  bool badgeVisible(WidgetTester tester) => tester
      .widget<Badge>(
        find.descendant(
          of: find.byTooltip('お知らせ'),
          matching: find.byType(Badge),
        ),
      )
      .isLabelVisible;

  Future<void> openNotifications(WidgetTester tester) async {
    await tester.tap(find.byTooltip('お知らせ'));
    await tester.pumpAndSettle();
  }

  Finder tileOf(ApiNotification n) =>
      find.ancestor(of: find.text(n.body), matching: find.byType(ListTile));

  Finder rowOf(ApiNotification n) =>
      find.ancestor(of: find.text(n.body), matching: find.byType(ListRow));

  /// 行の「未読」のしるし（新着の行だけに出る）
  Finder unreadMarkOf(ApiNotification n) =>
      find.descendant(of: rowOf(n), matching: find.text('未読'));

  double topOf(WidgetTester tester, Finder finder) =>
      tester.getTopLeft(finder).dy;

  const newHeading = '新着のお知らせ';
  const pastHeading = 'これまでのお知らせ';

  group('ホームのしるし', () {
    testWidgets('未読のお知らせがあれば、ホームのアプリバーの「お知らせ」に点のしるしを付ける', (tester) async {
      final api = FakeStudentApi(notifications: [booking, message]);
      await pumpHome(tester, api);

      expect(api.calls, contains('listMyNotifications'));
      expect(badgeVisible(tester), isTrue);
    });

    testWidgets('すべて既読か 0 件なら、しるしを付けない', (tester) async {
      await pumpHome(tester, FakeStudentApi(notifications: [message]));
      expect(badgeVisible(tester), isFalse);
    });

    testWidgets('お知らせを読めなくても、ホームの欄はそのまま出してしるしを付けないだけにする', (tester) async {
      final api = FakeStudentApi(
        notifications: [booking],
        failures: {'listMyNotifications': Fixtures.unreachable},
      );
      final container = await pumpHome(tester, api);

      expect(badgeVisible(tester), isFalse);
      expect(container.read(studentFlowProvider).homeFailures, isEmpty);
      expect(container.read(studentFlowProvider).errorMessage, isNull);
    });

    testWidgets('ほかの画面では、未読があってもしるしを付けない', (tester) async {
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: FakeStudentApi(),
        initial: home.copyWith(step: FlowStep.slotSearch),
        notifications: NotificationsState(notifications: [booking]),
      );
      await tester.pumpAndSettle();

      expect(badgeVisible(tester), isFalse);
    });
  });

  group('お知らせの画面', () {
    testWidgets('しるしを押すと開き、新しい順に本文と作った時刻を出す（副題は日時だけ）', (tester) async {
      final api = FakeStudentApi(notifications: [booking, review, message]);
      final container = await pumpHome(tester, api);
      api.calls.clear();

      await openNotifications(tester);

      expect(container.read(studentFlowProvider).step, FlowStep.notifications);
      expect(find.text('お知らせ'), findsOneWidget);
      final bodies = [
        for (final row in tester.widgetList<ListRow>(find.byType(ListRow)))
          row.title,
      ];
      expect(bodies, [booking.body, review.body, message.body]);
      for (final n in [booking, review, message]) {
        expect(find.text(formatDateTime(n.createdAt)), findsOneWidget);
      }
      // 副題の「新着・」は外した（欄の見出しと「未読」のしるしで示す）
      expect(find.textContaining('新着・'), findsNothing);
      // 面（Card）で囲まない
      expect(find.byType(Card), findsNothing);
    });

    testWidgets('新着と読んだものが混ざるとき、新着を上の欄、読んだものを下の欄に分け、新着の行だけ「未読」のしるしを付ける', (
      tester,
    ) async {
      final api = FakeStudentApi(notifications: [booking, message, review]);
      await pumpHome(tester, api);
      await openNotifications(tester);

      expect(find.text(newHeading), findsOneWidget);
      expect(find.text(pastHeading), findsOneWidget);
      final newTop = topOf(tester, find.text(newHeading));
      final pastTop = topOf(tester, find.text(pastHeading));
      final bookingTop = topOf(tester, tileOf(booking));
      final reviewTop = topOf(tester, tileOf(review));
      final messageTop = topOf(tester, tileOf(message));
      // 新着の見出し → 新着の 2 件（サーバーの並びのまま）→ これまでの見出し → 読んだ 1 件
      expect(newTop, lessThan(bookingTop));
      expect(bookingTop, lessThan(reviewTop));
      expect(reviewTop, lessThan(pastTop));
      expect(pastTop, lessThan(messageTop));

      expect(unreadMarkOf(booking), findsOneWidget);
      expect(unreadMarkOf(review), findsOneWidget);
      expect(unreadMarkOf(message), findsNothing);
      expect(tester.widget<ListRow>(rowOf(booking)).unread, isTrue);
      expect(tester.widget<ListRow>(rowOf(message)).unread, isFalse);
      // 読んだお知らせも今までどおり見返せて、開ける
      expect(find.text(message.body), findsOneWidget);
      expect(tester.widget<ListTile>(tileOf(message)).onTap, isNotNull);
    });

    testWidgets('新着が 0 件のときは、欄の見出しも「未読」のしるしも出さず、読んだものを 1 列で出す', (tester) async {
      final read2 = notification(
        'n-read2',
        kind: NotificationKind.videoReviewReturned,
        body: '先週の添削が返ってきました',
        minutesAgo: 60,
        isRead: true,
      );
      await pumpHome(tester, FakeStudentApi(notifications: [message, read2]));
      await openNotifications(tester);

      expect(find.text(newHeading), findsNothing);
      expect(find.text(pastHeading), findsNothing);
      expect(find.text('未読'), findsNothing);
      expect(find.text(message.body), findsOneWidget);
      expect(find.text(read2.body), findsOneWidget);
      expect(
        topOf(tester, tileOf(message)),
        lessThan(topOf(tester, tileOf(read2))),
      );
    });

    testWidgets('全部が新着のときは、新着の見出しだけを出し、これまでの見出しは出さない', (tester) async {
      await pumpHome(tester, FakeStudentApi(notifications: [booking, review]));
      await openNotifications(tester);

      expect(find.text(newHeading), findsOneWidget);
      expect(find.text(pastHeading), findsNothing);
      expect(find.text('未読'), findsNWidgets(2));
      expect(
        topOf(tester, find.text(newHeading)),
        lessThan(topOf(tester, tileOf(booking))),
      );
      expect(
        topOf(tester, tileOf(booking)),
        lessThan(topOf(tester, tileOf(review))),
      );
    });

    testWidgets('0 件のときは、欄の見出しも行も出さない', (tester) async {
      await pumpHome(tester, FakeStudentApi());
      await openNotifications(tester);
      expect(find.text(newHeading), findsNothing);
      expect(find.text(pastHeading), findsNothing);
      expect(find.byType(ListRow), findsNothing);
    });

    testWidgets('開けない行（知らない種類）は chevron を出さず、開ける行は出す', (tester) async {
      await pumpHome(tester, FakeStudentApi(notifications: [booking, unknown]));
      await openNotifications(tester);

      Finder chevronOf(ApiNotification n) => find.descendant(
        of: rowOf(n),
        matching: find.byIcon(Icons.chevron_right_rounded),
      );
      expect(chevronOf(booking), findsOneWidget);
      expect(chevronOf(unknown), findsNothing);
    });

    testWidgets('本部による予約のキャンセルは、予約の確定と別のアイコン（カレンダーにバツ）で出す', (tester) async {
      await pumpHome(
        tester,
        FakeStudentApi(notifications: [booking, cancelled]),
      );
      await openNotifications(tester);

      IconData? iconOf(ApiNotification n) =>
          (tester.widget<ListTile>(tileOf(n)).leading! as Icon).icon;
      expect(iconOf(booking), Icons.event_available_outlined);
      expect(iconOf(cancelled), Icons.event_busy_outlined);
    });

    testWidgets('開いたらすべて既読にし、閉じてホームに戻るとしるしが消える', (tester) async {
      final api = FakeStudentApi(notifications: [booking, message]);
      final container = await pumpHome(tester, api);
      expect(badgeVisible(tester), isTrue);
      api.calls.clear();

      await openNotifications(tester);

      expect(api.calls, ['listMyNotifications', 'markMyNotificationsRead']);
      expect(api.notifications.every((n) => n.isRead), isTrue);
      expect(container.read(notificationsProvider).hasUnread, isFalse);
      // 既読にしたあとも、開いたときに未読だったものは新着の欄に残り、「未読」のしるしで見分ける
      expect(find.text(newHeading), findsOneWidget);
      expect(unreadMarkOf(booking), findsOneWidget);
      expect(unreadMarkOf(message), findsNothing);

      await tester.tap(find.byTooltip('お知らせを閉じる'));
      await tester.pumpAndSettle();
      expect(container.read(studentFlowProvider).step, FlowStep.home);
      expect(badgeVisible(tester), isFalse);
    });

    testWidgets('未読がなければ既読にする操作は呼ばない', (tester) async {
      final api = FakeStudentApi(notifications: [message]);
      await pumpHome(tester, api);
      api.calls.clear();

      await openNotifications(tester);

      expect(api.calls, ['listMyNotifications']);
    });

    testWidgets('既読にできなくても一覧は出し、失敗の文言は出さず、しるしは残す', (tester) async {
      final api = FakeStudentApi(
        notifications: [booking],
        failures: {'markMyNotificationsRead': Fixtures.unreachable},
      );
      final container = await pumpHome(tester, api);

      await openNotifications(tester);

      expect(find.text(booking.body), findsOneWidget);
      // 新着の欄も残す
      expect(find.text(newHeading), findsOneWidget);
      expect(unreadMarkOf(booking), findsOneWidget);
      expect(container.read(studentFlowProvider).errorMessage, isNull);
      expect(container.read(notificationsProvider).hasUnread, isTrue);

      await tester.tap(find.byTooltip('お知らせを閉じる'));
      await tester.pumpAndSettle();
      expect(badgeVisible(tester), isTrue);
    });

    testWidgets('読み込み中はその旨を出す', (tester) async {
      final gate = Completer<void>();
      final api = FakeStudentApi(notifications: [booking])
        ..notificationsGate = gate;
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: api,
        initial: home.copyWith(step: FlowStep.slotSearch),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byTooltip('お知らせ'));
      await tester.pump();
      expect(find.text('お知らせを読み込んでいます…'), findsOneWidget);

      gate.complete();
      await tester.pumpAndSettle();
      expect(find.text('お知らせを読み込んでいます…'), findsNothing);
      expect(find.text(booking.body), findsOneWidget);
    });

    testWidgets('0 件ならその旨を出す', (tester) async {
      await pumpHome(tester, FakeStudentApi());
      await openNotifications(tester);

      expect(
        find.text('まだお知らせはありません。予約の確定・添削の返却・コーチからのメッセージがここに届きます。'),
        findsOneWidget,
      );
    });

    testWidgets('読めなければその旨と「もう一度読み込む」を出し（失敗の文言は出さない）、押すと読み直す', (tester) async {
      final failures = <String, StudentApiException>{
        'listMyNotifications': Fixtures.unreachable,
      };
      final api = FakeStudentApi(notifications: [booking], failures: failures);
      final container = await pumpHome(tester, api);

      await openNotifications(tester);

      expect(find.text('お知らせを読み込めませんでした。'), findsOneWidget);
      expect(container.read(studentFlowProvider).errorMessage, isNull);

      failures.clear();
      await tapText(tester, 'もう一度読み込む');
      expect(find.text('お知らせを読み込めませんでした。'), findsNothing);
      expect(find.text(booking.body), findsOneWidget);
    });

    testWidgets('ほかの画面から開くと、閉じたときに開いた画面に戻る', (tester) async {
      final container = await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: FakeStudentApi(notifications: [booking]),
        initial: home.copyWith(step: FlowStep.slotSearch),
      );
      await tester.pumpAndSettle();

      await openNotifications(tester);
      expect(container.read(studentFlowProvider).step, FlowStep.notifications);
      // お知らせの画面からはアプリバーでほかの脇の画面を開かない
      expect(find.byTooltip('お知らせ'), findsNothing);

      await tester.tap(find.byTooltip('お知らせを閉じる'));
      await tester.pumpAndSettle();
      expect(container.read(studentFlowProvider).step, FlowStep.slotSearch);
    });
  });

  group('行から進む', () {
    testWidgets('予約の確定は自分の予約を開き、閉じるとお知らせに戻る', (tester) async {
      final api = FakeStudentApi(notifications: [booking]);
      final container = await pumpHome(tester, api);
      await openNotifications(tester);
      api.calls.clear();

      await tester.tap(tileOf(booking));
      await tester.pumpAndSettle();

      expect(api.calls, ['listMyBookings']);
      expect(container.read(studentFlowProvider).step, FlowStep.myBookings);

      await tester.tap(find.byTooltip('自分の予約を閉じる'));
      await tester.pumpAndSettle();
      expect(container.read(studentFlowProvider).step, FlowStep.notifications);
      expect(find.text(booking.body), findsOneWidget);

      await tester.tap(find.byTooltip('お知らせを閉じる'));
      await tester.pumpAndSettle();
      expect(container.read(studentFlowProvider).step, FlowStep.home);
    });

    testWidgets('本部による予約のキャンセルも自分の予約を開く', (tester) async {
      final api = FakeStudentApi(notifications: [cancelled]);
      final container = await pumpHome(tester, api);
      await openNotifications(tester);
      api.calls.clear();

      await tester.tap(tileOf(cancelled));
      await tester.pumpAndSettle();

      expect(api.calls, ['listMyBookings']);
      expect(container.read(studentFlowProvider).step, FlowStep.myBookings);
    });

    testWidgets('レッスンのリマインドは booking_id の予約の入口を開き、開始 5 分前から入室前チェックに進める', (
      tester,
    ) async {
      final startsAt = Fixtures.now.add(const Duration(minutes: 3));
      final api = FakeStudentApi(
        notifications: [reminder],
        myBookings: [
          Fixtures.myBooking(
            bookingId: 'booking-other',
            startsIn: Duration.zero,
          ),
          Fixtures.myBooking(
            bookingId: Fixtures.bookingId,
            startsIn: startsAt.difference(Fixtures.now),
          ),
        ],
      );
      final container = await pumpHome(tester, api);
      await openNotifications(tester);
      expect(
        (tester.widget<ListTile>(tileOf(reminder)).leading! as Icon).icon,
        Icons.alarm_outlined,
      );
      api.calls.clear();

      await tester.tap(tileOf(reminder));
      await tester.pumpAndSettle();

      expect(api.calls, ['listMyBookings']);
      var state = container.read(studentFlowProvider);
      expect(state.step, FlowStep.bookingPending);
      expect(state.booking?.bookingId, Fixtures.bookingId);
      expect(state.booking?.startsAt, startsAt);

      await tapText(tester, 'ビデオ通話で受ける');

      state = container.read(studentFlowProvider);
      expect(state.step, FlowStep.prejoinCheck);
      expect(state.booking?.bookingId, Fixtures.bookingId);
    });

    testWidgets('体験でない確定済みの予約が 2 件あるとき、リマインドから開く予約は「ビデオ通話で受ける」だけを出し、5 分前を過ぎると入室前チェックに進める', (
      tester,
    ) async {
      final api = FakeStudentApi(
        notifications: [reminder],
        myBookings: [
          Fixtures.myBooking(
            bookingId: 'booking-other',
            startsIn: const Duration(days: 2),
          ),
          Fixtures.myBooking(
            bookingId: Fixtures.bookingId,
            startsIn: const Duration(minutes: 3),
          ),
        ],
      );
      expect(api.myBookings.every((b) => !b.booking.isTrial), isTrue);
      final container = await pumpHome(tester, api);
      await openNotifications(tester);

      await tester.tap(tileOf(reminder));
      await tester.pumpAndSettle();

      expect(find.text('予約が確定しました'), findsOneWidget);
      expect(find.text('ビデオ通話で受ける'), findsOneWidget);
      expect(find.text('レッスンの受け方を選んでください。'), findsNothing);
      expect(find.textContaining('初回'), findsNothing);
      expect(find.text('動画を送って添削を受ける'), findsNothing);

      await tapText(tester, 'ビデオ通話で受ける');

      final state = container.read(studentFlowProvider);
      expect(state.step, FlowStep.prejoinCheck);
      expect(state.booking?.bookingId, Fixtures.bookingId);
    });

    testWidgets('予約の入口は開いた時点のサーバーの記録で出し、キャンセル済みなら入室の道を出さない', (tester) async {
      final api = FakeStudentApi(
        notifications: [reminder],
        myBookings: [
          Fixtures.myBooking(
            bookingId: Fixtures.bookingId,
            startsIn: const Duration(hours: 1),
            status: BookingStatus.cancelled,
          ),
        ],
      );
      final container = await pumpHome(tester, api);
      await openNotifications(tester);

      await tester.tap(tileOf(reminder));
      await tester.pumpAndSettle();

      expect(container.read(studentFlowProvider).step, FlowStep.bookingPending);
      expect(find.text('ビデオ通話で受ける'), findsNothing);
      expect(find.text('ホームに戻る'), findsOneWidget);
    });

    testWidgets('booking_id のないリマインドは自分の予約を開く', (tester) async {
      final withoutBooking = notification(
        'n-reminder-old',
        kind: NotificationKind.lessonReminder,
        body: '予約したレッスンが近づいています',
        minutesAgo: 1,
      );
      final api = FakeStudentApi(notifications: [withoutBooking]);
      final container = await pumpHome(tester, api);
      await openNotifications(tester);
      api.calls.clear();

      await tester.tap(tileOf(withoutBooking));
      await tester.pumpAndSettle();

      expect(api.calls, ['listMyBookings']);
      expect(container.read(studentFlowProvider).step, FlowStep.myBookings);
    });

    testWidgets('添削の返却は自分の動画（添削結果の入口）を開き、閉じるとお知らせに戻る', (tester) async {
      final api = FakeStudentApi(notifications: [review]);
      final container = await pumpHome(tester, api);
      await openNotifications(tester);
      api.calls.clear();

      await tester.tap(tileOf(review));
      await tester.pumpAndSettle();

      expect(api.calls, ['listMyVideos']);
      expect(container.read(studentFlowProvider).step, FlowStep.myVideos);

      await tester.tap(find.byTooltip('自分の動画を閉じる'));
      await tester.pumpAndSettle();
      expect(container.read(studentFlowProvider).step, FlowStep.notifications);
    });

    testWidgets('メッセージの受信はチャットのスレッドの一覧を開き、閉じるとお知らせに戻る', (tester) async {
      final api = FakeStudentApi(notifications: [message]);
      final container = await pumpHome(tester, api);
      await openNotifications(tester);
      api.calls.clear();

      await tester.tap(tileOf(message));
      await tester.pumpAndSettle();

      expect(api.calls, ['listMessageThreads']);
      expect(container.read(studentFlowProvider).step, FlowStep.messageThreads);
      expect(container.read(chatProvider).returnStep, FlowStep.notifications);

      await tester.tap(find.byTooltip('チャットを閉じる'));
      await tester.pumpAndSettle();
      expect(container.read(studentFlowProvider).step, FlowStep.notifications);
    });

    testWidgets('知らない種類のお知らせは本文を出すが、行を押せない', (tester) async {
      final api = FakeStudentApi(notifications: [unknown]);
      final container = await pumpHome(tester, api);
      await openNotifications(tester);
      api.calls.clear();

      expect(find.text(unknown.body), findsOneWidget);
      expect(tester.widget<ListTile>(tileOf(unknown)).onTap, isNull);
      await tester.tap(tileOf(unknown));
      await tester.pumpAndSettle();

      expect(api.calls, isEmpty);
      expect(container.read(studentFlowProvider).step, FlowStep.notifications);
    });
  });
}
