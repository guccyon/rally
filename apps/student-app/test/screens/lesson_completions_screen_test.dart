import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/lesson_completions.dart';
import 'package:rally_student_app/state/lesson_review.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/ui/components/empty_state.dart';
import 'package:rally_student_app/ui/components/rally_button.dart';
import 'package:rally_student_app/ui/components/rally_card.dart';
import 'package:rally_student_app/ui/components/status_tag.dart';
import 'package:rally_student_app/ui/labels.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

void main() {
  final home = StudentFlowState(
    step: FlowStep.home,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );

  /// ホームを描き、「受けたレッスン」で開く（応答を待つかは [settle]）。3 件の行が一度に描けるよう画面を縦に広げる
  Future<ProviderContainer> openLessonCompletions(
    WidgetTester tester,
    FakeStudentApi api, {
    bool settle = true,
  }) async {
    tester.view.physicalSize = const Size(800, 2400);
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
    if (settle) {
      await tester.pumpAndSettle();
    } else {
      await tester.pump();
    }
    return container;
  }

  const unreviewedHeading = 'まだ評価していないレッスン';
  const reviewedHeading = '評価したレッスン';
  const unreviewedEmpty = '今、評価していないレッスンはありません。';
  const reviewedEmpty = '評価を済ませると、ここに出ます。';
  const bothEmpty = 'まだ受けたレッスンはありません。レッスンの完了を記録すると、ここで振り返れます。';

  /// 画面の上から下への位置（縦）
  double topOf(WidgetTester tester, Finder f) => tester.getTopLeft(f).dy;

  /// 一覧の行（RallyCard）ごとの文言を、上から順に
  List<List<String>> rows(WidgetTester tester) => [
    for (final card in find.byType(RallyCard).evaluate())
      [
        for (final text
            in find
                .descendant(
                  of: find.byWidget(card.widget),
                  matching: find.byType(Text),
                )
                .evaluate())
          (text.widget as Text).data ?? '',
      ],
  ];

  /// [lessonId] の行のカード
  Finder rowOf(String lessonId) {
    final completion = Fixtures.lessonCompletions.firstWhere(
      (c) => c.lessonId == lessonId,
    );
    return find.ancestor(
      of: find.text(formatDateTime(completion.completedAt)),
      matching: find.byType(RallyCard),
    );
  }

  testWidgets(
    'ホームから開くと受けたレッスンをサーバーの並びのまま出し、行ごとに日時・通話か動画添削か・コーチ・メニュー・評価したかを出す',
    (tester) async {
      final api = FakeStudentApi();
      final container = await openLessonCompletions(tester, api);

      expect(
        container.read(studentFlowProvider).step,
        FlowStep.lessonCompletions,
      );
      expect(api.calls.last, 'listMyLessonCompletions');
      final [async, reviewed, live] = Fixtures.lessonCompletions;
      // 上の欄（まだ評価していない）が先、下の欄（評価したレッスン）が後。欄の中は API の順のまま
      expect(rows(tester), [
        [
          formatDateTime(async.completedAt),
          '非同期レッスン（動画添削）',
          '鈴木 コーチ',
          'メニュー: サーブの動画添削',
          'まだ評価していません',
          '評価する',
          '添削結果を見る',
        ],
        // コーチの名前が引けなければ「担当コーチ」、メニューがなければ出さない
        [
          formatDateTime(live.completedAt),
          '同期レッスン（ビデオ通話）',
          '担当コーチ',
          'まだ評価していません',
          '評価する',
        ],
        [
          formatDateTime(reviewed.completedAt),
          '同期レッスン（ビデオ通話）',
          '佐藤 コーチ',
          'メニュー: フォアハンドの基礎',
          '評価済み',
        ],
      ]);
      // 見出しと行の上下: 見出し 1 → 未評価 2 行 → 見出し 2 → 評価済み 1 行
      final h1 = topOf(tester, find.text(unreviewedHeading));
      final h2 = topOf(tester, find.text(reviewedHeading));
      expect(h1, lessThan(h2));
      expect(topOf(tester, rowOf('lesson-async')), greaterThan(h1));
      expect(topOf(tester, rowOf('lesson-live')), lessThan(h2));
      expect(topOf(tester, rowOf('lesson-live-reviewed')), greaterThan(h2));
      // 状態は札（StatusTag）で出し、行のボタンは RallyButton
      expect(
        find.descendant(
          of: rowOf('lesson-live-reviewed'),
          matching: find.byWidgetPredicate(
            (w) => w is StatusTag && w.label == '評価済み',
          ),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: rowOf('lesson-live'),
          matching: find.widgetWithText(RallyButton, '評価する'),
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets('読み込みの間は読み込み中の旨を出す', (tester) async {
    final gate = Completer<void>();
    final api = FakeStudentApi()..lessonCompletionsGate = gate;
    await openLessonCompletions(tester, api, settle: false);

    expect(find.text('受けたレッスンを読み込んでいます…'), findsOneWidget);
    expect(find.byType(LinearProgressIndicator), findsOneWidget);
    expect(find.text(unreviewedHeading), findsNothing);
    expect(find.text(reviewedHeading), findsNothing);
    expect(find.byType(RallyCard), findsNothing);

    gate.complete();
    await tester.pumpAndSettle();
    expect(find.text('受けたレッスンを読み込んでいます…'), findsNothing);
    expect(rows(tester), hasLength(3));
  });

  testWidgets('受けたレッスンがなければ 0 件の旨を出す', (tester) async {
    final api = FakeStudentApi(lessonCompletions: const []);
    await openLessonCompletions(tester, api);

    expect(find.text(bothEmpty), findsOneWidget);
    expect(find.byType(RallyCard), findsNothing);
    // 2 欄の見出しも、欄の空の表示も出さない
    expect(find.text(unreviewedHeading), findsNothing);
    expect(find.text(reviewedHeading), findsNothing);
    expect(find.byType(EmptyState), findsNothing);
  });

  testWidgets('読み込めなければその旨と読み直しのボタンを出し、読み直せたら一覧を出す', (tester) async {
    final failures = {
      'listMyLessonCompletions': const StudentApiException(statusCode: 500),
    };
    final api = FakeStudentApi(failures: failures);
    final container = await openLessonCompletions(tester, api);

    expect(find.text('受けたレッスンを読み込めませんでした。'), findsOneWidget);
    expect(find.text('評価する'), findsNothing);
    expect(find.text(unreviewedHeading), findsNothing);
    expect(find.text(reviewedHeading), findsNothing);
    expect(find.byType(EmptyState), findsNothing);
    // 画面の欄にだけ旨を出し、直前の操作の失敗の文言にはしない
    expect(container.read(studentFlowProvider).errorMessage, isNull);
    expect(container.read(lessonCompletionsProvider).failed, isTrue);

    failures.clear();
    await tapText(tester, 'もう一度読み込む');

    expect(find.text('受けたレッスンを読み込めませんでした。'), findsNothing);
    expect(rows(tester), hasLength(3));
  });

  testWidgets('まだ評価していない行の「評価する」でそのレッスンを評価でき、戻ると評価済みになる', (tester) async {
    final api = FakeStudentApi();
    final container = await openLessonCompletions(tester, api);
    api.calls.clear();

    await tester.tap(
      find.descendant(of: rowOf('lesson-live'), matching: find.text('評価する')),
    );
    await tester.pumpAndSettle();

    expect(
      container.read(studentFlowProvider).step,
      FlowStep.lessonCompletionReview,
    );
    expect(find.text('同期レッスン（ビデオ通話）'), findsOneWidget);
    expect(find.text('担当コーチ'), findsOneWidget);
    // 受けたレッスンから来たときは一周シナリオの月額契約へは進ませない
    expect(find.text('月額契約へ進む'), findsNothing);

    await tapText(tester, ratingChoiceLabel(5));
    await tester.enterText(find.byType(TextField), 'わかりやすかった');
    await tester.pump();
    await tapText(tester, '評価を送る');

    expect(api.calls, ['submitLessonReview']);
    expect((api.requests.last as SubmitLessonReviewRequest).toJson(), {
      'lesson_id': 'lesson-live',
      'rating': 5,
      'comment': 'わかりやすかった',
    });
    expect(find.text('評価を送りました'), findsOneWidget);

    // サーバーも評価済みを返すようになる
    api.lessonCompletions[2] = Fixtures.lessonCompletion(
      lessonId: 'lesson-live',
      lessonType: LessonType.liveLesson,
      completedAgo: const Duration(days: 3),
      coachDisplayName: null,
      isReviewed: true,
    );
    await tester.tap(find.byTooltip('受けたレッスンに戻る'));
    await tester.pumpAndSettle();

    expect(
      container.read(studentFlowProvider).step,
      FlowStep.lessonCompletions,
    );
    expect(api.calls.last, 'listMyLessonCompletions');
    expect(
      find.descendant(of: rowOf('lesson-live'), matching: find.text('評価済み')),
      findsOneWidget,
    );
    expect(
      find.descendant(of: rowOf('lesson-live'), matching: find.text('評価する')),
      findsNothing,
    );
    // 行は上の欄から下の欄に移る（評価したレッスンの見出しより下）。上の欄に残るのは動画添削の 1 行だけ
    final h2 = topOf(tester, find.text(reviewedHeading));
    expect(topOf(tester, rowOf('lesson-live')), greaterThan(h2));
    expect(topOf(tester, rowOf('lesson-async')), lessThan(h2));
    expect(find.text('評価する'), findsOneWidget);
    // 評価済みの欄の中は API の順（評価済みだった 1 日前 → 3 日前）
    expect(
      topOf(tester, rowOf('lesson-live-reviewed')),
      lessThan(topOf(tester, rowOf('lesson-live'))),
    );
  });

  /// 縦 2400 の画面に、[api] の一覧を読んだ受けたレッスンを出す（[review] はこの端末で評価した ID）
  Future<ProviderContainer> openWith(
    WidgetTester tester,
    FakeStudentApi api, {
    Set<String> reviewedHere = const {},
  }) async {
    tester.view.physicalSize = const Size(800, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: home,
      review: LessonReviewState(reviewedLessonIds: reviewedHere),
    );
    final button = find.text('受けたレッスン');
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();
    return container;
  }

  MyLessonCompletion item(
    String id,
    Duration ago, {
    bool isReviewed = false,
    LessonType type = LessonType.liveLesson,
    String? videoId,
  }) => Fixtures.lessonCompletion(
    lessonId: id,
    lessonType: type,
    completedAgo: ago,
    isReviewed: isReviewed,
    videoId: videoId,
  );

  testWidgets('未評価と評価済みが混ざって返っても、未評価の行はすべて上の欄・評価済みは下の欄に、どちらも API の順のまま出る', (
    tester,
  ) async {
    // API の順（完了の新しい順）: 未評価・評価済み・未評価・評価済み・未評価
    final list = [
      item('u1', const Duration(hours: 1)),
      item('r1', const Duration(hours: 2), isReviewed: true),
      item('u2', const Duration(hours: 3)),
      item('r2', const Duration(hours: 4), isReviewed: true),
      item('u3', const Duration(hours: 5)),
    ];
    await openWith(tester, FakeStudentApi(lessonCompletions: list));

    Finder row(String id) {
      final c = list.firstWhere((c) => c.lessonId == id);
      return find.ancestor(
        of: find.text(formatDateTime(c.completedAt)),
        matching: find.byType(RallyCard),
      );
    }

    final h2 = topOf(tester, find.text(reviewedHeading));
    final upper = ['u1', 'u2', 'u3'];
    final lower = ['r1', 'r2'];
    for (final id in upper) {
      expect(topOf(tester, row(id)), lessThan(h2), reason: '$id は上の欄');
    }
    for (final id in lower) {
      expect(topOf(tester, row(id)), greaterThan(h2), reason: '$id は下の欄');
    }
    // 欄の中は API の順（上から下へ）
    for (final group in [upper, lower]) {
      final tops = [for (final id in group) topOf(tester, row(id))];
      expect(tops, [...tops]..sort(), reason: '$group は API の順');
    }
    // 評価するボタンは未評価の 3 行だけ
    expect(find.text('評価する'), findsNWidgets(3));
    expect(find.text('評価済み'), findsNWidgets(2));
    expect(find.text(unreviewedEmpty), findsNothing);
    expect(find.text(reviewedEmpty), findsNothing);
  });

  testWidgets('一覧を読んだあとにこの端末で評価したレッスンは、API が未評価のままでも評価済みの欄に出て「評価する」が出ない', (
    tester,
  ) async {
    final api = FakeStudentApi();
    await openWith(tester, api, reviewedHere: {'lesson-live'});

    final h2 = topOf(tester, find.text(reviewedHeading));
    expect(topOf(tester, rowOf('lesson-live')), greaterThan(h2));
    expect(
      find.descendant(of: rowOf('lesson-live'), matching: find.text('評価済み')),
      findsOneWidget,
    );
    expect(
      find.descendant(of: rowOf('lesson-live'), matching: find.text('評価する')),
      findsNothing,
    );
    expect(
      find.descendant(
        of: rowOf('lesson-live'),
        matching: find.text('まだ評価していません'),
      ),
      findsNothing,
    );
    // 上の欄に残るのは動画添削の 1 行だけ
    expect(topOf(tester, rowOf('lesson-async')), lessThan(h2));
    expect(find.text('評価する'), findsOneWidget);
  });

  testWidgets('未評価が 0 件なら、上の欄を出したまま「今、評価していないレッスンはありません。」を出し、評価済みの欄は通常どおり', (
    tester,
  ) async {
    final list = [
      item('r1', const Duration(hours: 1), isReviewed: true),
      item('r2', const Duration(hours: 2), isReviewed: true),
    ];
    await openWith(tester, FakeStudentApi(lessonCompletions: list));

    expect(find.text(unreviewedHeading), findsOneWidget);
    expect(find.text(reviewedHeading), findsOneWidget);
    expect(find.text(unreviewedEmpty), findsOneWidget);
    expect(find.text(reviewedEmpty), findsNothing);
    expect(find.byType(EmptyState), findsOneWidget);
    expect(rows(tester), hasLength(2));
    expect(find.text('評価する'), findsNothing);
    // 空の表示は 2 つの見出しのあいだ
    final empty = topOf(tester, find.text(unreviewedEmpty));
    expect(empty, greaterThan(topOf(tester, find.text(unreviewedHeading))));
    expect(empty, lessThan(topOf(tester, find.text(reviewedHeading))));
  });

  testWidgets('評価済みが 0 件なら、下の欄を出したまま「評価を済ませると、ここに出ます。」を出し、未評価の行は通常どおり', (
    tester,
  ) async {
    final list = [
      item('u1', const Duration(hours: 1)),
      item('u2', const Duration(hours: 2)),
    ];
    await openWith(tester, FakeStudentApi(lessonCompletions: list));

    expect(find.text(unreviewedHeading), findsOneWidget);
    expect(find.text(reviewedHeading), findsOneWidget);
    expect(find.text(reviewedEmpty), findsOneWidget);
    expect(find.text(unreviewedEmpty), findsNothing);
    expect(find.byType(EmptyState), findsOneWidget);
    expect(rows(tester), hasLength(2));
    expect(find.text('評価する'), findsNWidgets(2));
    expect(
      topOf(tester, find.text(reviewedEmpty)),
      greaterThan(topOf(tester, find.text(reviewedHeading))),
    );
  });

  testWidgets('この端末で評価して全部が評価済みになったら、再読み込みを待たず上の欄は空の表示になる', (tester) async {
    final list = [item('u1', const Duration(hours: 1))];
    await openWith(
      tester,
      FakeStudentApi(lessonCompletions: list),
      reviewedHere: {'u1'},
    );

    expect(find.text(unreviewedEmpty), findsOneWidget);
    expect(find.text('評価する'), findsNothing);
    expect(find.text(reviewedEmpty), findsNothing);
  });

  testWidgets('「添削結果を見る」は評価済みの欄の動画添削の行にも出る', (tester) async {
    final list = [
      item(
        'r-async',
        const Duration(hours: 1),
        isReviewed: true,
        type: LessonType.asyncLesson,
        videoId: 'video-returned',
      ),
    ];
    await openWith(tester, FakeStudentApi(lessonCompletions: list));

    expect(find.text('評価する'), findsNothing);
    expect(find.widgetWithText(RallyButton, '添削結果を見る'), findsOneWidget);
  });

  testWidgets('動画添削の行の「添削結果を見る」でその動画の添削結果を開き、閉じると一覧に戻る', (tester) async {
    final api = FakeStudentApi(
      videoReviews: {'video-returned': Fixtures.reviewReturned},
    );
    final container = await openLessonCompletions(tester, api);
    api.calls.clear();
    api.requests.clear();

    await tapText(tester, '添削結果を見る');

    expect(container.read(studentFlowProvider).step, FlowStep.myVideoReview);
    // 返却済みなので、完了の記録へ進めるかを次の操作で確かめ直す
    expect(api.calls, ['getVideoReview', 'getMyNextActions']);
    expect(api.requests, ['video-returned']);
    expect(find.text('コーチの添削'), findsOneWidget);
    // サーバーの次の操作に完了の記録がない（記録済み）ので、完了の記録には進ませない
    expect(find.text('完了の記録へ進む'), findsNothing);

    await tester.tap(find.byTooltip('添削結果を閉じる'));
    await tester.pumpAndSettle();

    expect(
      container.read(studentFlowProvider).step,
      FlowStep.lessonCompletions,
    );
    expect(rows(tester), hasLength(3));
  });

  testWidgets('添削結果を読めなければ一覧に留まって失敗の文言を出す', (tester) async {
    final api = FakeStudentApi()..videoReviewFailures.add('video-returned');
    final container = await openLessonCompletions(tester, api);

    await tapText(tester, '添削結果を見る');

    expect(
      container.read(studentFlowProvider).step,
      FlowStep.lessonCompletions,
    );
    expect(container.read(studentFlowProvider).errorMessage, isNotNull);
    expect(find.text('添削結果を見る'), findsOneWidget);
  });

  testWidgets('アプリバーの「ホーム」でホームに戻る', (tester) async {
    final api = FakeStudentApi();
    final container = await openLessonCompletions(tester, api);

    await tester.tap(find.byTooltip('ホーム'));
    await tester.pumpAndSettle();

    expect(container.read(studentFlowProvider).step, FlowStep.home);
  });
}
