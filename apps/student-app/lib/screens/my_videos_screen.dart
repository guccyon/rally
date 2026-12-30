import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/models.dart';
import '../state/student_flow.dart';
import '../ui/components/empty_state.dart';
import '../ui/components/rally_button.dart';
import '../ui/components/rally_card.dart';
import '../ui/components/status_tag.dart';
import '../ui/flow_scaffold.dart';
import '../ui/labels.dart';
import '../ui/theme/rally_tokens.dart';

/// 自分が送った動画の一覧（`listMyVideos`）。「添削が返ってきた動画」を上、「添削を待っている動画」を下の 2 つの欄に分ける
/// （分け方は [StudentFlowNotifier.myVideoSections]。欄の中は送った時刻の新しい順のまま）。
/// 返却済みの動画には「添削結果を見る」を出し、押すとその動画の添削結果（`getVideoReview`）を開く。
class MyVideosScreen extends ConsumerWidget {
  const MyVideosScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(studentFlowProvider);
    final notifier = ref.read(studentFlowProvider.notifier);
    final videos = state.myVideos;
    final sections = notifier.myVideoSections();
    final noVideos = videos != null && videos.isEmpty;
    return FlowScaffold(
      title: '自分の動画',
      leading: IconButton(
        tooltip: '自分の動画を閉じる',
        icon: const Icon(Icons.close),
        onPressed: state.busy ? null : notifier.closeMyVideos,
      ),
      children: [
        if (noVideos)
          const EmptyState(message: 'まだ動画を送っていません。動画を送ると、担当コーチが添削して、ここに返します。'),
        if (videos != null && !noVideos) ...[
          _Heading('添削が返ってきた動画'),
          const SizedBox(height: RallySpacing.sm),
          if (sections.returned.isEmpty)
            const EmptyState(
              message: '添削が返ると、ここに出ます。',
              variant: EmptyStateVariant.section,
            ),
          for (final item in sections.returned)
            _VideoCard(
              item: item,
              onOpen: state.busy
                  ? null
                  : () => notifier.openMyVideoReview(item.videoId),
            ),
          const SizedBox(height: RallySpacing.xl),
          _Heading('添削を待っている動画'),
          const SizedBox(height: RallySpacing.sm),
          if (sections.waiting.isEmpty)
            const EmptyState(
              message: '今、添削を待っている動画はありません。',
              variant: EmptyStateVariant.section,
            ),
          for (final item in sections.waiting) _VideoCard(item: item),
        ],
        const SizedBox(height: RallySpacing.md),
        RallyButton(
          label: '一覧を更新する',
          variant: RallyButtonVariant.text,
          onPressed: state.busy ? null : notifier.refreshMyVideos,
        ),
      ],
    );
  }
}

class _Heading extends StatelessWidget {
  const _Heading(this.text);

  final String text;

  @override
  Widget build(BuildContext context) => Text(
    text,
    style: RallyTypography.title.copyWith(color: RallyColors.text),
  );
}

/// 動画 1 件のカード。[onOpen] があれば（返却済みのとき）「添削結果を見る」を出す
class _VideoCard extends StatelessWidget {
  const _VideoCard({required this.item, this.onOpen});

  final MyVideo item;
  final VoidCallback? onOpen;

  @override
  Widget build(BuildContext context) {
    final returned = item.reviewStatus == VideoReviewStatus.returned;
    return Padding(
      padding: const EdgeInsets.only(bottom: RallySpacing.sm),
      child: RallyCard(
        children: [
          Text(
            '${formatDateTime(item.submittedAt)} に送信',
            style: RallyTypography.title.copyWith(color: RallyColors.text),
          ),
          Text(sportLabel(item.sport), style: RallyTypography.small),
          if (item.lessonMenu case final menu?)
            Text(videoLessonMenuLabel(menu), style: RallyTypography.small),
          if (item.coachDisplayName case final name?)
            Text('コーチ: $name', style: RallyTypography.small),
          StatusTag(
            label: videoReviewStatusLabel(item.reviewStatus),
            status: returned ? RallyStatus.success : RallyStatus.info,
          ),
          if (returned)
            SizedBox(
              width: double.infinity,
              child: RallyButton(
                label: '添削結果を見る',
                variant: RallyButtonVariant.secondary,
                onPressed: onOpen,
              ),
            ),
        ],
      ),
    );
  }
}
