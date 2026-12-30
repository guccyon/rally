import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/state/lesson_completions.dart';
import 'package:rally_student_app/state/lesson_review.dart';
import 'package:rally_student_app/state/student_flow.dart';

import '../support/fake_student_api.dart';

/// 受けたレッスンのコーチ絞り込み（tk-106・#1889）の状態の層の約束（ui_design の申し送り）:
/// 絞りは `LessonCompletionsState.coachId`（null が「すべて」）で持ち、`sections()` が絞った後の一覧を
/// 2 欄に分ける（判定は 1 か所）。選ぶ操作は `LessonCompletionsNotifier.selectCoach(coachId)` で、API は呼ばない。
/// 開き直す（`open()`）と「すべて」に戻り、評価の画面から戻る（`backFromReview()`）・読み直し（`refresh()`）は絞りを残す。
class _ReviewedHere extends LessonReviewNotifier {
  void mark(String lessonId) => state = state.copyWith(
    reviewedLessonIds: {...state.reviewedLessonIds, lessonId},
  );
}

void main() {
  MyLessonCompletion at(
    String id,
    int hoursAgo,
    String coachId, {
    String? coachName = '名前',
    bool isReviewed = false,
  }) => MyLessonCompletion(
    lessonId: id,
    coachId: coachId,
    coachDisplayName: coachName,
    lessonType: LessonType.liveLesson,
    completedAt: Fixtures.now.subtract(Duration(hours: hoursAgo)),
    isReviewed: isReviewed,
  );

  // API の順（完了の新しい順）。コーチ s（佐藤）・k（鈴木）が混ざり、未評価と評価済みも混ざる
  final mixed = [
    at('a', 1, 's'),
    at('b', 2, 'k', isReviewed: true),
    at('c', 3, 's', isReviewed: true),
    at('d', 4, 'k'),
    at('e', 5, 's'),
    at('f', 6, 's', isReviewed: true),
    at('g', 7, 'k'),
  ];

  List<String> ids(List<MyLessonCompletion> items) => [
    for (final item in items) item.lessonId,
  ];

  ProviderContainer containerOf(
    List<MyLessonCompletion>? completions, {
    String? coachId,
    FakeStudentApi? api,
    Set<String> reviewedHere = const {},
  }) {
    final review = _ReviewedHere();
    final container = ProviderContainer(
      overrides: [
        if (api != null) studentApiProvider.overrideWithValue(api),
        studentFlowProvider.overrideWith(() => StudentFlowNotifier()),
        lessonCompletionsProvider.overrideWith(
          () => LessonCompletionsNotifier(
            LessonCompletionsState(completions: completions, coachId: coachId),
          ),
        ),
        lessonReviewProvider.overrideWith(() => review),
      ],
    );
    addTearDown(container.dispose);
    container.read(lessonReviewProvider);
    for (final id in reviewedHere) {
      review.mark(id);
    }
    return container;
  }

  test('絞りが無い（すべて）なら、今と同じ 2 欄・同じ順', () {
    final c = containerOf(mixed);

    expect(c.read(lessonCompletionsProvider).coachId, isNull);
    final sections = c.read(lessonCompletionsProvider.notifier).sections();

    expect(ids(sections.unreviewed), ['a', 'd', 'e', 'g']);
    expect(ids(sections.reviewed), ['b', 'c', 'f']);
  });

  test('コーチを選ぶと、そのコーチのレッスンだけが 2 欄に分かれ、欄の中は API の順のまま', () {
    final c = containerOf(mixed);
    final notifier = c.read(lessonCompletionsProvider.notifier);

    notifier.selectCoach('s');

    expect(c.read(lessonCompletionsProvider).coachId, 's');
    var sections = notifier.sections();
    expect(ids(sections.unreviewed), ['a', 'e']);
    expect(ids(sections.reviewed), ['c', 'f']);

    notifier.selectCoach('k');
    sections = notifier.sections();
    expect(ids(sections.unreviewed), ['d', 'g']);
    expect(ids(sections.reviewed), ['b']);
  });

  test('絞りを選んでも一覧（completions）は変えず、API を呼び直さない', () {
    final api = FakeStudentApi(lessonCompletions: mixed);
    final c = containerOf(mixed, api: api);

    c.read(lessonCompletionsProvider.notifier).selectCoach('s');

    expect(ids(c.read(lessonCompletionsProvider).completions!), [
      for (final m in mixed) m.lessonId,
    ]);
    expect(api.calls, isEmpty);
  });

  test('「すべて」（null）を選ぶと絞りが外れ、元の 2 欄に戻る', () {
    final c = containerOf(mixed, coachId: 's');
    final notifier = c.read(lessonCompletionsProvider.notifier);
    expect(ids(notifier.sections().unreviewed), ['a', 'e']);

    notifier.selectCoach(null);

    expect(c.read(lessonCompletionsProvider).coachId, isNull);
    expect(ids(notifier.sections().unreviewed), ['a', 'd', 'e', 'g']);
    expect(ids(notifier.sections().reviewed), ['b', 'c', 'f']);
  });

  test('絞った結果の上の欄だけが 0 件なら、上の欄は空で下の欄は残る', () {
    final list = [
      at('x', 1, 's', isReviewed: true),
      at('y', 2, 's', isReviewed: true),
      at('z', 3, 'k'),
    ];
    final c = containerOf(list, coachId: 's');

    final sections = c.read(lessonCompletionsProvider.notifier).sections();

    expect(sections.unreviewed, isEmpty);
    expect(ids(sections.reviewed), ['x', 'y']);
  });

  test('絞ったままこの端末で評価すると、そのレッスンは絞りの中で評価済みの欄に移る（API は未評価のまま）', () {
    final c = containerOf(mixed, coachId: 's');
    final notifier = c.read(lessonCompletionsProvider.notifier);
    expect(ids(notifier.sections().unreviewed), ['a', 'e']);

    (c.read(lessonReviewProvider.notifier) as _ReviewedHere).mark('a');

    // a は評価済みの欄へ。欄の中は API の順（a は c より新しい）
    expect(ids(notifier.sections().unreviewed), ['e']);
    expect(ids(notifier.sections().reviewed), ['a', 'c', 'f']);
  });

  test('絞ったコーチのレッスンが（評価済みの印があっても）他のコーチの欄を巻き込まない', () {
    // 他のコーチ k の d を評価しても、s で絞った欄には何も増えない
    final c = containerOf(mixed, coachId: 's', reviewedHere: {'d'});

    final sections = c.read(lessonCompletionsProvider.notifier).sections();

    expect(ids(sections.unreviewed), ['a', 'e']);
    expect(ids(sections.reviewed), ['c', 'f']);
  });

  test('まだ読んでいない（null）・1 件も無いときに絞りが残っていても、どちらの欄も空', () {
    final loading = containerOf(
      null,
      coachId: 's',
    ).read(lessonCompletionsProvider.notifier).sections();
    expect(loading.unreviewed, isEmpty);
    expect(loading.reviewed, isEmpty);
    final empty = containerOf(
      const [],
      coachId: 's',
    ).read(lessonCompletionsProvider.notifier).sections();
    expect(empty.unreviewed, isEmpty);
    expect(empty.reviewed, isEmpty);
  });

  test('開き直す（open）と絞りは「すべて」に戻り、一覧は API から読み直す', () async {
    final api = FakeStudentApi(lessonCompletions: mixed);
    final c = containerOf(mixed, coachId: 's', api: api);
    final notifier = c.read(lessonCompletionsProvider.notifier);

    await notifier.open();

    expect(c.read(lessonCompletionsProvider).coachId, isNull);
    expect(api.calls, ['listMyLessonCompletions']);
    expect(ids(notifier.sections().unreviewed), ['a', 'd', 'e', 'g']);
  });

  test('評価の画面へ進んで戻っても（review → backFromReview）絞りは残る', () async {
    final api = FakeStudentApi(lessonCompletions: mixed);
    final c = containerOf(mixed, coachId: 's', api: api);
    final notifier = c.read(lessonCompletionsProvider.notifier);

    notifier.review(mixed.first);
    expect(c.read(lessonCompletionsProvider).coachId, 's');

    await notifier.backFromReview();

    expect(c.read(lessonCompletionsProvider).coachId, 's');
    expect(api.calls, ['listMyLessonCompletions']);
    expect(ids(notifier.sections().unreviewed), ['a', 'e']);
  });

  test('一覧の読み直し（refresh）でも絞りは残る', () async {
    final api = FakeStudentApi(lessonCompletions: mixed);
    final c = containerOf(mixed, coachId: 'k', api: api);
    final notifier = c.read(lessonCompletionsProvider.notifier);

    await notifier.refresh();

    expect(c.read(lessonCompletionsProvider).coachId, 'k');
    expect(ids(notifier.sections().unreviewed), ['d', 'g']);
  });

  group('守る: ホームの入口（loadForHome。student-books-after-first-lesson）', () {
    test('絞りに関わらず受けたレッスンの全件を読み、入口の出し方（1 件でもあれば出す）の元になる', () async {
      final api = FakeStudentApi(lessonCompletions: mixed);
      final c = containerOf(null, api: api);

      await c.read(lessonCompletionsProvider.notifier).loadForHome();

      final state = c.read(lessonCompletionsProvider);
      expect(ids(state.completions!), [for (final m in mixed) m.lessonId]);
      expect(state.coachId, isNull);
      expect(api.calls, ['listMyLessonCompletions']);
    });

    test('読めなければ completions は null のまま（入口を出さないだけ）で、絞りも無い', () async {
      final api = FakeStudentApi(
        failures: {
          'listMyLessonCompletions': const StudentApiException(statusCode: 500),
        },
      );
      final c = containerOf(null, api: api);

      await c.read(lessonCompletionsProvider.notifier).loadForHome();

      final state = c.read(lessonCompletionsProvider);
      expect(state.completions, isNull);
      expect(state.failed, isFalse);
      expect(state.coachId, isNull);
    });
  });
}
