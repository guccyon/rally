import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/messages_screen.dart';
import 'package:rally_student_app/state/chat.dart';
import 'package:rally_student_app/state/student_flow.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

void main() {
  const otherVideoId = '67676767-6767-4767-8767-676767676767';

  Message message(
    String id, {
    required MessageSenderRole role,
    MessageKind kind = MessageKind.text,
    required String body,
    String? videoId,
    String? reviewId,
    StampId? stampId,
    required int minutes,
  }) => Message(
    messageId: id,
    threadId: Fixtures.threadId,
    senderId: role == MessageSenderRole.student
        ? Fixtures.studentId
        : Fixtures.coachId,
    senderRole: role,
    kind: kind,
    body: body,
    videoId: videoId,
    reviewId: reviewId,
    stampId: stampId,
    sentAt: Fixtures.now.add(Duration(minutes: minutes)),
  );

  /// 本文・1 回目の依頼・その返却・2 回目の依頼・知らない種類 の順のスレッド
  final reviewThread = [
    message(
      'm1',
      role: MessageSenderRole.student,
      body: 'よろしくお願いします',
      minutes: 0,
    ),
    message(
      'm2',
      role: MessageSenderRole.student,
      kind: MessageKind.videoReviewRequest,
      body: '動画の添削を依頼しました',
      videoId: Fixtures.videoId,
      minutes: 1,
    ),
    message(
      'm3',
      role: MessageSenderRole.coach,
      kind: MessageKind.videoReviewReturned,
      body: '動画の添削を返しました',
      videoId: Fixtures.videoId,
      reviewId: Fixtures.reviewReturned.reviewId,
      minutes: 2,
    ),
    message(
      'm4',
      role: MessageSenderRole.student,
      kind: MessageKind.videoReviewRequest,
      body: '動画の添削を依頼しました',
      videoId: otherVideoId,
      minutes: 3,
    ),
    message(
      'm5',
      role: MessageSenderRole.coach,
      kind: MessageKind.other,
      body: 'スタンプを送りました',
      minutes: 4,
    ),
  ];

  double topOf(WidgetTester tester, String text) =>
      tester.getTopLeft(find.text(text)).dy;

  StudentFlowState threadOpened() => StudentFlowState(
    step: FlowStep.messages,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );

  ChatState threadChat() => ChatState(
    returnStep: FlowStep.subscription,
    threads: [Fixtures.thread],
    thread: Fixtures.thread,
    messages: Fixtures.messages,
  );

  ChatState namedChat(String? name) {
    final thread = MessageThread(
      threadId: Fixtures.threadId,
      studentId: Fixtures.studentId,
      coachId: Fixtures.coachId,
      openedAt: Fixtures.now,
      lastMessage: Fixtures.messages.last,
      unreadCount: 0,
      coachDisplayName: name,
    );
    return ChatState(
      returnStep: FlowStep.subscription,
      threads: [thread],
      thread: thread,
      messages: Fixtures.messages,
    );
  }

  testWidgets('コーチの名前があるスレッドの題は「<名前> コーチとのチャット」', (tester) async {
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: FakeStudentApi(),
      initial: threadOpened(),
      chat: namedChat('佐藤'),
    );

    expect(find.text('佐藤 コーチとのチャット'), findsOneWidget);
    expect(find.text('担当コーチとのチャット'), findsNothing);
  });

  testWidgets('コーチの名前が無いスレッドの題は「担当コーチとのチャット」', (tester) async {
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: FakeStudentApi(),
      initial: threadOpened(),
      chat: namedChat(null),
    );

    expect(find.text('担当コーチとのチャット'), findsOneWidget);
  });

  testWidgets('メッセージを送った順に出し、自分が送ったものにだけ既読・未読を出す', (tester) async {
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: FakeStudentApi(),
      initial: threadOpened(),
      chat: threadChat(),
    );

    expect(find.text('よろしくお願いします'), findsOneWidget);
    expect(find.text('体験レッスンでお待ちしています'), findsOneWidget);
    expect(
      tester.getTopLeft(find.text('よろしくお願いします')).dy,
      lessThan(tester.getTopLeft(find.text('体験レッスンでお待ちしています')).dy),
    );
    expect(find.textContaining(RegExp(r'^自分 ・ .* ・ 既読$')), findsOneWidget);
    expect(find.textContaining(RegExp(r'^コーチ ・ [^・]*$')), findsOneWidget);
    expect(find.textContaining('未読'), findsNothing);
  });

  testWidgets('送信すると sendMessage を呼び、未読のメッセージとして末尾に足して入力欄を空にする', (
    tester,
  ) async {
    final api = FakeStudentApi();
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );

    final send = find.widgetWithText(FilledButton, '送信する');
    expect(tester.widget<FilledButton>(send).onPressed, isNull);

    await tester.enterText(find.byType(TextField), '  フォームを見てください  ');
    await tester.pump();
    await tapText(tester, '送信する');

    expect(api.calls, ['sendMessage']);
    expect((api.requests.single as SendMessageRequest).toJson(), {
      'body': 'フォームを見てください',
    });
    expect(find.text('フォームを見てください'), findsOneWidget);
    expect(find.textContaining(RegExp(r'^自分 ・ .* ・ 未読$')), findsOneWidget);
    expect(
      tester.widget<TextField>(find.byType(TextField)).controller!.text,
      '',
    );
  });

  testWidgets('メッセージ欄の文字数の残りは、表示は 0/2000 のまま、読み上げは日本語（#1521）', (tester) async {
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: FakeStudentApi(),
      initial: threadOpened(),
      chat: threadChat(),
    );

    expect(find.text('0/2000'), findsOneWidget);
    expect(find.bySemanticsLabel('残り 2000 文字'), findsOneWidget);
    expect(find.bySemanticsLabel(RegExp('characters remaining')), findsNothing);

    await tester.enterText(find.byType(TextField), 'こんにちは');
    await tester.pump();

    expect(find.text('5/2000'), findsOneWidget);
    expect(find.bySemanticsLabel('残り 1995 文字'), findsOneWidget);
  });

  testWidgets('月額契約の前の生徒が送ると 403 chat_not_entitled の文言を出し、入力は残す', (
    tester,
  ) async {
    final api = FakeStudentApi(
      failures: {
        'sendMessage': const StudentApiException(
          statusCode: 403,
          error: ApiError(
            code: ErrorCode.chatNotEntitled,
            message: 'not entitled',
          ),
        ),
      },
    );
    final container = await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );

    await tester.enterText(find.byType(TextField), '質問です');
    await tester.pump();
    await tapText(tester, '送信する');

    expect(find.text('チャットは月額契約を始めると使えます。'), findsOneWidget);
    expect(find.text('月額契約へ進む'), findsOneWidget);
    expect(
      tester.widget<TextField>(find.byType(TextField)).controller!.text,
      '質問です',
    );

    await tapText(tester, '月額契約へ進む');
    expect(container.read(studentFlowProvider).step, FlowStep.subscription);
  });

  testWidgets('新しいメッセージを確かめると読み直して既読にし、戻るとスレッドの一覧を読み直す', (tester) async {
    final api = FakeStudentApi();
    final container = await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );

    await tapText(tester, '新しいメッセージを確かめる');
    expect(api.calls, ['markMessageThreadRead', 'listMessages']);

    await tester.tap(find.byTooltip('スレッドの一覧へ戻る'));
    await tester.pumpAndSettle();
    expect(api.calls.last, 'listMessageThreads');
    expect(container.read(studentFlowProvider).step, FlowStep.messageThreads);
  });

  testWidgets(
    '添削の依頼と返却を本文と見分けられるカードで時間の順に出し、返却にはコーチの添削と AI の一次フィードバックを別の枠で出す',
    (tester) async {
      // カードをすべて描いた状態で並びを比べる
      await tester.binding.setSurfaceSize(const Size(800, 2000));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      final api = FakeStudentApi(
        messages: reviewThread,
        videoReviews: {Fixtures.videoId: Fixtures.reviewReturnedWithAi},
      );
      await pumpScreen(
        tester,
        const MessagesScreen(),
        api: api,
        initial: threadOpened(),
        chat: threadChat(),
      );
      await tapText(tester, '新しいメッセージを確かめる');

      // 返却が流れた動画の添削だけを読む
      expect(api.calls, [
        'markMessageThreadRead',
        'listMessages',
        'getVideoReview',
      ]);
      expect(api.requests.last, Fixtures.videoId);

      expect(find.text('1 回目の添削の依頼'), findsOneWidget);
      expect(find.text('コーチの添削（1 回目の依頼）'), findsOneWidget);
      expect(find.text('2 回目の添削の依頼'), findsOneWidget);
      expect(find.text('動画を送って、添削を依頼しました。'), findsNWidgets(2));
      expect(find.text('テイクバックをもう少し早く'), findsOneWidget);
      expect(find.text('AI の一次フィードバック'), findsOneWidget);
      expect(find.text('フォームの全体の流れは安定しています'), findsOneWidget);
      // メニューを選ばずに送った動画の返却には、メニューを出さない
      expect(find.textContaining('メニュー: '), findsNothing);
      // 種類を知らない版向けの短い説明は、知っている種類では出さない
      expect(find.text('動画の添削を依頼しました'), findsNothing);
      expect(find.text('動画の添削を返しました'), findsNothing);
      // 知らない種類は隠さず、本文として出す
      expect(find.text('スタンプを送りました'), findsOneWidget);

      expect(
        topOf(tester, 'よろしくお願いします'),
        lessThan(topOf(tester, '1 回目の添削の依頼')),
      );
      expect(
        topOf(tester, '1 回目の添削の依頼'),
        lessThan(topOf(tester, 'コーチの添削（1 回目の依頼）')),
      );
      expect(
        topOf(tester, 'テイクバックをもう少し早く'),
        lessThan(topOf(tester, 'フォームの全体の流れは安定しています')),
      );
      expect(
        topOf(tester, 'コーチの添削（1 回目の依頼）'),
        lessThan(topOf(tester, '2 回目の添削の依頼')),
      );
      expect(
        topOf(tester, '2 回目の添削の依頼'),
        lessThan(topOf(tester, 'スタンプを送りました')),
      );

      // 添削の依頼・返却はアイコンと見出しの付いたカード、本文はアイコンのない吹き出しで見分ける
      Finder cardOf(String text) =>
          find.ancestor(of: find.text(text), matching: find.byType(Card)).first;
      expect(
        find.descendant(
          of: cardOf('1 回目の添削の依頼'),
          matching: find.byIcon(Icons.videocam_outlined),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: cardOf('コーチの添削（1 回目の依頼）'),
          matching: find.byIcon(Icons.rate_review_outlined),
        ),
        findsOneWidget,
      );
      for (final text in ['よろしくお願いします', 'スタンプを送りました']) {
        expect(
          find.descendant(of: cardOf(text), matching: find.byType(Icon)),
          findsNothing,
        );
      }

      // 読めた添削は読み直さない
      await tapText(tester, '新しいメッセージを確かめる');
      expect(api.calls.where((c) => c == 'getVideoReview'), hasLength(1));
    },
  );

  testWidgets('添削を読めなければ返却のカードにだけその旨を出し、確かめ直すと読み直す', (tester) async {
    final api = FakeStudentApi(
      messages: reviewThread,
      videoReviews: {Fixtures.videoId: Fixtures.reviewReturned},
    )..videoReviewFailures.add(Fixtures.videoId);
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );
    await tapText(tester, '新しいメッセージを確かめる');

    expect(
      find.text('添削の内容を読み込めませんでした。「新しいメッセージを確かめる」で読み直せます。'),
      findsOneWidget,
    );
    expect(find.text('よろしくお願いします'), findsOneWidget);
    expect(find.text('通信に失敗しました。時間をおいてもう一度お試しください。'), findsNothing);

    api.videoReviewFailures.clear();
    await tapText(tester, '新しいメッセージを確かめる');

    expect(find.textContaining('読み込めませんでした'), findsNothing);
    expect(find.text('テイクバックをもう少し早く'), findsOneWidget);
    expect(find.text('AI の一次フィードバック'), findsNothing);
  });

  testWidgets('「添削を依頼する」で動画を選んで送ると、担当コーチに submitVideo し、スレッドに添削の依頼が並ぶ', (
    tester,
  ) async {
    final api = FakeStudentApi();
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );

    await tapText(tester, '添削を依頼する');
    final submit = find.widgetWithText(FilledButton, '依頼する');
    expect(tester.widget<FilledButton>(submit).onPressed, isNull);

    await tapText(tester, '動画を選ぶ');
    expect(find.text('選んだ動画: swing.mp4'), findsOneWidget);
    await tester.enterText(
      find.descendant(
        of: find.byType(AlertDialog),
        matching: find.byType(TextField),
      ),
      '  バックハンドを見てください  ',
    );
    expect(find.text('指定しない'), findsNothing);
    await tapText(tester, '依頼する');

    expect(find.byType(AlertDialog), findsNothing);
    // 担当コーチにメニューがなければ選択の欄は出さず、メニューなしで送る
    expect(api.calls, [
      'listCoachLessonMenus',
      'submitVideo',
      'markMessageThreadRead',
      'listMessages',
    ]);
    expect(api.requests.whereType<SubmitVideoRequest>().single.toJson(), {
      'coach_id': Fixtures.coachId,
      'sport': 'tennis',
      'content_type': 'video/mp4',
      'note': 'バックハンドを見てください',
    });
    expect(find.text('1 回目の添削の依頼'), findsOneWidget);
    expect(find.textContaining(RegExp(r'^自分 ・ .* ・ 未読$')), findsOneWidget);
  });

  group('添削の依頼が 403 video_review_not_entitled なら月額契約への入口を出す', () {
    FakeStudentApi notEntitledApi() => FakeStudentApi(
      failures: {
        'submitVideo': const StudentApiException(
          statusCode: 403,
          error: ApiError(
            code: ErrorCode.videoReviewNotEntitled,
            message: 'not entitled',
          ),
        ),
      },
    );

    /// 入口は画面の下の方（依頼のボタンのそば）に出るので、押せるよう縦に長い画面にする
    Future<void> useTallSurface(WidgetTester tester) async {
      await tester.binding.setSurfaceSize(const Size(800, 1600));
      addTearDown(() => tester.binding.setSurfaceSize(null));
    }

    Future<void> requestReview(WidgetTester tester) async {
      await tapText(tester, '動画を選ぶ');
      await tapText(tester, '依頼する');
    }

    testWidgets('チャットの「添削を依頼する」から', (tester) async {
      await useTallSurface(tester);
      final api = notEntitledApi();
      final container = await pumpScreen(
        tester,
        const MessagesScreen(),
        api: api,
        initial: threadOpened(),
        chat: threadChat(),
      );
      expect(find.text('月額契約へ進む'), findsNothing);

      await tapText(tester, '添削を依頼する');
      await requestReview(tester);

      expect(find.byType(AlertDialog), findsNothing);
      expect(find.text('体験はすでに使っています。動画の添削は月額契約を始めると使えます。'), findsOneWidget);
      expect(find.text('月額契約へ進む'), findsOneWidget);

      await tapText(tester, '月額契約へ進む');
      final state = container.read(studentFlowProvider);
      expect(state.step, FlowStep.subscription);
      // 契約を始めたあとに、開いていたスレッドへ戻れる
      expect(state.subscriptionFromChat, isTrue);

      // ブラウザーの「戻る」（[StudentFlowNotifier.closeSubscription]）も開いていたスレッドへ戻る（#1584）
      await container.read(studentFlowProvider.notifier).closeSubscription();
      await tester.pumpAndSettle();
      expect(container.read(studentFlowProvider).step, FlowStep.messages);
    });

    testWidgets('ホームの「添削を依頼する」から（スレッドを開いてすぐに依頼を出す）', (tester) async {
      await useTallSurface(tester);
      final api = notEntitledApi();
      final container = await pumpScreen(
        tester,
        const MessagesScreen(),
        api: api,
        initial: threadOpened(),
        chat: threadChat().copyWith(promptVideoReviewRequest: true),
      );
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsOneWidget);

      await requestReview(tester);

      expect(find.text('月額契約へ進む'), findsOneWidget);
      await tapText(tester, '月額契約へ進む');
      expect(container.read(studentFlowProvider).step, FlowStep.subscription);
    });
  });

  testWidgets('「スタンプ」で 8 種類から選ぶと、そのスタンプを sendMessage で送り、スレッドに大きな絵文字で出す', (
    tester,
  ) async {
    final api = FakeStudentApi();
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );

    await tapText(tester, 'スタンプ');
    expect(find.text('送るスタンプを選んでください'), findsOneWidget);
    for (final label in [
      'ありがとう',
      'いいね',
      '了解',
      'がんばろう',
      'ナイスショット',
      'おつかれさま',
      '質問',
      'OK',
    ]) {
      expect(find.text(label), findsOneWidget);
    }
    expect(find.text('🙏'), findsOneWidget);

    await tapText(tester, 'ナイスショット');

    expect(find.text('送るスタンプを選んでください'), findsNothing);
    expect(api.calls, ['sendMessage']);
    expect((api.requests.single as SendMessageRequest).toJson(), {
      'stamp_id': 'nice_shot',
    });
    expect(find.text('🎯'), findsOneWidget);
    expect(find.text('ナイスショット'), findsOneWidget);
    // 古い版向けの body の説明は出さない
    expect(find.textContaining('スタンプ:'), findsNothing);
    expect(find.textContaining(RegExp(r'^自分 ・ .* ・ 未読$')), findsOneWidget);
  });

  testWidgets('スタンプの一覧で 1 つをすばやく二度押ししても、送るのは 1 回で、チャットの画面は残る（#1513）', (
    tester,
  ) async {
    final api = FakeStudentApi();
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );

    await tapText(tester, 'スタンプ');
    // 閉じ始めた一覧の 2 回目は、下の画面を閉じない
    await doubleTapInOneFrame(tester, find.text('ナイスショット'));

    expect(tester.takeException(), isNull);
    expect(find.text('送るスタンプを選んでください'), findsNothing);
    expect(api.calls, ['sendMessage']);
    expect(find.text('担当コーチとのチャット'), findsOneWidget);
    expect(find.text('🎯'), findsOneWidget);
    expect(find.text('スタンプ'), findsOneWidget);
  });

  testWidgets('スタンプを選ばずに閉じると何も送らない', (tester) async {
    final api = FakeStudentApi();
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );

    await tapText(tester, 'スタンプ');
    await tester.tapAt(const Offset(10, 10));
    await tester.pumpAndSettle();

    expect(find.text('送るスタンプを選んでください'), findsNothing);
    expect(api.calls, isEmpty);
  });

  testWidgets('月額契約の前の生徒がスタンプを送ると 403 chat_not_entitled の文言を出す', (
    tester,
  ) async {
    final api = FakeStudentApi(
      failures: {
        'sendMessage': const StudentApiException(
          statusCode: 403,
          error: ApiError(
            code: ErrorCode.chatNotEntitled,
            message: 'not entitled',
          ),
        ),
      },
    );
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );

    await tapText(tester, 'スタンプ');
    await tapText(tester, 'ありがとう');

    expect(find.text('チャットは月額契約を始めると使えます。'), findsOneWidget);
    expect(find.text('🙏'), findsNothing);
  });

  testWidgets('届いたスタンプは本文より大きな絵文字で吹き出しなしに出し、知らない ID のスタンプは body の説明を出す', (
    tester,
  ) async {
    final api = FakeStudentApi(
      messages: [
        message(
          'm1',
          role: MessageSenderRole.coach,
          body: 'がんばりましょう',
          minutes: 0,
        ),
        message(
          'm2',
          role: MessageSenderRole.coach,
          kind: MessageKind.stamp,
          body: 'スタンプ: がんばろう',
          stampId: StampId.letsGo,
          minutes: 1,
        ),
        // このアプリの版が知らないスタンプ（stampId は null に読まれる）
        message(
          'm3',
          role: MessageSenderRole.coach,
          kind: MessageKind.stamp,
          body: 'スタンプ: ハート',
          minutes: 2,
        ),
      ],
    );
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );
    await tapText(tester, '新しいメッセージを確かめる');

    expect(find.text('💪'), findsOneWidget);
    expect(find.text('がんばろう'), findsOneWidget);
    expect(find.text('スタンプ: がんばろう'), findsNothing);
    expect(find.text('スタンプ: ハート'), findsOneWidget);

    // 絵文字は本文のメッセージより大きい
    expect(
      tester.getSize(find.text('💪')).height,
      greaterThan(tester.getSize(find.text('がんばりましょう')).height * 2),
    );
    // スタンプは吹き出し（カード）に入れず、本文と知らない ID のスタンプは吹き出しに入れる
    Finder cardsOf(String text) =>
        find.ancestor(of: find.text(text), matching: find.byType(Card));
    expect(cardsOf('💪'), findsNothing);
    expect(cardsOf('がんばりましょう'), findsOneWidget);
    expect(cardsOf('スタンプ: ハート'), findsOneWidget);
    // コーチからのスタンプは左に寄せる
    expect(
      tester.getTopLeft(find.text('💪')).dx,
      lessThan(tester.getSize(find.byType(MaterialApp)).width / 2),
    );
  });

  testWidgets('添削の依頼をやめると何も送らない', (tester) async {
    final api = FakeStudentApi();
    await pumpScreen(
      tester,
      const MessagesScreen(),
      api: api,
      initial: threadOpened(),
      chat: threadChat(),
    );

    await tapText(tester, '添削を依頼する');
    await tapText(tester, '動画を選ぶ');
    await tapText(tester, 'やめる');

    expect(find.byType(AlertDialog), findsNothing);
    expect(api.calls, ['listCoachLessonMenus']);
  });

  group('添削の依頼のレッスンメニュー', () {
    /// 担当コーチのテニスの非同期のメニュー（説明あり）
    final swingMenu = LessonMenu(
      lessonMenuId: '15151515-1515-4515-8515-151515151515',
      coachId: Fixtures.coachId,
      sport: Sport.tennis,
      lessonType: LessonType.asyncLesson,
      name: 'スイングの動画添削',
      description: 'フォームを動画で見直します',
      isPublished: true,
      createdAt: Fixtures.now,
    );

    /// 担当コーチの野球の非同期のメニュー（生徒のスポーツではないので出さない）
    final baseballMenu = LessonMenu(
      lessonMenuId: '16161616-1616-4616-8616-161616161616',
      coachId: Fixtures.coachId,
      sport: Sport.baseball,
      lessonType: LessonType.asyncLesson,
      name: 'バッティングの動画添削',
      description: '',
      isPublished: true,
      createdAt: Fixtures.now,
    );

    FakeStudentApi apiWithMenus({Map<String, StudentApiException>? failures}) =>
        FakeStudentApi(
          lessonMenus: {
            Fixtures.coachId: [
              ...Fixtures.lessonMenus,
              swingMenu,
              baseballMenu,
            ],
          },
          failures: failures ?? {},
        );

    SubmitVideoRequest lastRequest(FakeStudentApi api) =>
        api.requests.whereType<SubmitVideoRequest>().last;

    Future<void> openDialog(WidgetTester tester, FakeStudentApi api) async {
      await tester.binding.setSurfaceSize(const Size(800, 1600));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await pumpScreen(
        tester,
        const MessagesScreen(),
        api: api,
        initial: threadOpened(),
        chat: threadChat(),
      );
      await tapText(tester, '添削を依頼する');
      await tapText(tester, '動画を選ぶ');
    }

    testWidgets('担当コーチの非同期のメニューのうち生徒のスポーツのものを名前と説明で出し、既定は「指定しない」でメニューなしで送る', (
      tester,
    ) async {
      final api = apiWithMenus();
      await openDialog(tester, api);

      expect(api.requests.first, (
        coachId: Fixtures.coachId,
        sport: Sport.tennis,
      ));
      expect(find.text('指定しない'), findsOneWidget);
      expect(find.text('サーブの動画添削'), findsOneWidget);
      expect(find.text('スイングの動画添削'), findsOneWidget);
      expect(find.text('フォームを動画で見直します'), findsOneWidget);
      // 同期のメニューと、生徒のスポーツでないメニューは出さない
      expect(find.text('フォアハンドの基礎'), findsNothing);
      expect(find.text('バッティングの動画添削'), findsNothing);
      // 作った時刻の古い順
      expect(topOf(tester, 'サーブの動画添削'), lessThan(topOf(tester, 'スイングの動画添削')));

      await tapText(tester, '依頼する');

      expect(lastRequest(api).toJson(), isNot(contains('lesson_menu_id')));
      expect(find.text('1 回目の添削の依頼'), findsOneWidget);
    });

    testWidgets('メニューを選んで送ると lesson_menu_id を付けて submitVideo する', (
      tester,
    ) async {
      final api = apiWithMenus();
      await openDialog(tester, api);

      await tapText(tester, 'スイングの動画添削');
      await tapText(tester, '依頼する');

      expect(find.byType(AlertDialog), findsNothing);
      expect(lastRequest(api).toJson(), {
        'coach_id': Fixtures.coachId,
        'sport': 'tennis',
        'content_type': 'video/mp4',
        'lesson_menu_id': swingMenu.lessonMenuId,
      });
      expect(find.text('1 回目の添削の依頼'), findsOneWidget);
    });

    testWidgets('メニューを付けて 422 で断られたら、メニューが変わった可能性を伝えて読み直し、動画と相談内容はそのまま選び直させる', (
      tester,
    ) async {
      final failures = <String, StudentApiException>{
        'submitVideo': Fixtures.validationFailed,
      };
      final api = apiWithMenus(failures: failures);
      await openDialog(tester, api);
      await tester.enterText(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.byType(TextField),
        ),
        'サーブを見てください',
      );
      await tapText(tester, 'スイングの動画添削');

      // 選んだ後にコーチがメニューを非公開にした
      api.lessonMenus[Fixtures.coachId]!.remove(swingMenu);
      await tapText(tester, '依頼する');

      expect(api.calls, [
        'listCoachLessonMenus',
        'submitVideo',
        'listCoachLessonMenus',
      ]);
      expect(find.byType(AlertDialog), findsOneWidget);
      expect(find.textContaining('メニューが非公開になったか'), findsOneWidget);
      // 画面の失敗の文言（入力内容を確かめてください）は出さない
      expect(find.text('入力内容を確かめてください。'), findsNothing);
      expect(find.text('選んだ動画: swing.mp4'), findsOneWidget);
      expect(find.text('サーブを見てください'), findsOneWidget);
      expect(find.text('スイングの動画添削'), findsNothing);
      final submit = find.widgetWithText(FilledButton, '依頼する');
      expect(tester.widget<FilledButton>(submit).onPressed, isNotNull);

      failures.clear();
      await tapText(tester, '依頼する');

      expect(find.byType(AlertDialog), findsNothing);
      expect(lastRequest(api).toJson(), {
        'coach_id': Fixtures.coachId,
        'sport': 'tennis',
        'content_type': 'video/mp4',
        'note': 'サーブを見てください',
      });
      expect(find.text('1 回目の添削の依頼'), findsOneWidget);
    });

    testWidgets('メニューを付けずに断られたら、今までどおり画面に失敗の文言を出す', (tester) async {
      final api = apiWithMenus(
        failures: {'submitVideo': Fixtures.validationFailed},
      );
      await openDialog(tester, api);
      await tapText(tester, '依頼する');

      expect(find.byType(AlertDialog), findsNothing);
      expect(find.text('入力内容を確かめてください。'), findsOneWidget);
      expect(api.calls, ['listCoachLessonMenus', 'submitVideo']);
    });

    testWidgets('メニューを読めなければその旨を出し、メニューなしで送れる', (tester) async {
      final api = apiWithMenus(
        failures: {'listCoachLessonMenus': Fixtures.unreachable},
      );
      await openDialog(tester, api);

      expect(
        find.text('レッスンメニューを読み込めませんでした。メニューを指定せずに依頼できます。'),
        findsOneWidget,
      );
      expect(find.text('指定しない'), findsNothing);
      await tapText(tester, '依頼する');

      expect(lastRequest(api).toJson(), isNot(contains('lesson_menu_id')));
      expect(find.text('1 回目の添削の依頼'), findsOneWidget);
    });

    testWidgets('返却のカードに、依頼で選んだメニューの名前を出す', (tester) async {
      final api = FakeStudentApi(
        messages: reviewThread,
        videoReviews: {Fixtures.videoId: Fixtures.reviewReturnedWithMenu},
      );
      await pumpScreen(
        tester,
        const MessagesScreen(),
        api: api,
        initial: threadOpened(),
        chat: threadChat(),
      );
      await tapText(tester, '新しいメッセージを確かめる');

      expect(find.text('メニュー: サーブの動画添削'), findsOneWidget);
      expect(
        find.descendant(
          of: find.ancestor(
            of: find.text('コーチの添削（1 回目の依頼）'),
            matching: find.byType(Card),
          ),
          matching: find.text('メニュー: サーブの動画添削'),
        ),
        findsOneWidget,
      );
    });
  });
}
