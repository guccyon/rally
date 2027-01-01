import '../api/models.dart';

/// 記録・取り消しの応答 [practice] を、一覧の 2 か所へ置き換えた新しい一覧を返す（元の一覧は書き換えない）。
/// 1 つは `booking_id == bookingId` の予約の `practice`、もう 1 つは `previous_practice.booking_id == bookingId` の
/// 予約（次のカード）の `previous_practice.practice`。どちらも練習を持つものだけを置き換え（練習の無い予約に段を作らない）、
/// ほかの予約・項目は変えない
List<MyBooking> applyBookingPractice(
  List<MyBooking> bookings,
  String bookingId,
  BookingPractice practice,
) => [for (final item in bookings) _apply(item, bookingId, practice)];

MyBooking _apply(MyBooking item, String bookingId, BookingPractice practice) {
  final own = item.booking.bookingId == bookingId && item.practice != null;
  final previous = item.previousPractice;
  final viaPrevious = previous?.bookingId == bookingId;
  if (!own && !viaPrevious) return item;
  return item.copyWith(
    practice: own ? practice : null,
    previousPractice: previous != null && viaPrevious
        ? PreviousBookingPractice(
            bookingId: bookingId,
            startsAt: previous.startsAt,
            practice: practice,
          )
        : null,
  );
}
