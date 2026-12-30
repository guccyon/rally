import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/state/lesson_completions.dart';
import 'package:rally_student_app/state/lesson_review.dart';
import 'package:rally_student_app/state/student_flow.dart';

import '../support/fake_student_api.dart';

/// 受けたレッスンの欄分け（`LessonCompletionsNotifier.sections()`）。ui_design（t-568）の状態の層の約束:
/// 評価済みの判定（API の isReviewed か、この端末で評価した lessonReviewProvider の isReviewed）は
/// ここの 1 か所に置き、画面は読み直さない。欄の中は API の順のまま。
/// この端末で評価したことにするだけの、試験用の評価の状態の持ち主
class _ReviewedHere extends LessonReviewNotifier {
  void mark(String lessonId) => state = state.copyWith(
    reviewedLessonIds: {...state.reviewedLessonIds, lessonId},
  );
}

void main() {
  MyLessonCompletion at(String id, Duration ago, {bool isReviewed = false}) =>
      Fixtures.lessonCompletion(
        lessonId: id,
        lessonType: LessonType.liveLesson,
        completedAgo: ago,
        isReviewed: isReviewed,
      );

  ProviderContainer containerOf(
    List<MyLessonCompletion>? completions, {
    Set<String> reviewedHere = const {},
  }) {
    final review = _ReviewedHere();
    final container = ProviderContainer(
      overrides: [
        studentFlowProvider.overrideWith(() => StudentFlowNotifier()),
        lessonCompletionsProvider.overrideWith(
          () => LessonCompletionsNotifier(
            LessonCompletionsState(completions: completions),
          ),
        ),
        lessonReviewProvider.overrideWith(() => review),
      ],
    );
    addTearDown(container.dispose);
    container.read(lessonReviewProvider); // 先に作る
    for (final id in reviewedHere) {
      review.mark(id);
    }
    return container;
  }

  List<String> ids(List<MyLessonCompletion> items) => [
    for (final item in items) item.lessonId,
  ];

  // API の順（完了の新しい順）。未評価と評価済みが混ざる
  final mixed = [
    at('a', const Duration(hours: 1)),
    at('b', const Duration(hours: 2), isReviewed: true),
    at('c', const Duration(hours: 3)),
    at('d', const Duration(hours: 4), isReviewed: true),
    at('e', const Duration(hours: 5)),
  ];

  test('未評価と評価済みに分け、どちらの欄も API の順のまま並べ替えない', () {
    final c = containerOf(mixed);

    final sections = c.read(lessonCompletionsProvider.notifier).sections();

    expect(ids(sections.unreviewed), ['a', 'c', 'e']);
    expect(ids(sections.reviewed), ['b', 'd']);
  });

  test('一覧を読んだあとにこの端末で評価したレッスンは、API が未評価のままでも評価済みの欄に入る', () {
    final c = containerOf(mixed, reviewedHere: {'c'});

    final sections = c.read(lessonCompletionsProvider.notifier).sections();

    expect(ids(sections.unreviewed), ['a', 'e']);
    // 評価済みの欄の中も API の順（b・c・d）で、c は完了した時刻の位置に入る
    expect(ids(sections.reviewed), ['b', 'c', 'd']);
  });

  test('評価を送ると（lessonReviewProvider が変わると）欄の分け方もすぐ変わる', () {
    final c = containerOf(mixed);
    final notifier = c.read(lessonCompletionsProvider.notifier);
    expect(ids(notifier.sections().unreviewed), ['a', 'c', 'e']);

    (c.read(lessonReviewProvider.notifier) as _ReviewedHere).mark('a');

    expect(ids(notifier.sections().unreviewed), ['c', 'e']);
    expect(ids(notifier.sections().reviewed), ['a', 'b', 'd']);
  });

  test('全部評価済みなら未評価の欄は空、全部未評価なら評価済みの欄は空', () {
    final allReviewed = containerOf([
      at('x', const Duration(hours: 1), isReviewed: true),
    ]).read(lessonCompletionsProvider.notifier).sections();
    expect(allReviewed.unreviewed, isEmpty);
    expect(ids(allReviewed.reviewed), ['x']);

    final noneReviewed = containerOf([at('y', const Duration(hours: 1))])
        .read(lessonCompletionsProvider.notifier)
        .sections();
    expect(ids(noneReviewed.unreviewed), ['y']);
    expect(noneReviewed.reviewed, isEmpty);
  });

  test('まだ読んでいない（null）・1 件も無いときは、どちらの欄も空', () {
    expect(
      containerOf(null)
          .read(lessonCompletionsProvider.notifier)
          .sections()
          .unreviewed,
      isEmpty,
    );
    final empty = containerOf(const [])
        .read(lessonCompletionsProvider.notifier)
        .sections();
    expect(empty.unreviewed, isEmpty);
    expect(empty.reviewed, isEmpty);
  });
}
