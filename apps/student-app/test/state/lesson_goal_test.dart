import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/server_clock.dart';
import 'package:rally_student_app/state/student_flow.dart';

import '../support/fake_student_api.dart';

/// 「やりたいこと」の状態の層（t-702・tk-144）。設計書 §4.5・§6、ADR 0023 の決定 3。
/// 受け入れ条件の番号は test/screens/lesson_goal_screen_test.dart の先頭を参照。
///
/// 約束（実装が満たす名前と動き）:
/// - `canWriteLessonGoal(MyBooking)`: 補正済みの時計が `lessonGoalEditableUntil` より前のときだけ真。null は偽。開始時刻・状態から数え直さない
/// - `openLessonGoal(MyBooking)`: 段を `FlowStep.lessonGoal` にする（API は呼ばない）。`closeLessonGoal()` で自分の予約（`FlowStep.myBookings`）に戻る
/// - `saveLessonGoal(String)`: 前後の空白を除いた本文を `saveMyBookingLessonGoal` で送る。空・空白だけは送らない。
///   保存できたら一覧のその予約の `lessonGoal` を置き換えて `FlowStep.myBookings` に戻る。失敗（409 など）は段を動かさず、一覧も変えない
void main() {
  ProviderContainer containerOf(
    FakeStudentApi api, {
    DateTime Function()? deviceNow,
  }) {
    final container = ProviderContainer(
      overrides: [
        studentApiProvider.overrideWithValue(api),
        if (deviceNow == null)
          clockProvider.overrideWithValue(() => Fixtures.now)
        else
          serverClockProvider.overrideWith(
            () => ServerClockNotifier(ServerClock(deviceNow)),
          ),
        studentFlowProvider.overrideWith(
          () => StudentFlowNotifier(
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

  MyBooking bookingWith(
    String id, {
    Duration startsIn = const Duration(days: 3),
    DateTime? until,
    String? goal,
    BookingStatus status = BookingStatus.confirmed,
  }) => Fixtures.myBooking(
    bookingId: id,
    startsIn: startsIn,
    status: status,
    lessonGoalEditableUntil: until,
    lessonGoal: goal == null
        ? null
        : BookingLessonGoal(body: goal, updatedAt: Fixtures.now),
  );

  MyBooking itemOf(ProviderContainer c, String id) =>
      stateOf(c).myBookings!.firstWhere((b) => b.booking.bookingId == id);

  Future<ProviderContainer> loaded(List<MyBooking> bookings) async {
    final api = FakeStudentApi(myBookings: bookings);
    final c = containerOf(api);
    await notifierOf(c).openMyBookings();
    return c;
  }

  group(
    'canWriteLessonGoal（条件 6・7。補正済みの時計と lesson_goal_editable_until だけで決める）',
    () {
      test('境目が無い（null。古い backend の応答）なら、予約がこれからでも偽', () async {
        final c = await loaded([bookingWith('a')]);
        expect(itemOf(c, 'a').lessonGoalEditableUntil, isNull);
        expect(notifierOf(c).canWriteLessonGoal(itemOf(c, 'a')), isFalse);
      });

      test('境目の 1 秒前までは真。境目ちょうど・過ぎたら偽（開始まで 12 時間あっても）', () async {
        const second = Duration(seconds: 1);
        final c = await loaded([
          bookingWith('before', until: Fixtures.now.add(second)),
          bookingWith(
            'at',
            until: Fixtures.now,
            startsIn: const Duration(hours: 12),
          ),
          bookingWith(
            'after',
            until: Fixtures.now.subtract(second),
            startsIn: const Duration(hours: 12),
          ),
        ]);

        expect(notifierOf(c).canWriteLessonGoal(itemOf(c, 'before')), isTrue);
        expect(notifierOf(c).canWriteLessonGoal(itemOf(c, 'at')), isFalse);
        expect(notifierOf(c).canWriteLessonGoal(itemOf(c, 'after')), isFalse);
      });

      test('境目が先なら、開始が過ぎていても（開始から数え直さず）真。状態にも依らない', () async {
        // サーバーが決めた境目だけで決める。アプリは「始まったから偽」「確定待ちだから偽」と数え直さない
        final c = await loaded([
          bookingWith(
            'x',
            startsIn: const Duration(hours: -1),
            until: Fixtures.now.add(const Duration(hours: 1)),
          ),
          bookingWith(
            'pending',
            status: BookingStatus.pending,
            until: Fixtures.now.add(const Duration(days: 3)),
          ),
        ]);

        expect(notifierOf(c).canWriteLessonGoal(itemOf(c, 'x')), isTrue);
        expect(notifierOf(c).canWriteLessonGoal(itemOf(c, 'pending')), isTrue);
      });

      for (final (title, skew, serverOffset, expected) in [
        ('端末が 2 分進み、サーバーは境目の 1 秒前 → 真', const Duration(minutes: 2), -1, true),
        ('端末が 2 分遅れ、サーバーは境目ちょうど → 偽', const Duration(minutes: -2), 0, false),
      ]) {
        test('端末の時計がずれていても、一覧の応答のずれで補正した時計で境目と比べる: $title', () async {
          final until = Fixtures.now.add(const Duration(hours: 6));
          final server = until.add(Duration(seconds: serverOffset));
          final api = FakeStudentApi(
            myBookings: [bookingWith('a', until: until)],
          )..clockOffset = -skew;
          final c = containerOf(api, deviceNow: () => server.add(skew));
          await notifierOf(c).openMyBookings();

          expect(notifierOf(c).canWriteLessonGoal(itemOf(c, 'a')), expected);
        });
      }
    },
  );

  group('開く・保存する・閉じる', () {
    MyBooking writable(String id, {String? goal}) => bookingWith(
      id,
      goal: goal,
      until: Fixtures.now.add(const Duration(days: 3)),
    );

    test('開くと段が lessonGoal になり、閉じると自分の予約に戻る。どちらも API を呼ばない', () async {
      final api = FakeStudentApi(myBookings: [writable('a')]);
      final c = containerOf(api);
      await notifierOf(c).openMyBookings();
      api.calls.clear();

      notifierOf(c).openLessonGoal(itemOf(c, 'a'));
      expect(stateOf(c).step, FlowStep.lessonGoal);
      notifierOf(c).closeLessonGoal();

      expect(stateOf(c).step, FlowStep.myBookings);
      expect(api.calls, isEmpty);
      expect(itemOf(c, 'a').lessonGoal, isNull);
    });

    test('条件 1: 保存すると前後の空白を除いた本文を送り、一覧のその予約だけが書いた内容になって一覧に戻る', () async {
      final api = FakeStudentApi(
        myBookings: [
          writable('a'),
          writable('b', goal: '触らない B'),
        ],
      );
      final c = containerOf(api);
      await notifierOf(c).openMyBookings();
      notifierOf(c).openLessonGoal(itemOf(c, 'a'));

      await notifierOf(c).saveLessonGoal('  トスが安定しない \n');

      expect(api.lessonGoalBodies, ['トスが安定しない']);
      expect(api.requests, contains('a'));
      expect(stateOf(c).step, FlowStep.myBookings);
      expect(stateOf(c).busy, isFalse);
      expect(itemOf(c, 'a').lessonGoal!.body, 'トスが安定しない');
      expect(itemOf(c, 'b').lessonGoal!.body, '触らない B');
      // 境目はサーバーの値のまま（アプリが数え直して変えない）
      expect(
        itemOf(c, 'a').lessonGoalEditableUntil,
        Fixtures.now.add(const Duration(days: 3)),
      );
    });

    test('条件 3: 書き直しは同じ予約に上書きする', () async {
      final api = FakeStudentApi(myBookings: [writable('a', goal: '前の文')]);
      final c = containerOf(api);
      await notifierOf(c).openMyBookings();
      notifierOf(c).openLessonGoal(itemOf(c, 'a'));

      await notifierOf(c).saveLessonGoal('新しい文');

      expect(api.lessonGoalBodies, ['新しい文']);
      expect(itemOf(c, 'a').lessonGoal!.body, '新しい文');
    });

    test('条件 4: 空・空白だけ（全角・改行を含む）は API を呼ばず、段も動かさない', () async {
      final api = FakeStudentApi(myBookings: [writable('a')]);
      final c = containerOf(api);
      await notifierOf(c).openMyBookings();
      notifierOf(c).openLessonGoal(itemOf(c, 'a'));
      api.calls.clear();

      for (final blank in ['', '   ', ' \n\t', '　　']) {
        await notifierOf(c).saveLessonGoal(blank);
      }

      expect(api.lessonGoalBodies, isEmpty);
      expect(api.calls, isEmpty);
      expect(stateOf(c).step, FlowStep.lessonGoal);
      expect(itemOf(c, 'a').lessonGoal, isNull);
    });

    for (final (title, failure) in [
      ('409 booking_already_started', Fixtures.bookingAlreadyStarted),
      ('409 invalid_booking_state', Fixtures.invalidBookingState),
      ('通信の失敗', Fixtures.unreachable),
    ]) {
      test('条件 5: $title は段を動かさず、一覧も変えず、処理中を外す', () async {
        final api = FakeStudentApi(
          myBookings: [writable('a')],
          failures: {'saveMyBookingLessonGoal': failure},
        );
        final c = containerOf(api);
        await notifierOf(c).openMyBookings();
        notifierOf(c).openLessonGoal(itemOf(c, 'a'));

        await notifierOf(c).saveLessonGoal('書く');

        expect(api.lessonGoalBodies, ['書く']);
        expect(stateOf(c).step, FlowStep.lessonGoal);
        expect(stateOf(c).busy, isFalse);
        expect(itemOf(c, 'a').lessonGoal, isNull);
      });
    }

    test('送信中にもう一度保存しても、API は 1 回だけ', () async {
      final api = FakeStudentApi(myBookings: [writable('a')]);
      final c = containerOf(api);
      await notifierOf(c).openMyBookings();
      notifierOf(c).openLessonGoal(itemOf(c, 'a'));

      await Future.wait([
        notifierOf(c).saveLessonGoal('二度押し'),
        notifierOf(c).saveLessonGoal('二度押し'),
      ]);

      expect(api.lessonGoalBodies, ['二度押し']);
    });
  });

  group('条件 8・9: 今までの流れは変わらない', () {
    test('キャンセルしても、ほかの予約の lessonGoal と境目が残り、キャンセルした予約の予約・スロットは応答のまま', () async {
      final until = Fixtures.now.add(const Duration(days: 3));
      final c = await loaded([
        bookingWith('a', goal: 'A の文', until: until),
        bookingWith('b', goal: 'B の文', until: until),
        bookingWith('c', until: until),
      ]);
      final before = itemOf(c, 'b');

      await notifierOf(c).cancelBooking(itemOf(c, 'a').booking);

      expect(itemOf(c, 'a').booking.status, BookingStatus.cancelled);
      expect(itemOf(c, 'a').slot.slotId, 'slot-a');
      for (final id in ['b', 'c']) {
        expect(itemOf(c, id).booking.status, BookingStatus.confirmed);
      }
      expect(itemOf(c, 'b').lessonGoal!.body, 'B の文');
      expect(
        itemOf(c, 'b').lessonGoal!.updatedAt,
        before.lessonGoal!.updatedAt,
      );
      expect(itemOf(c, 'b').lessonGoalEditableUntil, until);
      expect(itemOf(c, 'c').lessonGoal, isNull);
      expect(itemOf(c, 'c').lessonGoalEditableUntil, until);
    });

    test(
      'キャンセルしたあと、入口が要る予約（cancelled）は canWriteLessonGoal を使わず、これまでの予約に移る',
      () async {
        final c = await loaded([
          bookingWith('a', until: Fixtures.now.add(const Duration(days: 3))),
        ]);

        await notifierOf(c).cancelBooking(itemOf(c, 'a').booking);

        final sections = notifierOf(c).myBookingSections();
        expect(sections.upcoming, isEmpty);
        expect(sections.past.map((b) => b.booking.bookingId), ['a']);
      },
    );

    test('書かないまま（未記入の書ける予約があっても）、確定済みの予約の入室前チェックへ今までどおり進める', () async {
      final startsIn = const Duration(minutes: 4);
      final api = FakeStudentApi(
        myBookings: [
          bookingWith(
            'soon',
            startsIn: startsIn,
            until: Fixtures.now.add(startsIn),
          ),
          bookingWith(
            'other',
            until: Fixtures.now.add(const Duration(days: 3)),
          ),
        ],
      );
      final c = containerOf(api);

      await notifierOf(c).openPrejoinCheckFor('soon');

      expect(stateOf(c).step, FlowStep.prejoinCheck);
      expect(api.lessonGoalBodies, isEmpty);
      expect(api.calls, isNot(contains('saveMyBookingLessonGoal')));
    });
  });
}
