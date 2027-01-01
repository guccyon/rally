import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/state/apply_booking_practice.dart';

import '../support/fake_student_api.dart';

/// 記録・取り消しの応答を、一覧の 2 か所（その予約の `practice` と、次のカードの `previous_practice.practice`）へ
/// 置き換える純粋関数（tk-151・設計書 §6。受け入れ条件 D2）。
///
/// 約束（実装が満たす名前と動き）:
/// `List<MyBooking> applyBookingPractice(List<MyBooking> bookings, String bookingId, BookingPractice practice)`
/// （`lib/state/apply_booking_practice.dart`）。
/// - `booking.bookingId == bookingId` の予約の `practice` を [practice] にする
/// - `previousPractice.bookingId == bookingId` の予約の `previousPractice.practice` を [practice] にする（`bookingId`・`startsAt` は変えない）
/// - ほかの予約・項目は変えない。元の一覧は書き換えず、新しい一覧を返す。並びと件数は同じ
void main() {
  final done = Fixtures.practice(done: true, body: '新しい本文');

  MyBooking withPractice(String id, {bool isDone = false}) =>
      Fixtures.myBooking(
        bookingId: id,
        startsIn: const Duration(days: -2),
        practice: Fixtures.practice(done: isDone),
      );

  MyBooking nextOf(String id, String previousId, {bool isDone = false}) =>
      Fixtures.myBooking(
        bookingId: id,
        startsIn: const Duration(days: 3),
        previousPractice: Fixtures.previousPractice(
          bookingId: previousId,
          practice: Fixtures.practice(done: isDone),
        ),
      );

  MyBooking byId(List<MyBooking> list, String id) =>
      list.firstWhere((b) => b.booking.bookingId == id);

  test('同じ booking_id の practice と、previous_practice.booking_id が同じカードの previous_practice.practice を両方置き換える', () {
    final before = [nextOf('next', 'past'), withPractice('past')];

    final after = applyBookingPractice(before, 'past', done);

    expect(byId(after, 'past').practice, same(done));
    expect(byId(after, 'next').previousPractice!.practice, same(done));
    expect(byId(after, 'next').previousPractice!.bookingId, 'past');
    expect(
      byId(after, 'next').previousPractice!.startsAt,
      byId(before, 'next').previousPractice!.startsAt,
    );
  });

  test('取り消しの応答（done_at が null）でも 2 か所が同じ内容になる', () {
    final before = [
      nextOf('next', 'past', isDone: true),
      withPractice('past', isDone: true),
    ];
    final undone = Fixtures.practice(body: '戻した');

    final after = applyBookingPractice(before, 'past', undone);

    expect(byId(after, 'past').practice!.doneAt, isNull);
    expect(byId(after, 'next').previousPractice!.practice.doneAt, isNull);
    expect(byId(after, 'next').previousPractice!.practice.body, '戻した');
  });

  test('ほかの予約の practice・previous_practice・やりたいこと・並びは変えない。元の一覧は書き換えない', () {
    final goal = BookingLessonGoal(body: '書いた', updatedAt: Fixtures.now);
    final other = withPractice('other');
    final otherNext = nextOf('otherNext', 'other');
    final plain = Fixtures.myBooking(
      bookingId: 'plain',
      startsIn: const Duration(days: 5),
      lessonGoal: goal,
    );
    final target = withPractice('past');
    final before = [plain, otherNext, nextOf('next', 'past'), target, other];

    final after = applyBookingPractice(before, 'past', done);

    expect(after.map((b) => b.booking.bookingId), [
      'plain',
      'otherNext',
      'next',
      'past',
      'other',
    ]);
    expect(byId(after, 'plain'), same(plain));
    expect(byId(after, 'otherNext'), same(otherNext));
    expect(byId(after, 'other'), same(other));
    expect(byId(after, 'plain').lessonGoal!.body, '書いた');
    // 元の一覧の中身は変わらない
    expect(byId(before, 'past').practice, same(target.practice));
    expect(byId(before, 'past').practice!.doneAt, isNull);
  });

  test('宛先が一覧に無いときは、何も変えない（内容は同じ）', () {
    final before = [nextOf('next', 'past'), withPractice('past')];

    final after = applyBookingPractice(before, 'missing', done);

    expect(after, hasLength(2));
    expect(byId(after, 'past').practice!.doneAt, isNull);
    expect(byId(after, 'next').previousPractice!.practice.doneAt, isNull);
  });

  test('practice も previous_practice も無い予約（古い backend の応答）はそのまま通る', () {
    final plain = Fixtures.myBooking(
      bookingId: 'plain',
      startsIn: const Duration(days: 1),
    );

    final after = applyBookingPractice([plain], 'plain', done);

    // 自分の practice が無い予約に、練習を作って付けない
    expect(byId(after, 'plain').practice, isNull);
    expect(byId(after, 'plain').previousPractice, isNull);
  });
}
