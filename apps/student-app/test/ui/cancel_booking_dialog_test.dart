import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/student_cancel_answer.dart';
import 'package:rally_student_app/api/student_cancel_reason.dart';
import 'package:rally_student_app/ui/cancel_booking_dialog.dart';
import 'package:rally_student_app/ui/theme/rally_theme.dart';

/// 予約のキャンセルの確認（t-579 の画面 1）。画面ごとの動き（呼ばれる回数・失敗後の保持）は
/// my_bookings_screen_test・booking_pending_screen_test で確かめ、ここでは確認そのものの中身を確かめる。
void main() {
  const heading = '理由を教えてください（答えなくても進めます）';
  const chips = [
    '予定が合わなくなった',
    '体調やけが',
    'コーチと合わなかった',
    'アプリが使いにくい・うまく動かない',
    'そのほか',
  ];

  ({bool confirmed, StudentCancelAnswer? answer})? result;

  Future<void> open(WidgetTester tester, {StudentCancelAnswer? initial}) async {
    result = null;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildRallyTheme(),
        home: Builder(
          builder: (context) => Scaffold(
            body: TextButton(
              onPressed: () async {
                result = await showCancelBookingDialog(
                  context,
                  title: '予約をキャンセルしますか？',
                  body: '10:00-10:30 のテニスの予約をキャンセルします。',
                  confirmLabel: 'キャンセルする',
                  initial: initial,
                );
              },
              child: const Text('開く'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('開く'));
    await tester.pumpAndSettle();
  }

  testWidgets('題・本文・見出しと、チップ 5 つが決めた語と順で出る。一言の欄はまだ出ない', (tester) async {
    await open(tester);

    expect(find.text('予約をキャンセルしますか？'), findsOneWidget);
    expect(find.text('10:00-10:30 のテニスの予約をキャンセルします。'), findsOneWidget);
    expect(find.text(heading), findsOneWidget);
    for (final chip in chips) {
      expect(find.text(chip), findsOneWidget, reason: chip);
    }
    final xs = [
      for (final chip in chips) tester.getTopLeft(find.text(chip)),
    ];
    // 上から下、同じ行なら左から右の順で語の一覧どおり
    for (var i = 1; i < xs.length; i++) {
      final before = xs[i - 1];
      final after = xs[i];
      expect(
        after.dy > before.dy || (after.dy == before.dy && after.dx > before.dx),
        isTrue,
        reason: chips[i],
      );
    }
    expect(find.byType(TextField), findsNothing);
    expect(find.text('ご自由にどうぞ'), findsNothing);
  });

  testWidgets('何も選ばずに「キャンセルする」を押すと、確定して答えなし', (tester) async {
    await open(tester);
    await tester.tap(find.text('キャンセルする'));
    await tester.pumpAndSettle();

    expect(result!.confirmed, isTrue);
    expect(result!.answer, isNull);
  });

  testWidgets('「やめる」は確定せず、選んでいた理由も返さない', (tester) async {
    await open(tester);
    await tester.tap(find.text('体調やけが'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('やめる'));
    await tester.pumpAndSettle();

    expect(result!.confirmed, isFalse);
    expect(result!.answer, isNull);
  });

  testWidgets('「そのほか」のときだけ一言の欄が出る（ラベル・案内・500 字まで）。別のチップに替えると消え、一言は送らない', (
    tester,
  ) async {
    await open(tester);

    await tester.tap(find.text('そのほか'));
    await tester.pumpAndSettle();
    expect(find.byType(TextField), findsOneWidget);
    expect(find.text('ご自由にどうぞ'), findsOneWidget);
    expect(find.text('本部だけが読みます。500 字まで。'), findsOneWidget);
    expect(tester.widget<TextField>(find.byType(TextField)).maxLength, 500);

    await tester.enterText(find.byType(TextField), '書きかけ');
    await tester.pumpAndSettle();
    await tester.tap(find.text('体調やけが'));
    await tester.pumpAndSettle();
    expect(find.byType(TextField), findsNothing);

    await tester.tap(find.text('キャンセルする'));
    await tester.pumpAndSettle();
    expect(result!.answer!.reason, StudentCancelReason.illnessOrInjury);
    expect(result!.answer!.note, isNull);
  });

  testWidgets('選んだチップをもう一度押すと外れ、答えなしに戻る（一言の欄も消える）', (tester) async {
    await open(tester);
    await tester.tap(find.text('そのほか'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('そのほか'));
    await tester.pumpAndSettle();
    expect(find.byType(TextField), findsNothing);

    await tester.tap(find.text('キャンセルする'));
    await tester.pumpAndSettle();
    expect(result!.confirmed, isTrue);
    expect(result!.answer, isNull);
  });

  testWidgets('initial を渡すと、その選択と一言を入れた状態で開く', (tester) async {
    await open(
      tester,
      initial: StudentCancelAnswer(
        reason: StudentCancelReason.other,
        note: '仕事が忙しい',
      ),
    );

    expect(
      tester.widget<TextField>(find.byType(TextField)).controller!.text,
      '仕事が忙しい',
    );
    await tester.tap(find.text('キャンセルする'));
    await tester.pumpAndSettle();
    expect(result!.answer!.reason, StudentCancelReason.other);
    expect(result!.answer!.note, '仕事が忙しい');
  });

  testWidgets('読み上げの名前は題で、チップは選択の状態を持つボタンとして読まれる', (tester) async {
    final handle = tester.ensureSemantics();
    try {
      await open(tester);
      expect(
        find.bySemanticsLabel('予約をキャンセルしますか？'),
        findsWidgets,
      );
      await tester.tap(find.text('体調やけが'));
      await tester.pumpAndSettle();
      expect(find.bySemanticsLabel('体調やけが'), findsWidgets);
    } finally {
      handle.dispose();
    }
  });
}
