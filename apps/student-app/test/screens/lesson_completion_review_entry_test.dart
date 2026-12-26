import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/screens/lesson_completion_screen.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/student_flow.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

/// #1784: 完了の記録の画面（記録前）から、返ってきた添削を読める入口「添削結果を見る」
void main() {
  final beforeRecordAsync = StudentFlowState(
    step: FlowStep.lessonCompletion,
    student: Fixtures.student,
    bookedSlot: Fixtures.slot,
    booking: Fixtures.bookingConfirmed,
    video: Fixtures.video,
    review: Fixtures.reviewReturned,
    completing: const AsyncLessonCompletion(videoId: Fixtures.videoId),
  );

  final afterCall = StudentFlowState(
    step: FlowStep.lessonCompletion,
    student: Fixtures.student,
    bookedSlot: Fixtures.slot,
    booking: Fixtures.bookingConfirmed,
    session: Fixtures.sessionEnded,
    completing: const LiveLessonCompletion(sessionId: Fixtures.sessionId),
  );

  testWidgets('動画の添削のあと、記録前に「添削結果を見る」の入口が出て、案内文は変わらない', (tester) async {
    await pumpScreen(
      tester,
      const LessonCompletionScreen(),
      api: FakeStudentApi(),
      initial: beforeRecordAsync,
    );

    expect(find.text('添削が返されました。'), findsOneWidget);
    expect(find.text('レッスンを受け終えたら、完了を記録してください。'), findsOneWidget);
    expect(find.text('添削結果を見る'), findsOneWidget);
    expect(find.text('完了を記録する'), findsOneWidget);
  });

  testWidgets('入口を押すと getVideoReview が呼ばれ、コーチの添削が出る', (tester) async {
    final api = FakeStudentApi(
      videoReviews: {Fixtures.videoId: Fixtures.reviewReturned},
    );
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: beforeRecordAsync,
    );
    api.calls.clear();

    await tapText(tester, '添削結果を見る');

    expect(api.calls, contains('getVideoReview'));
    expect(container.read(studentFlowProvider).step, FlowStep.myVideoReview);
    expect(find.text('コーチの添削'), findsOneWidget);
    expect(find.text('テイクバックをもう少し早く'), findsOneWidget);
  });

  testWidgets('添削結果を閉じると完了の記録の画面に戻り、「完了を記録する」で記録できる', (tester) async {
    final api = FakeStudentApi(
      videoReviews: {Fixtures.videoId: Fixtures.reviewReturned},
    );
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: beforeRecordAsync,
    );

    await tapText(tester, '添削結果を見る');
    expect(find.text('テイクバックをもう少し早く'), findsOneWidget);

    // 閉じる操作（添削結果の画面の閉じるボタン）
    await tester.tap(find.byTooltip('添削結果を閉じる'));
    await tester.pumpAndSettle();

    expect(container.read(studentFlowProvider).step, FlowStep.lessonCompletion);
    expect(find.text('添削が返されました。'), findsOneWidget);
    expect(find.text('完了を記録する'), findsOneWidget);
    expect(find.text('添削結果を見る'), findsOneWidget);

    api.requests.clear();
    await tapText(tester, '完了を記録する');
    final request = api.requests.last as AsyncLessonCompletion;
    expect(request.videoId, Fixtures.videoId);
    expect(container.read(studentFlowProvider).lesson, isNotNull);
  });

  testWidgets('ビデオ通話の完了では入口を出さない', (tester) async {
    await pumpScreen(
      tester,
      const LessonCompletionScreen(),
      api: FakeStudentApi(),
      initial: afterCall,
    );

    expect(find.text('通話が終わりました。'), findsOneWidget);
    expect(find.text('完了を記録する'), findsOneWidget);
    expect(find.text('添削結果を見る'), findsNothing);
  });

  testWidgets('記録したあとの表示には入口を出さない', (tester) async {
    await pumpScreen(
      tester,
      const LessonCompletionScreen(),
      api: FakeStudentApi(),
      initial: beforeRecordAsync,
    );

    await tapText(tester, '完了を記録する');

    expect(find.text('レッスンを評価する'), findsOneWidget);
    expect(find.text('添削結果を見る'), findsNothing);
  });
}
