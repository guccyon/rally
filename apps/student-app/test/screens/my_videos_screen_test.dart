import 'package:flutter/painting.dart' show Size;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/state/subscription.dart';
import 'package:rally_student_app/ui/components/empty_state.dart';
import 'package:rally_student_app/ui/components/rally_button.dart';
import 'package:rally_student_app/ui/components/rally_card.dart';
import 'package:rally_student_app/ui/components/status_tag.dart';
import 'package:rally_student_app/ui/labels.dart';
import 'package:rally_student_app/ui/theme/rally_tokens.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

void main() {
  final afterSubscription = StudentFlowState(
    step: FlowStep.subscription,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );
  final subscribed = SubscriptionState(
    subscription: Fixtures.subscriptionStarted.subscription,
    entitlement: Fixtures.subscriptionStarted.entitlement,
  );

  const openReviewLabel = '添削結果を見る';
  const returnedHeading = '添削が返ってきた動画';
  const waitingHeading = '添削を待っている動画';
  const returnedEmpty = '添削が返ると、ここに出ます。';
  const waitingEmpty = '今、添削を待っている動画はありません。';
  const bothEmpty = 'まだ動画を送っていません。動画を送ると、担当コーチが添削して、ここに返します。';

  MyVideo videoOf(String videoId) =>
      Fixtures.myVideos.firstWhere((v) => v.videoId == videoId);

  /// 一覧の 1 件（送った日時の行で探す）
  Finder cardOf(MyVideo item) =>
      find.widgetWithText(RallyCard, '${formatDateTime(item.submittedAt)} に送信');

  /// カードの中の状態の札（status_tag）。字と点の色の対応を見る
  Finder tagIn(MyVideo item, String label, RallyStatus status) =>
      find.descendant(
        of: cardOf(item),
        matching: find.byWidgetPredicate(
          (w) => w is StatusTag && w.label == label && w.status == status,
        ),
      );

  /// 「添削結果を見る」（RallyButton）。カードの中で探す
  Finder openButtonIn(MyVideo item) => find.descendant(
    of: cardOf(item),
    matching: find.widgetWithText(RallyButton, openReviewLabel),
  );

  /// 画面の上から下への位置（縦）
  double topOf(WidgetTester tester, Finder f) => tester.getTopLeft(f).dy;

  /// 欄の見出しの下に並ぶカードの動画 ID を、画面の上から下の順に返す
  List<String> idsInOrder(WidgetTester tester, List<MyVideo> items) {
    final sorted = [...items]
      ..sort(
        (a, b) => topOf(tester, cardOf(a)).compareTo(topOf(tester, cardOf(b))),
      );
    return [for (final v in sorted) v.videoId];
  }

  Future<void> openVideos(WidgetTester tester) async {
    await tester.tap(find.byTooltip('自分の動画'));
    await tester.pumpAndSettle();
  }

  /// 縦に長い画面にする（ListView が下の欄まで描き、位置を比べられるように）
  void useTallScreen(WidgetTester tester) {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(800, 3000);
    addTearDown(tester.view.reset);
  }

  Future<ProviderContainer> pumpVideos(
    WidgetTester tester,
    FakeStudentApi api,
  ) async {
    useTallScreen(tester);
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openVideos(tester);
    return container;
  }

  Finder inCard(MyVideo item, String text) =>
      find.descendant(of: cardOf(item), matching: find.text(text));

  testWidgets(
    'アプリバーから開くと listMyVideos で読み込み、送った日時・スポーツ・メニュー・コーチ・状態を出し、閉じると開いた画面に戻る',
    (tester) async {
      final api = FakeStudentApi();
      useTallScreen(tester);
      final container = await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: api,
        initial: afterSubscription,
        subscription: subscribed,
      );

      await openVideos(tester);

      expect(api.calls, ['listMyVideos']);
      expect(find.text('自分の動画'), findsOneWidget);
      expect(find.byType(RallyCard), findsNWidgets(2));
      final waiting = videoOf('video-waiting');
      final returned = videoOf('video-returned');
      for (final (item, texts) in [
        (waiting, ['テニス', 'メニュー: サーブの動画添削', 'コーチ: 佐藤']),
        (returned, ['サッカー', 'コーチ: 鈴木']),
      ]) {
        expect(cardOf(item), findsOneWidget, reason: item.videoId);
        for (final text in texts) {
          expect(inCard(item, text), findsOneWidget, reason: text);
        }
      }
      // 状態は「状態: ◯◯」の文でなく、状態の札（点と字。返却済み＝success・添削待ち＝info）で出す
      expect(tagIn(waiting, '添削待ち', RallyStatus.info), findsOneWidget);
      expect(tagIn(returned, '返却済み', RallyStatus.success), findsOneWidget);
      expect(find.textContaining('状態:'), findsNothing);
      // 返却済みの欄が上、添削待ちの欄が下。送った時刻は添削待ちのほうが新しいが、返却済みを先に出す
      expect(
        topOf(tester, find.text(returnedHeading)),
        lessThan(topOf(tester, cardOf(returned))),
      );
      expect(
        topOf(tester, cardOf(returned)),
        lessThan(topOf(tester, find.text(waitingHeading))),
      );
      expect(
        topOf(tester, find.text(waitingHeading)),
        lessThan(topOf(tester, cardOf(waiting))),
      );
      // メニューを選ばずに送った動画には、メニューを出さない
      expect(
        find.descendant(
          of: cardOf(returned),
          matching: find.textContaining('メニュー:'),
        ),
        findsNothing,
      );
      // 返却済みの動画にだけ、添削結果を開くボタン
      expect(openButtonIn(waiting), findsNothing);
      expect(inCard(waiting, openReviewLabel), findsNothing);
      expect(openButtonIn(returned), findsOneWidget);
      expect(inCard(returned, openReviewLabel), findsOneWidget);
      // 自分の動画の画面からはほかの脇の画面を重ねて開かない
      expect(find.byTooltip('自分の予約'), findsNothing);
      expect(find.byTooltip('チャット'), findsNothing);
      expect(find.byTooltip('通知の設定'), findsNothing);

      await tester.tap(find.byTooltip('自分の動画を閉じる'));
      await tester.pumpAndSettle();
      expect(container.read(studentFlowProvider).step, FlowStep.subscription);
    },
  );

  testWidgets('コーチの名前がない動画は名前の行を出さず、動画がなければそう伝える', (tester) async {
    final api = FakeStudentApi(
      myVideos: [
        Fixtures.myVideo(
          videoId: 'video-no-coach',
          submittedAgo: const Duration(hours: 1),
          coachDisplayName: null,
        ),
      ],
    );
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openVideos(tester);

    expect(find.textContaining('コーチ:'), findsNothing);
    expect(find.text('テニス'), findsOneWidget);
    expect(find.text(bothEmpty), findsNothing);

    api.myVideos.clear();
    await tapText(tester, '一覧を更新する');
    expect(api.calls, ['listMyVideos', 'listMyVideos']);
    expect(find.byType(RallyCard), findsNothing);
    expect(find.text(bothEmpty), findsOneWidget);
  });

  testWidgets('読み込みに失敗したら、ほかの画面と同じ文言を出し、空の一覧とは言わない', (tester) async {
    final api = FakeStudentApi(
      failures: {'listMyVideos': Fixtures.unreachable},
    );
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openVideos(tester);

    expect(find.text('サーバーにつながりませんでした。通信状態を確かめてください。'), findsOneWidget);
    expect(find.text(bothEmpty), findsNothing);
    expect(find.text(returnedHeading), findsNothing);
    expect(find.text(waitingHeading), findsNothing);
    expect(find.byType(EmptyState), findsNothing);
    expect(find.text('自分の動画'), findsOneWidget);
  });

  testWidgets('返却済みの行から getVideoReview でその動画の添削結果を開き、完了記録には進めず、閉じると一覧に戻る', (
    tester,
  ) async {
    final returned = videoOf('video-returned');
    final api = FakeStudentApi(
      videoReviews: {returned.videoId: Fixtures.reviewReturnedWithAi},
    );
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openVideos(tester);

    final button = openButtonIn(returned);
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();

    expect(api.calls, ['listMyVideos', 'getVideoReview', 'getMyNextActions']);
    expect(api.requests.single, returned.videoId);
    final state = container.read(studentFlowProvider);
    expect(state.step, FlowStep.myVideoReview);
    // 一周シナリオの添削（state.review）は書き換えない
    expect(state.review, isNull);
    expect(find.text('添削結果'), findsOneWidget);
    expect(find.text('コーチの添削'), findsOneWidget);
    expect(find.text('テイクバックをもう少し早く'), findsOneWidget);
    expect(find.text('AI の一次フィードバック'), findsOneWidget);
    expect(find.text('動画を送りました。'), findsNothing);
    expect(find.text('完了の記録へ進む'), findsNothing);
    expect(find.byTooltip('チャット'), findsNothing);

    await tester.tap(find.byTooltip('添削結果を閉じる'));
    await tester.pumpAndSettle();
    expect(container.read(studentFlowProvider).step, FlowStep.myVideos);
    expect(cardOf(returned), findsOneWidget);

    await tester.tap(find.byTooltip('自分の動画を閉じる'));
    await tester.pumpAndSettle();
    expect(container.read(studentFlowProvider).step, FlowStep.subscription);
  });

  testWidgets('添削結果を読めなければ一覧に留まり、失敗の文言を出す', (tester) async {
    final returned = videoOf('video-returned');
    final api = FakeStudentApi()..videoReviewFailures.add(returned.videoId);
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await openVideos(tester);

    final button = openButtonIn(returned);
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();

    expect(container.read(studentFlowProvider).step, FlowStep.myVideos);
    expect(find.text('サーバーにつながりませんでした。通信状態を確かめてください。'), findsOneWidget);
    expect(cardOf(returned), findsOneWidget);
  });

  /// 送った新しい順（API の順）と返却の新しい順が食い違う 5 件。返却済みは r-old（送ったのが一番新しい・返却は一番古い）から
  MyVideo returnedAt(String id, Duration submittedAgo, Duration returnedAgo) =>
      MyVideo(
        videoId: id,
        coachId: Fixtures.coachId,
        coachDisplayName: '鈴木',
        sport: Sport.soccer,
        submittedAt: Fixtures.now.subtract(submittedAgo),
        reviewStatus: VideoReviewStatus.returned,
        returnedAt: Fixtures.now.subtract(returnedAgo),
      );
  MyVideo waitingAt(String id, Duration submittedAgo) =>
      Fixtures.myVideo(videoId: id, submittedAgo: submittedAgo);

  final mixed = [
    waitingAt('w-1h', const Duration(hours: 1)),
    returnedAt('r-2h', const Duration(hours: 2), const Duration(days: 3)),
    waitingAt('w-3h', const Duration(hours: 3)),
    returnedAt('r-1d', const Duration(days: 1), const Duration(hours: 1)),
    returnedAt('r-3d', const Duration(days: 3), const Duration(days: 2)),
  ];

  testWidgets('返却済みと添削待ちが混ざって返っても、2 つの欄に分かれ、欄の中は API の順（送った新しい順）のまま並べ替えない', (
    tester,
  ) async {
    await pumpVideos(tester, FakeStudentApi(myVideos: mixed));
    MyVideo v(String id) => mixed.firstWhere((m) => m.videoId == id);

    expect(find.byType(RallyCard), findsNWidgets(5));
    final returnedTop = tester.getTopLeft(find.text(returnedHeading)).dy;
    final waitingTop = tester.getTopLeft(find.text(waitingHeading)).dy;
    expect(returnedTop, lessThan(waitingTop));
    for (final id in ['r-2h', 'r-1d', 'r-3d']) {
      final top = topOf(tester, cardOf(v(id)));
      expect(top, greaterThan(returnedTop), reason: id);
      expect(top, lessThan(waitingTop), reason: '$id は返却済みの欄');
    }
    for (final id in ['w-1h', 'w-3h']) {
      expect(
        topOf(tester, cardOf(v(id))),
        greaterThan(waitingTop),
        reason: '$id は添削待ちの欄',
      );
    }
    // 欄の中は送った新しい順。返却の新しい順（r-1d, r-3d, r-2h）にしない
    expect(idsInOrder(tester, [v('r-2h'), v('r-1d'), v('r-3d')]), [
      'r-2h',
      'r-1d',
      'r-3d',
    ]);
    expect(idsInOrder(tester, [v('w-1h'), v('w-3h')]), ['w-1h', 'w-3h']);
    // 返却済みの 3 件それぞれに「添削結果を見る」。添削待ちには出さない
    expect(find.byType(RallyButton).evaluate().length, greaterThanOrEqualTo(4));
    for (final id in ['r-2h', 'r-1d', 'r-3d']) {
      expect(openButtonIn(v(id)), findsOneWidget, reason: id);
    }
    for (final id in ['w-1h', 'w-3h']) {
      expect(openButtonIn(v(id)), findsNothing, reason: id);
    }
    // 見出しは各 1 つ
    expect(find.text(returnedHeading), findsOneWidget);
    expect(find.text(waitingHeading), findsOneWidget);
  });

  testWidgets('「一覧を更新する」は両欄の下に 1 つだけあり、押すと読み直して、添削が返った動画を上の欄に移す', (
    tester,
  ) async {
    final api = FakeStudentApi(
      myVideos: [
        waitingAt('v-new', const Duration(hours: 1)),
        waitingAt('v-old', const Duration(hours: 5)),
      ],
    );
    await pumpVideos(tester, api);
    final newest = api.myVideos[0];

    // 返却済みが 0 件: 上の欄は空の表示で、動画は下の欄だけ
    expect(find.text(returnedEmpty), findsOneWidget);
    expect(find.text(waitingEmpty), findsNothing);
    expect(find.byType(RallyCard), findsNWidgets(2));
    expect(openButtonIn(newest), findsNothing);

    final refresh = find.widgetWithText(RallyButton, '一覧を更新する');
    expect(refresh, findsOneWidget);
    expect(
      topOf(tester, refresh),
      greaterThan(topOf(tester, cardOf(api.myVideos[1]))),
    );

    // その間に添削が返った
    api.myVideos[0] = returnedAt(
      'v-new',
      const Duration(hours: 1),
      const Duration(minutes: 5),
    );
    await tapText(tester, '一覧を更新する');

    expect(api.calls, ['listMyVideos', 'listMyVideos']);
    final moved = api.myVideos[0];
    expect(find.text(returnedEmpty), findsNothing);
    expect(
      topOf(tester, cardOf(moved)),
      lessThan(topOf(tester, find.text(waitingHeading))),
    );
    expect(openButtonIn(moved), findsOneWidget);
    expect(tagIn(moved, '返却済み', RallyStatus.success), findsOneWidget);
    expect(find.byType(RallyCard), findsNWidgets(2));
  });

  testWidgets('返却済みが 0 件なら、見出しは出したまま上の欄に空の表示（section）を出し、添削待ちは下に残す', (
    tester,
  ) async {
    await pumpVideos(
      tester,
      FakeStudentApi(myVideos: [waitingAt('w-only', const Duration(hours: 1))]),
    );

    expect(find.text(returnedHeading), findsOneWidget);
    expect(find.text(waitingHeading), findsOneWidget);
    expect(find.text(returnedEmpty), findsOneWidget);
    expect(find.text(waitingEmpty), findsNothing);
    expect(find.text(bothEmpty), findsNothing);
    final empty = tester.widget<EmptyState>(find.byType(EmptyState));
    expect(empty.variant, EmptyStateVariant.section);
    expect(empty.actionLabel, isNull);
    expect(find.text(openReviewLabel), findsNothing);
    expect(find.byType(RallyCard), findsOneWidget);
    // 空の表示は上の見出しと下の見出しのあいだ
    final emptyTop = topOf(tester, find.byType(EmptyState));
    expect(emptyTop, greaterThan(topOf(tester, find.text(returnedHeading))));
    expect(emptyTop, lessThan(topOf(tester, find.text(waitingHeading))));
  });

  testWidgets('添削待ちが 0 件なら、見出しは出したまま下の欄に空の表示（section）を出し、返却済みは上に残す', (
    tester,
  ) async {
    await pumpVideos(
      tester,
      FakeStudentApi(
        myVideos: [
          returnedAt(
            'r-only',
            const Duration(days: 1),
            const Duration(hours: 2),
          ),
        ],
      ),
    );

    expect(find.text(returnedHeading), findsOneWidget);
    expect(find.text(waitingHeading), findsOneWidget);
    expect(find.text(waitingEmpty), findsOneWidget);
    expect(find.text(returnedEmpty), findsNothing);
    expect(find.text(bothEmpty), findsNothing);
    final empty = tester.widget<EmptyState>(find.byType(EmptyState));
    expect(empty.variant, EmptyStateVariant.section);
    expect(find.text(openReviewLabel), findsOneWidget);
    expect(find.byType(RallyCard), findsOneWidget);
    expect(
      topOf(tester, find.byType(EmptyState)),
      greaterThan(topOf(tester, find.text(waitingHeading))),
    );
  });

  testWidgets('動画が 1 件もなければ、欄の見出しを出さず、画面いっぱいの空の表示（screen）を 1 つだけ出す', (
    tester,
  ) async {
    await pumpVideos(tester, FakeStudentApi(myVideos: const []));

    expect(find.text(returnedHeading), findsNothing);
    expect(find.text(waitingHeading), findsNothing);
    expect(find.text(returnedEmpty), findsNothing);
    expect(find.text(waitingEmpty), findsNothing);
    expect(find.text(bothEmpty), findsOneWidget);
    expect(find.byType(EmptyState), findsOneWidget);
    expect(
      tester.widget<EmptyState>(find.byType(EmptyState)).variant,
      EmptyStateVariant.screen,
    );
    expect(find.text(openReviewLabel), findsNothing);
  });

  testWidgets('上の欄の動画は、ホームの「返ってきた添削」の元（returnedVideos）と同じ集合で、取りこぼさない', (
    tester,
  ) async {
    final container = await pumpVideos(tester, FakeStudentApi(myVideos: mixed));
    final fromState = container
        .read(studentFlowProvider.notifier)
        .returnedVideos(limit: mixed.length)
        .map((v) => v.videoId)
        .toSet();
    expect(fromState, {'r-2h', 'r-1d', 'r-3d'});

    final waitingTop = tester.getTopLeft(find.text(waitingHeading)).dy;
    final onScreen = {
      for (final v in mixed)
        if (topOf(tester, cardOf(v)) < waitingTop) v.videoId,
    };
    expect(onScreen, fromState);
  });
}
