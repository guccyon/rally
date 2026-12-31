import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/models.dart';
import '../state/notifications.dart';
import '../state/student_flow.dart';
import '../ui/components/list_row.dart';
import '../ui/flow_scaffold.dart';
import '../ui/labels.dart';
import '../ui/theme/rally_tokens.dart';

/// お知らせ（`listMyNotifications`。作った時刻の新しい順）。開いたらすべて既読にし（`markMyNotificationsRead`）、
/// 開いたときに未読だったものは「新着のお知らせ」の欄に分け、「未読」のしるしを付ける（読んだものは「これまでのお知らせ」の欄で見返せる）。行を押すと、種類に応じて自分の予約・自分の動画・チャットを開き、
/// レッスンのリマインドは結び付く予約の画面（入室前チェックへ進める入口）を開く
/// （本部からのお知らせと、このアプリの版が知らない種類の行は押せない）
class NotificationsScreen extends ConsumerWidget {
  const NotificationsScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final busy = ref.watch(studentFlowProvider.select((s) => s.busy));
    final state = ref.watch(notificationsProvider);
    final notifier = ref.read(notificationsProvider.notifier);
    final notifications = state.notifications;
    // 開いたときに未読だったもの（新着）と、それ以外。欄の中はサーバーの並び（新しい順）のまま
    final newOnes = [
      for (final n in notifications ?? const <ApiNotification>[])
        if (state.newIds.contains(n.notificationId)) n,
    ];
    final pastOnes = [
      for (final n in notifications ?? const <ApiNotification>[])
        if (!state.newIds.contains(n.notificationId)) n,
    ];
    return FlowScaffold(
      title: 'お知らせ',
      leading: IconButton(
        tooltip: 'お知らせを閉じる',
        icon: const Icon(Icons.close),
        onPressed: busy ? null : notifier.close,
      ),
      children: [
        if (state.failed) ...[
          Card(
            color: Theme.of(context).colorScheme.errorContainer,
            child: const Padding(
              padding: EdgeInsets.all(12),
              child: Text('お知らせを読み込めませんでした。'),
            ),
          ),
          Align(
            alignment: Alignment.centerLeft,
            child: TextButton(
              onPressed: busy ? null : notifier.refresh,
              child: const Text('もう一度読み込む'),
            ),
          ),
        ] else if (notifications == null)
          const Text('お知らせを読み込んでいます…')
        else if (notifications.isEmpty)
          const Text('まだお知らせはありません。予約の確定・添削の返却・コーチからのメッセージがここに届きます。')
        else ...[
          if (newOnes.isNotEmpty) const _SectionTitle('新着のお知らせ'),
          for (final notification in newOnes)
            _row(notifier, busy, notification, unread: true),
          if (newOnes.isNotEmpty && pastOnes.isNotEmpty)
            const SizedBox(height: RallySpacing.lg),
          if (newOnes.isNotEmpty && pastOnes.isNotEmpty)
            const _SectionTitle('これまでのお知らせ'),
          for (final notification in pastOnes)
            _row(notifier, busy, notification, unread: false),
        ],
      ],
    );
  }

  Widget _row(
    NotificationsNotifier notifier,
    bool busy,
    ApiNotification notification, {
    required bool unread,
  }) {
    final canOpen = notifier.canOpen(notification);
    return ListRow(
      key: ValueKey('notification-${notification.notificationId}'),
      leading: Icon(_iconOf(notification.kind)),
      title: notification.body,
      subtitle: formatDateTime(notification.createdAt),
      unread: unread,
      // 開ける行は、busy 中も chevron を残す（onTap が null だと ListRow は chevron を出さない）
      trailing: canOpen ? const Icon(Icons.chevron_right_rounded) : null,
      onTap: busy || !canOpen ? null : () => notifier.select(notification),
    );
  }

  static IconData _iconOf(NotificationKind? kind) => switch (kind) {
    NotificationKind.bookingConfirmed => Icons.event_available_outlined,
    NotificationKind.bookingCancelledByHeadquarters =>
      Icons.event_busy_outlined,
    NotificationKind.videoReviewReturned => Icons.rate_review_outlined,
    NotificationKind.messageReceived => Icons.chat_bubble_outline,
    NotificationKind.announcement => Icons.campaign_outlined,
    NotificationKind.lessonReminder => Icons.alarm_outlined,
    NotificationKind.firstLessonFollowup => Icons.waving_hand_outlined,
    null => Icons.notifications_outlined,
  };
}

/// 欄の見出し（予約の欄の見出しと同じ title の段）
class _SectionTitle extends StatelessWidget {
  const _SectionTitle(this.text);

  final String text;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: RallySpacing.sm),
    child: Text(text, style: Theme.of(context).textTheme.titleMedium),
  );
}
