import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/models.dart';
import '../state/student_flow.dart';
import '../ui/components/rally_button.dart';
import '../ui/flow_scaffold.dart';
import '../ui/labels.dart';
import '../ui/pop_once.dart';

/// 自分の予約の一覧（`listMyBookings`）とキャンセル（`cancelBooking`）。
/// まだ始まっていない確定待ちの予約には「内容を確かめて確定する」を出し、押すと予約の ID で予約の確定待ちの画面を開く（確定はその画面で押す）。
/// まだ始まっていない予約にだけキャンセルのボタンと、枠を使わずにキャンセルできる境目か、今キャンセルすると
/// 枠を使うことを出し（`listMyBookings` の `free_cancel_until` / `cancel_consumes_quota`）、押したら確認してからキャンセルする。
class MyBookingsScreen extends ConsumerWidget {
  const MyBookingsScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(studentFlowProvider);
    final notifier = ref.read(studentFlowProvider.notifier);
    final bookings = state.myBookings;
    return FlowScaffold(
      title: '自分の予約',
      leading: IconButton(
        tooltip: '自分の予約を閉じる',
        icon: const Icon(Icons.close),
        onPressed: state.busy ? null : notifier.closeMyBookings,
      ),
      children: [
        if (bookings != null && bookings.isEmpty)
          const Text('まだ予約はありません。スロットを探して予約すると、ここに出ます。'),
        for (final item in bookings ?? const <MyBooking>[])
          Card(
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    formatTimeRange(item.slot.startsAt, item.slot.endsAt),
                    style: Theme.of(context).textTheme.titleMedium,
                  ),
                  Text(sportLabel(item.slot.sport)),
                  if (item.booking.lessonMenu case final menu?)
                    Text(bookingLessonMenuLabel(menu)),
                  if (item.slot.coachDisplayName case final name?)
                    Text('コーチ: $name'),
                  Text('状態: ${bookingStatusLabel(item.booking.status)}'),
                  if (notifier.canConfirm(item.booking)) ...[
                    const SizedBox(height: 8),
                    RallyButton(
                      label: '内容を確かめて確定する',
                      variant: RallyButtonVariant.text,
                      onPressed: state.busy
                          ? null
                          : () => notifier.openBooking(item.booking.bookingId),
                    ),
                  ],
                  if (notifier.canCancel(item.booking)) ...[
                    if (notifier.cancellationUsesQuota(item))
                      const Text(cancelConsumesQuotaNotice)
                    else if (item.freeCancelUntil case final until?)
                      Text(freeCancelUntilLabel(until)),
                    const SizedBox(height: 8),
                    OutlinedButton(
                      onPressed: state.busy
                          ? null
                          : () => _confirmCancel(context, ref, item),
                      child: const Text('この予約をキャンセルする'),
                    ),
                  ],
                ],
              ),
            ),
          ),
        const SizedBox(height: 8),
        OutlinedButton(
          onPressed: state.busy ? null : notifier.refreshMyBookings,
          child: const Text('一覧を更新する'),
        ),
      ],
    );
  }

  /// キャンセルしてよいかを確かめ、よければ `cancelBooking`。
  /// 今キャンセルすると今月のビデオ通話の枠を使うなら、そのことを添える。
  /// すばやい二度押しの 2 回目（画面の読み上げや Web 版のセマンティクスの要素からの押下は、開いたダイアログの下のボタンにも届く）は、
  /// もう確認が上に出ているので何もしない。2 枚目を重ねると、1 枚目でキャンセルしたあとに残った 2 枚目が
  /// 409 invalid_booking_state を返し、自分の操作のあとなのに状態が変わったと知らせてしまう（#1583）
  Future<void> _confirmCancel(
    BuildContext context,
    WidgetRef ref,
    MyBooking item,
  ) async {
    if (!(ModalRoute.of(context)?.isCurrent ?? true)) return;
    final notifier = ref.read(studentFlowProvider.notifier);
    final usesQuota = notifier.cancellationUsesQuota(item);
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        semanticLabel: '予約をキャンセルしますか？',
        title: const Text('予約をキャンセルしますか？'),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              '${formatTimeRange(item.slot.startsAt, item.slot.endsAt)} の'
              '${sportLabel(item.slot.sport)}の予約をキャンセルします。',
            ),
            if (usesQuota) ...[
              const SizedBox(height: 8),
              const Text(cancelConsumesQuotaNotice),
            ],
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => popOnce(context, false),
            child: const Text('やめる'),
          ),
          FilledButton(
            onPressed: () => popOnce(context, true),
            child: const Text('キャンセルする'),
          ),
        ],
      ),
    );
    if (confirmed ?? false) await notifier.cancelBooking(item.booking);
  }
}
