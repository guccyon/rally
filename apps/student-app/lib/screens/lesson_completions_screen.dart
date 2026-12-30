import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/models.dart';
import '../state/lesson_completions.dart';
import '../state/lesson_review.dart';
import '../state/student_flow.dart';
import '../ui/components/empty_state.dart';
import '../ui/components/rally_button.dart';
import '../ui/components/rally_card.dart';
import '../ui/components/rally_choice_chips.dart';
import '../ui/components/status_tag.dart';
import '../ui/flow_scaffold.dart';
import '../ui/labels.dart';
import '../ui/theme/rally_tokens.dart';

/// 受けたレッスン（`listMyLessonCompletions`）。「まだ評価していないレッスン」を上、「評価したレッスン」を下の 2 つの欄に分ける
/// （分け方と評価済みの判定は [LessonCompletionsNotifier.sections] の 1 か所。欄の中は完了した時刻の新しい順のまま）。
/// 各行は完了した日時 → 通話か動画添削か → コーチ → レッスンメニュー（あれば）→ 評価したか。
/// 上の欄の行の「評価する」でそのレッスンの評価を開き、動画添削の行の「添削結果を見る」でその動画の添削結果を開く
class LessonCompletionsScreen extends ConsumerWidget {
  const LessonCompletionsScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final busy = ref.watch(studentFlowProvider.select((s) => s.busy));
    final state = ref.watch(lessonCompletionsProvider);
    // 一覧を読んだあとにこの端末で評価したものも欄に反映するため、評価の状態も見る（判定は sections() の中）
    ref.watch(lessonReviewProvider);
    final notifier = ref.read(lessonCompletionsProvider.notifier);
    final completions = state.completions;
    final sections = notifier.sections();
    final options = notifier.coachOptions();
    final selectedLabel = [
      for (final o in options)
        if (o.coachId == state.coachId)
          coachFilterChipLabel(o.displayName, number: o.number),
    ].firstOrNull;
    return FlowScaffold(
      title: '受けたレッスン',
      children: [
        if (state.failed) ...[
          Card(
            color: Theme.of(context).colorScheme.errorContainer,
            child: const Padding(
              padding: EdgeInsets.all(12),
              child: Text('受けたレッスンを読み込めませんでした。'),
            ),
          ),
          Align(
            alignment: Alignment.centerLeft,
            child: TextButton(
              onPressed: busy ? null : notifier.refresh,
              child: const Text('もう一度読み込む'),
            ),
          ),
        ] else if (completions == null)
          const Text('受けたレッスンを読み込んでいます…')
        else if (completions.isEmpty)
          const Text('まだ受けたレッスンはありません。レッスンの完了を記録すると、ここで振り返れます。')
        else ...[
          if (options.isNotEmpty) ...[
            RallyChoiceChips<String?>(
              label: 'コーチ',
              options: [
                const RallyChipOption<String?>(null, 'すべて'),
                for (final o in options)
                  RallyChipOption<String?>(
                    o.coachId,
                    coachFilterChipLabel(o.displayName, number: o.number),
                  ),
              ],
              selected: state.coachId,
              onSelected: notifier.selectCoach,
            ),
            const SizedBox(height: RallySpacing.md),
          ],
          const _Heading('まだ評価していないレッスン'),
          const SizedBox(height: RallySpacing.sm),
          if (sections.unreviewed.isEmpty)
            EmptyState(
              message: selectedLabel == null
                  ? '今、評価していないレッスンはありません。'
                  : coachFilterAllReviewedLabel(selectedLabel),
              variant: EmptyStateVariant.section,
            ),
          for (final item in sections.unreviewed)
            _CompletionCard(
              item: item,
              reviewed: false,
              busy: busy,
              notifier: notifier,
            ),
          const SizedBox(height: RallySpacing.xl),
          const _Heading('評価したレッスン'),
          const SizedBox(height: RallySpacing.sm),
          if (sections.reviewed.isEmpty)
            const EmptyState(
              message: '評価を済ませると、ここに出ます。',
              variant: EmptyStateVariant.section,
            ),
          for (final item in sections.reviewed)
            _CompletionCard(
              item: item,
              reviewed: true,
              busy: busy,
              notifier: notifier,
            ),
        ],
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

/// 受けたレッスン 1 件のカード。[reviewed] は欄（[LessonCompletionsNotifier.sections]）が決めた値で、ここでは判定しない
class _CompletionCard extends StatelessWidget {
  const _CompletionCard({
    required this.item,
    required this.reviewed,
    required this.busy,
    required this.notifier,
  });

  final MyLessonCompletion item;
  final bool reviewed;
  final bool busy;
  final LessonCompletionsNotifier notifier;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: RallySpacing.sm),
      child: RallyCard(
        children: [
          Text(
            formatDateTime(item.completedAt),
            style: RallyTypography.title.copyWith(color: RallyColors.text),
          ),
          Text(lessonTypeLabel(item.lessonType), style: RallyTypography.small),
          Text(
            coachNameLabel(item.coachDisplayName),
            style: RallyTypography.small,
          ),
          if (item.lessonMenu case final menu?)
            Text(lessonCompletionMenuLabel(menu), style: RallyTypography.small),
          StatusTag(
            label: reviewed ? '評価済み' : 'まだ評価していません',
            status: reviewed ? RallyStatus.success : RallyStatus.info,
          ),
          if (!reviewed)
            SizedBox(
              width: double.infinity,
              child: RallyButton(
                label: '評価する',
                variant: RallyButtonVariant.secondary,
                onPressed: busy ? null : () => notifier.review(item),
              ),
            ),
          if (item.lessonType == LessonType.asyncLesson && item.videoId != null)
            SizedBox(
              width: double.infinity,
              child: RallyButton(
                label: '添削結果を見る',
                variant: RallyButtonVariant.secondary,
                onPressed: busy ? null : () => notifier.openVideoReview(item),
              ),
            ),
        ],
      ),
    );
  }
}
