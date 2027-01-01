import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/state/subscription.dart';
import 'package:rally_student_app/ui/components/booking_card.dart';
import 'package:rally_student_app/ui/components/notice.dart';
import 'package:rally_student_app/ui/components/rally_button.dart';
import 'package:rally_student_app/ui/labels.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

/// 「自分の予約」の「次までの練習」の段と「やったと記録する」（tk-151・t-759。設計書 §4.4・§6、承認済みデザイン S3、ADR 0024）。
///
/// 受け入れ条件（plan.md の番号）:
/// 1. これまでのカード（`practice`）と、これからのカード（`previous_practice`）の下に段が出る。本文は全文・改行のまま。これからの側はラベルの行に「・M/D（曜）のレッスンから」
/// 2. これからのカードから押しても、`previous_practice.booking_id` に送る。応答のあと 2 か所のタグとボタンが同じになる
/// 3. 状態: 送信中（押したボタンが無効）・やった・取り消し・失敗（ボタンの下の inline。タグとボタンは押す前のまま）
/// 4. D7: `practice`・`previous_practice` のキーが無い・null でも一覧が出て、段は出ない
/// 5. D4: 練習が無い・記録しなくても、確定・キャンセルの操作が今までどおり出て、促しが出ない
///
/// 約束（実装が満たす名前）: 段は今の「やりたいこと」の段と同じく、予約のまとまり（`ValueKey('my-booking-<bookingId>')`）の中に置く。
/// 記録・取り消しの応答の置き換えは `applyBookingPractice`（test/state/apply_booking_practice_test.dart）。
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

  const sectionLabel = '次までの練習';
  const markLabel = 'やったと記録する';
  const unmarkLabel = '記録を取り消す';
  const notYet = 'まだ';
  const markedNotice = 'やったと記録しました';
  const unmarkedNotice = '記録を取り消しました';
  const markFailed = '記録できませんでした。「やったと記録する」をもう一度押してください。';
  const unmarkFailed = '記録を取り消せませんでした。「記録を取り消す」をもう一度押してください。';
  const confirmLabel = '内容を確かめて確定する';
  const cancelLabel = 'この予約をキャンセルする';

  /// 端末のタイムゾーンで `M/D（曜）`（「やった 10/30（金）」「・10/28（水）のレッスンから」の日付）
  String mdw(DateTime v) {
    final local = v.toLocal();
    return '${local.month}/${local.day}（${'月火水木金土日'[local.weekday - 1]}）';
  }

  String plain(Text t) => t.data ?? t.textSpan?.toPlainText() ?? '';

  Finder blockOf(String id) => find.byKey(ValueKey('my-booking-$id'));
  Finder inBlock(String id, Finder f) =>
      find.descendant(of: blockOf(id), matching: f);
  Finder buttonIn(String id, String label) =>
      inBlock(id, find.widgetWithText(RallyButton, label));

  /// ラベルの行（「次までの練習」を含む 1 つの文字）。[suffix] を含むものに絞る
  Finder labelRow(String id, [String? suffix]) => inBlock(
    id,
    find.byWidgetPredicate(
      (w) =>
          w is Text &&
          plain(w).contains(sectionLabel) &&
          (suffix == null || plain(w).contains(suffix)),
    ),
  );

  double topOf(WidgetTester tester, Finder f) => tester.getTopLeft(f).dy;

  /// 残した回（これまで）の練習
  const pastId = 'past-1';
  const nextId = 'next-1';
  final pastStartsIn = const Duration(days: -9);
  final multiline = 'サーブのトスを 20 回\nフォアの素振り 50 回\n\n次は球出しで確かめる';

  /// 練習を残した回（これまで）と、同じコーチの次のカード（これから）。記録の宛先は [pastId]
  List<MyBooking> scenario({bool done = false, String? body}) {
    final practice = Fixtures.practice(
      body: body ?? multiline,
      done: done,
      doneAt: Fixtures.now,
    );
    return [
      Fixtures.myBooking(
        bookingId: nextId,
        startsIn: const Duration(days: 3),
        previousPractice: Fixtures.previousPractice(
          bookingId: pastId,
          startsIn: pastStartsIn,
          practice: practice,
        ),
      ),
      Fixtures.myBooking(
        bookingId: pastId,
        startsIn: pastStartsIn,
        practice: practice,
      ),
    ];
  }

  Future<FakeStudentApi> open(
    WidgetTester tester,
    List<MyBooking> bookings, {
    FakeStudentApi? api,
    bool omitPractice = false,
  }) async {
    final fake = api ?? FakeStudentApi(myBookings: bookings)
      ..omitPractice = omitPractice;
    await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: fake,
      initial: afterSubscription,
      subscription: subscribed,
    );
    await tester.binding.setSurfaceSize(const Size(800, 2400));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await tester.tap(find.byTooltip('自分の予約'));
    await tester.pumpAndSettle();
    return fake;
  }

  Future<void> tapIn(WidgetTester tester, String id, String label) async {
    final button = buttonIn(id, label);
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();
  }

  /// 2 か所（これまで・これから）のタグとボタンが、同じ表示になっていること
  void expectBothShow(
    String tag,
    String button, {
    required String absentButton,
  }) {
    for (final id in [pastId, nextId]) {
      expect(inBlock(id, find.text(tag)), findsOneWidget, reason: '$id: $tag');
      expect(buttonIn(id, button), findsOneWidget, reason: '$id: $button');
      expect(buttonIn(id, absentButton), findsNothing, reason: id);
    }
  }

  group('段の表示（条件 1）', () {
    testWidgets(
      'これまでのカードの下に、ラベル・本文（改行のまま全文）・「まだ」・「やったと記録する」を出す。「のレッスンから」は付けない',
      (tester) async {
        await open(tester, scenario());

        expect(labelRow(pastId), findsOneWidget);
        expect(inBlock(pastId, find.textContaining('のレッスンから')), findsNothing);
        // 本文は 1 つの文字として、改行を保って全文を出す（たたまない・省略しない）
        final body = inBlock(pastId, find.text(multiline));
        expect(body, findsOneWidget);
        final text = tester.widget<Text>(body);
        expect(text.maxLines, isNull);
        expect(text.overflow, isNot(TextOverflow.ellipsis));
        expect(inBlock(pastId, find.text(notYet)), findsOneWidget);
        expect(buttonIn(pastId, markLabel), findsOneWidget);
        expect(buttonIn(pastId, unmarkLabel), findsNothing);
        // 段はカードの下
        expect(
          topOf(tester, labelRow(pastId)),
          greaterThan(
            tester
                    .getBottomLeft(
                      inBlock(pastId, find.byType(RallyBookingCard)),
                    )
                    .dy -
                1,
          ),
        );
      },
    );

    testWidgets('300 文字の本文も、省略せず全文を出す', (tester) async {
      final long = List.generate(30, (i) => '行${i + 1}あいうえお').join('\n');
      final full = '${'あ' * 230}\n$long'.substring(0, 300);
      await open(tester, scenario(body: full));

      expect(inBlock(pastId, find.text(full)), findsOneWidget);
      expect(inBlock(nextId, find.text(full)), findsOneWidget);
    });

    testWidgets(
      'これからのカードの下に、ラベルの行に「・M/D（曜）のレッスンから」を続け、本文・タグ・ボタンを確定・キャンセルより上に並べる',
      (tester) async {
        await open(tester, scenario());

        final from = '・${mdw(Fixtures.now.add(pastStartsIn))}のレッスンから';
        expect(labelRow(nextId, from), findsOneWidget);
        expect(inBlock(nextId, find.text(multiline)), findsOneWidget);
        expect(inBlock(nextId, find.text(notYet)), findsOneWidget);
        expect(buttonIn(nextId, markLabel), findsOneWidget);
        final order = [
          topOf(tester, labelRow(nextId, from)),
          topOf(tester, inBlock(nextId, find.text(multiline))),
          topOf(tester, buttonIn(nextId, markLabel)),
          topOf(tester, inBlock(nextId, find.text(cancelLabel))),
        ];
        expect(order, [...order]..sort());
        expect(order.toSet(), hasLength(order.length));
      },
    );

    testWidgets(
      '記録済みは「やった M/D（曜）」と「記録を取り消す」を出し、「まだ」と「やったと記録する」は出さない（知らせは出さない）',
      (tester) async {
        await open(tester, scenario(done: true));

        for (final id in [pastId, nextId]) {
          expect(
            inBlock(id, find.text('やった ${mdw(Fixtures.now)}')),
            findsOneWidget,
            reason: id,
          );
          expect(buttonIn(id, unmarkLabel), findsOneWidget, reason: id);
          expect(buttonIn(id, markLabel), findsNothing, reason: id);
          expect(inBlock(id, find.text(notYet)), findsNothing, reason: id);
          expect(
            inBlock(id, find.text(markedNotice)),
            findsNothing,
            reason: id,
          );
        }
      },
    );

    testWidgets('練習の無いカード（キャンセル済みを含む）には段を出さない。練習を残した回のカードだけに出る', (
      tester,
    ) async {
      await open(tester, [
        ...scenario(),
        Fixtures.myBooking(
          bookingId: 'cancelled',
          startsIn: const Duration(days: -3),
          status: BookingStatus.cancelled,
        ),
        Fixtures.myBooking(
          bookingId: 'plain-upcoming',
          startsIn: const Duration(days: 5),
        ),
      ]);

      for (final id in ['cancelled', 'plain-upcoming']) {
        expect(
          inBlock(id, find.textContaining(sectionLabel)),
          findsNothing,
          reason: id,
        );
        expect(buttonIn(id, markLabel), findsNothing, reason: id);
      }
      expect(blockOf(pastId), findsOneWidget);
      expect(labelRow(pastId), findsOneWidget);
    });
  });

  group('記録・取り消し（条件 2・3）', () {
    testWidgets(
      'これからのカードから押すと、previous_practice.booking_id（残した回）に送る。次の回の ID では呼ばない',
      (tester) async {
        final api = await open(tester, scenario());

        await tapIn(tester, nextId, markLabel);

        expect(api.practiceMarkedBookingIds, [pastId]);
        expect(api.practiceUnmarkedBookingIds, isEmpty);
      },
    );

    testWidgets(
      'これからのカードから記録すると、2 か所ともタグ「やった」・「記録を取り消す」になり、押した所のボタンの下に「やったと記録しました」が出る',
      (tester) async {
        await open(tester, scenario());

        await tapIn(tester, nextId, markLabel);

        expectBothShow(
          'やった ${mdw(Fixtures.now)}',
          unmarkLabel,
          absentButton: markLabel,
        );
        final notice = inBlock(nextId, find.text(markedNotice));
        expect(notice, findsOneWidget);
        expect(
          topOf(tester, notice),
          greaterThan(topOf(tester, buttonIn(nextId, unmarkLabel))),
        );
        // 知らせは notice（成功）の部品で出す
        expect(
          find.ancestor(of: notice, matching: find.byType(Notice)),
          findsOneWidget,
        );
      },
    );

    testWidgets('これまでのカードから記録しても、同じ宛先に送り、2 か所が同じ表示になる。取り消しも同じ', (tester) async {
      final api = await open(tester, scenario());

      await tapIn(tester, pastId, markLabel);
      expect(api.practiceMarkedBookingIds, [pastId]);
      expectBothShow(
        'やった ${mdw(Fixtures.now)}',
        unmarkLabel,
        absentButton: markLabel,
      );
      expect(inBlock(pastId, find.text(markedNotice)), findsOneWidget);

      await tapIn(tester, pastId, unmarkLabel);
      expect(api.practiceUnmarkedBookingIds, [pastId]);
      expectBothShow(notYet, markLabel, absentButton: unmarkLabel);
      expect(inBlock(pastId, find.text(unmarkedNotice)), findsOneWidget);
      expect(inBlock(pastId, find.text(markedNotice)), findsNothing);
    });

    testWidgets('これからのカードから取り消すと、宛先は残した回で、2 か所が「まだ」に戻り「記録を取り消しました」が出る', (
      tester,
    ) async {
      final api = await open(tester, scenario(done: true));

      await tapIn(tester, nextId, unmarkLabel);

      expect(api.practiceUnmarkedBookingIds, [pastId]);
      expectBothShow(notYet, markLabel, absentButton: unmarkLabel);
      expect(inBlock(nextId, find.text(unmarkedNotice)), findsOneWidget);
    });

    testWidgets('ほかの回の練習は変わらない（宛先の 2 か所だけが替わる）', (tester) async {
      await open(tester, [
        ...scenario(),
        Fixtures.myBooking(
          bookingId: 'other-past',
          startsIn: const Duration(days: -20),
          practice: Fixtures.practice(body: '別の回の練習'),
        ),
      ]);

      await tapIn(tester, nextId, markLabel);

      expect(inBlock('other-past', find.text(notYet)), findsOneWidget);
      expect(buttonIn('other-past', markLabel), findsOneWidget);
      expect(inBlock('other-past', find.text(markedNotice)), findsNothing);
    });

    testWidgets('送信中は押したボタンが読み込み中で無効（二度押しても 1 回だけ送る）。応答が来ると「やった」になる', (
      tester,
    ) async {
      final gate = Completer<void>();
      final api = FakeStudentApi(myBookings: scenario())..practiceGate = gate;
      await open(tester, const [], api: api);
      // 支援技術からも押せない状態か（SemanticsHandle は try / finally で解放する）
      final handle = tester.ensureSemantics();
      try {
        final label = find.descendant(
          of: buttonIn(nextId, markLabel),
          matching: find.text(markLabel),
        );
        expect(
          tester
              .getSemantics(label)
              .getSemanticsData()
              .hasAction(SemanticsAction.tap),
          isTrue,
        );

        await tester.ensureVisible(buttonIn(nextId, markLabel));
        await tester.tap(buttonIn(nextId, markLabel));
        await tester.pump();

        expect(
          tester.widget<RallyButton>(buttonIn(nextId, markLabel)).loading,
          isTrue,
        );
        expect(
          tester
              .getSemantics(label)
              .getSemanticsData()
              .hasAction(SemanticsAction.tap),
          isFalse,
        );
        await tester.tap(buttonIn(nextId, markLabel), warnIfMissed: false);
        await tester.pump();
        expect(api.practiceMarkedBookingIds, [pastId]);
        // 応答が来るまで、タグは押す前のまま
        expect(inBlock(nextId, find.text(notYet)), findsOneWidget);

        gate.complete();
        await tester.pumpAndSettle();

        expect(api.practiceMarkedBookingIds, [pastId]);
        expect(buttonIn(nextId, unmarkLabel), findsOneWidget);
      } finally {
        handle.dispose();
      }
    });

    testWidgets('記録の失敗は、ボタンの下に inline の文言で残り、タグとボタンは押す前のまま。もう一方のカードも変わらない', (
      tester,
    ) async {
      final api = FakeStudentApi(myBookings: scenario())
        ..practiceFailures[pastId] = Fixtures.unreachable;
      await open(tester, const [], api: api);

      await tapIn(tester, nextId, markLabel);
      await tester.pump(const Duration(seconds: 10));

      expect(api.practiceMarkedBookingIds, [pastId]);
      final notice = inBlock(nextId, find.text(markFailed));
      expect(notice, findsOneWidget);
      expect(
        topOf(tester, notice),
        greaterThan(topOf(tester, buttonIn(nextId, markLabel))),
      );
      expectBothShow(notYet, markLabel, absentButton: unmarkLabel);
      expect(find.text(markedNotice), findsNothing);
      // 押し直せる。今度は通ると、失敗の文言は消える
      api.practiceFailures.clear();
      await tapIn(tester, nextId, markLabel);
      expect(find.text(markFailed), findsNothing);
      expectBothShow(
        'やった ${mdw(Fixtures.now)}',
        unmarkLabel,
        absentButton: markLabel,
      );
    });

    testWidgets('取り消しの失敗は、取り消しの文言で残り、「やった」と「記録を取り消す」は押す前のまま', (tester) async {
      final api = FakeStudentApi(myBookings: scenario(done: true))
        ..practiceFailures[pastId] = Fixtures.entitlementNotFound;
      await open(tester, const [], api: api);

      await tapIn(tester, pastId, unmarkLabel);

      expect(inBlock(pastId, find.text(unmarkFailed)), findsOneWidget);
      expect(find.text(markFailed), findsNothing);
      expectBothShow(
        'やった ${mdw(Fixtures.now)}',
        unmarkLabel,
        absentButton: markLabel,
      );
    });
  });

  group('項目が無い応答（D7）', () {
    testWidgets(
      'practice・previous_practice のキーが無い応答（omitPractice）でも一覧が出て、段（「次までの練習」・「まだ」・ボタン）は出ない',
      (tester) async {
        await open(tester, scenario(), omitPractice: true);

        expect(blockOf(nextId), findsOneWidget);
        expect(blockOf(pastId), findsOneWidget);
        expect(find.textContaining(sectionLabel), findsNothing);
        expect(find.text(markLabel), findsNothing);
        expect(find.text(unmarkLabel), findsNothing);
        expect(find.text(notYet), findsNothing);
        // これまでのカードには段のための「—」も出ない（「やりたいこと」の段はこれからのカードだけ）
        expect(inBlock(pastId, find.text('—')), findsNothing);
      },
    );

    testWidgets('見本の予約（項目を載せない）と null の応答でも、一覧が出て段は出ない', (tester) async {
      await open(tester, [
        ...Fixtures.myBookings,
        Fixtures.myBooking(
          bookingId: 'explicit-null',
          startsIn: const Duration(days: -4),
          practice: null,
          previousPractice: null,
        ),
      ]);

      expect(
        find.byKey(const ValueKey('my-booking-booking-later')),
        findsOneWidget,
      );
      expect(blockOf('explicit-null'), findsOneWidget);
      expect(find.textContaining(sectionLabel), findsNothing);
      expect(find.text(markLabel), findsNothing);
    });
  });

  group('今の操作は変えない（D4）', () {
    /// 開始まで 40 時間のこれからのカード。枠を使わずにキャンセルできる境目は開始の 24 時間前
    final starts = Fixtures.now.add(const Duration(hours: 40));
    final rule = freeCancelUntilLabel(
      starts.subtract(const Duration(hours: 24)),
    );

    for (final (title, status, withPractice, done) in [
      ('練習の無い確定待ちの', BookingStatus.pending, false, false),
      ('練習の無い確定済みの', BookingStatus.confirmed, false, false),
      ('前回の練習が「まだ」の確定待ちの', BookingStatus.pending, true, false),
      ('前回の練習を記録済みの確定済みの', BookingStatus.confirmed, true, true),
    ]) {
      testWidgets(
        '$titleカードにも、キャンセル規定の文・キャンセル${status == BookingStatus.pending ? '・確定' : ''}が今までどおり出る。練習の促しは出ない',
        (tester) async {
          final practice = Fixtures.practice(done: done);
          await open(tester, [
            Fixtures.myBooking(
              bookingId: nextId,
              startsIn: const Duration(hours: 40),
              status: status,
              previousPractice: withPractice
                  ? Fixtures.previousPractice(
                      bookingId: pastId,
                      practice: practice,
                    )
                  : null,
            ),
            if (withPractice)
              Fixtures.myBooking(
                bookingId: pastId,
                startsIn: pastStartsIn,
                practice: practice,
              ),
          ]);

          expect(inBlock(nextId, find.text(rule)), findsOneWidget);
          expect(inBlock(nextId, find.text(cancelLabel)), findsOneWidget);
          expect(
            inBlock(nextId, find.text(confirmLabel)),
            status == BookingStatus.pending ? findsOneWidget : findsNothing,
          );
          if (!withPractice) {
            // 残さない・記録しないことを促す文や段は、どこにも出ない
            expect(find.textContaining('練習'), findsNothing);
            expect(find.text(markLabel), findsNothing);
          }
        },
      );
    }

    testWidgets('練習を記録しても、同じカードの確定・キャンセルは残る', (tester) async {
      final practice = Fixtures.practice();
      await open(tester, [
        Fixtures.myBooking(
          bookingId: nextId,
          startsIn: const Duration(hours: 40),
          status: BookingStatus.pending,
          previousPractice: Fixtures.previousPractice(
            bookingId: pastId,
            practice: practice,
          ),
        ),
        Fixtures.myBooking(
          bookingId: pastId,
          startsIn: pastStartsIn,
          practice: practice,
        ),
      ]);

      await tapIn(tester, nextId, markLabel);

      expect(inBlock(nextId, find.text(rule)), findsOneWidget);
      expect(inBlock(nextId, find.text(confirmLabel)), findsOneWidget);
      expect(inBlock(nextId, find.text(cancelLabel)), findsOneWidget);
    });
  });
}
