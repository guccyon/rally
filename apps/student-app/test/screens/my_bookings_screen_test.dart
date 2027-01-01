import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/server_clock.dart';
import 'package:rally_student_app/api/student_cancel_answer.dart';
import 'package:rally_student_app/api/student_cancel_reason.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/state/subscription.dart';
import 'package:rally_student_app/ui/components/booking_card.dart';
import 'package:rally_student_app/ui/components/empty_state.dart';
import 'package:rally_student_app/ui/components/notice.dart';
import 'package:rally_student_app/ui/components/rally_button.dart';
import 'package:rally_student_app/ui/labels.dart';
import 'package:rally_student_app/ui/theme/rally_tokens.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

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

  /// 月額契約の前（受講権がない）
  final beforeSubscription = StudentFlowState(
    step: FlowStep.slotSearch,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );

  const quotaNotice = cancelConsumesQuotaNotice;
  const cancelLabel = 'この予約をキャンセルする';

  MyBooking bookingOf(String bookingId) =>
      Fixtures.myBookings.firstWhere((b) => b.booking.bookingId == bookingId);

  String timeOf(MyBooking item) =>
      formatTimeRange(item.slot.startsAt, item.slot.endsAt);

  /// 一覧の 1 件。予約のカードと、その下の操作（確定・キャンセル規定の文・キャンセル）を含む 1 つのまとまり。
  /// 実装は、このまとまりに `ValueKey('my-booking-<bookingId>')` を付ける（これまでの予約はカードだけのまとまり）
  Finder blockOf(String bookingId) =>
      find.byKey(ValueKey('my-booking-$bookingId'));
  Finder cardOf(MyBooking item) => blockOf(item.booking.bookingId);

  /// まとまりの中の予約のカード
  Finder bookingCardIn(String bookingId) => find.descendant(
    of: blockOf(bookingId),
    matching: find.byType(RallyBookingCard),
  );

  double topOf(WidgetTester tester, Finder finder) =>
      tester.getTopLeft(finder).dy;

  const failedNotice = '予約を読み込めませんでした。「一覧を更新する」でもう一度読み込めます。';
  const unreachableBanner = 'サーバーにつながりませんでした。通信状態を確かめてください。';
  const expiredBanner = 'ログインの有効期限が切れました。登録からやり直してください。';
  const refreshLabel = '一覧を更新する';

  /// 「次のレッスンは 10/28（水）12:00〜12:30」
  String nextLessonSentence(MyBooking item) =>
      '次のレッスンは ${formatTimeRange(item.slot.startsAt, item.slot.endsAt)}';

  RallyButton buttonOf(WidgetTester tester, Finder finder) =>
      tester.widget<RallyButton>(finder);

  /// キャンセルの確認の中の文
  Finder inDialog(String text) =>
      find.descendant(of: find.byType(AlertDialog), matching: find.text(text));

  /// 行の中の文
  Finder inCard(MyBooking item, String text) =>
      find.descendant(of: cardOf(item), matching: find.text(text));

  Future<void> openBookings(WidgetTester tester) async {
    // 4 件のカードがどれも画面に収まる高さにする（一覧は見えている行だけを作る）
    await tester.binding.setSurfaceSize(const Size(800, 1600));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await tester.tap(find.byTooltip('自分の予約'));
    await tester.pumpAndSettle();
  }

  Future<void> tapCancelOf(WidgetTester tester, MyBooking item) async {
    final button = find.descendant(
      of: cardOf(item),
      matching: find.widgetWithText(RallyButton, cancelLabel),
    );
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();
  }

  testWidgets(
    'アプリバーから開くと listMyBookings で読み込み、日時・スポーツ・コーチ・状態を出し、閉じると開いた画面に戻る',
    (tester) async {
      final api = FakeStudentApi();
      final container = await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: api,
        initial: afterSubscription,
        subscription: subscribed,
      );

      await openBookings(tester);

      expect(api.calls, ['listMyBookings']);
      expect(find.text('自分の予約'), findsOneWidget);
      expect(find.byType(RallyBookingCard), findsNWidgets(4));
      for (final (id, meta, status) in [
        ('booking-later', 'テニス・コーチ: 佐藤', '確定済み'),
        ('booking-soon', 'サッカー・コーチ: 鈴木', '確定待ち'),
        ('booking-cancelled', 'テニス・コーチ: 佐藤', 'キャンセル済み'),
        ('booking-past', 'テニス・コーチ: 佐藤', '確定済み'),
      ]) {
        final card = cardOf(bookingOf(id));
        expect(card, findsOneWidget, reason: id);
        for (final text in [meta, status]) {
          expect(
            find.descendant(of: card, matching: find.text(text)),
            findsOneWidget,
            reason: '$id: $text',
          );
        }
        // 状態は「状態: 〜」の文字でなく、状態のタグで出す
        expect(
          find.descendant(of: card, matching: find.textContaining('状態:')),
          findsNothing,
          reason: id,
        );
      }
      // まだ始まっていない予約（キャンセル済みを除く）だけにキャンセルのボタン
      for (final (id, cancellable) in [
        ('booking-later', true),
        ('booking-soon', true),
        ('booking-cancelled', false),
        ('booking-past', false),
      ]) {
        expect(
          find.descendant(
            of: cardOf(bookingOf(id)),
            matching: find.text(cancelLabel),
          ),
          cancellable ? findsOneWidget : findsNothing,
          reason: id,
        );
      }
      // 自分の予約の画面からはほかの脇の画面を重ねて開かない
      expect(find.byTooltip('チャット'), findsNothing);
      expect(find.byTooltip('通知の設定'), findsNothing);
      expect(find.byTooltip('自分の予約'), findsNothing);

      await tester.tap(find.byTooltip('自分の予約を閉じる'));
      await tester.pumpAndSettle();
      expect(container.read(studentFlowProvider).step, FlowStep.subscription);
    },
  );

  testWidgets('予約した時点のレッスンメニューの名前と 1 回の時間を、スポーツとコーチの間に出す。メニューのない予約には出さない', (
    tester,
  ) async {
    final withMenu = Fixtures.myBooking(
      bookingId: 'booking-menu',
      startsIn: const Duration(days: 3),
      lessonMenu: Fixtures.bookingLessonMenu,
    );
    final asyncMenu = Fixtures.myBooking(
      bookingId: 'booking-async-menu',
      startsIn: const Duration(days: 2),
      lessonMenu: const BookingLessonMenu(
        lessonMenuId: '13131313-1313-4313-8313-131313131313',
        name: 'サーブの動画添削',
      ),
    );
    final noMenu = Fixtures.myBooking(
      bookingId: 'booking-no-menu',
      startsIn: const Duration(days: 1),
    );
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: FakeStudentApi(myBookings: [withMenu, asyncMenu, noMenu]),
      initial: afterSubscription,
      subscription: subscribed,
    );

    await openBookings(tester);

    // 1 つの meta に「スポーツ・メニュー・コーチ」の順で入る
    expect(
      inCard(withMenu, 'テニス・メニュー: フォアハンドの基礎（1 回 60 分）・コーチ: 佐藤'),
      findsOneWidget,
    );
    // 予約した時点で非同期に直されていたメニューは名前だけ
    expect(inCard(asyncMenu, 'テニス・メニュー: サーブの動画添削・コーチ: 佐藤'), findsOneWidget);
    expect(inCard(noMenu, 'テニス・コーチ: 佐藤'), findsOneWidget);
    expect(
      find.descendant(
        of: cardOf(noMenu),
        matching: find.textContaining('メニュー:'),
      ),
      findsNothing,
    );
  });

  testWidgets('コーチの名前がない予約は名前の行を出さず、予約がなければそう伝える', (tester) async {
    final api = FakeStudentApi(
      myBookings: [
        Fixtures.myBooking(
          bookingId: 'booking-no-coach',
          startsIn: const Duration(days: 3),
          coachDisplayName: null,
        ),
      ],
    );
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);

    expect(find.textContaining('コーチ:'), findsNothing);
    expect(find.text('テニス'), findsOneWidget);

    api.myBookings.clear();
    await tapText(tester, '一覧を更新する');
    expect(api.calls, ['listMyBookings', 'listMyBookings']);
    expect(find.byType(RallyBookingCard), findsNothing);
    expect(find.text('まだ予約はありません。スロットを探して予約すると、ここに出ます。'), findsOneWidget);
    expect(find.widgetWithText(RallyButton, 'スロットを探す'), findsOneWidget);
  });

  testWidgets('24 時間より先の予約は、確認してから cancelBooking でキャンセルし、状態をキャンセル済みにする', (
    tester,
  ) async {
    final api = FakeStudentApi();
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);
    final later = bookingOf('booking-later');

    await tapCancelOf(tester, later);

    expect(find.text('予約をキャンセルしますか？'), findsOneWidget);
    expect(find.text('${timeOf(later)} のテニスの予約をキャンセルします。'), findsOneWidget);
    expect(inDialog(quotaNotice), findsNothing);
    expect(api.calls, ['listMyBookings']);

    await tapText(tester, 'キャンセルする');

    expect(api.calls, ['listMyBookings', 'cancelBooking']);
    expect(api.requests.single, 'booking-later');
    expect(find.text('予約をキャンセルしますか？'), findsNothing);
    final card = cardOf(later);
    expect(
      find.descendant(of: card, matching: find.text('キャンセル済み')),
      findsOneWidget,
    );
    expect(
      find.descendant(of: card, matching: find.text(cancelLabel)),
      findsNothing,
    );
    // キャンセルした予約は「これまでの予約」の欄へ移る
    expect(
      topOf(tester, card),
      greaterThan(topOf(tester, find.text('これまでの予約'))),
    );
    expect(
      container
          .read(studentFlowProvider)
          .myBookings!
          .firstWhere((b) => b.booking.bookingId == 'booking-later')
          .booking
          .status,
      BookingStatus.cancelled,
    );
    // ほかの予約はそのまま
    expect(find.text(cancelLabel), findsOneWidget);
  });

  testWidgets('確認の「キャンセルする」をすばやく二度押ししても、キャンセルは 1 回で、一覧とアプリバーは残る（#1513）', (
    tester,
  ) async {
    final api = FakeStudentApi();
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);
    final later = bookingOf('booking-later');

    await tapCancelOf(tester, later);
    // 閉じ始めた確認の 2 回目は、下の画面を閉じない
    await doubleTapInOneFrame(
      tester,
      find.widgetWithText(FilledButton, 'キャンセルする'),
    );

    expect(tester.takeException(), isNull);
    expect(api.calls, ['listMyBookings', 'cancelBooking']);
    expect(api.requests.single, 'booking-later');
    expect(find.text('予約をキャンセルしますか？'), findsNothing);
    expect(
      find.descendant(of: cardOf(later), matching: find.text('キャンセル済み')),
      findsOneWidget,
    );
    expect(find.text('自分の予約'), findsOneWidget);
    expect(find.byTooltip('自分の予約を閉じる'), findsOneWidget);
    expect(find.text('一覧を更新する'), findsOneWidget);
  });

  testWidgets(
    '「この予約をキャンセルする」をすばやく二度押ししても、確認は 1 枚だけで、1 回の「キャンセルする」でキャンセル済みになる（#1583）',
    (tester) async {
      final api = FakeStudentApi();
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: api,
        initial: afterSubscription,
        subscription: subscribed,
      );
      await openBookings(tester);
      final later = bookingOf('booking-later');
      final button = find.descendant(
        of: cardOf(later),
        matching: find.widgetWithText(RallyButton, cancelLabel),
      );
      await tester.ensureVisible(button);

      await doubleTapInOneFrame(tester, button);

      expect(find.byType(AlertDialog), findsOneWidget);
      expect(find.text('${timeOf(later)} のテニスの予約をキャンセルします。'), findsOneWidget);

      await tapText(tester, 'キャンセルする');

      expect(find.byType(AlertDialog), findsNothing);
      expect(api.calls, ['listMyBookings', 'cancelBooking']);
      expect(
        find.descendant(of: cardOf(later), matching: find.text('キャンセル済み')),
        findsOneWidget,
      );
      expect(find.text('予約の状態が変わっています。予約を確かめてください。'), findsNothing);
    },
  );

  testWidgets('24 時間を切った予約は、確認に今月のビデオ通話の回数を 1 回使うことを添え、やめればキャンセルしない', (
    tester,
  ) async {
    final api = FakeStudentApi();
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);
    final soon = bookingOf('booking-soon');

    await tapCancelOf(tester, soon);

    expect(find.text('${timeOf(soon)} のサッカーの予約をキャンセルします。'), findsOneWidget);
    expect(inDialog(quotaNotice), findsOneWidget);

    await tapText(tester, 'やめる');

    expect(api.calls, ['listMyBookings']);
    expect(find.text('予約をキャンセルしますか？'), findsNothing);
    expect(
      find.descendant(of: cardOf(soon), matching: find.text('確定待ち')),
      findsOneWidget,
    );

    await tapCancelOf(tester, soon);
    await tapText(tester, 'キャンセルする');
    expect(api.calls, ['listMyBookings', 'cancelBooking']);
    expect(api.requests.single, 'booking-soon');
    expect(
      find.descendant(of: cardOf(soon), matching: find.text('キャンセル済み')),
      findsOneWidget,
    );
  });

  for (final (title, before, notice) in [
    ('開始のちょうど 24 時間前は回数を使うことを添える', Duration(hours: 24), true),
    ('開始の 24 時間と 1 分前なら回数のことは添えない', Duration(hours: 24, minutes: 1), false),
  ]) {
    testWidgets(title, (tester) async {
      final later = bookingOf('booking-later');
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: FakeStudentApi(),
        initial: afterSubscription,
        subscription: subscribed,
        now: later.booking.startsAt.subtract(before),
      );
      await openBookings(tester);

      await tapCancelOf(tester, later);

      expect(find.text('予約をキャンセルしますか？'), findsOneWidget);
      expect(inDialog(quotaNotice), notice ? findsOneWidget : findsNothing);
    });
  }

  testWidgets(
    '月額の受講権のない生徒の予約（cancel_consumes_quota が false・free_cancel_until が null）は、24 時間を切っていても行にも確認にも枠のことを出さない',
    (tester) async {
      final soon = Fixtures.myBooking(
        bookingId: 'booking-trial-soon',
        startsIn: const Duration(hours: 1),
        subscribed: false,
      );
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: FakeStudentApi(myBookings: [soon]),
        initial: beforeSubscription,
      );
      await openBookings(tester);

      expect(find.text(cancelLabel), findsOneWidget);
      expect(find.text(quotaNotice), findsNothing);
      expect(find.textContaining('枠を使わずに'), findsNothing);

      await tapCancelOf(tester, soon);

      expect(find.text('予約をキャンセルしますか？'), findsOneWidget);
      expect(find.text(quotaNotice), findsNothing);
    },
  );

  testWidgets('境目の前の予約の行には、枠を使わずにキャンセルできる日時を出し、確認には枠のことを添えない', (tester) async {
    final later = bookingOf('booking-later');
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: FakeStudentApi(),
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);

    final until = later.freeCancelUntil!.toLocal();
    final label =
        '${until.month}月${until.day}日 ${until.hour}時までなら、'
        'ビデオ通話の枠を使わずにキャンセルできます。';
    expect(inCard(later, label), findsOneWidget);
    expect(inCard(later, quotaNotice), findsNothing);

    await tapCancelOf(tester, later);
    expect(inDialog(quotaNotice), findsNothing);
  });

  testWidgets('境目を過ぎた予約の行には、今キャンセルすると今月の枠を 1 回使うことを出し、確認にも添える', (tester) async {
    final soon = bookingOf('booking-soon');
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: FakeStudentApi(),
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);

    expect(inCard(soon, quotaNotice), findsOneWidget);
    expect(
      find.descendant(
        of: cardOf(soon),
        matching: find.textContaining('枠を使わずに'),
      ),
      findsNothing,
    );

    await tapCancelOf(tester, soon);
    expect(inDialog(quotaNotice), findsOneWidget);
  });

  testWidgets('一覧を読んだあとで境目を過ぎたら、今の時刻で枠を使う側の案内にする', (tester) async {
    // 一覧は Fixtures.now の見込み（境目の前で cancel_consumes_quota が false）のまま、今は境目ちょうど
    final later = bookingOf('booking-later');
    expect(later.cancelConsumesQuota, isFalse);
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: FakeStudentApi(),
      initial: afterSubscription,
      subscription: subscribed,
      now: later.freeCancelUntil,
    );
    await openBookings(tester);

    expect(inCard(later, quotaNotice), findsOneWidget);
    expect(
      find.descendant(
        of: cardOf(later),
        matching: find.textContaining('枠を使わずに'),
      ),
      findsNothing,
    );
  });

  testWidgets('境目が null の予約（キャンセル済み・始まった予約）には枠の案内を出さない', (tester) async {
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: FakeStudentApi(),
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);

    final cancelled = bookingOf('booking-cancelled');
    expect(cancelled.cancelConsumesQuota, isNull);
    expect(cancelled.freeCancelUntil, isNull);
    for (final id in ['booking-cancelled', 'booking-past']) {
      final card = cardOf(bookingOf(id));
      expect(
        find.descendant(of: card, matching: find.textContaining('枠を')),
        findsNothing,
        reason: id,
      );
    }
  });

  group('キャンセルの理由（任意。t-590 の受け入れ）', () {
    Future<FakeStudentApi> openWith(
      WidgetTester tester, {
      Map<String, StudentApiException>? failures,
    }) async {
      final api = FakeStudentApi(failures: failures ?? const {});
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: api,
        initial: afterSubscription,
        subscription: subscribed,
      );
      await openBookings(tester);
      return api;
    }

    testWidgets(
      'チップを選ばずに押すと、確認を開く 1 回＋「キャンセルする」1 回で cancelBooking が答えなしで 1 回呼ばれる',
      (tester) async {
        final api = await openWith(tester);
        final later = bookingOf('booking-later');

        await tapCancelOf(tester, later); // 1 回目: 確認を開く
        expect(find.text('理由を教えてください（答えなくても進めます）'), findsOneWidget);
        expect(find.byType(TextField), findsNothing);
        await tapText(tester, 'キャンセルする'); // 2 回目: 確定

        expect(api.calls, ['listMyBookings', 'cancelBooking']);
        expect(api.requests.single, 'booking-later');
        expect(api.cancelAnswers, [null]);
        expect(find.text('予約をキャンセルしますか？'), findsNothing);
      },
    );

    testWidgets('1 つ選ぶとその理由が送られ、選んだチップをもう一度押すと外れて答えなしになる', (tester) async {
      final api = await openWith(tester);
      final later = bookingOf('booking-later');

      await tapCancelOf(tester, later);
      await tapText(tester, '体調やけが');
      await tapText(tester, 'キャンセルする');

      expect(api.cancelAnswers, hasLength(1));
      expect(
        api.cancelAnswers.single!.reason,
        StudentCancelReason.illnessOrInjury,
      );
      expect(api.cancelAnswers.single!.note, isNull);

      // もう一方の予約: 選んで、もう一度押して外す
      final soon = bookingOf('booking-soon');
      await tapCancelOf(tester, soon);
      await tapText(tester, 'コーチと合わなかった');
      await tapText(tester, 'コーチと合わなかった');
      await tapText(tester, 'キャンセルする');

      expect(api.cancelAnswers, hasLength(2));
      expect(api.cancelAnswers.last, isNull);
    });

    testWidgets('「そのほか」を選ぶと一言の欄が出て、書いた一言が前後の空白を除いて送られる', (tester) async {
      final api = await openWith(tester);
      final later = bookingOf('booking-later');

      await tapCancelOf(tester, later);
      expect(find.byType(TextField), findsNothing);
      await tapText(tester, 'そのほか');
      expect(find.byType(TextField), findsOneWidget);
      await tester.enterText(find.byType(TextField), '  引っ越しました  ');
      await tester.pumpAndSettle();
      await tapText(tester, 'キャンセルする');

      final answer = api.cancelAnswers.single!;
      expect(answer.reason, StudentCancelReason.other);
      expect(answer.note, '引っ越しました');
    });

    testWidgets('送信に失敗して開き直すと選択と一言が残り、「やめる」で閉じて開き直すと未選択に戻る', (tester) async {
      final failures = <String, StudentApiException>{
        'cancelBooking': Fixtures.unreachable,
      };
      final api = await openWith(tester, failures: failures);
      final later = bookingOf('booking-later');

      await tapCancelOf(tester, later);
      await tapText(tester, 'そのほか');
      await tester.enterText(find.byType(TextField), '仕事が忙しい');
      await tester.pumpAndSettle();
      await tapText(tester, 'キャンセルする'); // 失敗する
      expect(api.cancelAnswers, hasLength(1));

      // ほかの予約の確認には持ち越さない（選択は予約 id ごと）
      final soon = bookingOf('booking-soon');
      await tapCancelOf(tester, soon);
      expect(find.byType(TextField), findsNothing);
      await tapText(tester, 'やめる');

      // 失敗した予約を開き直すと、そのほか＋一言が残っている
      await tapCancelOf(tester, later);
      expect(find.byType(TextField), findsOneWidget);
      expect(
        tester.widget<TextField>(find.byType(TextField)).controller!.text,
        '仕事が忙しい',
      );

      // 直さずに送ると前の答えがそのまま送られる
      failures.clear();
      await tapText(tester, 'キャンセルする');
      expect(api.cancelAnswers, hasLength(2));
      expect(api.cancelAnswers.last!.reason, StudentCancelReason.other);
      expect(api.cancelAnswers.last!.note, '仕事が忙しい');
    });

    testWidgets('失敗のあと「やめる」で閉じて開き直すと、選択は捨てられて未選択に戻る', (tester) async {
      final failures = <String, StudentApiException>{
        'cancelBooking': Fixtures.unreachable,
      };
      final api = await openWith(tester, failures: failures);
      final later = bookingOf('booking-later');

      await tapCancelOf(tester, later);
      await tapText(tester, '体調やけが');
      await tapText(tester, 'キャンセルする'); // 失敗する
      await tapCancelOf(tester, later);
      await tapText(tester, 'やめる');

      failures.clear();
      await tapCancelOf(tester, later);
      await tapText(tester, 'キャンセルする');

      expect(api.cancelAnswers, hasLength(2));
      expect(api.cancelAnswers.last, isNull);
    });
  });

  testWidgets('キャンセルに失敗したら状態を変えずに知らせ、やり直せる', (tester) async {
    final api = FakeStudentApi(
      failures: {
        'cancelBooking': const StudentApiException(
          statusCode: 409,
          error: ApiError(
            code: ErrorCode.invalidBookingState,
            message: 'invalid booking state',
          ),
        ),
      },
    );
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);
    final later = bookingOf('booking-later');

    await tapCancelOf(tester, later);
    await tapText(tester, 'キャンセルする');

    expect(api.calls, ['listMyBookings', 'cancelBooking']);
    // 失敗の文言は一覧の先頭に出る（ボタンを押すときに ensureVisible で下へ送ったので戻す）
    await tester.drag(find.byType(ListView), const Offset(0, 600));
    await tester.pumpAndSettle();
    expect(find.text('予約の状態が変わっています。予約を確かめてください。'), findsOneWidget);
    expect(
      find.descendant(of: cardOf(later), matching: find.text('確定済み')),
      findsOneWidget,
    );
    final button = tester.widget<RallyButton>(
      find.descendant(
        of: cardOf(later),
        matching: find.widgetWithText(RallyButton, cancelLabel),
      ),
    );
    expect(button.onPressed, isNotNull);
    expect(button.loading, isFalse);
  });

  Future<ProviderContainer> pumpBookings(
    WidgetTester tester,
    FakeStudentApi api,
  ) async {
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);
    return container;
  }

  /// 同じ 1 画面を、読み込みの途中から見る（開く操作の後、門が開くまで待つ）
  Future<void> openWithoutSettling(WidgetTester tester) async {
    await tester.binding.setSurfaceSize(const Size(800, 1600));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await tester.tap(find.byTooltip('自分の予約'));
    await tester.pump();
  }

  testWidgets(
    'これからの予約を開始の近い順に上の欄へ、先頭の 1 件だけライムのコマで、上に「次のレッスンは …」の 1 文を出す（要件 1）',
    (tester) async {
      await pumpBookings(tester, FakeStudentApi());
      final soon = bookingOf('booking-soon');

      // 見本の並び（API は開始の新しい順）の later より、近い soon が先に出る
      final sentence = find.text(nextLessonSentence(soon));
      expect(sentence, findsOneWidget);
      final upcomingHeading = find.text('これからの予約');
      expect(upcomingHeading, findsOneWidget);
      final soonTop = topOf(tester, cardOf(soon));
      final laterTop = topOf(tester, cardOf(bookingOf('booking-later')));
      expect(topOf(tester, sentence), lessThan(topOf(tester, upcomingHeading)));
      expect(topOf(tester, upcomingHeading), lessThan(soonTop));
      expect(soonTop, lessThan(laterTop));
      // 次のレッスンの日時が、開いてすぐの見える範囲（上から 600px 以内）にある
      expect(topOf(tester, sentence), lessThan(600));
      expect(tester.getBottomLeft(cardOf(soon)).dy, lessThan(600));

      // ライムのコマは 1 つだけで、いちばん近い予約
      final cards = find.byType(RallyBookingCard);
      expect(cards, findsNWidgets(4));
      final nexts = [
        for (final element in cards.evaluate())
          (element.widget as RallyBookingCard).next,
      ];
      expect(nexts.where((next) => next), hasLength(1));
      expect(
        tester.widget<RallyBookingCard>(bookingCardIn('booking-soon')).next,
        isTrue,
      );
      for (final id in ['booking-later', 'booking-cancelled', 'booking-past']) {
        expect(
          tester.widget<RallyBookingCard>(bookingCardIn(id)).next,
          isFalse,
          reason: id,
        );
      }
    },
  );

  testWidgets('キャンセル済みと終わった予約は下の「これまでの予約」へ API の順のまま並び、操作ボタンは出ない（要件 2）', (
    tester,
  ) async {
    await pumpBookings(tester, FakeStudentApi());

    final pastHeading = find.text('これまでの予約');
    expect(pastHeading, findsOneWidget);
    final headingTop = topOf(tester, pastHeading);
    final laterTop = topOf(tester, cardOf(bookingOf('booking-later')));
    final cancelledTop = topOf(tester, cardOf(bookingOf('booking-cancelled')));
    final pastTop = topOf(tester, cardOf(bookingOf('booking-past')));
    // これからの 2 件 → 見出し → これまでの 2 件（API の順: キャンセル済み・終わった）
    expect(laterTop, lessThan(headingTop));
    expect(headingTop, lessThan(cancelledTop));
    expect(cancelledTop, lessThan(pastTop));

    // これまでの予約には、確定・キャンセルのボタンも、キャンセル規定の文も出ない
    for (final id in ['booking-cancelled', 'booking-past']) {
      final block = blockOf(id);
      expect(block, findsOneWidget, reason: id);
      for (final type in [RallyButton, TextButton, OutlinedButton]) {
        expect(
          find.descendant(of: block, matching: find.byType(type)),
          findsNothing,
          reason: '$id: $type',
        );
      }
      expect(
        find.descendant(of: block, matching: find.textContaining('キャンセル')),
        id == 'booking-cancelled' ? findsOneWidget : findsNothing,
        reason: '$id（キャンセル済みの状態のタグだけ）',
      );
    }
    // 操作が出るのは、これからの 2 件だけ
    expect(find.text(cancelLabel), findsNWidgets(2));
    expect(find.text('内容を確かめて確定する'), findsOneWidget);
  });

  testWidgets('これからの予約だけのとき、これまでの予約の欄は見出しごと出さない', (tester) async {
    await pumpBookings(
      tester,
      FakeStudentApi(
        myBookings: [
          Fixtures.myBooking(
            bookingId: 'only-1',
            startsIn: const Duration(days: 2),
          ),
          Fixtures.myBooking(
            bookingId: 'only-2',
            startsIn: const Duration(hours: 30),
          ),
        ],
      ),
    );

    expect(find.text('これからの予約'), findsOneWidget);
    expect(find.text('これまでの予約'), findsNothing);
    expect(find.byType(EmptyState), findsNothing);
    expect(
      find.text(
        nextLessonSentence(
          Fixtures.myBooking(
            bookingId: 'only-2',
            startsIn: const Duration(hours: 30),
          ),
        ),
      ),
      findsOneWidget,
    );
    // 近い順（API は新しい順）
    expect(
      topOf(tester, blockOf('only-2')),
      lessThan(topOf(tester, blockOf('only-1'))),
    );
  });

  testWidgets(
    'これまでの予約だけ（これからが空）のとき、上の欄に「スロットを探す」つきの空の表示を出し、次のレッスンの文とライムは出さない。押すとスロットの検索へ進む',
    (tester) async {
      final container = await pumpBookings(
        tester,
        FakeStudentApi(
          myBookings: [
            Fixtures.myBooking(
              bookingId: 'old-1',
              startsIn: const Duration(days: -3),
            ),
            Fixtures.myBooking(
              bookingId: 'old-2',
              startsIn: const Duration(days: 1),
              status: BookingStatus.cancelled,
            ),
          ],
        ),
      );

      expect(find.text('これからの予約'), findsOneWidget);
      expect(find.text('これまでの予約'), findsOneWidget);
      expect(find.byType(EmptyState), findsOneWidget);
      expect(find.text('まだこれからの予約はありません。コーチを探して始めましょう'), findsOneWidget);
      expect(find.textContaining('次のレッスンは'), findsNothing);
      for (final element in find.byType(RallyBookingCard).evaluate()) {
        expect((element.widget as RallyBookingCard).next, isFalse);
      }
      // 空の表示は、これからの見出しとこれまでの見出しの間にある
      expect(
        topOf(tester, find.text('これからの予約')),
        lessThan(topOf(tester, find.byType(EmptyState))),
      );
      expect(
        topOf(tester, find.byType(EmptyState)),
        lessThan(topOf(tester, find.text('これまでの予約'))),
      );

      await tapText(tester, 'スロットを探す');

      expect(container.read(studentFlowProvider).step, FlowStep.slotSearch);
    },
  );

  testWidgets('予約が 1 件もないときは、空の表示（「スロットを探す」つき）だけで、欄の見出しは出さず、押すとスロットの検索へ進む', (
    tester,
  ) async {
    final container = await pumpBookings(
      tester,
      FakeStudentApi(myBookings: const []),
    );

    expect(find.byType(EmptyState), findsOneWidget);
    expect(find.text('まだ予約はありません。スロットを探して予約すると、ここに出ます。'), findsOneWidget);
    expect(find.text('これからの予約'), findsNothing);
    expect(find.text('これまでの予約'), findsNothing);
    expect(find.textContaining('次のレッスンは'), findsNothing);
    expect(find.text('まだこれからの予約はありません。コーチを探して始めましょう'), findsNothing);
    expect(find.text(refreshLabel), findsOneWidget);

    await tapText(tester, 'スロットを探す');

    expect(container.read(studentFlowProvider).step, FlowStep.slotSearch);
  });

  group('読み込み中（300ms 以上かかったときだけ一文を出す）', () {
    const loadingText = '予約を読み込んでいます…';

    testWidgets('300ms 未満は出さず、300ms 以上で欄の場所に出す。「一覧を更新する」は無効。読めたら消える', (
      tester,
    ) async {
      final api = FakeStudentApi();
      final gate = api.myBookingsGate = Completer<void>();
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: api,
        initial: afterSubscription,
        subscription: subscribed,
      );

      await openWithoutSettling(tester);
      expect(find.text('自分の予約'), findsOneWidget);
      expect(find.text(loadingText), findsNothing);
      await tester.pump(const Duration(milliseconds: 299));
      expect(find.text(loadingText), findsNothing, reason: '299ms');
      // 読み込み中に「予約が無い」と誤って伝えない
      expect(find.byType(EmptyState), findsNothing);

      await tester.pump(const Duration(milliseconds: 1));
      await tester.pump();
      expect(find.text(loadingText), findsOneWidget, reason: '300ms');
      expect(find.byType(EmptyState), findsNothing);
      expect(find.byType(Notice), findsNothing);
      final refresh = find.widgetWithText(RallyButton, refreshLabel);
      expect(refresh, findsOneWidget);
      expect(buttonOf(tester, refresh).onPressed, isNull);

      gate.complete();
      await tester.pumpAndSettle();

      expect(find.text(loadingText), findsNothing);
      expect(find.byType(RallyBookingCard), findsNWidgets(4));
    });

    testWidgets('300ms より前に読めたら、一文は出ない（あとで時間がたっても出ず、タイマーも残らない）', (
      tester,
    ) async {
      final api = FakeStudentApi();
      final gate = api.myBookingsGate = Completer<void>();
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: api,
        initial: afterSubscription,
        subscription: subscribed,
      );

      await openWithoutSettling(tester);
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.text(loadingText), findsNothing);
      gate.complete();
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));

      expect(find.text(loadingText), findsNothing);
      expect(find.byType(RallyBookingCard), findsNWidgets(4));
    });

    testWidgets('読み直し（前の一覧がある）では、前の一覧を出したままで、読み込み中の一文には替えない', (tester) async {
      final api = FakeStudentApi();
      await pumpBookings(tester, api);
      final gate = api.myBookingsGate = Completer<void>();

      await tester.tap(find.text(refreshLabel));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));

      expect(find.text(loadingText), findsNothing);
      expect(find.byType(RallyBookingCard), findsNWidgets(4));

      gate.complete();
      await tester.pumpAndSettle();
      expect(find.byType(RallyBookingCard), findsNWidgets(4));
    });
  });

  group('読み込みの失敗（消えない notice。共通の帯と二重に出さない）', () {
    testWidgets(
      'はじめて読めなかったら、欄の場所に notice だけを出し（空の表示・欄の見出しは出さない）、消えず、更新で読み直せる',
      (tester) async {
        final failures = {'listMyBookings': Fixtures.unreachable};
        final api = FakeStudentApi(failures: failures);
        await pumpBookings(tester, api);

        final notice = find.widgetWithText(Notice, failedNotice);
        expect(notice, findsOneWidget);
        expect(tester.widget<Notice>(notice).status, RallyStatus.danger);
        // 画面の上の共通の帯には同じ失敗を出さない
        expect(find.text(unreachableBanner), findsNothing);
        expect(find.byType(Notice), findsOneWidget);
        // 「予約が無い」と誤って伝えない
        expect(find.byType(EmptyState), findsNothing);
        expect(find.text('まだ予約はありません。スロットを探して予約すると、ここに出ます。'), findsNothing);
        expect(find.text('これからの予約'), findsNothing);
        expect(find.text('これまでの予約'), findsNothing);
        expect(find.byType(RallyBookingCard), findsNothing);
        // 自動では消えない
        await tester.pump(const Duration(seconds: 30));
        expect(notice, findsOneWidget);
        expect(find.text(refreshLabel), findsOneWidget);

        failures.clear();
        await tapText(tester, refreshLabel);

        expect(api.calls, ['listMyBookings', 'listMyBookings']);
        expect(find.byType(RallyBookingCard), findsNWidgets(4));
        expect(find.byType(Notice), findsNothing);
        expect(find.text(failedNotice), findsNothing);
        expect(find.text(unreachableBanner), findsNothing);
      },
    );

    testWidgets('読み直しに失敗したら、前の一覧を残したまま、先頭（次のレッスンの文の上）に同じ notice を添える。帯は出さない', (
      tester,
    ) async {
      final failures = <String, StudentApiException>{};
      final api = FakeStudentApi(failures: failures);
      await pumpBookings(tester, api);
      expect(find.byType(Notice), findsNothing);

      failures['listMyBookings'] = Fixtures.unreachable;
      await tapText(tester, refreshLabel);
      await tester.drag(find.byType(ListView), const Offset(0, 2000));
      await tester.pumpAndSettle();

      expect(api.calls, ['listMyBookings', 'listMyBookings']);
      final notice = find.widgetWithText(Notice, failedNotice);
      expect(notice, findsOneWidget);
      expect(find.byType(Notice), findsOneWidget);
      expect(find.text(unreachableBanner), findsNothing);
      // 前の一覧（2 つの欄・4 件）がそのまま出ている
      expect(find.byType(RallyBookingCard), findsNWidgets(4));
      expect(find.text('これからの予約'), findsOneWidget);
      expect(find.text('これまでの予約'), findsOneWidget);
      expect(find.text(cancelLabel), findsNWidgets(2));
      expect(
        topOf(tester, notice),
        lessThan(
          topOf(
            tester,
            find.text(nextLessonSentence(bookingOf('booking-soon'))),
          ),
        ),
      );

      failures.clear();
      await tapText(tester, refreshLabel);
      expect(find.byType(Notice), findsNothing);
      expect(find.byType(RallyBookingCard), findsNWidgets(4));
    });

    testWidgets('401（ログインの期限切れ）は notice でなく、今までどおり共通の帯に出す', (tester) async {
      final api = FakeStudentApi(
        failures: {
          'listMyBookings': const StudentApiException(
            statusCode: 401,
            error: ApiError(
              code: ErrorCode.unauthorized,
              message: 'unauthorized',
            ),
          ),
        },
      );
      await pumpBookings(tester, api);

      expect(find.text(expiredBanner), findsOneWidget);
      expect(find.text(failedNotice), findsNothing);
      expect(find.byType(Notice), findsNothing);
    });

    testWidgets('キャンセルの失敗も今までどおり帯で、読み込みの notice は出さない', (tester) async {
      final api = FakeStudentApi(
        failures: {
          'cancelBooking': const StudentApiException(
            statusCode: 409,
            error: ApiError(
              code: ErrorCode.invalidBookingState,
              message: 'invalid booking state',
            ),
          ),
        },
      );
      await pumpBookings(tester, api);

      await tapCancelOf(tester, bookingOf('booking-later'));
      await tapText(tester, 'キャンセルする');
      await tester.drag(find.byType(ListView), const Offset(0, 2000));
      await tester.pumpAndSettle();

      expect(find.text('予約の状態が変わっています。予約を確かめてください。'), findsOneWidget);
      expect(find.text(failedNotice), findsNothing);
      expect(find.byType(Notice), findsNothing);
    });
  });

  group('送信中（押したボタンだけが読み込み中になる）', () {
    testWidgets('「一覧を更新する」を押した間は、そのボタンだけが loading で、ほかのボタンと閉じるは無効。前の一覧は出たまま', (
      tester,
    ) async {
      final api = FakeStudentApi();
      await pumpBookings(tester, api);
      final gate = api.myBookingsGate = Completer<void>();

      await tester.ensureVisible(find.text(refreshLabel));
      await tester.tap(find.text(refreshLabel));
      await tester.pump();

      final refresh = find.widgetWithText(RallyButton, refreshLabel);
      expect(buttonOf(tester, refresh).loading, isTrue);
      for (final id in ['booking-later', 'booking-soon']) {
        final cancel = find.descendant(
          of: blockOf(id),
          matching: find.widgetWithText(RallyButton, cancelLabel),
        );
        expect(buttonOf(tester, cancel).loading, isFalse, reason: id);
        expect(buttonOf(tester, cancel).onPressed, isNull, reason: id);
      }
      expect(
        tester
            .widget<IconButton>(find.widgetWithIcon(IconButton, Icons.close))
            .onPressed,
        isNull,
      );
      expect(find.byType(RallyBookingCard), findsNWidgets(4));

      gate.complete();
      await tester.pumpAndSettle();

      expect(buttonOf(tester, refresh).loading, isFalse);
      expect(buttonOf(tester, refresh).onPressed, isNotNull);
    });

    testWidgets(
      'キャンセルを確認したあと送信中は、押した予約の「この予約をキャンセルする」だけが loading。終わるとその予約はこれまでの欄へ移る',
      (tester) async {
        final api = _SlowCancelApi();
        await pumpBookings(tester, api);
        final later = bookingOf('booking-later');
        final soon = bookingOf('booking-soon');

        await tapCancelOf(tester, later);
        await tester.tap(find.widgetWithText(FilledButton, 'キャンセルする'));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 400));

        Finder cancelIn(MyBooking item) => find.descendant(
          of: cardOf(item),
          matching: find.widgetWithText(RallyButton, cancelLabel),
        );
        expect(buttonOf(tester, cancelIn(later)).loading, isTrue);
        expect(buttonOf(tester, cancelIn(soon)).loading, isFalse);
        expect(buttonOf(tester, cancelIn(soon)).onPressed, isNull);
        expect(
          buttonOf(
            tester,
            find.widgetWithText(RallyButton, refreshLabel),
          ).loading,
          isFalse,
        );
        expect(
          buttonOf(
            tester,
            find.widgetWithText(RallyButton, refreshLabel),
          ).onPressed,
          isNull,
        );

        api.gate.complete();
        await tester.pumpAndSettle();

        expect(find.byType(AlertDialog), findsNothing);
        expect(cancelIn(later), findsNothing);
        expect(
          topOf(tester, cardOf(later)),
          greaterThan(topOf(tester, find.text('これまでの予約'))),
        );
        expect(inCard(later, 'キャンセル済み'), findsOneWidget);
        expect(buttonOf(tester, cancelIn(soon)).onPressed, isNotNull);
      },
    );
  });

  testWidgets('キャンセルして残りが無くなったら、次のレッスンの文を消し、これからの欄に「スロットを探す」つきの空の表示を出す', (
    tester,
  ) async {
    final only = Fixtures.myBooking(
      bookingId: 'only-one',
      startsIn: const Duration(days: 3),
    );
    await pumpBookings(tester, FakeStudentApi(myBookings: [only]));
    expect(find.text(nextLessonSentence(only)), findsOneWidget);

    await tapCancelOf(tester, only);
    await tapText(tester, 'キャンセルする');

    expect(find.textContaining('次のレッスンは'), findsNothing);
    expect(find.text('まだこれからの予約はありません。コーチを探して始めましょう'), findsOneWidget);
    expect(find.widgetWithText(RallyButton, 'スロットを探す'), findsOneWidget);
    expect(find.text('これまでの予約'), findsOneWidget);
    expect(
      tester.widget<RallyBookingCard>(bookingCardIn('only-one')).next,
      isFalse,
    );
  });

  testWidgets('まだ始まっていない確定待ちの予約にだけ「内容を確かめて確定する」を出し、押すとその予約を読み直して確定待ちの画面を開く', (
    tester,
  ) async {
    const confirmLabel = '内容を確かめて確定する';
    final api = FakeStudentApi();
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);

    expect(find.text(confirmLabel), findsOneWidget);
    expect(inCard(bookingOf('booking-soon'), confirmLabel), findsOneWidget);

    // 主なボタンにしない（文字のボタン）
    final button = find.widgetWithText(TextButton, confirmLabel);
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();

    final state = container.read(studentFlowProvider);
    expect(api.calls, ['listMyBookings', 'listMyBookings']);
    expect(state.step, FlowStep.bookingPending);
    expect(state.booking!.bookingId, 'booking-soon');
    expect(state.bookedSlot!.sport, Sport.soccer);
    expect(find.text('予約の確定待ち'), findsOneWidget);
    expect(find.text('予約を確定する'), findsOneWidget);
    expect(find.text('この予約をキャンセルする'), findsOneWidget);
    // 確定は呼ばない（中身を見せた画面で押す）
    expect(api.calls, isNot(contains('confirmBooking')));
  });

  testWidgets('自分の予約の「内容を確かめて確定する」から開いた確定待ちの画面で、その予約を確定できる', (tester) async {
    final api = FakeStudentApi();
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openBookings(tester);

    final open = find.widgetWithText(TextButton, '内容を確かめて確定する');
    await tester.ensureVisible(open);
    await tester.tap(open);
    await tester.pumpAndSettle();
    api.calls.clear();

    await tapText(tester, '予約を確定する');

    // 自分の予約で選んだ予約を確定する
    expect(api.calls.first, 'confirmBooking');
    expect(api.requests.last, 'booking-soon');
    expect(
      container.read(studentFlowProvider).booking!.status,
      BookingStatus.confirmed,
    );
    expect(find.text('予約が確定しました'), findsOneWidget);
  });

  // --- tk-144「やりたいこと」の段（受け入れ条件の番号は test/screens/lesson_goal_screen_test.dart の先頭を参照） ---
  group('「やりたいこと」の段', () {
    const writeLabel = 'やりたいことを書く';
    const rewriteLabel = '書き直す';
    const goalLabel = 'やりたいこと';
    const confirmLabel = '内容を確かめて確定する';

    /// サーバーが開始時刻を書ける境目にした予約
    MyBooking goalBooking(
      String id,
      Duration startsIn, {
      String? goal,
      BookingStatus status = BookingStatus.confirmed,
      DateTime? until,
    }) => Fixtures.myBooking(
      bookingId: id,
      startsIn: startsIn,
      status: status,
      lessonGoalEditableUntil: until ?? Fixtures.now.add(startsIn),
      lessonGoal: goal == null
          ? null
          : BookingLessonGoal(body: goal, updatedAt: Fixtures.now),
    );

    Finder inBlock(String id, Finder f) =>
        find.descendant(of: blockOf(id), matching: f);
    Finder entry(String id, String label) =>
        inBlock(id, find.widgetWithText(RallyButton, label));

    Future<FakeStudentApi> open(
      WidgetTester tester,
      List<MyBooking> bookings, {
      bool omitLessonGoal = false,
      DateTime? now,
    }) async {
      final api = FakeStudentApi(myBookings: bookings)
        ..omitLessonGoal = omitLessonGoal;
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: api,
        initial: afterSubscription,
        subscription: subscribed,
        now: now,
      );
      await openBookings(tester);
      return api;
    }

    testWidgets('書ける予約は、カードのすぐ下に、ラベル・未記入の「—」・「やりたいことを書く」を出し、確定・キャンセルより上に並べる', (
      tester,
    ) async {
      final pending = goalBooking(
        'p',
        const Duration(hours: 12),
        status: BookingStatus.pending,
      );
      await open(tester, [pending]);

      expect(inBlock('p', find.text(goalLabel)), findsOneWidget);
      expect(inBlock('p', find.text('—')), findsOneWidget);
      expect(entry('p', writeLabel), findsOneWidget);
      expect(entry('p', rewriteLabel), findsNothing);
      final order = [
        topOf(tester, bookingCardIn('p')),
        topOf(tester, inBlock('p', find.text(goalLabel))),
        topOf(tester, entry('p', writeLabel)),
        topOf(tester, inBlock('p', find.text(confirmLabel))),
        topOf(tester, inBlock('p', find.text(cancelLabel))),
      ];
      expect(order, [...order]..sort());
      expect(order.toSet(), hasLength(order.length));
    });

    testWidgets('記入済みは抜粋と「書き直す」を出し、「—」と「やりたいことを書く」は出さない', (tester) async {
      await open(tester, [
        goalBooking('g', const Duration(days: 3), goal: 'サーブの安定'),
      ]);

      expect(inBlock('g', find.text('サーブの安定')), findsOneWidget);
      expect(entry('g', rewriteLabel), findsOneWidget);
      expect(entry('g', writeLabel), findsNothing);
      expect(inBlock('g', find.text('—')), findsNothing);
    });

    testWidgets(
      '条件 6: lesson_goal_editable_until が無い（古い backend）予約は、入口を出さず、未記入は「—」',
      (tester) async {
        // 見本の予約は「やりたいこと」の 2 項目を載せない（古い backend の応答と同じ）
        await open(tester, Fixtures.myBookings);

        for (final id in ['booking-later', 'booking-soon']) {
          expect(inBlock(id, find.text(goalLabel)), findsOneWidget, reason: id);
          expect(inBlock(id, find.text('—')), findsOneWidget, reason: id);
          expect(entry(id, writeLabel), findsNothing, reason: id);
          expect(entry(id, rewriteLabel), findsNothing, reason: id);
        }
        expect(find.text(writeLabel), findsNothing);
      },
    );

    testWidgets('条件 6: omitLessonGoal の応答（2 項目が載らない）でも、入口を出さず「—」。一覧・キャンセルは動く', (
      tester,
    ) async {
      final api = await open(tester, [
        goalBooking('g', const Duration(days: 3), goal: '載らない'),
        goalBooking('h', const Duration(days: 4)),
      ], omitLessonGoal: true);

      for (final id in ['g', 'h']) {
        expect(inBlock(id, find.text('—')), findsOneWidget, reason: id);
        expect(entry(id, writeLabel), findsNothing, reason: id);
        expect(entry(id, rewriteLabel), findsNothing, reason: id);
      }
      expect(find.text('載らない'), findsNothing);
      expect(api.calls, ['listMyBookings']);
      // 段があっても、これまでどおりキャンセルできる
      expect(find.text(cancelLabel), findsNWidgets(2));
    });

    testWidgets(
      '条件 7: 境目（lesson_goal_editable_until）を過ぎた予約は、開始前でも入口を出さず、未記入は「—」',
      (tester) async {
        // 開始は 12 時間先。境目だけが過ぎている（アプリは開始時刻から数え直さない）
        final past = Fixtures.now.subtract(const Duration(seconds: 1));
        await open(tester, [
          goalBooking('p', const Duration(hours: 12), until: past),
          goalBooking('o', const Duration(days: 3)),
        ]);

        expect(inBlock('p', find.text('—')), findsOneWidget);
        expect(entry('p', writeLabel), findsNothing);
        expect(entry('p', rewriteLabel), findsNothing);
        // 境目の前の予約は今までどおり入口が出る
        expect(entry('o', writeLabel), findsOneWidget);
      },
    );

    testWidgets('条件 7: 境目を過ぎても、書いてあった文は抜粋で読め、書き直しの入口だけが消える', (tester) async {
      await open(tester, [
        goalBooking(
          'p',
          const Duration(hours: 12),
          goal: '読むだけ',
          until: Fixtures.now,
        ),
      ]);

      expect(inBlock('p', find.text('読むだけ')), findsOneWidget);
      expect(entry('p', rewriteLabel), findsNothing);
      expect(entry('p', writeLabel), findsNothing);
    });

    for (final (title, skew, serverNow, writableNow) in [
      ('端末の時計が 2 分進み、サーバーは境目の 1 秒前', const Duration(minutes: 2), -1, true),
      ('端末の時計が 2 分遅れ、サーバーは境目ちょうど', const Duration(minutes: -2), 0, false),
    ]) {
      testWidgets(
        '条件 7: $title → 入口は${writableNow ? '出る' : '出ない'}（補正済みの時計で境目と比べる）',
        (tester) async {
          final until = Fixtures.now.add(const Duration(hours: 6));
          final server = until.add(Duration(seconds: serverNow));
          final api = FakeStudentApi(
            myBookings: [
              goalBooking('p', const Duration(hours: 12), until: until),
            ],
          )..clockOffset = -skew;
          await tester.binding.setSurfaceSize(const Size(800, 1600));
          addTearDown(() => tester.binding.setSurfaceSize(null));
          await pumpScreen(
            tester,
            const StudentFlowScreen(),
            api: api,
            initial: afterSubscription,
            subscription: subscribed,
            serverClock: ServerClock(() => server.add(skew)),
          );
          await tester.tap(find.byTooltip('自分の予約'));
          await tester.pumpAndSettle();

          expect(
            entry('p', writeLabel),
            writableNow ? findsOneWidget : findsNothing,
          );
          expect(inBlock('p', find.text('—')), findsOneWidget);
        },
      );
    }

    testWidgets('「これまでの予約」（キャンセル済み・始まった）には、段（ラベル・「—」・入口）を出さない', (tester) async {
      await open(tester, [
        goalBooking('up', const Duration(days: 3)),
        goalBooking(
          'c',
          const Duration(hours: 6),
          status: BookingStatus.cancelled,
        ),
        goalBooking('old', const Duration(days: -2), goal: '終わった'),
      ]);

      for (final id in ['c', 'old']) {
        expect(inBlock(id, find.text(goalLabel)), findsNothing, reason: id);
        expect(inBlock(id, find.text('—')), findsNothing, reason: id);
        expect(entry(id, writeLabel), findsNothing, reason: id);
        expect(entry(id, rewriteLabel), findsNothing, reason: id);
      }
      expect(inBlock('old', find.text('終わった')), findsNothing);
    });

    testWidgets('守る（次のレッスンの 1 文・並び）: 段を足しても、次のレッスンの 1 文と、開始の近い順の並びは今のまま', (
      tester,
    ) async {
      final later = goalBooking('later', const Duration(days: 3), goal: 'A');
      final soon = goalBooking('soon', const Duration(hours: 12));
      await open(tester, [later, soon]);

      expect(find.text(nextLessonSentence(soon)), findsOneWidget);
      expect(
        topOf(tester, find.text(nextLessonSentence(soon))),
        lessThan(topOf(tester, find.text('これからの予約'))),
      );
      expect(
        topOf(tester, blockOf('soon')),
        lessThan(topOf(tester, blockOf('later'))),
      );
    });

    testWidgets(
      '条件 8: キャンセルしても、ほかの予約の「やりたいこと」は残り、キャンセルした予約は入口のない「これまでの予約」へ移る',
      (tester) async {
        final a = goalBooking('a', const Duration(days: 3), goal: '残る A');
        final api = await open(tester, [
          a,
          goalBooking('b', const Duration(days: 5), goal: '残る B'),
        ]);

        await tapCancelOf(tester, a);
        await tapText(tester, 'キャンセルする');

        expect(api.calls, ['listMyBookings', 'cancelBooking']);
        expect(api.requests.single, 'a');
        expect(inBlock('b', find.text('残る B')), findsOneWidget);
        expect(entry('b', rewriteLabel), findsOneWidget);
        expect(
          topOf(tester, blockOf('a')),
          greaterThan(topOf(tester, find.text('これまでの予約'))),
        );
        expect(entry('a', rewriteLabel), findsNothing);
        expect(entry('a', writeLabel), findsNothing);
        expect(inBlock('a', find.text(goalLabel)), findsNothing);
      },
    );

    testWidgets('条件 9: 書かないままでも、確定待ちの予約は今までどおり確定待ちの画面で確定できる。やりたいことは送らない', (
      tester,
    ) async {
      final pending = goalBooking(
        'p',
        const Duration(hours: 12),
        status: BookingStatus.pending,
      );
      final api = await open(tester, [pending]);

      final open_ = find.widgetWithText(TextButton, confirmLabel);
      await tester.ensureVisible(open_);
      await tester.tap(open_);
      await tester.pumpAndSettle();
      expect(find.text('予約の確定待ち'), findsOneWidget);
      await tapText(tester, '予約を確定する');

      expect(api.calls, contains('confirmBooking'));
      expect(find.text('予約が確定しました'), findsOneWidget);
      expect(api.lessonGoalBodies, isEmpty);
      expect(api.calls, isNot(contains('saveMyBookingLessonGoal')));
    });

    testWidgets('条件 9: 書かないままでも、キャンセルの確認・規定の文・結果は今のまま（枠を使う側の文も変わらない）', (
      tester,
    ) async {
      // 開始の 12 時間前: 24 時間を切っていて、キャンセルすると今月の枠を 1 回使う
      final soon = goalBooking('s', const Duration(hours: 12));
      final api = await open(tester, [soon]);

      expect(inCard(soon, quotaNotice), findsOneWidget);
      await tapCancelOf(tester, soon);
      expect(find.text('予約をキャンセルしますか？'), findsOneWidget);
      expect(inDialog(quotaNotice), findsOneWidget);
      await tapText(tester, 'キャンセルする');

      expect(api.calls, ['listMyBookings', 'cancelBooking']);
      expect(api.lessonGoalBodies, isEmpty);
      expect(
        find.descendant(of: cardOf(soon), matching: find.text('キャンセル済み')),
        findsOneWidget,
      );
    });

    testWidgets('送信中（キャンセル・更新）は、入口を無効にする', (tester) async {
      final api = await open(tester, [
        goalBooking('a', const Duration(days: 3)),
      ]);
      api.myBookingsGate = Completer<void>();

      await tester.tap(find.text('一覧を更新する'));
      await tester.pump();

      final button = tester.widget<RallyButton>(entry('a', writeLabel));
      expect(button.onPressed, isNull);
      api.myBookingsGate!.complete();
      await tester.pumpAndSettle();
      expect(
        tester.widget<RallyButton>(entry('a', writeLabel)).onPressed,
        isNotNull,
      );
    });
  });
}

/// キャンセルの応答を、[gate] を開けるまで待たせる（送信中の表示を確かめる）
class _SlowCancelApi extends FakeStudentApi {
  _SlowCancelApi();

  final gate = Completer<void>();

  @override
  Future<Booking> cancelBooking(
    String bookingId, {
    StudentCancelAnswer? answer,
  }) => gate.future.then((_) => super.cancelBooking(bookingId, answer: answer));
}
