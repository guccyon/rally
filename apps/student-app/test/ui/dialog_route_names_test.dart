import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/app.dart';
import 'package:rally_student_app/device/local_media.dart';
import 'package:rally_student_app/screens/messages_screen.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/chat.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/state/subscription.dart';
import 'package:rally_student_app/ui/components/rally_button.dart';

import '../support/fake_local_media.dart';
import '../support/fake_student_api.dart';
import '../support/pump.dart';

/// 確かめのダイアログ・スタンプの選択を、スクリーンリーダーが読み上げる名前（route の名前）の試験（#1699）。
/// 利用者の操作（ボタンを押す）で開いてから、セマンティクスの木の namesRoute のノードの label を確かめる。
/// 英語の「Alert」「Dialog」を名乗らず、題（または日本語の既定の名前）を名乗ること。
void main() {
  final atHome = StudentFlowState(
    step: FlowStep.home,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );
  final afterSubscription = StudentFlowState(
    step: FlowStep.subscription,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );
  final subscribed = SubscriptionState(
    subscription: Fixtures.subscriptionStarted.subscription,
    entitlement: Fixtures.subscriptionStarted.entitlement,
  );
  final threadOpened = StudentFlowState(
    step: FlowStep.messages,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );
  final threadChat = ChatState(
    returnStep: FlowStep.subscription,
    threads: [Fixtures.thread],
    thread: Fixtures.thread,
    messages: Fixtures.messages,
  );

  /// セマンティクスの木（根から全部）のノード
  List<SemanticsNode> allNodes(WidgetTester tester) {
    final nodes = <SemanticsNode>[];
    void visit(SemanticsNode node) {
      nodes.add(node);
      node.visitChildren((child) {
        visit(child);
        return true;
      });
    }

    // rootPipelineOwner は描画の木を持たず semanticsOwner が null になる。
    // 描画の木（RenderView）が属する PipelineOwner から取る
    final owner = tester.binding.renderViews.first.owner;
    final semanticsOwner = owner?.semanticsOwner;
    if (semanticsOwner == null) {
      fail('semanticsOwner が無い。tester.ensureSemantics() で semantics を有効にしてから読む');
    }
    final root = semanticsOwner.rootSemanticsNode;
    if (root == null) {
      fail('セマンティクスの木の根が無い。pump のあとに読む');
    }
    visit(root);
    return nodes;
  }

  /// 前面の route の名前（namesRoute のノードの label）。開いているダイアログのものが最後に来る
  List<String> routeNames(WidgetTester tester) => [
    for (final node in allNodes(tester))
      if (node.flagsCollection.namesRoute) node.label,
  ];

  /// 読み上げの木のラベル（英語の名乗りが紛れていないかを見る）
  List<String> allLabels(WidgetTester tester) => [
    for (final node in allNodes(tester)) node.label,
  ];

  void expectNoEnglishNames(WidgetTester tester) {
    for (final label in allLabels(tester)) {
      expect(label, isNot(contains('Alert')), reason: label);
      expect(label, isNot(contains('Dialog')), reason: label);
    }
  }

  // SemanticsHandle は、各試験で try / finally で解放する。addTearDown(semantics.dispose) にはしない:
  // flutter_test は試験の本体の終わり（addTearDown より前）に、開いたままの handle を
  // 「A SemanticsHandle was active at the end of the test.」として落とす
  Future<String> jaDialogLabel() async =>
      (await GlobalMaterialLocalizations.delegate.load(
        const Locale('ja'),
      )).dialogLabel;

  testWidgets('予約のキャンセルの確かめは、route の名前が題「予約をキャンセルしますか？」で、英語の Alert を名乗らない', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    try {
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: FakeStudentApi(),
        initial: afterSubscription,
        subscription: subscribed,
      );
      await tester.binding.setSurfaceSize(const Size(800, 1600));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await tester.tap(find.byTooltip('自分の予約'));
      await tester.pumpAndSettle();
      final button = find.widgetWithText(RallyButton, 'この予約をキャンセルする');
      await tester.ensureVisible(button.first);
      await tester.tap(button.first);
      await tester.pumpAndSettle();

      expect(find.text('予約をキャンセルしますか？'), findsOneWidget);
      expect(routeNames(tester), contains('予約をキャンセルしますか？'));
      expect(routeNames(tester).last, '予約をキャンセルしますか？');
      expectNoEnglishNames(tester);
    } finally {
      semantics.dispose();
    }
  });

  testWidgets('ログアウトの確かめは、route の名前が題「ログアウトしますか？」で、英語の Alert を名乗らない', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    try {
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: FakeStudentApi(),
        initial: atHome,
      );
      await tester.tap(find.byTooltip('プロフィール'));
      await tester.pumpAndSettle();
      await tapText(tester, 'ログアウトする');

      expect(find.text('ログアウトしますか？'), findsOneWidget);
      expect(routeNames(tester).last, 'ログアウトしますか？');
      expectNoEnglishNames(tester);
    } finally {
      semantics.dispose();
    }
  });

  testWidgets('添削の依頼は、route の名前が題「動画の添削を依頼する」で、英語の Alert を名乗らない', (tester) async {
    final semantics = tester.ensureSemantics();
    try {
      await pumpScreen(
        tester,
        const MessagesScreen(),
        api: FakeStudentApi(),
        initial: threadOpened,
        chat: threadChat,
      );
      await tapText(tester, '添削を依頼する');

      expect(find.text('動画の添削を依頼する'), findsOneWidget);
      expect(routeNames(tester).last, '動画の添削を依頼する');
      expectNoEnglishNames(tester);
    } finally {
      semantics.dispose();
    }
  });

  testWidgets('スタンプの選択は、route の名前が日本語の dialogLabel（英語の Dialog でない）で、題が読み上げの木に入っている', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    try {
      await pumpScreen(
        tester,
        const MessagesScreen(),
        api: FakeStudentApi(),
        initial: threadOpened,
        chat: threadChat,
      );
      await tapText(tester, 'スタンプ');

      expect(find.text('送るスタンプを選んでください'), findsOneWidget);
      final expected = await jaDialogLabel();
      expect(expected, isNot('Dialog'));
      expect(routeNames(tester).last, expected);
      expect(
        allLabels(tester).any((l) => l.contains('送るスタンプを選んでください')),
        isTrue,
        reason: '題が読み上げの木にない',
      );
      expectNoEnglishNames(tester);
    } finally {
      semantics.dispose();
    }
  });

  testWidgets('StudentApp は locale ja で描かれ、MaterialLocalizations が日本語になる', (tester) async {
    final container = ProviderContainer(
      overrides: [
        studentApiProvider.overrideWithValue(FakeStudentApi()),
        localMediaProvider.overrideWithValue(FakeLocalMedia()),
      ],
    );
    addTearDown(container.dispose);
    await tester.pumpWidget(
      UncontrolledProviderScope(
        container: container,
        child: const StudentApp(),
      ),
    );
    await tester.pumpAndSettle();

    final context = tester.element(find.byType(Scaffold).first);
    expect(Localizations.localeOf(context).languageCode, 'ja');
    final ja = await GlobalMaterialLocalizations.delegate.load(
      const Locale('ja'),
    );
    final actual = MaterialLocalizations.of(context);
    expect(actual.dialogLabel, ja.dialogLabel);
    expect(actual.alertDialogLabel, ja.alertDialogLabel);
    expect(actual.alertDialogLabel, isNot('Alert'));
  });
}
