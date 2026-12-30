import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/lesson_completions.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/ui/components/empty_state.dart';
import 'package:rally_student_app/ui/components/rally_card.dart';
import 'package:rally_student_app/ui/components/rally_choice_chips.dart';
import 'package:rally_student_app/ui/labels.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

/// 受けたレッスンのコーチ絞り込み（tk-106・#1889）の画面。ui_design（t-575）の決め:
/// 見出しの下・2 欄の上に、group「コーチ」の RallyChoiceChips（「すべて」＋コーチごと。コーチは API の並びのまま、同じコーチは 1 つ）。
/// 選ぶと手元の一覧を即座に絞って 2 欄に分け（API は呼び直さない）、コーチが 1 人なら出さず、7 人以上でも折り返してすべて並べる。
/// 確かめるのはウィジェットの描画・押下・状態まで。実機の見た目（360px の折り返し・長い名前・色）は確かめていない。
void main() {
  final home = StudentFlowState(
    step: FlowStep.home,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );

  const unreviewedHeading = 'まだ評価していないレッスン';
  const reviewedHeading = '評価したレッスン';
  const unreviewedEmpty = '今、評価していないレッスンはありません。';
  const reviewedEmpty = '評価を済ませると、ここに出ます。';
  const all = 'すべて';

  MyLessonCompletion at(
    String id,
    int hoursAgo,
    String coachId,
    String? coachName, {
    bool isReviewed = false,
  }) => MyLessonCompletion(
    lessonId: id,
    coachId: coachId,
    coachDisplayName: coachName,
    lessonType: LessonType.liveLesson,
    completedAt: Fixtures.now.subtract(Duration(hours: hoursAgo)),
    isReviewed: isReviewed,
  );

  // API の順（新しい順）。コーチは 佐藤（s）・鈴木（k）・名前なし（n）の 3 人が混ざる
  final three = [
    at('a', 1, 's', '佐藤'),
    at('b', 2, 'k', '鈴木', isReviewed: true),
    at('c', 3, 'n', null),
    at('d', 4, 's', '佐藤', isReviewed: true),
    at('e', 5, 'k', '鈴木'),
    at('f', 6, 's', '佐藤'),
  ];

  Future<ProviderContainer> open(
    WidgetTester tester,
    FakeStudentApi api,
  ) async {
    tester.view.physicalSize = const Size(800, 3200);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: home,
    );
    final button = find.text('受けたレッスン');
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();
    return container;
  }

  double topOf(WidgetTester tester, Finder f) => tester.getTopLeft(f).dy;

  Finder chips() => find.byType(RallyChoiceChips<String?>);

  /// 絞りの chip（一覧の行の同じ文言と区別するため chip の中だけを探す）
  Finder chip(String label) =>
      find.descendant(of: chips(), matching: find.text(label));

  Future<void> choose(WidgetTester tester, String label) async {
    await tester.tap(chip(label));
    await tester.pumpAndSettle();
  }

  List<String> chipLabels(WidgetTester tester) => [
    for (final e
        in find.descendant(of: chips(), matching: find.byType(Text)).evaluate())
      (e.widget as Text).data ?? '',
  ]..remove('コーチ');

  Finder row(List<MyLessonCompletion> list, String id) {
    final c = list.firstWhere((c) => c.lessonId == id);
    return find.ancestor(
      of: find.text(formatDateTime(c.completedAt)),
      matching: find.byType(RallyCard),
    );
  }

  /// 画面に出ている行の lessonId を上から順に
  List<String> shown(WidgetTester tester, List<MyLessonCompletion> list) {
    final found = <(double, String)>[];
    for (final c in list) {
      final f = row(list, c.lessonId);
      if (f.evaluate().isNotEmpty) {
        found.add((topOf(tester, f), c.lessonId));
      }
    }
    found.sort((a, b) => a.$1.compareTo(b.$1));
    return [for (final (_, id) in found) id];
  }

  /// 選択中かは chip の semantics（label「◯◯、選択中」）で見る。ensureSemantics は try / finally で解放する
  Future<void> expectSelected(WidgetTester tester, String label) async {
    final handle = tester.ensureSemantics();
    try {
      expect(find.bySemanticsLabel('$label、選択中'), findsOneWidget);
    } finally {
      handle.dispose();
    }
  }

  testWidgets('「すべて」のとき: 先頭に「すべて」、続いてコーチを API の並びのまま 1 人 1 つで出し、2 欄は今と同じ・同じ順', (
    tester,
  ) async {
    await open(tester, FakeStudentApi(lessonCompletions: three));

    expect(chips(), findsOneWidget);
    expect(find.text('コーチ'), findsOneWidget); // group のラベル
    expect(chipLabels(tester), [all, '佐藤 コーチ', '鈴木 コーチ', '担当コーチ']);
    await expectSelected(tester, all);
    // 絞りは見出し（受けたレッスン）の下・上の欄の見出しの上
    expect(
      topOf(tester, chips()),
      lessThan(topOf(tester, find.text(unreviewedHeading))),
    );
    final h2 = topOf(tester, find.text(reviewedHeading));
    expect(shown(tester, three), ['a', 'c', 'e', 'f', 'b', 'd']);
    for (final id in ['a', 'c', 'e', 'f']) {
      expect(topOf(tester, row(three, id)), lessThan(h2));
    }
    for (final id in ['b', 'd']) {
      expect(topOf(tester, row(three, id)), greaterThan(h2));
    }
  });

  testWidgets('コーチを選ぶと、そのコーチのレッスンだけが 2 欄に分かれて出て、欄の中は API の順のまま。API は呼び直さない', (
    tester,
  ) async {
    final api = FakeStudentApi(lessonCompletions: three);
    final container = await open(tester, api);
    api.calls.clear();

    await choose(tester, '佐藤 コーチ');

    expect(shown(tester, three), ['a', 'f', 'd']);
    final h2 = topOf(tester, find.text(reviewedHeading));
    expect(topOf(tester, row(three, 'a')), lessThan(h2));
    expect(topOf(tester, row(three, 'f')), lessThan(h2));
    expect(topOf(tester, row(three, 'd')), greaterThan(h2));
    expect(find.text('評価する'), findsNWidgets(2));
    expect(find.text('評価済み'), findsOneWidget);
    expect(api.calls, isEmpty);
    expect(container.read(lessonCompletionsProvider).coachId, 's');
    await expectSelected(tester, '佐藤 コーチ');

    await choose(tester, '鈴木 コーチ');
    expect(shown(tester, three), ['e', 'b']);
    await expectSelected(tester, '鈴木 コーチ');
    expect(api.calls, isEmpty);
  });

  testWidgets('コーチの名前が無いレッスンは「担当コーチ」の chip で絞れる', (tester) async {
    await open(tester, FakeStudentApi(lessonCompletions: three));

    await choose(tester, '担当コーチ');

    expect(shown(tester, three), ['c']);
    expect(find.text('評価する'), findsOneWidget);
    // 下の欄は 0 件（コーチ名の絞りの空の文言ではなく、下の欄の空の表示）
    expect(find.text(reviewedEmpty), findsOneWidget);
  });

  testWidgets('名前の無いコーチが 2 人以上いるときは「担当コーチ 1」「担当コーチ 2」と番号で見分ける', (tester) async {
    final list = [
      at('a', 1, 'n1', null),
      at('b', 2, 'n2', null),
      at('c', 3, 'n1', null),
      at('d', 4, 's', '佐藤'),
    ];
    await open(tester, FakeStudentApi(lessonCompletions: list));

    expect(chipLabels(tester), [all, '担当コーチ 1', '担当コーチ 2', '佐藤 コーチ']);

    await choose(tester, '担当コーチ 2');
    expect(shown(tester, list), ['b']);
    await choose(tester, '担当コーチ 1');
    expect(shown(tester, list), ['a', 'c']);
  });

  testWidgets('絞った結果の上の欄が 0 件なら絞りの空の文言を出し、「すべて」に戻すと元の 2 欄に戻る', (tester) async {
    final list = [
      at('a', 1, 's', '佐藤', isReviewed: true),
      at('b', 2, 'k', '鈴木'),
      at('c', 3, 's', '佐藤', isReviewed: true),
    ];
    await open(tester, FakeStudentApi(lessonCompletions: list));
    // すべてなら上の欄に b があり、空の文言は出ない
    expect(find.text(unreviewedEmpty), findsNothing);

    await choose(tester, '佐藤 コーチ');

    const filteredEmpty = '佐藤 コーチのレッスンは、すべて評価済みです。下の「評価したレッスン」で振り返れます。';
    expect(find.text(filteredEmpty), findsOneWidget);
    expect(find.text(unreviewedEmpty), findsNothing);
    expect(find.byType(EmptyState), findsOneWidget);
    expect(shown(tester, list), ['a', 'c']);
    expect(find.text('評価する'), findsNothing);
    // 空の文言は 2 つの見出しのあいだ
    final empty = topOf(tester, find.text(filteredEmpty));
    expect(empty, greaterThan(topOf(tester, find.text(unreviewedHeading))));
    expect(empty, lessThan(topOf(tester, find.text(reviewedHeading))));

    await choose(tester, all);

    expect(find.text(filteredEmpty), findsNothing);
    expect(find.byType(EmptyState), findsNothing);
    expect(shown(tester, list), ['b', 'a', 'c']);
    expect(find.text('評価する'), findsOneWidget);
  });

  testWidgets('「すべて」でも上の欄が 0 件なら、絞りの文言ではなく今の「今、評価していないレッスンはありません。」のまま', (
    tester,
  ) async {
    final list = [
      at('a', 1, 's', '佐藤', isReviewed: true),
      at('b', 2, 'k', '鈴木', isReviewed: true),
    ];
    await open(tester, FakeStudentApi(lessonCompletions: list));

    expect(find.text(unreviewedEmpty), findsOneWidget);
    expect(find.textContaining('すべて評価済みです'), findsNothing);
  });

  testWidgets('絞った結果の下の欄が 0 件なら「評価を済ませると、ここに出ます。」を出し、「すべて」に戻すと消える', (
    tester,
  ) async {
    final list = [
      at('a', 1, 's', '佐藤'),
      at('b', 2, 'k', '鈴木', isReviewed: true),
    ];
    await open(tester, FakeStudentApi(lessonCompletions: list));
    expect(find.text(reviewedEmpty), findsNothing);

    await choose(tester, '佐藤 コーチ');

    expect(find.text(reviewedEmpty), findsOneWidget);
    expect(shown(tester, list), ['a']);

    await choose(tester, all);

    expect(find.text(reviewedEmpty), findsNothing);
    expect(shown(tester, list), ['a', 'b']);
  });

  testWidgets('コーチが 1 人だけなら絞り込みを出さず、2 欄は今のまま（名前の無い 1 人でも同じ）', (tester) async {
    final list = [
      at('a', 1, 's', '佐藤'),
      at('b', 2, 's', '佐藤', isReviewed: true),
      at('c', 3, 's', '佐藤'),
    ];
    await open(tester, FakeStudentApi(lessonCompletions: list));

    expect(chips(), findsNothing);
    expect(find.text('コーチ'), findsNothing);
    expect(shown(tester, list), ['a', 'c', 'b']);
    expect(find.text(unreviewedHeading), findsOneWidget);
    expect(find.text(reviewedHeading), findsOneWidget);
  });

  testWidgets('コーチが名前の無い 1 人だけでも絞り込みを出さない', (tester) async {
    final unnamed = [at('x', 1, 'n', null), at('y', 2, 'n', null)];
    await open(tester, FakeStudentApi(lessonCompletions: unnamed));
    expect(chips(), findsNothing);
  });

  testWidgets('コーチが 7 人以上でも、省略も「ほかのコーチ」も作らず全員の chip を並べ、どのコーチでも絞れる', (
    tester,
  ) async {
    final names = ['佐藤', '鈴木', '高橋', '田中', '伊藤', '渡辺', '山本', '中村'];
    final list = [
      for (final (i, name) in names.indexed) at('l$i', i + 1, 'c$i', name),
    ];
    await open(tester, FakeStudentApi(lessonCompletions: list));

    expect(chipLabels(tester), [all, for (final n in names) '$n コーチ']);
    expect(find.textContaining('ほかの'), findsNothing);
    expect(find.textContaining('もっと'), findsNothing);

    await choose(tester, '中村 コーチ'); // 最後の（8 人目の）コーチ
    expect(shown(tester, list), ['l7']);
  });

  testWidgets('受けたレッスンが 0 件のときは絞りを出さない', (tester) async {
    await open(tester, FakeStudentApi(lessonCompletions: const []));
    expect(chips(), findsNothing);
    expect(
      find.text('まだ受けたレッスンはありません。レッスンの完了を記録すると、ここで振り返れます。'),
      findsOneWidget,
    );
  });

  testWidgets('読み込めなかったときは絞りを出さない', (tester) async {
    final failing = FakeStudentApi(
      lessonCompletions: three,
      failures: {
        'listMyLessonCompletions': const StudentApiException(statusCode: 500),
      },
    );
    await open(tester, failing);
    expect(find.text('受けたレッスンを読み込めませんでした。'), findsOneWidget);
    expect(chips(), findsNothing);
  });

  testWidgets('読み込みの間は絞りを出さない', (tester) async {
    final gate = Completer<void>();
    final api = FakeStudentApi(lessonCompletions: three)
      ..lessonCompletionsGate = gate;
    tester.view.physicalSize = const Size(800, 3200);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: home,
    );
    await tester.tap(find.text('受けたレッスン'));
    await tester.pump();

    expect(find.text('受けたレッスンを読み込んでいます…'), findsOneWidget);
    expect(chips(), findsNothing);

    gate.complete();
    await tester.pumpAndSettle();
    expect(chips(), findsOneWidget);
  });

  testWidgets('この端末で評価した直後も、絞ったまま評価済みの欄に移り、絞りは残る（評価の画面から戻ったとき）', (
    tester,
  ) async {
    final api = FakeStudentApi(lessonCompletions: three);
    final container = await open(tester, api);
    await choose(tester, '佐藤 コーチ');
    expect(shown(tester, three), ['a', 'f', 'd']);

    await tester.tap(
      find.descendant(of: row(three, 'f'), matching: find.text('評価する')),
    );
    await tester.pumpAndSettle();
    await tapText(tester, ratingChoiceLabel(4));
    await tester.enterText(find.byType(TextField), 'よかった');
    await tester.pump();
    await tapText(tester, '評価を送る');
    expect(find.text('評価を送りました'), findsOneWidget);

    // API は未評価のまま返す（この端末の評価の記録だけで欄が動く）
    await tester.tap(find.byTooltip('受けたレッスンに戻る'));
    await tester.pumpAndSettle();

    expect(
      container.read(studentFlowProvider).step,
      FlowStep.lessonCompletions,
    );
    expect(container.read(lessonCompletionsProvider).coachId, 's');
    await expectSelected(tester, '佐藤 コーチ');
    // 佐藤のレッスンだけのまま、f は評価済みの欄（見出しより下）へ。下の欄の中は API の順（d は f より新しい）
    expect(shown(tester, three), ['a', 'd', 'f']);
    final h2 = topOf(tester, find.text(reviewedHeading));
    expect(topOf(tester, row(three, 'a')), lessThan(h2));
    expect(topOf(tester, row(three, 'f')), greaterThan(h2));
    expect(topOf(tester, row(three, 'd')), greaterThan(h2));
    expect(
      find.descendant(of: row(three, 'f'), matching: find.text('評価済み')),
      findsOneWidget,
    );
    expect(
      find.descendant(of: row(three, 'f'), matching: find.text('評価する')),
      findsNothing,
    );
    expect(find.text('評価する'), findsOneWidget);
  });

  testWidgets('画面を入り直す（ホームに戻って開き直す）と絞りは「すべて」に戻る', (tester) async {
    final api = FakeStudentApi(lessonCompletions: three);
    final container = await open(tester, api);
    await choose(tester, '鈴木 コーチ');
    expect(shown(tester, three), ['e', 'b']);

    await tester.tap(find.byTooltip('ホーム'));
    await tester.pumpAndSettle();
    expect(container.read(studentFlowProvider).step, FlowStep.home);
    final button = find.text('受けたレッスン');
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();

    expect(container.read(lessonCompletionsProvider).coachId, isNull);
    await expectSelected(tester, all);
    expect(shown(tester, three), ['a', 'c', 'e', 'f', 'b', 'd']);
  });

  testWidgets('守る: ホームの入口は絞りとは別に受けたレッスンの一覧を読んで出し、入口の画面では絞りを出さない', (
    tester,
  ) async {
    final api = FakeStudentApi(lessonCompletions: three);
    tester.view.physicalSize = const Size(800, 3200);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: home,
    );

    await container.read(lessonCompletionsProvider.notifier).loadForHome();
    await tester.pumpAndSettle();

    expect(container.read(lessonCompletionsProvider).completions, hasLength(6));
    expect(container.read(lessonCompletionsProvider).coachId, isNull);
    expect(chips(), findsNothing); // ホームには絞りは出ない
  });
}
