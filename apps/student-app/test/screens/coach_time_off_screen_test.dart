import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/server_clock.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/coach_profile.dart';
import 'package:rally_student_app/state/student_flow.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

/// コーチの紹介の「お休みの予定」の欄（student-sees-coach-time-off）。
/// 時計は [serverClockProvider] に [ServerClock] を差し替えて決め、日付は暦の日付のまま出す。
void main() {
  final home = StudentFlowState(
    step: FlowStep.home,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );

  const upcomingText = '5/12（火）から 5/18（月）までお休みです。';
  const duringText = '今はお休み中です。5/19（火）から再開します。';
  const bookingsUnchanged = 'すでに入っている予約は変わりません。';
  const failedText = 'お休みの予定を読み込めませんでした。「もう一度読み込む」で読み直せます。';
  const loadingText = 'お休みの予定を読み込んでいます…';

  /// ホームから「コーチを探す」→「佐藤」の紹介を、[now]（サーバーに合わせた今）で開く
  Future<ProviderContainer> openProfile(
    WidgetTester tester,
    FakeStudentApi api, {
    DateTime? now,
  }) async {
    await tester.binding.setSurfaceSize(const Size(800, 2400));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final clockNow = now ?? Fixtures.beforeTimeOff;
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: home,
      serverClock: ServerClock(() => clockNow),
    );
    await tapText(tester, 'コーチを探す');
    await tester.tap(find.text('佐藤').first);
    await tester.pumpAndSettle();
    return container;
  }

  FakeStudentApi apiWith(
    List<CoachTimeOffNotice> notices, {
    Map<String, StudentApiException> failures = const {},
  }) => FakeStudentApi(
    coachTimeOffNotices: notices,
    failures: failures,
    lessonMenus: {Fixtures.coachId: Fixtures.lessonMenus},
  );

  /// ほかの欄と空き枠への移動が今までどおり出て押せる
  Future<void> expectRestIntact(
    WidgetTester tester,
    ProviderContainer container,
  ) async {
    expect(find.text(Fixtures.coachBio), findsOneWidget);
    expect(find.text('自己紹介'), findsOneWidget);
    expect(find.text('★ 4.5（2 件）'), findsOneWidget);
    expect(find.text('評価'), findsOneWidget);
    expect(find.text('丁寧でした'), findsOneWidget);
    expect(find.text('レッスンメニュー'), findsOneWidget);
    expect(find.text('フォアハンドの基礎'), findsOneWidget);
    expect(find.text('お気に入りに入れる'), findsOneWidget);
    expect(find.text('このコーチの空き枠を見る'), findsOneWidget);
    await tapText(tester, 'このコーチの空き枠を見る');
    expect(container.read(studentFlowProvider).step, FlowStep.slotSearch);
    // 「お休み中」は空き枠の画面に書き足さない
    expect(find.textContaining('お休み'), findsNothing);
  }

  group('これからの予告', () {
    testWidgets('お気に入りボタンと「自己紹介」の間に、見出し・期間の文・期間・戻る日・ひとことと、末尾に 1 回だけ予約は変わらない旨が出る', (
      tester,
    ) async {
      final api = apiWith([Fixtures.timeOffNotice()]);
      final container = await openProfile(tester, api);

      expect(api.calls, contains('listCoachTimeOffNotices'));
      expect(api.requests, contains(Fixtures.coachId));
      expect(find.text('お休みの予定'), findsOneWidget);
      expect(find.text(upcomingText), findsOneWidget);
      expect(find.text(duringText), findsNothing);
      expect(find.text('期間'), findsOneWidget);
      expect(find.text('5/12（火）〜5/18（月）'), findsOneWidget);
      expect(find.text('戻る日'), findsOneWidget);
      expect(find.text('5/19（火）'), findsOneWidget);
      expect(find.text('ひとこと'), findsOneWidget);
      expect(find.text('体調を整えて戻ります'), findsOneWidget);
      expect(find.text(bookingsUnchanged), findsOneWidget);
      expect(find.textContaining('読み込めませんでした'), findsNothing);

      // 位置: お気に入りボタン → お休みの予定 → 自己紹介。予約は変わらない旨は欄の末尾（ひとことの下）
      final favorite = tester.getTopLeft(find.text('お気に入りに入れる')).dy;
      final heading = tester.getTopLeft(find.text('お休みの予定')).dy;
      final bio = tester.getTopLeft(find.text('自己紹介')).dy;
      expect(favorite, lessThan(heading));
      expect(heading, lessThan(tester.getTopLeft(find.text(upcomingText)).dy));
      expect(
        tester.getTopLeft(find.text('体調を整えて戻ります')).dy,
        lessThan(tester.getTopLeft(find.text(bookingsUnchanged)).dy),
      );
      expect(
        tester.getTopLeft(find.text(bookingsUnchanged)).dy,
        lessThan(bio),
      );
      await expectRestIntact(tester, container);
    });

    testWidgets('ひとこと（100 字）は折り返して全文が出る', (tester) async {
      final message = 'あ' * 100;
      await openProfile(
        tester,
        apiWith([Fixtures.timeOffNotice(message: message)]),
      );
      expect(find.text(message), findsOneWidget);
    });

    testWidgets('ひとこと（null）が無い予告では「ひとこと」の行が出ない（期間・戻る日は出る）', (tester) async {
      await openProfile(tester, apiWith([Fixtures.timeOffNotice(message: null)]));
      expect(find.text(upcomingText), findsOneWidget);
      expect(find.text('期間'), findsOneWidget);
      expect(find.text('戻る日'), findsOneWidget);
      expect(find.text('ひとこと'), findsNothing);
      expect(find.text('—'), findsNothing);
      expect(find.text(bookingsUnchanged), findsOneWidget);
    });

    testWidgets('ひとことが空の文字列でも「ひとこと」の行を出さない', (tester) async {
      await openProfile(tester, apiWith([Fixtures.timeOffNotice(message: '')]));
      expect(find.text('ひとこと'), findsNothing);
    });

    testWidgets('日付は returns_on・*_on の暦の日付のまま出す（starts_at・ends_at から数えず、戻る日も足し算しない）', (
      tester,
    ) async {
      // starts_at・ends_at の日本時間の日付は 5/13・5/19 だが、表示は *_on のとおり
      await openProfile(
        tester,
        apiWith([
          Fixtures.timeOffNotice(
            startsAt: '2026-05-12T20:00:00Z',
            endsAt: '2026-05-18T20:00:00Z',
            returnsOn: '2026-05-25',
          ),
        ]),
      );
      expect(find.text(upcomingText), findsOneWidget);
      expect(find.text('5/12（火）〜5/18（月）'), findsOneWidget);
      // サーバーが出した戻る日のまま（5/25 は月曜）
      expect(find.text('5/25（月）'), findsOneWidget);
      expect(find.text('5/19（火）'), findsNothing);
    });
  });

  group('お休み中', () {
    testWidgets('「今はお休み中です。M/D（曜）から再開します。」が先頭に出て、これからの文は出ない', (tester) async {
      final api = apiWith([Fixtures.timeOffNotice()]);
      final container = await openProfile(
        tester,
        api,
        now: Fixtures.duringTimeOff,
      );

      expect(find.text('お休みの予定'), findsOneWidget);
      expect(find.text(duringText), findsOneWidget);
      expect(find.text(upcomingText), findsNothing);
      expect(find.text('戻る日'), findsOneWidget);
      expect(find.text('5/19（火）'), findsOneWidget);
      expect(find.text(bookingsUnchanged), findsOneWidget);
      // 先頭: 見出しのすぐ下で、期間・戻る日の前
      expect(
        tester.getTopLeft(find.text(duringText)).dy,
        lessThan(tester.getTopLeft(find.text('期間')).dy),
      );
      // 休み中でも空き枠へ進める
      await expectRestIntact(tester, container);
    });

    for (final (label, now, expected) in [
      ('始まりの時刻の 1 ミリ秒前はこれから', DateTime.utc(2026, 5, 11, 14, 59, 59, 999), upcomingText),
      ('始まりの時刻ちょうどはお休み中', DateTime.utc(2026, 5, 11, 15), duringText),
      ('終わりの時刻の 1 ミリ秒前はお休み中', DateTime.utc(2026, 5, 18, 14, 59, 59, 999), duringText),
      ('終わりの時刻ちょうどは欄ごと出ない', DateTime.utc(2026, 5, 18, 15), null),
    ]) {
      testWidgets('同じデータで、今が $label', (tester) async {
        await openProfile(tester, apiWith([Fixtures.timeOffNotice()]), now: now);
        if (expected == null) {
          expect(find.text('お休みの予定'), findsNothing);
          expect(find.text(upcomingText), findsNothing);
          expect(find.text(duringText), findsNothing);
          expect(find.text(bookingsUnchanged), findsNothing);
        } else {
          expect(find.text(expected), findsOneWidget);
          expect(
            find.text(expected == upcomingText ? duringText : upcomingText),
            findsNothing,
          );
        }
      });
    }

    testWidgets('開いたままサーバーに合わせた今が進むと、読み直さずに表示が切り替わり、終わったものは消える', (
      tester,
    ) async {
      final api = apiWith([Fixtures.timeOffNotice()]);
      final container = await openProfile(tester, api);
      expect(find.text(upcomingText), findsOneWidget);
      api.calls.clear();

      final clock = container.read(serverClockProvider.notifier);
      clock.adjust(const Duration(days: 3));
      await tester.pumpAndSettle();
      expect(find.text(duringText), findsOneWidget);
      expect(find.text(upcomingText), findsNothing);

      clock.adjust(const Duration(days: 8));
      await tester.pumpAndSettle();
      expect(find.text('お休みの予定'), findsNothing);
      expect(find.text(duringText), findsNothing);
      expect(find.text(bookingsUnchanged), findsNothing);
      expect(api.calls, isEmpty);
      expect(find.text(Fixtures.coachBio), findsOneWidget);
    });
  });

  group('複数・予告なし', () {
    testWidgets('始まりの早い順に並び、お休み中のものが先頭で、予約は変わらない旨は欄の末尾に 1 回だけ', (tester) async {
      final api = apiWith([
        Fixtures.timeOffNotice(message: '一つ目'),
        Fixtures.timeOffNotice(
          noticeId: 'eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee',
          startsOn: '2026-06-01',
          endsOn: '2026-06-02',
          returnsOn: '2026-06-03',
          startsAt: '2026-05-31T15:00:00Z',
          endsAt: '2026-06-02T15:00:00Z',
          message: '二つ目',
        ),
      ]);
      await openProfile(tester, api, now: Fixtures.duringTimeOff);

      const second = '6/1（月）から 6/2（火）までお休みです。';
      expect(find.text('お休みの予定'), findsOneWidget);
      expect(find.text(duringText), findsOneWidget);
      expect(find.text(second), findsOneWidget);
      expect(find.text('6/3（水）'), findsOneWidget);
      expect(find.text('戻る日'), findsNWidgets(2));
      expect(find.text(bookingsUnchanged), findsOneWidget);

      final first = tester.getTopLeft(find.text(duringText)).dy;
      expect(first, lessThan(tester.getTopLeft(find.text('一つ目')).dy));
      expect(
        tester.getTopLeft(find.text('一つ目')).dy,
        lessThan(tester.getTopLeft(find.text(second)).dy),
      );
      expect(
        tester.getTopLeft(find.text(second)).dy,
        lessThan(tester.getTopLeft(find.text('二つ目')).dy),
      );
      expect(
        tester.getTopLeft(find.text('二つ目')).dy,
        lessThan(tester.getTopLeft(find.text(bookingsUnchanged)).dy),
      );
      expect(
        tester.getTopLeft(find.text(bookingsUnchanged)).dy,
        lessThan(tester.getTopLeft(find.text('自己紹介')).dy),
      );
    });

    testWidgets('今がどちらの前でもこれからの 2 件が早い順に並ぶ', (tester) async {
      await openProfile(
        tester,
        apiWith([
          Fixtures.timeOffNotice(),
          Fixtures.timeOffNotice(
            noticeId: 'eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee',
            startsOn: '2026-06-01',
            endsOn: '2026-06-02',
            returnsOn: '2026-06-03',
            startsAt: '2026-05-31T15:00:00Z',
            endsAt: '2026-06-02T15:00:00Z',
          ),
        ]),
      );
      expect(
        tester.getTopLeft(find.text(upcomingText)).dy,
        lessThan(
          tester.getTopLeft(find.text('6/1（月）から 6/2（火）までお休みです。')).dy,
        ),
      );
      expect(find.text(bookingsUnchanged), findsOneWidget);
    });

    testWidgets('0 件は見出しも欄も出ず、ほかの欄は今までどおり', (tester) async {
      final api = apiWith(const []);
      final container = await openProfile(tester, api);

      expect(api.calls, contains('listCoachTimeOffNotices'));
      expect(find.text('お休みの予定'), findsNothing);
      expect(find.text(bookingsUnchanged), findsNothing);
      expect(find.textContaining('お休み'), findsNothing);
      expect(find.textContaining('読み込'), findsNothing);
      await expectRestIntact(tester, container);
    });

    testWidgets('終わった予告だけ返ってきても欄ごと出さない', (tester) async {
      await openProfile(
        tester,
        apiWith([Fixtures.timeOffNotice()]),
        now: Fixtures.afterTimeOff,
      );
      expect(find.text('お休みの予定'), findsNothing);
      expect(find.text(bookingsUnchanged), findsNothing);
    });
  });

  group('読み込み中・失敗', () {
    testWidgets('読み込み中は見出しつきで欄の中に旨を出し、終わると予告に変わる', (tester) async {
      final gate = Completer<void>();
      final api = apiWith([Fixtures.timeOffNotice()])
        ..coachTimeOffNoticesGate = gate;
      await tester.binding.setSurfaceSize(const Size(800, 2400));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await pumpScreen(
        tester,
        const StudentFlowScreen(),
        api: api,
        initial: home,
        serverClock: ServerClock(() => Fixtures.beforeTimeOff),
      );
      await tapText(tester, 'コーチを探す');
      await tester.tap(find.text('佐藤').first);
      await tester.pump();
      await tester.pump();

      expect(find.text('お休みの予定'), findsOneWidget);
      expect(find.text(loadingText), findsOneWidget);
      expect(find.text(upcomingText), findsNothing);

      gate.complete();
      await tester.pumpAndSettle();
      expect(find.text(loadingText), findsNothing);
      expect(find.text(upcomingText), findsOneWidget);
    });

    for (final status in [500, 404]) {
      testWidgets('$status は欄の中に失敗の旨と「もう一度読み込む」を出し（予告なしにしない）、押すとこの欄だけ読み直す', (
        tester,
      ) async {
        final failures = {
          'listCoachTimeOffNotices': StudentApiException(statusCode: status),
        };
        final api = apiWith([Fixtures.timeOffNotice()], failures: failures);
        final container = await openProfile(tester, api);

        expect(find.text('お休みの予定'), findsOneWidget);
        expect(find.text(failedText), findsOneWidget);
        expect(find.text('もう一度読み込む'), findsOneWidget);
        expect(find.text(upcomingText), findsNothing);
        expect(find.text(bookingsUnchanged), findsNothing);
        expect(
          container.read(coachProfileProvider).failures,
          {CoachProfileSection.timeOffNotices},
        );
        // 直前の操作の失敗の文言にはしない。ほかの欄は崩れない
        expect(container.read(studentFlowProvider).errorMessage, isNull);
        expect(find.text(Fixtures.coachBio), findsOneWidget);
        expect(find.text('丁寧でした'), findsOneWidget);
        expect(find.text('フォアハンドの基礎'), findsOneWidget);
        expect(
          tester.getTopLeft(find.text('お休みの予定')).dy,
          lessThan(tester.getTopLeft(find.text('自己紹介')).dy),
        );

        failures.clear();
        api.calls.clear();
        await tapText(tester, 'もう一度読み込む');

        // 読み直すのはこの欄だけ
        expect(api.calls, ['listCoachTimeOffNotices']);
        expect(find.text(failedText), findsNothing);
        expect(find.text('もう一度読み込む'), findsNothing);
        expect(find.text(upcomingText), findsOneWidget);
        expect(find.text(bookingsUnchanged), findsOneWidget);
        await expectRestIntact(tester, container);
      });
    }

    testWidgets('通信の失敗（status なし）も欄の失敗で、読み直しても失敗ならそのまま残る', (tester) async {
      final api = apiWith(
        [Fixtures.timeOffNotice()],
        failures: {'listCoachTimeOffNotices': Fixtures.unreachable},
      );
      await openProfile(tester, api);
      expect(find.text(failedText), findsOneWidget);

      await tapText(tester, 'もう一度読み込む');
      expect(find.text(failedText), findsOneWidget);
      expect(find.text('もう一度読み込む'), findsOneWidget);
    });

    testWidgets('読み込めない欄があっても「このコーチの空き枠を見る」は押せる', (tester) async {
      final api = apiWith(
        [Fixtures.timeOffNotice()],
        failures: {'listCoachTimeOffNotices': const StudentApiException(statusCode: 500)},
      );
      final container = await openProfile(tester, api);
      await tapText(tester, 'このコーチの空き枠を見る');
      expect(container.read(studentFlowProvider).step, FlowStep.slotSearch);
    });

    testWidgets('401 は欄の失敗にしない（「読み込めませんでした」も「もう一度読み込む」も出さない）', (tester) async {
      final api = apiWith(
        [Fixtures.timeOffNotice()],
        failures: {'listCoachTimeOffNotices': const StudentApiException(statusCode: 401)},
      );
      final container = await openProfile(tester, api);

      expect(find.text(failedText), findsNothing);
      expect(find.textContaining('お休みの予定を読み込めませんでした'), findsNothing);
      expect(
        container.read(coachProfileProvider).failures,
        isNot(contains(CoachProfileSection.timeOffNotices)),
      );
    });

    testWidgets('予告だけ読めなくても、ほかの欄が 500 でもそれぞれの欄だけに旨を出す', (tester) async {
      final api = apiWith(
        [Fixtures.timeOffNotice()],
        failures: {
          'listCoachTimeOffNotices': const StudentApiException(statusCode: 500),
          'listCoachReviews': const StudentApiException(statusCode: 500),
        },
      );
      await openProfile(tester, api);
      expect(find.text(failedText), findsOneWidget);
      expect(find.text('最近の評価を読み込めませんでした。'), findsOneWidget);
      expect(find.text('もう一度読み込む'), findsNWidgets(2));
    });
  });
}
