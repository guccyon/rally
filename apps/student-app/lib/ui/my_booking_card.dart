import 'package:flutter/material.dart';

import '../api/models.dart';
import 'components/booking_card.dart';
import 'components/status_tag.dart';
import 'labels.dart';
import 'theme/rally_tokens.dart';

/// 自分の予約の 1 件のカード（components.yaml の card の booking）。ホームの「これからの予約」と自分の予約の画面で使う。
/// 押せない（予約の操作は、自分の予約の画面ではカードの下に続けて置く）
class MyBookingCard extends StatelessWidget {
  const MyBookingCard(this.item, {super.key, this.next = false});

  final MyBooking item;

  /// 次のレッスン（日付のコマをライムにする）。1 画面に 1 つだけ
  final bool next;

  @override
  Widget build(BuildContext context) {
    final date = dateBlockLabels(item.slot.startsAt);
    return RallyBookingCard(
      month: date.month,
      day: date.day,
      weekday: date.weekday,
      time: formatClockRange(item.slot.startsAt, item.slot.endsAt),
      meta: [
        sportLabel(item.slot.sport),
        if (item.booking.lessonMenu case final menu?)
          bookingLessonMenuLabel(menu),
        if (item.slot.coachDisplayName case final name?) 'コーチ: $name',
      ].join('・'),
      status: StatusTag(
        label: bookingStatusLabel(item.booking.status),
        status: _bookingState(item.booking.status).status,
      ),
      next: next,
    );
  }
}

RallyBookingState _bookingState(BookingStatus status) => switch (status) {
  BookingStatus.pending => RallyBookingState.pending,
  BookingStatus.confirmed => RallyBookingState.confirmed,
  BookingStatus.cancelled => RallyBookingState.cancelled,
};
