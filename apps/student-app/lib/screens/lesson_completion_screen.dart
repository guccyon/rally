import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/models.dart';
import '../state/student_flow.dart';
import '../ui/flow_scaffold.dart';
import '../ui/labels.dart';

/// レッスンの完了記録（`recordLessonCompletion`）。記録する対象（通話セッションか動画の ID）は開いたときに渡された
/// [StudentFlowState.completing]（通話の終了・添削結果・ホームの「次にやること」から）
class LessonCompletionScreen extends ConsumerWidget {
  const LessonCompletionScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final state = ref.watch(studentFlowProvider);
    final notifier = ref.read(studentFlowProvider.notifier);
    final lesson = state.lesson;
    return FlowScaffold(
      title: 'レッスンの完了',
      children: [
        if (lesson == null) ...[
          Text(
            state.completing is LiveLessonCompletion
                ? '通話が終わりました。'
                : '添削が返されました。',
          ),
          const Text('レッスンを受け終えたら、完了を記録してください。'),
          const SizedBox(height: 16),
          if (state.completing case AsyncLessonCompletion(:final videoId)) ...[
            FilledButton.tonal(
              onPressed: state.busy
                  ? null
                  : () => notifier.openMyVideoReview(videoId),
              child: const Text('添削結果を見る'),
            ),
            const SizedBox(height: 16),
          ],
          FilledButton(
            onPressed: state.busy ? null : notifier.recordCompletion,
            child: const Text('完了を記録する'),
          ),
        ] else ...[
          Text(lesson.isFirstLesson ? '初回レッスンを完了しました' : 'レッスンを完了しました'),
          Text(lessonTypeLabel(lesson.lessonType)),
          Text('記録: ${formatDateTime(lesson.completedAt)}'),
          const SizedBox(height: 16),
          FilledButton(
            onPressed: state.busy ? null : notifier.goToReview,
            child: const Text('レッスンを評価する'),
          ),
          const SizedBox(height: 16),
          const Text('月額契約で、動画とチャットは送り放題、ビデオ通話は選んだプランの回数まで毎月受けられます。'),
          const SizedBox(height: 8),
          OutlinedButton(
            onPressed: state.busy ? null : notifier.goToSubscription,
            child: const Text('月額契約へ進む'),
          ),
        ],
      ],
    );
  }
}
