import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/state/student_flow.dart';

import '../support/fake_student_api.dart';

/// 自分の予約の欄分け（`myBookingSections`）と、読み込み失敗の印（`myBookingsLoadFailed`）。
/// 設計書 t-489 の 4.1・4.3.1 の状態の層の約束。ホームの「これからの予約」（`upcomingBookings`）も同じ分け方に従う。
void main() {
  const unauthorized = StudentApiException(
    statusCode: 401,
    error: ApiError(code: ErrorCode.unauthorized, message: 'unauthorized'),
  );
  const serverError = StudentApiException(statusCode: 500);
  const expiredMessage = 'ログインの有効期限が切れました。登録からやり直してください。';

  MyBooking bookingAt(
    String id,
    Duration startsIn, {
    BookingStatus status = BookingStatus.confirmed,
  }) => Fixtures.myBooking(bookingId: id, startsIn: startsIn, status: status);

  ProviderContainer containerOf(
    FakeStudentApi api, {
    StudentFlowState? initial,
  }) {
    final container = ProviderContainer(
      overrides: [
        studentApiProvider.overrideWithValue(api),
        clockProvider.overrideWithValue(() => Fixtures.now),
        studentFlowProvider.overrideWith(
          () => StudentFlowNotifier(
            initial ??
                StudentFlowState(
                  step: FlowStep.subscription,
                  accessToken: Fixtures.registered.accessToken,
                  student: Fixtures.student,
                ),
          ),
        ),
      ],
    );
    addTearDown(container.dispose);
    return container;
  }

  StudentFlowNotifier notifierOf(ProviderContainer c) =>
      c.read(studentFlowProvider.notifier);
  StudentFlowState stateOf(ProviderContainer c) => c.read(studentFlowProvider);

  List<String> ids(List<MyBooking> items) => [
    for (final item in items) item.booking.bookingId,
  ];

  /// 一覧を読んだ状態（[bookings] は API が返す並び）
  Future<ProviderContainer> loaded(List<MyBooking> bookings) async {
    final c = containerOf(FakeStudentApi(myBookings: bookings));
    await notifierOf(c).openMyBookings();
    return c;
  }

  group('myBookingSections', () {
    test('まだ読んでいない（myBookings が null）なら、これからもこれまでも空', () {
      final c = containerOf(FakeStudentApi());
      expect(stateOf(c).myBookings, isNull);

      final sections = notifierOf(c).myBookingSections();

      expect(sections.upcoming, isEmpty);
      expect(sections.past, isEmpty);
    });

    test('canCancel が真の予約（キャンセル済みでなく始まっていない）だけがこれから。開始の近い順に並ぶ', () async {
      // 見本の並び（開始の新しい順）: later(+3 日)・soon(+12 時間・確定待ち)・cancelled(+6 時間)・past(-2 日)
      final c = await loaded(Fixtures.myBookings);

      final sections = notifierOf(c).myBookingSections();

      expect(ids(sections.upcoming), ['booking-soon', 'booking-later']);
      expect(ids(sections.past), ['booking-cancelled', 'booking-past']);
      // 欄分けの条件は、キャンセルのボタンを出す条件と同じ
      for (final item in sections.upcoming) {
        expect(notifierOf(c).canCancel(item.booking), isTrue);
      }
      for (final item in sections.past) {
        expect(notifierOf(c).canCancel(item.booking), isFalse);
      }
    });

    test('開始がちょうど今の予約・開始を過ぎた確定待ちの予約は、これまで（状態は変えない）', () async {
      final c = await loaded([
        bookingAt('later', const Duration(hours: 5)),
        bookingAt('starts-now', Duration.zero),
        bookingAt(
          'started-pending',
          const Duration(minutes: -1),
          status: BookingStatus.pending,
        ),
      ]);

      final sections = notifierOf(c).myBookingSections();

      expect(ids(sections.upcoming), ['later']);
      expect(ids(sections.past), ['starts-now', 'started-pending']);
      expect(sections.past.last.booking.status, BookingStatus.pending);
    });

    test('同じ開始の予約は API の並びの逆（作成の古い順）で安定に並ぶ。ほかの予約の間でも入れ替わらない', () async {
      // API は開始の新しい順で、同じ開始は作成の新しい順（= 先に来るほど新しい）
      final c = await loaded([
        bookingAt('far', const Duration(days: 5)),
        bookingAt('same-new', const Duration(days: 2)),
        bookingAt('same-mid', const Duration(days: 2)),
        bookingAt('same-old', const Duration(days: 2)),
        bookingAt('near', const Duration(hours: 30)),
      ]);

      final upcoming = notifierOf(c).myBookingSections().upcoming;

      expect(ids(upcoming), [
        'near',
        'same-old',
        'same-mid',
        'same-new',
        'far',
      ]);
    });

    test('これまでは API が返した順のまま（並べ替えない）', () async {
      // わざと開始の新しい順になっていない並びにして、並べ替えていないことを確かめる
      final c = await loaded([
        bookingAt('past-old', const Duration(days: -9)),
        bookingAt(
          'cancelled-future',
          const Duration(days: 4),
          status: BookingStatus.cancelled,
        ),
        bookingAt('past-new', const Duration(days: -1)),
        bookingAt('next', const Duration(days: 1)),
      ]);

      final sections = notifierOf(c).myBookingSections();

      expect(ids(sections.past), ['past-old', 'cancelled-future', 'past-new']);
      expect(ids(sections.upcoming), ['next']);
    });

    test('予約が 0 件なら両方とも空。全部これまでなら、これからは空', () async {
      final none = await loaded(const []);
      expect(notifierOf(none).myBookingSections().upcoming, isEmpty);
      expect(notifierOf(none).myBookingSections().past, isEmpty);

      final onlyPast = await loaded([
        bookingAt('a', const Duration(days: -1)),
        bookingAt(
          'b',
          const Duration(days: 2),
          status: BookingStatus.cancelled,
        ),
      ]);
      expect(notifierOf(onlyPast).myBookingSections().upcoming, isEmpty);
      expect(ids(notifierOf(onlyPast).myBookingSections().past), ['a', 'b']);
    });

    test('キャンセルした予約は、次の読み直しを待たずにこれからからこれまでへ移る', () async {
      final c = await loaded(Fixtures.myBookings);

      await notifierOf(c).cancelBooking(
        stateOf(c).myBookings!
            .firstWhere((b) => b.booking.bookingId == 'booking-soon')
            .booking,
      );

      final sections = notifierOf(c).myBookingSections();
      expect(ids(sections.upcoming), ['booking-later']);
      expect(ids(sections.past), contains('booking-soon'));
    });
  });

  group('upcomingBookings（ホーム）', () {
    test('myBookingSections().upcoming の先頭から limit 件と一致する（既定は 3 件）', () async {
      final c = await loaded([
        for (var i = 5; i >= 1; i--) bookingAt('day-$i', Duration(days: i)),
        bookingAt(
          'cancelled',
          const Duration(hours: 2),
          status: BookingStatus.cancelled,
        ),
        bookingAt('past', const Duration(days: -1)),
      ]);
      final notifier = notifierOf(c);
      final all = notifier.myBookingSections().upcoming;

      expect(ids(all), ['day-1', 'day-2', 'day-3', 'day-4', 'day-5']);
      expect(ids(notifier.upcomingBookings()), ids(all.take(3).toList()));
      for (final limit in [0, 1, 2, 5, 9]) {
        expect(
          ids(notifier.upcomingBookings(limit: limit)),
          ids(all.take(limit).toList()),
          reason: 'limit: $limit',
        );
      }
    });

    test('同じ開始の予約の並びも、自分の予約の上の欄と同じ（食い違わない）', () async {
      final c = await loaded([
        bookingAt('same-new', const Duration(days: 2)),
        bookingAt('same-old', const Duration(days: 2)),
      ]);

      expect(ids(notifierOf(c).upcomingBookings()), ['same-old', 'same-new']);
      expect(
        ids(notifierOf(c).upcomingBookings()),
        ids(notifierOf(c).myBookingSections().upcoming),
      );
    });

    test('まだ読んでいなければ空', () {
      final c = containerOf(FakeStudentApi());
      expect(notifierOf(c).upcomingBookings(), isEmpty);
    });
  });

  group('myBookingsLoadFailed', () {
    test('既定は false。読めたら false のまま', () async {
      final c = containerOf(FakeStudentApi());
      expect(stateOf(c).myBookingsLoadFailed, isFalse);

      await notifierOf(c).openMyBookings();

      expect(stateOf(c).myBookingsLoadFailed, isFalse);
      expect(stateOf(c).myBookings, hasLength(4));
      expect(stateOf(c).errorMessage, isNull);
    });

    for (final (title, failure) in [
      ('つながらない', Fixtures.unreachable),
      ('サーバーの失敗（500）', serverError),
    ]) {
      test(
        '開いて読めなかった（$title）: 印が立つ。共通の帯の errorMessage は立てず、一覧は null のまま、busy は戻る',
        () async {
          final api = FakeStudentApi(failures: {'listMyBookings': failure});
          final c = containerOf(api);

          await notifierOf(c).openMyBookings();

          final state = stateOf(c);
          expect(state.myBookingsLoadFailed, isTrue);
          expect(state.errorMessage, isNull);
          expect(state.myBookings, isNull);
          expect(state.busy, isFalse);
          expect(state.step, FlowStep.myBookings);
        },
      );
    }

    test('失敗のあと読み直して読めたら、印が下りて一覧が入る（立ち下がり）', () async {
      final failures = {'listMyBookings': Fixtures.unreachable};
      final c = containerOf(FakeStudentApi(failures: failures));
      await notifierOf(c).openMyBookings();
      expect(stateOf(c).myBookingsLoadFailed, isTrue);

      failures.clear();
      await notifierOf(c).refreshMyBookings();

      expect(stateOf(c).myBookingsLoadFailed, isFalse);
      expect(stateOf(c).myBookings, hasLength(4));
      expect(stateOf(c).errorMessage, isNull);
    });

    test('読み直しが失敗しても、前の一覧（myBookings）は消さない。印だけが立つ', () async {
      final failures = <String, StudentApiException>{};
      final c = containerOf(FakeStudentApi(failures: failures));
      await notifierOf(c).openMyBookings();
      final before = stateOf(c).myBookings!;

      failures['listMyBookings'] = Fixtures.unreachable;
      await notifierOf(c).refreshMyBookings();

      final state = stateOf(c);
      expect(state.myBookingsLoadFailed, isTrue);
      expect(state.errorMessage, isNull);
      expect(ids(state.myBookings!), ids(before));
      expect(ids(notifierOf(c).myBookingSections().upcoming), [
        'booking-soon',
        'booking-later',
      ]);
    });

    test('読み直しの結果が出るまでは印は今のまま（notice がちらつかない）。結果が出たら下りる', () async {
      final failures = {'listMyBookings': Fixtures.unreachable};
      final api = FakeStudentApi(failures: failures);
      final c = containerOf(api);
      await notifierOf(c).openMyBookings();
      expect(stateOf(c).myBookingsLoadFailed, isTrue);

      failures.clear();
      final gate = api.myBookingsGate = Completer<void>();
      final refreshing = notifierOf(c).refreshMyBookings();
      await Future<void>.delayed(Duration.zero);
      expect(stateOf(c).busy, isTrue);
      expect(stateOf(c).myBookingsLoadFailed, isTrue);
      gate.complete();
      await refreshing;
      expect(stateOf(c).myBookingsLoadFailed, isFalse);
    });

    test('段を移して開くときは、読み始める前に印を下ろす', () async {
      final api = FakeStudentApi();
      final c = containerOf(
        api,
        initial: StudentFlowState(
          step: FlowStep.subscription,
          accessToken: Fixtures.registered.accessToken,
          student: Fixtures.student,
          myBookingsLoadFailed: true,
        ),
      );
      final gate = api.myBookingsGate = Completer<void>();

      final opening = notifierOf(c).openMyBookings();
      await Future<void>.delayed(Duration.zero);

      expect(stateOf(c).step, FlowStep.myBookings);
      expect(stateOf(c).busy, isTrue);
      expect(stateOf(c).myBookingsLoadFailed, isFalse);
      gate.complete();
      await opening;
      expect(stateOf(c).myBookingsLoadFailed, isFalse);
      expect(stateOf(c).myBookings, hasLength(4));
    });

    test('401 は印を立てず、共通の帯の errorMessage（ログインの期限切れ）になる。前の一覧は残る', () async {
      final failures = <String, StudentApiException>{};
      final c = containerOf(FakeStudentApi(failures: failures));
      await notifierOf(c).openMyBookings();

      failures['listMyBookings'] = unauthorized;
      await notifierOf(c).refreshMyBookings();

      final state = stateOf(c);
      expect(state.myBookingsLoadFailed, isFalse);
      expect(state.errorMessage, expiredMessage);
      expect(state.myBookings, hasLength(4));
      expect(state.busy, isFalse);
    });

    test('はじめて開いて 401 でも、印は立てず errorMessage だけ（notice は出さない）', () async {
      final c = containerOf(
        FakeStudentApi(failures: {'listMyBookings': unauthorized}),
      );

      await notifierOf(c).openMyBookings();

      expect(stateOf(c).myBookingsLoadFailed, isFalse);
      expect(stateOf(c).errorMessage, expiredMessage);
      expect(stateOf(c).myBookings, isNull);
    });

    test('キャンセルの失敗は印を立てない（読み込みの失敗とは別。今までどおり帯の errorMessage）', () async {
      final failures = <String, StudentApiException>{};
      final c = containerOf(FakeStudentApi(failures: failures));
      await notifierOf(c).openMyBookings();

      failures['cancelBooking'] = serverError;
      await notifierOf(c).cancelBooking(stateOf(c).myBookings!.first.booking);

      expect(stateOf(c).myBookingsLoadFailed, isFalse);
      expect(stateOf(c).errorMessage, isNotNull);
      expect(stateOf(c).myBookings, hasLength(4));
    });
  });

  group('キャンセルの作り直し（tk-144・条件 8）', () {
    test('キャンセルした予約以外の「やりたいこと」と境目は、キャンセルのあとも一覧に残る', () async {
      final until = Fixtures.now.add(const Duration(days: 3));
      final keep = BookingLessonGoal(
        body: '残る文',
        updatedAt: Fixtures.now.subtract(const Duration(hours: 1)),
      );
      final c = await loaded([
        Fixtures.myBooking(
          bookingId: 'gone',
          startsIn: const Duration(days: 2),
          lessonGoalEditableUntil: until,
        ),
        Fixtures.myBooking(
          bookingId: 'keep',
          startsIn: const Duration(days: 3),
          lessonGoal: keep,
          lessonGoalEditableUntil: until,
        ),
      ]);

      await notifierOf(c).cancelBooking(stateOf(c).myBookings!.first.booking);

      final kept = stateOf(c).myBookings!
          .firstWhere((b) => b.booking.bookingId == 'keep');
      expect(kept.lessonGoal!.body, '残る文');
      expect(kept.lessonGoal!.updatedAt, keep.updatedAt);
      expect(kept.lessonGoalEditableUntil, until);
      expect(kept.booking.status, BookingStatus.confirmed);
      // キャンセルした予約は応答で置き換わる（スロットはそのまま）
      final gone = stateOf(c).myBookings!
          .firstWhere((b) => b.booking.bookingId == 'gone');
      expect(gone.booking.status, BookingStatus.cancelled);
      expect(gone.slot.slotId, 'slot-gone');
    });
  });
}
