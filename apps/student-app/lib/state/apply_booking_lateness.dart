import '../api/models.dart';

/// 知らせる・取り消すの結果を、一覧の中のその予約 1 件だけへ置き換えた新しい一覧を返す（元の一覧は書き換えない）。
/// [lateness] が null なら取り消し（その予約の `lateness` を外す）。ほかの予約・項目は変えない
List<MyBooking> applyBookingLateness(
  List<MyBooking> bookings,
  String bookingId,
  BookingLateness? lateness,
) => [
  for (final item in bookings)
    item.booking.bookingId == bookingId
        ? item.copyWith(lateness: lateness, clearLateness: lateness == null)
        : item,
];
