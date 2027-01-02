import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/app.dart';
import 'package:rally_student_app/device/local_media.dart';
import 'package:rally_student_app/session/draft_store.dart';
import 'package:rally_student_app/session/session_store.dart';
import 'package:rally_student_app/state/student_flow.dart';

import 'support/fake_local_media.dart';
import 'support/fake_student_api.dart';
import 'support/pump.dart';

/// 一周シナリオ（体験予約 → 初回レッスン → 完了記録 → 評価 → 月額契約）を画面遷移でたどる。
/// 今の時刻は端末の時計のまま（見本のスロットの開始時刻より後なので、入室前チェックを開けて入室できる）。端末のカメラ・マイクは作り物。
void main() {
  /// [now] を渡すと、端末の時計の代わりにその時刻にする
  Future<void> pumpApp(
    WidgetTester tester,
    FakeStudentApi api, {
    DateTime? now,
  }) => tester.pumpWidget(
    ProviderScope(
      overrides: [
        studentApiProvider.overrideWithValue(api),
        localMediaProvider.overrideWithValue(FakeLocalMedia()),
        if (now != null) clockProvider.overrideWithValue(() => now),
      ],
      child: const StudentApp(),
    ),
  );

  Future<void> registerAndBook(WidgetTester tester) async {
    expect(find.text('アカウント登録'), findsOneWidget);
    await tester.enterText(
      find.widgetWithText(TextFormField, 'メールアドレス'),
      'yamada@example.com',
    );
    await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
    await tapText(tester, 'テニス');
    await tapText(tester, '登録する');

    expect(find.text('ホーム'), findsOneWidget);
    expect(find.text('まだこれからの予約はありません。'), findsOneWidget);
    await tapText(tester, 'スロットを探して予約する');
    expect(find.text('スロットを探す'), findsOneWidget);
    await tapText(tester, '体験予約する');

    expect(find.text('予約の確定待ち'), findsOneWidget);
    await tapText(tester, '予約を確定する');
    expect(find.text('予約が確定しました'), findsOneWidget);
  }

  /// 完了の記録 → 評価のあと、評価の画面の「月額契約へ進む」から月額契約の画面を開く
  Future<void> recordAndOpenSubscription(WidgetTester tester) async {
    expect(find.text('レッスンの完了'), findsOneWidget);
    await tapText(tester, '完了を記録する');
    expect(find.text('初回レッスンを完了しました'), findsOneWidget);
    await tapText(tester, 'レッスンを評価する');

    expect(find.text('レッスンの評価'), findsOneWidget);
    await tapText(tester, '5　とてもよかった');
    await tester.enterText(find.byType(TextField), 'わかりやすかったです');
    await tester.pump();
    await tapText(tester, '評価を送る');
    expect(find.text('評価を送りました'), findsOneWidget);
    await tapText(tester, '月額契約へ進む');
    expect(find.text('月額契約'), findsOneWidget);
  }

  Future<void> recordAndSubscribe(WidgetTester tester) async {
    await recordAndOpenSubscription(tester);
    await tapText(tester, '月額契約を始める');
    expect(find.text('月額契約を開始しました'), findsOneWidget);
  }

  testWidgets('通話で受ける一周: 登録 → 検索 → 体験予約 → 確定 → 通話 → 完了記録 → 評価 → 月額契約', (
    tester,
  ) async {
    // 登録したばかりの生徒（予約がないので体験予約できる）
    final api = FakeStudentApi(
      myBookings: const [],
      lessonCompletions: const [],
    );
    await pumpApp(tester, api);

    await registerAndBook(tester);
    await tapText(tester, 'ビデオ通話で受ける');
    expect(find.text('入室前チェック'), findsOneWidget);
    await tapText(tester, '入室する');
    expect(find.text('ビデオ通話'), findsOneWidget);
    await tapText(tester, '通話を終了する');
    await recordAndSubscribe(tester);

    expect(api.calls, [
      'registerAccount',
      'listMyBookings',
      'getMyEntitlement',
      'listMessageThreads',
      'listMyVideos',
      'listMyNotifications',
      'listFavoriteCoaches',
      'listMyLessonCompletions',
      'getMyNextActions',
      'listMyBookings',
      'searchSlots',
      'getCoachReviewSummary',
      'createBooking',
      'confirmBooking',
      'startLiveLessonSession',
      'endLiveLessonSession',
      'recordLessonCompletion',
      'submitLessonReview',
      'listSubscriptionPlans',
      'getMyEntitlement',
      'startSubscription',
    ]);
  });

  testWidgets(
    '動画で受ける一周: 登録 → 検索 → 体験予約 → 確定 → 動画の送付 → 添削結果 → 完了記録 → 評価 → 月額契約',
    (tester) async {
      final api = FakeStudentApi(
        myBookings: const [],
        lessonCompletions: const [],
        reviews: [Fixtures.reviewInProgress, Fixtures.reviewReturned],
      );
      await pumpApp(tester, api);

      await registerAndBook(tester);
      await tapText(tester, '動画を送って添削を受ける');
      expect(find.text('動画を送る'), findsOneWidget);
      await tapText(tester, '動画を選ぶ');
      await tapText(tester, '送付する');

      expect(find.text('添削結果'), findsOneWidget);
      expect(find.text('コーチが添削しています。返却されるまでお待ちください。'), findsOneWidget);
      // コーチが添削を返した（サーバーの次の操作に、その動画の完了の記録が出る）
      api.nextActions.add(Fixtures.nextRecordAsyncCompletion);
      await tapText(tester, '添削結果を確かめる');
      expect(find.text('テイクバックをもう少し早く'), findsOneWidget);
      await tapText(tester, '完了の記録へ進む');
      await recordAndSubscribe(tester);

      expect(api.calls, [
        'registerAccount',
        'listMyBookings',
        'getMyEntitlement',
        'listMessageThreads',
        'listMyVideos',
        'listMyNotifications',
        'listFavoriteCoaches',
        'listMyLessonCompletions',
        'getMyNextActions',
        'listMyBookings',
        'searchSlots',
        'getCoachReviewSummary',
        'createBooking',
        'confirmBooking',
        'listCoachLessonMenus',
        'submitVideo',
        'getVideoReview',
        'getVideoReview',
        'getMyNextActions',
        'recordLessonCompletion',
        'submitLessonReview',
        'listSubscriptionPlans',
        'getMyEntitlement',
        'startSubscription',
      ]);
    },
  );

  testWidgets(
    '別のタブで月額契約したあと、このタブが前面に戻るとホームの契約の欄と「次にやること」を読み直し、「月額契約へ進む」を出さない（#1606）',
    (tester) async {
      // 契約の前は「次にやること」にも「月額契約へ進む」が出る
      final api = FakeStudentApi(myBookings: const [])
        ..nextActions.add(Fixtures.nextStartSubscription);
      // 「次にやること」のカードの下の今月のビデオ通話の欄まで 1 画面に収める
      tester.view.physicalSize = const Size(1200, 4000);
      addTearDown(tester.view.reset);
      await pumpApp(tester, api);
      await tester.enterText(
        find.widgetWithText(TextFormField, 'メールアドレス'),
        'yamada@example.com',
      );
      await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
      await tapText(tester, 'テニス');
      await tapText(tester, '登録する');
      expect(
        find.text('まだ月額契約はありません。月額契約を始めると、毎月のビデオ通話の残りの回数がここに出ます。'),
        findsOneWidget,
      );
      expect(find.text('月額契約で、続けて教わりましょう'), findsOneWidget);

      // 別のタブでスタンダードを始め、このタブは裏に回っていた（サーバーの次の操作からも契約が消える）
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
      await tester.pump();
      api.entitlement = Fixtures.subscriptionStartedWith(
        SubscriptionPlan.standard,
      ).entitlement;
      api.nextActions.clear();
      api.calls.clear();
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pumpAndSettle();

      expect(api.calls, [
        'getMyEntitlement',
        'listMyBookings',
        'getMyNextActions',
      ]);
      expect(find.text('月額契約で、続けて教わりましょう'), findsNothing);
      expect(
        find.text('まだ月額契約はありません。月額契約を始めると、毎月のビデオ通話の残りの回数がここに出ます。'),
        findsNothing,
      );
      expect(find.text('月額契約へ進む'), findsNothing);
      expect(find.text('月 2 回のうち残り 2 回'), findsOneWidget);
      expect(find.text('プラン: スタンダード'), findsOneWidget);
    },
  );

  /// 自分の予約を開き、一覧の先頭（いま体験予約した予約）をキャンセルして閉じる（キャンセルできるよう、開始より前の時刻で描いておく）
  Future<void> cancelTrialInMyBookings(WidgetTester tester) async {
    await tester.tap(find.byTooltip('自分の予約'));
    await tester.pumpAndSettle();
    final cancel = find.text('この予約をキャンセルする').first;
    await tester.ensureVisible(cancel);
    await tester.tap(cancel);
    await tester.pumpAndSettle();
    await tapText(tester, 'キャンセルする');
    expect(find.text('キャンセル済み'), findsOneWidget);
    await tester.tap(find.byTooltip('自分の予約を閉じる'));
    await tester.pumpAndSettle();
  }

  void expectCancelledBooking(WidgetTester tester) {
    expect(find.text('状態: キャンセル済み'), findsOneWidget);
    expect(find.textContaining('この予約はもう確定待ちではありません。'), findsOneWidget);
    expect(find.text('ホームに戻る'), findsOneWidget);
    expect(find.text('予約が確定しました'), findsNothing);
    expect(find.text('ビデオ通話で受ける'), findsNothing);
    expect(find.text('動画を送って添削を受ける'), findsNothing);
  }

  testWidgets('確定した予約を自分の予約でキャンセルして閉じると、元の画面はキャンセル済みを出し、レッスンに進めない（#1364）', (
    tester,
  ) async {
    final api = FakeStudentApi(myBookings: [], lessonCompletions: const []);
    await pumpApp(tester, api, now: Fixtures.now);

    await registerAndBook(tester);
    await cancelTrialInMyBookings(tester);

    expectCancelledBooking(tester);
    expect(api.calls.last, 'listMyBookings');
    await tapText(tester, 'ホームに戻る');
    expect(find.text('ホーム'), findsOneWidget);
  });

  testWidgets('動画の送付を開いてから自分の予約でキャンセルして閉じると、送付に戻らずキャンセル済みを出す', (tester) async {
    final api = FakeStudentApi(myBookings: [], lessonCompletions: const []);
    await pumpApp(tester, api, now: Fixtures.now);

    await registerAndBook(tester);
    await tapText(tester, '動画を送って添削を受ける');
    expect(find.text('動画を送る'), findsOneWidget);
    await cancelTrialInMyBookings(tester);

    expectCancelledBooking(tester);
    expect(api.calls, isNot(contains('submitVideo')));
  });

  testWidgets(
    '途中で離れる一周: 登録 → 体験予約 → 自分の予約から確定 → ホームの次にやることからレッスン → 完了の記録 → 今月のビデオ通話から月額契約',
    (tester) async {
      // 今の時刻はテストで進める（見本のスロットの 2 日前から始める。確定待ちの予約は始まる前だけ確定できる）
      var now = Fixtures.now;
      final api = FakeStudentApi(
        myBookings: const [],
        lessonCompletions: const [],
      );
      tester.view.physicalSize = const Size(800, 3000);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            studentApiProvider.overrideWithValue(api),
            localMediaProvider.overrideWithValue(FakeLocalMedia()),
            clockProvider.overrideWithValue(() => now),
          ],
          child: const StudentApp(),
        ),
      );
      Future<void> goHome() async {
        await tester.tap(find.byTooltip('ホーム'));
        await tester.pumpAndSettle();
        expect(find.text('ホーム'), findsOneWidget);
      }

      // 登録して体験予約を作り、確定せずにホームへ離れる
      expect(find.text('アカウント登録'), findsOneWidget);
      await tester.enterText(
        find.widgetWithText(TextFormField, 'メールアドレス'),
        'yamada@example.com',
      );
      await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
      await tapText(tester, 'テニス');
      await tapText(tester, '登録する');
      await tapText(tester, 'スロットを探して予約する');
      await tapText(tester, '体験予約する');
      expect(find.text('予約の確定待ち'), findsOneWidget);
      api.nextActions
        ..clear()
        ..add(Fixtures.nextConfirmBooking);
      await goHome();
      expect(find.text('体験予約がまだ確定していません'), findsOneWidget);

      // 自分の予約の確定待ちから確定する
      await tester.tap(find.byTooltip('自分の予約'));
      await tester.pumpAndSettle();
      await tapText(tester, '内容を確かめて確定する');
      expect(find.text('予約の確定待ち'), findsOneWidget);
      await tapText(tester, '予約を確定する');
      expect(find.text('予約が確定しました'), findsOneWidget);
      expect(api.calls, contains('confirmBooking'));

      // 受け方を選ばずにホームへ離れ、開始時刻を過ぎてから次にやることのビデオ通話で受ける
      api.nextActions
        ..clear()
        ..add(Fixtures.nextJoinLiveLesson);
      await goHome();
      expect(find.text('体験予約のレッスンを受けましょう'), findsOneWidget);
      now = Fixtures.slot.startsAt.add(const Duration(minutes: 1));
      await tester.pump(const Duration(seconds: 1));
      await tapText(tester, 'ビデオ通話で受ける');
      expect(find.text('入室前チェック'), findsOneWidget);
      await tapText(tester, '入室する');
      expect(find.text('ビデオ通話'), findsOneWidget);
      await tapText(tester, '通話を終了する');
      expect(find.text('レッスンの完了'), findsOneWidget);

      // 完了を記録せずにホームへ離れ、次にやることから完了を記録する
      api.nextActions
        ..clear()
        ..add(Fixtures.nextRecordLiveCompletion);
      await goHome();
      expect(find.text('ビデオ通話が終わりました'), findsOneWidget);
      await tapText(tester, '完了の記録へ進む');
      expect(find.text('レッスンの完了'), findsOneWidget);
      await tapText(tester, '完了を記録する');
      expect(find.text('初回レッスンを完了しました'), findsOneWidget);
      expect(
        (api.requests.whereType<RecordLessonCompletionRequest>().single)
            .toJson()['session_id'],
        Fixtures.sessionId,
      );

      // 月額契約へ進まずにホームへ離れる。プロフィールにも「月額契約へ進む」がある
      api.nextActions
        ..clear()
        ..add(Fixtures.nextStartSubscription);
      await goHome();
      expect(find.text('月額契約で、続けて教わりましょう'), findsOneWidget);
      await tester.tap(find.byTooltip('プロフィール'));
      await tester.pumpAndSettle();
      expect(find.text('月額契約へ進む'), findsOneWidget);
      expect(find.text('まだ月額契約はありません'), findsOneWidget);
      await tester.tap(find.byTooltip('プロフィールを閉じる'));
      await tester.pumpAndSettle();

      // 今月のビデオ通話の欄の文字のボタンから月額契約を始める
      final quotaEntry = find.widgetWithText(TextButton, '月額契約へ進む');
      await tester.ensureVisible(quotaEntry);
      await tester.tap(quotaEntry);
      await tester.pumpAndSettle();
      await tapText(tester, '月額契約を始める');
      expect(find.text('月額契約を開始しました'), findsOneWidget);

      // 契約したあとは、ホームにもプロフィールにも「月額契約へ進む」を出さない
      api.nextActions.clear();
      await goHome();
      expect(find.text('次にやること'), findsNothing);
      expect(find.text('月額契約へ進む'), findsNothing);
      expect(find.text('月 2 回のうち残り 2 回'), findsOneWidget);
      await tester.tap(find.byTooltip('プロフィール'));
      await tester.pumpAndSettle();
      expect(find.text('月額契約へ進む'), findsNothing);
      expect(find.textContaining('プラン: スタンダード・'), findsOneWidget);
      expect(api.calls.where((c) => c == 'startSubscription'), hasLength(1));
    },
  );

  testWidgets('チャット: 月額契約の後 → スレッドの一覧 → メッセージ（既読にする）→ 送信 → 一覧 → 閉じて元の画面', (
    tester,
  ) async {
    // 登録したばかりの生徒（予約がないので体験予約できる）
    final api = FakeStudentApi(
      myBookings: const [],
      lessonCompletions: const [],
    );
    await pumpApp(tester, api);

    expect(find.byTooltip('チャット'), findsNothing);
    await registerAndBook(tester);
    await tapText(tester, 'ビデオ通話で受ける');
    await tapText(tester, '入室する');
    await tapText(tester, '通話を終了する');
    await recordAndSubscribe(tester);
    api.calls.clear();

    await tester.tap(find.byTooltip('チャット'));
    await tester.pumpAndSettle();
    expect(find.text('チャット'), findsOneWidget);
    expect(find.text('未読 1'), findsOneWidget);

    await tapText(tester, '担当コーチ');
    expect(find.text('担当コーチとのチャット'), findsOneWidget);
    expect(find.text('体験レッスンでお待ちしています'), findsOneWidget);

    await tester.enterText(find.byType(TextField), '次回もお願いします');
    await tester.pump();
    await tapText(tester, '送信する');
    expect(find.text('次回もお願いします'), findsOneWidget);

    await tester.tap(find.byTooltip('スレッドの一覧へ戻る'));
    await tester.pumpAndSettle();
    expect(find.text('自分: 次回もお願いします'), findsOneWidget);
    expect(find.text('未読 1'), findsNothing);

    await tester.tap(find.byTooltip('チャットを閉じる'));
    await tester.pumpAndSettle();
    expect(find.text('月額契約を開始しました'), findsOneWidget);

    expect(api.calls, [
      'listMessageThreads',
      'markMessageThreadRead',
      'listMessages',
      'sendMessage',
      'listMessageThreads',
    ]);
  });

  /// 月額契約の前（送ると 403 chat_not_entitled）の生徒として、体験予約を確定してチャットの担当コーチを開き、[draft] を書いて送る。
  /// 送れずに「月額契約へ進む」が出たところで返す。返した失敗の表から sendMessage を外すと、契約の後として送れる
  Future<Map<String, StudentApiException>> writeBeforeSubscription(
    WidgetTester tester,
    String draft,
  ) async {
    final failures = <String, StudentApiException>{
      'sendMessage': const StudentApiException(
        statusCode: 403,
        error: ApiError(
          code: ErrorCode.chatNotEntitled,
          message: 'not entitled',
        ),
      ),
    };
    await pumpApp(
      tester,
      FakeStudentApi(
        myBookings: const [],
        lessonCompletions: const [],
        failures: failures,
      ),
    );
    await registerAndBook(tester);
    await tester.tap(find.byTooltip('チャット'));
    await tester.pumpAndSettle();
    await tapText(tester, '担当コーチ');
    await tester.enterText(find.byType(TextField), draft);
    await tester.pump();
    await tapText(tester, '送信する');
    expect(find.text('チャットは月額契約を始めると使えます。'), findsOneWidget);
    return failures;
  }

  String messageField(WidgetTester tester) =>
      tester.widget<TextField>(find.byType(TextField)).controller!.text;

  testWidgets(
    'チャットから月額契約を始めると、完了の画面の「チャットへ戻る」で同じスレッドに戻り、書いた相談がそのまま送れる（#1565）',
    (tester) async {
      final failures = await writeBeforeSubscription(tester, 'フォームの相談です');

      await tapText(tester, '月額契約へ進む');
      expect(find.text('プランを選んでください'), findsOneWidget);
      await tapText(tester, '月額契約を始める');
      expect(find.text('月額契約を開始しました'), findsOneWidget);
      failures.remove('sendMessage');

      await tapText(tester, 'チャットへ戻る');
      expect(find.text('担当コーチとのチャット'), findsOneWidget);
      expect(messageField(tester), 'フォームの相談です');
      expect(find.text('チャットは月額契約を始めると使えます。'), findsNothing);
      expect(find.text('月額契約へ進む'), findsNothing);

      // チャットを閉じると、チャットを開いた段（予約の確定）に戻る（契約の画面には戻らない）
      await tester.tap(find.byTooltip('スレッドの一覧へ戻る'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('チャットを閉じる'));
      await tester.pumpAndSettle();
      expect(find.text('予約が確定しました'), findsOneWidget);

      // 開き直しても書いた相談は残っていて、そのまま送れる
      await tester.tap(find.byTooltip('チャット'));
      await tester.pumpAndSettle();
      await tapText(tester, '担当コーチ');
      expect(messageField(tester), 'フォームの相談です');
      await tapText(tester, '送信する');
      expect(find.text('フォームの相談です'), findsOneWidget);
      expect(messageField(tester), '');

      // 送ったら下書きは消える
      await tester.tap(find.byTooltip('スレッドの一覧へ戻る'));
      await tester.pumpAndSettle();
      await tapText(tester, '担当コーチ');
      expect(messageField(tester), '');
    },
  );

  testWidgets('チャットから月額契約を始めたあと、アプリバーからチャットを開き直しても書いた相談が残っている（#1565）', (
    tester,
  ) async {
    await writeBeforeSubscription(tester, 'フォームの相談です');

    await tapText(tester, '月額契約へ進む');
    await tapText(tester, '月額契約を始める');
    await tester.tap(find.byTooltip('チャット'));
    await tester.pumpAndSettle();
    await tapText(tester, '担当コーチ');
    expect(messageField(tester), 'フォームの相談です');
  });

  testWidgets('ホームから月額契約を始めたときは「チャットへ戻る」を出さない', (tester) async {
    await pumpApp(
      tester,
      FakeStudentApi(myBookings: const [], lessonCompletions: const []),
    );
    await registerAndBook(tester);
    await tapText(tester, 'ビデオ通話で受ける');
    await tapText(tester, '入室する');
    await tapText(tester, '通話を終了する');
    await recordAndSubscribe(tester);
    expect(find.text('チャットへ戻る'), findsNothing);
  });

  /// 体験を使い終えた（受けたレッスンがある）月額契約の前の生徒として登録し、ホームの「次のレッスンを予約する」でスロットを探す画面を開く。
  /// 通常の予約は 403 live_lesson_not_entitled（契約の後は [failures] から createBooking を外すと予約できる）
  Future<(FakeStudentApi, Map<String, StudentApiException>)>
  openSlotSearchBeforeSubscription(WidgetTester tester) async {
    final failures = <String, StudentApiException>{
      'createBooking': const StudentApiException(
        statusCode: 403,
        error: ApiError(
          code: ErrorCode.liveLessonNotEntitled,
          message: 'not entitled',
        ),
      ),
    };
    final api = FakeStudentApi(failures: failures);
    await pumpApp(tester, api);
    await tester.enterText(
      find.widgetWithText(TextFormField, 'メールアドレス'),
      'yamada@example.com',
    );
    await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
    await tapText(tester, 'テニス');
    await tapText(tester, '登録する');
    await tapText(tester, '次のレッスンを予約する');
    expect(find.text('スロットを探す'), findsOneWidget);
    return (api, failures);
  }

  testWidgets(
    'スロットを探す画面から月額契約を始めると、完了の画面の「スロットを探す画面へ戻る」でスロットに戻り、断りと「月額契約へ進む」が消え、予約に進める（#1783）',
    (tester) async {
      final (api, failures) = await openSlotSearchBeforeSubscription(tester);
      await tapText(tester, '予約する');
      expect(
        find.text('体験はすでに使っています。ビデオ通話のレッスンは月額契約を始めると予約できます。'),
        findsOneWidget,
      );

      await tapText(tester, '月額契約へ進む');
      expect(find.text('プランを選んでください'), findsOneWidget);
      // 契約の前（プランを選ぶ欄）には出さない
      expect(find.text('スロットを探す画面へ戻る'), findsNothing);
      await tapText(tester, '月額契約を始める');
      expect(find.text('月額契約を開始しました'), findsOneWidget);
      expect(find.text('スロットを探す画面へ戻る'), findsOneWidget);
      expect(find.text('チャットへ戻る'), findsNothing);
      failures.remove('createBooking');

      await tapText(tester, 'スロットを探す画面へ戻る');
      expect(find.text('スロットを探す'), findsOneWidget);
      expect(find.text('月額契約を開始しました'), findsNothing);
      expect(
        find.text('体験はすでに使っています。ビデオ通話のレッスンは月額契約を始めると予約できます。'),
        findsNothing,
      );
      expect(find.text('月額契約へ進む'), findsNothing);
      // 開く前のスポーツのスロットを開き直している
      expect(api.requests.whereType<Sport>().last, Sport.tennis);
      expect(find.text('予約する'), findsOneWidget);

      await tapText(tester, '予約する');
      final request = api.requests.last as CreateBookingRequest;
      expect(request.toJson(), {'slot_id': Fixtures.slotId, 'is_trial': false});
      expect(find.text('予約の確定待ち'), findsOneWidget);
    },
  );

  testWidgets('ホームから月額契約を始めたときは「スロットを探す画面へ戻る」を出さない（#1783）', (tester) async {
    await pumpApp(tester, FakeStudentApi(entitlement: null));
    await tester.enterText(
      find.widgetWithText(TextFormField, 'メールアドレス'),
      'yamada@example.com',
    );
    await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
    await tapText(tester, 'テニス');
    await tapText(tester, '登録する');
    await tapText(tester, '月額契約へ進む');
    await tapText(tester, '月額契約を始める');
    expect(find.text('月額契約を開始しました'), findsOneWidget);
    expect(find.text('スロットを探す画面へ戻る'), findsNothing);
    expect(find.text('チャットへ戻る'), findsNothing);
  });

  testWidgets('プロフィールから月額契約を始めたときは「スロットを探す画面へ戻る」を出さない（#1783）', (tester) async {
    await pumpApp(tester, FakeStudentApi(entitlement: null));
    await tester.enterText(
      find.widgetWithText(TextFormField, 'メールアドレス'),
      'yamada@example.com',
    );
    await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
    await tapText(tester, 'テニス');
    await tapText(tester, '登録する');
    await tester.tap(find.byTooltip('プロフィール'));
    await tester.pumpAndSettle();
    await tapText(tester, '月額契約へ進む');
    await tapText(tester, '月額契約を始める');
    expect(find.text('月額契約を開始しました'), findsOneWidget);
    expect(find.text('スロットを探す画面へ戻る'), findsNothing);
  });

  testWidgets('評価の画面から月額契約を始めたときは「スロットを探す画面へ戻る」を出さない（#1783）', (tester) async {
    await pumpApp(
      tester,
      FakeStudentApi(myBookings: const [], lessonCompletions: const []),
    );
    await registerAndBook(tester);
    await tapText(tester, 'ビデオ通話で受ける');
    await tapText(tester, '入室する');
    await tapText(tester, '通話を終了する');
    await recordAndSubscribe(tester);
    expect(find.text('スロットを探す画面へ戻る'), findsNothing);
  });

  testWidgets('チャットから月額契約を始めたときは「チャットへ戻る」だけを出し、「スロットを探す画面へ戻る」は出さない（#1783）', (
    tester,
  ) async {
    await writeBeforeSubscription(tester, 'フォームの相談です');
    await tapText(tester, '月額契約へ進む');
    await tapText(tester, '月額契約を始める');
    expect(find.text('月額契約を開始しました'), findsOneWidget);
    expect(find.text('チャットへ戻る'), findsOneWidget);
    expect(find.text('スロットを探す画面へ戻る'), findsNothing);
  });

  testWidgets('月額契約の前の生徒が月額契約の画面を開くと、プランを選べる（#1630）', (tester) async {
    final api = FakeStudentApi(
      myBookings: const [],
      lessonCompletions: const [],
    );
    await pumpApp(tester, api);
    await registerAndBook(tester);
    await tapText(tester, 'ビデオ通話で受ける');
    await tapText(tester, '入室する');
    await tapText(tester, '通話を終了する');
    await recordAndOpenSubscription(tester);

    expect(find.text('プランを選んでください'), findsOneWidget);
    expect(find.byType(RadioGroup<SubscriptionPlan>), findsOneWidget);
    expect(find.text('月額契約を始める'), findsOneWidget);
    expect(find.text('今の月額契約'), findsNothing);
    expect(api.calls, contains('listSubscriptionPlans'));
  });

  testWidgets('サーバーの受講権が月額の生徒が月額契約の画面を開くと、プランの欄を出さず今の契約を出す（ADR 0010。#1630）', (
    tester,
  ) async {
    final api = FakeStudentApi(
      myBookings: const [],
      lessonCompletions: const [],
      entitlement: Fixtures.subscriptionStarted.entitlement,
    );
    await pumpApp(tester, api);
    await registerAndBook(tester);
    await tapText(tester, 'ビデオ通話で受ける');
    await tapText(tester, '入室する');
    await tapText(tester, '通話を終了する');
    await recordAndOpenSubscription(tester);

    expect(find.text('今の月額契約'), findsOneWidget);
    expect(find.text('プラン: スタンダード'), findsOneWidget);
    expect(find.textContaining('今月のビデオ通話: '), findsOneWidget);
    expect(find.text('プランを選んでください'), findsNothing);
    expect(find.text('月額契約を始める'), findsNothing);
    expect(find.text('チャットへ戻る'), findsNothing);
    expect(api.calls, isNot(contains('listSubscriptionPlans')));
    expect(api.calls, isNot(contains('startSubscription')));
  });

  test('自分の予約は copyWith で読み取り専用にして持ち、外から書き換えられない', () {
    final source = [...Fixtures.myBookings];
    final state = StudentFlowState(step: FlowStep.myBookings)
        .copyWith(myBookings: source);
    source.clear();
    expect(state.myBookings, hasLength(Fixtures.myBookings.length));
    expect(
      () => state.myBookings!.add(Fixtures.myBookings.first),
      throwsUnsupportedError,
    );
  });

  test('自分の動画は、コンストラクタで直接渡しても copyWith で渡しても写して持ち、外から書き換えられない', () {
    // コンストラクタで直接渡した元のリストを後で変えても、状態は変わらない
    final direct = [...Fixtures.myVideos];
    final constructed = StudentFlowState(
      step: FlowStep.myVideos,
      myVideos: direct,
    );
    direct.clear();
    expect(constructed.myVideos, Fixtures.myVideos);
    expect(
      () => constructed.myVideos!.add(Fixtures.myVideos.first),
      throwsUnsupportedError,
    );
    expect(() => constructed.myVideos!.clear(), throwsUnsupportedError);
    // myVideos を渡さない copyWith でも、元のリストとのつながりは次の状態に残らない
    final next = constructed.copyWith(busy: true);
    direct.addAll(Fixtures.myVideos);
    expect(next.myVideos, Fixtures.myVideos);

    // copyWith で渡した元のリストを後で変えても、状態は変わらない
    final source = [...Fixtures.myVideos];
    final copied = StudentFlowState(step: FlowStep.myVideos)
        .copyWith(myVideos: source);
    source.clear();
    expect(copied.myVideos, Fixtures.myVideos);
    expect(() => copied.myVideos!.clear(), throwsUnsupportedError);
    // 渡さなければ未取得のまま
    expect(StudentFlowState().myVideos, isNull);
  });

  // ---- 送る前の相談を端末に残す（tk-127）。同じ MemorySessionStore / MemoryDraftStore を渡した新しい ProviderContainer で開き直しを再現する ----

  /// `main` と同じ順で開く（残した登録の結果を読んでから最初の画面を描く）。[session]・[drafts] を同じものにして開き直す
  Future<ProviderContainer> openWith(
    WidgetTester tester,
    FakeStudentApi api,
    MemorySessionStore session,
    MemoryDraftStore drafts,
  ) async {
    final container = ProviderContainer(
      overrides: [
        studentApiProvider.overrideWithValue(api),
        localMediaProvider.overrideWithValue(FakeLocalMedia()),
        sessionStoreProvider.overrideWithValue(session),
        draftStoreProvider.overrideWithValue(drafts),
      ],
    );
    addTearDown(container.dispose);
    container.read(studentFlowProvider.notifier).resumeSavedSession();
    await tester.pumpWidget(
      UncontrolledProviderScope(
        container: container,
        child: const StudentApp(),
      ),
    );
    await tester.pumpAndSettle();
    return container;
  }

  /// アプリバーのチャットから担当コーチのスレッドを開く
  Future<void> openCoachThread(WidgetTester tester) async {
    await tester.tap(find.byTooltip('チャット'));
    await tester.pumpAndSettle();
    await tapText(tester, '担当コーチ');
  }

  FakeStudentApi notEntitledApi() => FakeStudentApi(
    myBookings: const [],
    lessonCompletions: const [],
    failures: const {
      'sendMessage': StudentApiException(
        statusCode: 403,
        error: ApiError(
          code: ErrorCode.chatNotEntitled,
          message: 'not entitled',
        ),
      ),
    },
  );

  const draft = 'フォームの相談です';

  testWidgets(
    '送れなかった相談を残して開き直し、ホームから契約しても、アプリバーのチャットの同じスレッドに同じ相談と文字数があり送れる。完了に「チャットへ戻る」は出ない。送れたら開き直しても空（tk-127 (1)(2)(3)）',
    (tester) async {
      final session = MemorySessionStore();
      final drafts = MemoryDraftStore();
      await openWith(tester, notEntitledApi(), session, drafts);
      await registerAndBook(tester);
      await openCoachThread(tester);
      await tester.enterText(find.byType(TextField), draft);
      await tester.pump();
      await tapText(tester, '送信する');
      expect(find.text('チャットは月額契約を始めると使えます。'), findsOneWidget);
      // 端末に残っている（開き直しの土台）
      expect(drafts.read(Fixtures.studentId), {Fixtures.threadId: draft});

      // 開き直し（ホームから始まる。チャットも月額契約の段も戻らない）
      await openWith(
        tester,
        FakeStudentApi(myBookings: const [], lessonCompletions: const []),
        session,
        drafts,
      );
      expect(find.text('山田さん、こんにちは'), findsOneWidget);

      // ホーム（プロフィール）から月額契約を始める
      await tester.tap(find.byTooltip('プロフィール'));
      await tester.pumpAndSettle();
      await tapText(tester, '月額契約へ進む');
      await tapText(tester, '月額契約を始める');
      expect(find.text('月額契約を開始しました'), findsOneWidget);
      expect(find.text('チャットへ戻る'), findsNothing);

      // アプリバーのチャットで同じスレッドを開くと、同じ相談と文字数の表示がある
      await openCoachThread(tester);
      expect(messageField(tester), draft);
      expect(
        find.text('${draft.length}/${SendMessageRequest.maxBodyLength}'),
        findsOneWidget,
      );
      await tapText(tester, '送信する');
      expect(find.text(draft), findsOneWidget);
      expect(messageField(tester), '');
      expect(drafts.read(Fixtures.studentId), isEmpty);

      // 送れたあとの開き直しでも欄は空
      await openWith(
        tester,
        FakeStudentApi(myBookings: const [], lessonCompletions: const []),
        session,
        drafts,
      );
      await openCoachThread(tester);
      expect(messageField(tester), '');
      expect(
        find.text('0/${SendMessageRequest.maxBodyLength}'),
        findsOneWidget,
      );
      expect(drafts.read(Fixtures.studentId), isEmpty);
    },
  );

  testWidgets('開き直しで 401 なら DraftStore は消え、登録し直した人の欄に前の相談は出ない（tk-127 (5)）', (
    tester,
  ) async {
    final session = MemorySessionStore()
      ..save(
        SavedSession(accessToken: 'expired-token', student: Fixtures.student),
      );
    final drafts = MemoryDraftStore()
      ..save(Fixtures.studentId, {Fixtures.threadId: draft});
    final api = FakeStudentApi(
      failures: const {
        'getMyStudentProfile': StudentApiException(
          statusCode: 401,
          error: ApiError(
            code: ErrorCode.unauthorized,
            message: 'unauthorized',
          ),
        ),
      },
    );

    await openWith(tester, api, session, drafts);

    expect(find.text('アカウント登録'), findsOneWidget);
    expect(drafts.read(Fixtures.studentId), isEmpty);

    // 登録の画面のあと（見本のサーバーは同じ生徒 ID を返すので、消えていなければ出てしまう）
    await tester.enterText(
      find.widgetWithText(TextFormField, 'メールアドレス'),
      'yamada@example.com',
    );
    await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
    await tapText(tester, 'テニス');
    await tapText(tester, '登録する');
    expect(find.text('ホーム'), findsOneWidget);
    await openCoachThread(tester);
    expect(messageField(tester), '');
    expect(drafts.read(Fixtures.studentId), isEmpty);
  });

  testWidgets('通信の失敗（401 でない）で開き直したときは相談を消さず、欄に戻す（tk-127）', (tester) async {
    final session = MemorySessionStore()
      ..save(
        SavedSession(
          accessToken: Fixtures.registered.accessToken,
          student: Fixtures.student,
        ),
      );
    final drafts = MemoryDraftStore()
      ..save(Fixtures.studentId, {Fixtures.threadId: draft});
    await openWith(
      tester,
      FakeStudentApi(
        failures: const {
          'getMyStudentProfile': StudentApiException(
            statusCode: 500,
            error: ApiError(code: ErrorCode.unknown, message: 'error'),
          ),
        },
      ),
      session,
      drafts,
    );

    await openCoachThread(tester);
    expect(messageField(tester), draft);
    expect(drafts.read(Fixtures.studentId), {Fixtures.threadId: draft});
  });
}
