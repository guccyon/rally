import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/register_screen.dart';
import 'package:rally_student_app/state/student_flow.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

void main() {
  Future<void> fillForm(WidgetTester tester) async {
    await tester.enterText(
      find.widgetWithText(TextFormField, 'メールアドレス'),
      'yamada@example.com',
    );
    await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
    await tapText(tester, 'テニス');
  }

  testWidgets('登録すると registerAccount を呼び、ホームの欄を読んでホームに進む', (tester) async {
    final api = FakeStudentApi();
    final container = await pumpScreen(
      tester,
      const RegisterScreen(),
      api: api,
    );

    await fillForm(tester);
    await tapText(tester, '登録する');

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
    ]);
    final request = api.requests.first as RegisterAccountRequest;
    expect(request.toJson(), {
      'email': 'yamada@example.com',
      'display_name': '山田',
      'sport': 'tennis',
    });
    final state = container.read(studentFlowProvider);
    expect(state.step, FlowStep.home);
    expect(state.accessToken, Fixtures.registered.accessToken);
    expect(state.searchSport, isNull);
  });

  testWidgets('表示名欄の文字数の残りは、表示は 0/50 のまま、読み上げは日本語（#1521）', (
    tester,
  ) async {
    await pumpScreen(tester, const RegisterScreen(), api: FakeStudentApi());

    expect(find.text('0/50'), findsOneWidget);
    expect(find.bySemanticsLabel('残り 50 文字'), findsOneWidget);
    expect(find.bySemanticsLabel(RegExp('characters remaining')), findsNothing);

    await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
    await tester.pump();

    expect(find.text('2/50'), findsOneWidget);
    expect(find.bySemanticsLabel('残り 48 文字'), findsOneWidget);
  });

  testWidgets('水泳を選んで登録すると、水泳で登録し、ホームからスロットを探すと水泳で絞る', (tester) async {
    final api = FakeStudentApi();
    final container = await pumpScreen(
      tester,
      const RegisterScreen(),
      api: api,
    );

    await tester.enterText(
      find.widgetWithText(TextFormField, 'メールアドレス'),
      'yamada@example.com',
    );
    await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
    await tapText(tester, '水泳');
    await tapText(tester, '登録する');

    final request = api.requests.first as RegisterAccountRequest;
    expect(request.toJson()['sport'], 'swimming');
    await container.read(studentFlowProvider.notifier).goToSlotSearch();
    expect(api.calls.last, 'searchSlots');
    expect(api.requests.last, Sport.swimming);
    expect(api.requests.whereType<Sport>().last, Sport.swimming);
    expect(container.read(studentFlowProvider).searchSport, Sport.swimming);
  });

  testWidgets('未入力なら API を呼ばずに入力を促す', (tester) async {
    final api = FakeStudentApi();
    await pumpScreen(tester, const RegisterScreen(), api: api);

    await tapText(tester, '登録する');

    expect(api.calls, isEmpty);
    expect(find.text('メールアドレスを入力してください'), findsOneWidget);
    expect(find.text('表示名を入力してください'), findsOneWidget);
    expect(find.text('スポーツを選んでください'), findsOneWidget);
  });

  Future<void> submitWithEmail(WidgetTester tester, String email) async {
    await tester.enterText(
      find.widgetWithText(TextFormField, 'メールアドレス'),
      email,
    );
    await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
    await tapText(tester, 'テニス');
    await tapText(tester, '登録する');
  }

  testWidgets('@ の無いメールアドレスは、入力済みなので形の誤りを出し API を呼ばない（#1566）', (tester) async {
    final api = FakeStudentApi();
    await pumpScreen(tester, const RegisterScreen(), api: api);

    await submitWithEmail(tester, 'taro.example.com');

    expect(api.calls, isEmpty);
    expect(find.text('メールアドレスの形が正しくありません'), findsOneWidget);
    expect(find.text('メールアドレスを入力してください'), findsNothing);
  });

  testWidgets('@ が 2 つあるメールアドレスは、形の誤りを欄に出し API を呼ばない（#1566）', (tester) async {
    final api = FakeStudentApi();
    await pumpScreen(tester, const RegisterScreen(), api: api);

    await submitWithEmail(tester, 'taro@example.comtaro@example.com');

    expect(api.calls, isEmpty);
    expect(find.text('メールアドレスの形が正しくありません'), findsOneWidget);
    expect(find.text('入力内容を確かめてください。'), findsNothing);
  });

  testWidgets('形の誤りのメールアドレスはどれも API を呼ばず形の誤りを出す（#1566）', (tester) async {
    // backend の malformed_email_is_a_domain_error（空は別の試験）と同じ並び
    for (final email in [
      'taro',
      '@example.com',
      'taro@',
      'a@b@c',
      'ta ro@example.com',
    ]) {
      final api = FakeStudentApi();
      await pumpScreen(tester, const RegisterScreen(), api: api);

      await submitWithEmail(tester, email);

      expect(api.calls, isEmpty, reason: email);
      expect(
        find.text('メールアドレスの形が正しくありません'),
        findsOneWidget,
        reason: email,
      );
      expect(find.text('メールアドレスを入力してください'), findsNothing, reason: email);
    }
  });

  testWidgets('前後に空白のある正しいメールアドレスは、空白を除いて登録する（#1566）', (tester) async {
    final api = FakeStudentApi();
    await pumpScreen(tester, const RegisterScreen(), api: api);

    await submitWithEmail(tester, ' yamada@example.com ');

    expect(api.calls.first, 'registerAccount');
    final request = api.requests.first as RegisterAccountRequest;
    expect(request.toJson()['email'], 'yamada@example.com');
    expect(find.text('メールアドレスの形が正しくありません'), findsNothing);
  });

  testWidgets('登録済みのメールアドレスなら文言を出してこの画面に留まる', (tester) async {
    final api = FakeStudentApi(
      failures: {
        'registerAccount': const StudentApiException(
          statusCode: 409,
          error: ApiError(
            code: ErrorCode.emailAlreadyRegistered,
            message: 'email already registered',
          ),
        ),
      },
    );
    final container = await pumpScreen(
      tester,
      const RegisterScreen(),
      api: api,
    );

    await fillForm(tester);
    await tapText(tester, '登録する');

    expect(find.text('このメールアドレスはすでに登録されています。'), findsOneWidget);
    expect(container.read(studentFlowProvider).step, FlowStep.register);
  });
}
