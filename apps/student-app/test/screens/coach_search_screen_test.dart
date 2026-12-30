import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/coach_profile.dart';
import 'package:rally_student_app/state/coach_search.dart';
import 'package:rally_student_app/state/student_flow.dart';

import '../support/fake_student_api.dart';
import '../support/pump.dart';

void main() {
  final home = StudentFlowState(
    step: FlowStep.home,
    accessToken: Fixtures.registered.accessToken,
    student: Fixtures.student,
  );

  /// ホームを描き、「コーチを探す」で開く（応答を待つかは [settle]）
  Future<ProviderContainer> openCoachSearch(
    WidgetTester tester,
    FakeStudentApi api, {
    bool settle = true,
  }) async {
    final container = await pumpScreen(
      tester,
      const StudentFlowScreen(),
      api: api,
      initial: home,
    );
    final button = find.text('コーチを探す');
    await tester.ensureVisible(button);
    await tester.tap(button);
    if (settle) {
      await tester.pumpAndSettle();
    } else {
      await tester.pump();
    }
    return container;
  }


  const favoritesHeader = 'お気に入りのコーチ';
  const allHeader = 'すべてのコーチ';
  final sato = Fixtures.coachListings[0];
  final suzuki = Fixtures.coachListings[1];
  final takahashi = Fixtures.coachListings[2];

  FavoriteCoach favoriteOf(CoachListing c) =>
      Fixtures.favoriteCoach(coachId: c.coachId, displayName: c.displayName);

  /// 4 行以上の 2 つの欄が、遅延して作られず全部見える高さにする
  Future<void> tallSurface(WidgetTester tester) async {
    await tester.binding.setSurfaceSize(const Size(800, 2400));
    addTearDown(() => tester.binding.setSurfaceSize(null));
  }

  /// 欄の見出しの上端（無ければ null）
  double? headerTop(WidgetTester tester, String text) {
    final finder = find.text(text);
    return finder.evaluate().isEmpty
        ? null
        : tester.getTopLeft(finder).dy;
  }

  /// 行の表示名を、見出しの位置で上の欄と下の欄に分ける。下の見出しが無いときは全部を [all] に入れる
  ({List<String> favorites, List<String> all}) sections(WidgetTester tester) {
    final allTop = headerTop(tester, allHeader);
    final favorites = <String>[];
    final all = <String>[];
    for (final tile in tester.widgetList<ListTile>(find.byType(ListTile))) {
      final name = (tile.title! as Text).data!;
      final top = tester.getTopLeft(find.byWidget(tile)).dy;
      if (allTop != null && top < allTop) {
        favorites.add(name);
      } else {
        all.add(name);
      }
    }
    return (favorites: favorites, all: all);
  }

  /// 一覧の行の表示名を、上から順に
  List<String> rowNames(WidgetTester tester) => [
    for (final tile in tester.widgetList<ListTile>(
      find.descendant(of: find.byType(Card), matching: find.byType(ListTile)),
    ))
      (tile.title! as Text).data!,
  ];

  testWidgets('ホームから開くと生徒のスポーツのコーチをサーバーの並びのまま出し、行ごとに評価の平均と件数・メニューの数を出す', (
    tester,
  ) async {
    final api = FakeStudentApi();
    final container = await openCoachSearch(tester, api);

    expect(container.read(studentFlowProvider).step, FlowStep.coachSearch);
    // スポーツは省き、サーバーが生徒自身のスポーツで探す
    expect(api.calls.last, 'listCoachesForStudent');
    expect(api.requests.whereType<Sport>(), isEmpty);
    expect(find.text('テニスのコーチ'), findsOneWidget);
    expect(rowNames(tester), ['佐藤', '鈴木', '高橋']);
    expect(find.text('★ 4.3（12 件）・レッスンメニュー 2 件'), findsOneWidget);
    expect(find.text('★ 3.7（3 件）・レッスンメニュー 1 件'), findsOneWidget);
    // 評価が 0 件のコーチは「評価なし」
    expect(find.text('評価なし・レッスンメニュー 0 件'), findsOneWidget);
  });

  testWidgets('お気に入りのコーチの行にだけハートのしるしを付ける（上の欄の行と、全員の欄の行の両方）', (tester) async {
    final api = FakeStudentApi(favoriteCoaches: [Fixtures.favoriteCoach()]);
    await openCoachSearch(tester, api);

    // 鈴木の行は上の欄と全員の欄に 1 つずつ。佐藤・高橋の行にはハートが無い
    expect(find.byIcon(Icons.favorite), findsNWidgets(2));
    expect(
      find.descendant(
        of: find.ancestor(
          of: find.text('鈴木'),
          matching: find.byType(ListTile),
        ),
        matching: find.byIcon(Icons.favorite),
      ),
      findsNWidgets(2),
    );
  });

  testWidgets('読み込みの間は読み込み中の旨を出す', (tester) async {
    final gate = Completer<void>();
    final api = FakeStudentApi()..coachListingsGate = gate;
    await openCoachSearch(tester, api, settle: false);

    expect(find.text('コーチを読み込んでいます…'), findsOneWidget);
    expect(find.byType(LinearProgressIndicator), findsOneWidget);
    expect(find.byType(ListTile), findsNothing);

    gate.complete();
    await tester.pumpAndSettle();
    expect(find.text('コーチを読み込んでいます…'), findsNothing);
    expect(rowNames(tester), ['佐藤', '鈴木', '高橋']);
  });

  testWidgets('該当するコーチがいなければ 0 件の旨を出す', (tester) async {
    final api = FakeStudentApi(coachListings: const []);
    await openCoachSearch(tester, api);

    expect(find.text('まだこのスポーツのコーチはいません。'), findsOneWidget);
    expect(find.byType(ListTile), findsNothing);
  });

  testWidgets('読み込めなければその旨と読み直しのボタンを出し、読み直せたら一覧を出す', (tester) async {
    final failures = {
      'listCoachesForStudent': const StudentApiException(statusCode: 500),
    };
    final api = FakeStudentApi(failures: failures);
    final container = await openCoachSearch(tester, api);

    expect(find.text('コーチの一覧を読み込めませんでした。'), findsOneWidget);
    expect(find.byType(ListTile), findsNothing);
    // 画面の欄にだけ旨を出し、直前の操作の失敗の文言にはしない
    expect(container.read(studentFlowProvider).errorMessage, isNull);
    expect(container.read(coachSearchProvider).failed, isTrue);

    failures.clear();
    await tapText(tester, 'もう一度読み込む');

    expect(find.text('コーチの一覧を読み込めませんでした。'), findsNothing);
    expect(rowNames(tester), ['佐藤', '鈴木', '高橋']);
  });

  testWidgets('行を押すとそのコーチの紹介を開く', (tester) async {
    final api = FakeStudentApi();
    final container = await openCoachSearch(tester, api);
    api.calls.clear();
    api.requests.clear();

    await tapText(tester, '鈴木');

    expect(container.read(studentFlowProvider).step, FlowStep.coachProfile);
    expect(container.read(coachProfileProvider).coach?.displayName, '鈴木');
    expect(api.calls, contains('getCoachProfile'));
    expect(api.requests, contains(Fixtures.coachListings[1].coachId));
  });

  // --- お気に入りの欄（#1878） ---

  testWidgets('お気に入りがあれば、上に「お気に入りのコーチ」の欄、下に「すべてのコーチ」の欄を出し、全員の欄にもお気に入りを残す', (
    tester,
  ) async {
    await tallSurface(tester);
    final api = FakeStudentApi(favoriteCoaches: [favoriteOf(suzuki)]);
    await openCoachSearch(tester, api);

    expect(find.text(favoritesHeader), findsOneWidget);
    expect(find.text(allHeader), findsOneWidget);
    expect(
      headerTop(tester, favoritesHeader)!,
      lessThan(headerTop(tester, allHeader)!),
    );
    final rows = sections(tester);
    expect(rows.favorites, ['鈴木']);
    // 全員の欄は今までどおりサーバーの並びで、お気に入りも抜かない
    expect(rows.all, ['佐藤', '鈴木', '高橋']);
    // 一覧は 1 回の読み込みで両欄に使う（お気に入りの一覧を別に呼ばない）
    expect(api.calls.where((c) => c == 'listCoachesForStudent'), hasLength(1));
    expect(find.text('テニスのコーチ'), findsOneWidget);
  });

  testWidgets('上の欄のお気に入りは、入れた順でなくサーバーの評価の順に並べる', (tester) async {
    await tallSurface(tester);
    // お気に入りに入れたのは鈴木が先・佐藤があと。一覧の並び（佐藤、鈴木）に従う
    final api = FakeStudentApi(
      favoriteCoaches: [favoriteOf(suzuki), favoriteOf(sato)],
    );
    await openCoachSearch(tester, api);

    final rows = sections(tester);
    expect(rows.favorites, ['佐藤', '鈴木']);
    expect(rows.all, ['佐藤', '鈴木', '高橋']);
    expect(find.byIcon(Icons.favorite), findsNWidgets(4));
  });

  testWidgets('お気に入りが 0 人なら、上の欄も「すべてのコーチ」の見出しも出さず、今までどおり全員の一覧だけを出す', (
    tester,
  ) async {
    await tallSurface(tester);
    final api = FakeStudentApi();
    await openCoachSearch(tester, api);

    expect(find.text(favoritesHeader), findsNothing);
    expect(find.text(allHeader), findsNothing);
    expect(sections(tester).all, ['佐藤', '鈴木', '高橋']);
    expect(sections(tester).favorites, isEmpty);
    expect(find.byIcon(Icons.favorite), findsNothing);
  });

  testWidgets('全員がお気に入りなら、両方の欄に全員が並び、行を欄ごとに数えて重ならない', (tester) async {
    await tallSurface(tester);
    final api = FakeStudentApi(
      favoriteCoaches: [
        favoriteOf(sato),
        favoriteOf(suzuki),
        favoriteOf(takahashi),
      ],
    );
    await openCoachSearch(tester, api);

    final rows = sections(tester);
    expect(rows.favorites, ['佐藤', '鈴木', '高橋']);
    expect(rows.all, ['佐藤', '鈴木', '高橋']);
    expect(find.text(favoritesHeader), findsOneWidget);
    expect(find.text(allHeader), findsOneWidget);
    expect(find.byIcon(Icons.favorite), findsNWidgets(6));
  });

  testWidgets('上の欄の行を押しても全員の欄の行を押しても、そのコーチの紹介を開く', (tester) async {
    await tallSurface(tester);
    final api = FakeStudentApi(favoriteCoaches: [favoriteOf(suzuki)]);
    final container = await openCoachSearch(tester, api);
    api.calls.clear();
    api.requests.clear();

    // 鈴木の行は 2 つある。上の欄（先に出る方）を押す
    await tester.tap(find.text('鈴木').first);
    await tester.pumpAndSettle();

    expect(container.read(studentFlowProvider).step, FlowStep.coachProfile);
    expect(container.read(coachProfileProvider).coach?.displayName, '鈴木');
    expect(api.requests, contains(suzuki.coachId));

    await tester.tap(find.byTooltip('コーチの一覧に戻る'));
    await tester.pumpAndSettle();
    // 全員の欄（あとに出る方）の鈴木を押す
    await tester.tap(find.text('鈴木').last);
    await tester.pumpAndSettle();
    expect(container.read(studentFlowProvider).step, FlowStep.coachProfile);
    expect(container.read(coachProfileProvider).coach?.displayName, '鈴木');
  });

  testWidgets('紹介でお気に入りに入れて戻ると、読み直さずに上の欄へ入り（0 → 1 人で欄と見出しが出る）、外して戻ると欄ごと消える', (
    tester,
  ) async {
    await tallSurface(tester);
    final api = FakeStudentApi();
    await openCoachSearch(tester, api);
    expect(find.text(favoritesHeader), findsNothing);

    await tapText(tester, '鈴木');
    api.calls.clear();
    await tapText(tester, 'お気に入りに入れる');
    await tester.tap(find.byTooltip('コーチの一覧に戻る'));
    await tester.pumpAndSettle();

    // 一覧は読み直さない
    expect(api.calls, ['addFavoriteCoach']);
    expect(find.text(favoritesHeader), findsOneWidget);
    expect(find.text(allHeader), findsOneWidget);
    var rows = sections(tester);
    expect(rows.favorites, ['鈴木']);
    // 全員の欄は行の位置もそのまま、ハートだけが付く
    expect(rows.all, ['佐藤', '鈴木', '高橋']);
    expect(find.byIcon(Icons.favorite), findsNWidgets(2));

    // 上の欄の鈴木を開いて外すと、1 → 0 人で上の欄も見出しも消える
    await tester.tap(find.text('鈴木').first);
    await tester.pumpAndSettle();
    api.calls.clear();
    await tapText(tester, 'お気に入りから外す');
    await tester.tap(find.byTooltip('コーチの一覧に戻る'));
    await tester.pumpAndSettle();

    expect(api.calls, ['removeFavoriteCoach']);
    expect(find.text(favoritesHeader), findsNothing);
    expect(find.text(allHeader), findsNothing);
    rows = sections(tester);
    expect(rows.favorites, isEmpty);
    expect(rows.all, ['佐藤', '鈴木', '高橋']);
    expect(find.byIcon(Icons.favorite), findsNothing);
  });

  testWidgets('読み込み中は欄の見出しを出さない（お気に入りがあっても）', (tester) async {
    final gate = Completer<void>();
    final api = FakeStudentApi(favoriteCoaches: [favoriteOf(suzuki)])
      ..coachListingsGate = gate;
    await openCoachSearch(tester, api, settle: false);

    expect(find.text('コーチを読み込んでいます…'), findsOneWidget);
    expect(find.text(favoritesHeader), findsNothing);
    expect(find.text(allHeader), findsNothing);
    gate.complete();
    await tester.pumpAndSettle();
  });

  testWidgets('読み込めなかったときは欄の見出しも一覧も出さない（お気に入りがあっても）', (tester) async {
    final api = FakeStudentApi(
      favoriteCoaches: [favoriteOf(suzuki)],
      failures: {
        'listCoachesForStudent': const StudentApiException(statusCode: 500),
      },
    );
    await openCoachSearch(tester, api);

    expect(find.text('コーチの一覧を読み込めませんでした。'), findsOneWidget);
    expect(find.text(favoritesHeader), findsNothing);
    expect(find.text(allHeader), findsNothing);
    expect(find.byType(ListTile), findsNothing);
  });

  testWidgets('コーチが 0 人のときは欄の見出しを出さず、一文だけを出す', (tester) async {
    await openCoachSearch(tester, FakeStudentApi(coachListings: const []));

    expect(find.text('まだこのスポーツのコーチはいません。'), findsOneWidget);
    expect(find.text(favoritesHeader), findsNothing);
    expect(find.text(allHeader), findsNothing);
  });

  testWidgets('アプリバーの「ホーム」でホームに戻る', (tester) async {
    final api = FakeStudentApi();
    final container = await openCoachSearch(tester, api);

    await tester.tap(find.byTooltip('ホーム'));
    await tester.pumpAndSettle();

    expect(container.read(studentFlowProvider).step, FlowStep.home);
  });
}
