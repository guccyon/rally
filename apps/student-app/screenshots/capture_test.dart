// 画面のキャプチャ。テストではなく、PR の前後で見た目を比べるための撮影。
//
//   SCREENSHOT_DIR=screenshots/out flutter test screenshots/
//
// SCREENSHOT_DIR がないときは何もしない（`flutter test` の既定の対象 test/ にも入れていない）。
// 画面ごとに <id>.png と <id>.json（題名・取れたか）を書き、比較の道具（tools/screenshots）が読む。
// アプリ全体（StudentApp）を API のモック（test/support の FakeStudentApi）で動かし、画面を押してたどる。
// 画面を足したり、たどり方（押す文言）を変えたりしたら、下の screens を直す。
// id はファイル名と前後の突き合わせに使うので変えない（変えると「消えた画面」と「新しい画面」になる）。
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/app.dart';
import 'package:rally_student_app/device/local_media.dart';
import 'package:rally_student_app/screens/design_catalog_screen.dart';
import 'package:rally_student_app/screens/student_flow_screen.dart';
import 'package:rally_student_app/state/prejoin_check.dart';
import 'package:rally_student_app/state/student_flow.dart';
import 'package:rally_student_app/ui/theme/rally_tokens.dart';

import '../test/support/fake_local_media.dart';
import '../test/support/fake_student_api.dart';
import '../test/support/pump.dart';

typedef Navigate = Future<void> Function(WidgetTester tester);

class Screen {
  const Screen(
    this.id,
    this.title,
    this.navigate, {
    this.home,
    this.media,
    this.api,
    this.width,
  });
  final String id;
  final String title;
  final Navigate navigate;

  /// 最初の画面（なければアプリの画面の流れ）
  final Widget? home;

  /// 端末のカメラ・マイク・スピーカー（なければどれも使える作り物の端末）
  final FakeLocalMedia Function()? media;

  /// API のモック（なければ [_api]）
  final FakeStudentApi Function()? api;

  /// 画面の幅（論理ピクセル。なければ [_defaultWidth]）
  final double? width;
}

/// 既定の画面の幅（論理ピクセル）
const _defaultWidth = 390.0;

/// 画面の高さ（論理ピクセル）。幅を変えても揃える
const _height = 844.0;

/// 今の時刻。撮るたびに [Fixtures.now]（予約したスロットの 2 日前）に戻し、入室前チェックをたどるときは [_setNow] で進める
var _now = Fixtures.now;

/// 今の時刻を [now] に進め、時刻で切り替わる表示（入室前チェックの入口・入室の帯）を描き直す
Future<void> _setNow(WidgetTester tester, DateTime now) async {
  _now = now;
  await tester.pump(const Duration(seconds: 1));
  await tester.pumpAndSettle();
}

/// 開始の 2 分 48 秒前（入室前チェックの画面の仕様の代表の「あと 2:48」）
final _beforeStart = Fixtures.slot.startsAt.subtract(
  const Duration(minutes: 2, seconds: 48),
);

Future<void> _register(WidgetTester tester) async {
  await tester.enterText(
    find.widgetWithText(TextFormField, 'メールアドレス'),
    'yamada@example.com',
  );
  await tester.enterText(find.widgetWithText(TextFormField, '表示名'), '山田');
  await tapText(tester, 'テニス');
  await tapText(tester, '登録する');
}

Future<void> _tapTooltip(WidgetTester tester, String tooltip) async {
  await tester.tap(find.byTooltip(tooltip));
  await tester.pumpAndSettle();
}

/// 縦に長い画面を、画面の高さを伸ばして下まで 1 枚に収める。
Future<void> _showWholePage(WidgetTester tester) async {
  final position = tester
      .state<ScrollableState>(find.byType(Scrollable).first)
      .position;
  final ratio = tester.view.devicePixelRatio;
  final size = tester.view.physicalSize / ratio;
  tester.view.physicalSize =
      Size(size.width, size.height + position.maxScrollExtent) * ratio;
  await tester.pumpAndSettle();
}

/// 既定の [_api] の生徒は予約があり体験予約を使っているので、ボタンは「予約する」
Future<void> _toBooking(WidgetTester tester) async {
  await _register(tester);
  await tapText(tester, 'スロットを探して予約する');
  await tapText(tester, '予約する');
}

Future<void> _toConfirmed(WidgetTester tester) async {
  await _toBooking(tester);
  await tapText(tester, '予約を確定する');
}

/// 予約の確定から、[now]（開始 5 分前より後）に入室前チェックを開く
Future<void> _toPrejoin(WidgetTester tester, DateTime now) async {
  await _toConfirmed(tester);
  await _setNow(tester, now);
  await tapText(tester, 'ビデオ通話で受ける');
}

/// 開始時刻に入室前チェックから入室する
Future<void> _toLiveLesson(WidgetTester tester) async {
  await _toPrejoin(tester, Fixtures.slot.startsAt);
  await tapText(tester, '入室する');
}

Future<void> _toCompletion(WidgetTester tester) async {
  await _toLiveLesson(tester);
  await tapText(tester, '通話を終了する');
}

Future<void> _toReview(WidgetTester tester) async {
  await _toCompletion(tester);
  await tapText(tester, '完了を記録する');
  await tapText(tester, 'レッスンを評価する');
}

final screens = <Screen>[
  Screen('register', 'アカウント登録', (_) async {}),
  // デザインシステムの部品のカタログ（アプリの流れからは開けない）。部品が変わるとここに出る
  Screen(
    'design-catalog',
    'デザインシステム: 部品のカタログ',
    _showWholePage,
    home: const DesignCatalogScreen(),
  ),
  Screen('home', 'ホーム', _register),
  // ホームの「次にやること」（1 件目をカード、2 件目からを行。サーバーが返した順のまま）
  Screen(
    'home-next-actions',
    'ホーム: 次にやること',
    _register,
    api: () => _api()
      ..nextActions.addAll([
        Fixtures.nextConfirmBooking,
        Fixtures.nextRecordAsyncCompletion,
        Fixtures.nextVideoReviewInProgress,
      ]),
  ),
  Screen(
    'home-next-actions-failed',
    'ホーム: 次にやることを読めない',
    _register,
    api: () => _api(failures: {'getMyNextActions': Fixtures.unreachable}),
  ),
  // 見本の一覧にはお気に入り（鈴木）がいるので、上の「お気に入りのコーチ」欄と下の「すべてのコーチ」欄が撮れる
  Screen('coach-search', 'コーチを探す', (t) async {
    await _register(t);
    await tapText(t, 'コーチを探す');
  }),
  Screen('coach-profile', 'コーチの紹介', (t) async {
    await _register(t);
    await tapText(t, 'コーチを探す');
    await tapText(t, Fixtures.coachListings.first.displayName);
  }),
  // コーチに休みの予告がある（お休み中とこれからを 1 件ずつ。今は Fixtures.now = 日本時間 10/26 12:00）
  Screen(
    'coach-profile-time-off',
    'コーチの紹介: お休みの予定',
    (t) async {
      await _register(t);
      await tapText(t, 'コーチを探す');
      await tapText(t, Fixtures.coachListings.first.displayName);
    },
    api: () => _api(
      timeOffNotices: [
        Fixtures.timeOffNotice(
          noticeId: 'dddddddd-dddd-4ddd-8ddd-ddddddddddd1',
          startsOn: '2026-10-24',
          endsOn: '2026-10-28',
          returnsOn: '2026-10-29',
          startsAt: '2026-10-23T15:00:00Z',
          endsAt: '2026-10-28T15:00:00Z',
          message: '体調を整えて戻ります',
        ),
        Fixtures.timeOffNotice(
          noticeId: 'dddddddd-dddd-4ddd-8ddd-ddddddddddd2',
          startsOn: '2026-11-10',
          endsOn: '2026-11-16',
          returnsOn: '2026-11-17',
          startsAt: '2026-11-09T15:00:00Z',
          endsAt: '2026-11-16T15:00:00Z',
          message: null,
        ),
      ],
    ),
  ),
  Screen('slot-search', 'スロットを探す', (t) async {
    await _register(t);
    await tapText(t, 'スロットを探して予約する');
  }),
  // 予約も受けたレッスンもまだない生徒（サーバーの trial_available が true なので「体験予約する」）
  Screen('slot-search-trial', 'スロットを探す: 体験予約', (t) async {
    await _register(t);
    await tapText(t, 'スロットを探して予約する');
  }, api: () => _api(myBookings: const [], lessonCompletions: const [])),
  // 体験を使った月額契約の前の生徒の通常の予約が断られた（403 live_lesson_not_entitled。「月額契約へ進む」を出す。#1656）
  Screen(
    'slot-search-not-entitled',
    'スロットを探す: 月額契約の前で予約できない',
    (t) async {
      await _register(t);
      await tapText(t, 'スロットを探して予約する');
      await tapText(t, '予約する');
    },
    api: () => _api(
      failures: const {
        'createBooking': StudentApiException(
          statusCode: 403,
          error: ApiError(
            code: ErrorCode.liveLessonNotEntitled,
            message: 'not entitled',
          ),
        ),
      },
    ),
  ),
  Screen('slot-search-coach', 'スロットを探す: コーチで絞る', (t) async {
    await _register(t);
    await tapText(t, 'コーチを探す');
    await tapText(t, Fixtures.coachListings.first.displayName);
    await tapText(t, 'このコーチの空き枠を見る');
  }),
  Screen('booking-pending', '予約の確定待ち', _toBooking),
  // 「この予約をキャンセルする」を押した確認（理由のチップは未選択）
  Screen('booking-pending-cancel-confirm', '予約の確定待ち: キャンセルの確認', (t) async {
    await _toBooking(t);
    await tapText(t, 'この予約をキャンセルする');
  }),
  // 開始 5 分前より早い（「ビデオ通話で受ける」は押せず、開ける時刻を出す）
  Screen('booking-confirmed', '予約の確定', _toConfirmed),
  Screen('booking-confirmed-prejoin-open', '予約の確定: 入室前チェックを開ける', (t) async {
    await _toConfirmed(t);
    await _setNow(t, prejoinCheckOpensAt(Fixtures.slot.startsAt));
  }),
  Screen('prejoin-check', '入室前チェック: 開始前', (t) async {
    await _toPrejoin(t, _beforeStart);
    await _showWholePage(t);
  }),
  Screen(
    'prejoin-check-waiting',
    '入室前チェック: 許可を待っている',
    (t) => _toPrejoin(t, _beforeStart),
    media: () => FakeLocalMedia()..permissionGate = Completer<void>(),
  ),
  Screen('prejoin-check-off', '入室前チェック: カメラ・マイクを切っている', (t) async {
    await _toPrejoin(t, _beforeStart);
    await tapText(t, 'カメラを切る');
    await tapText(t, 'マイクを切る');
    await _showWholePage(t);
  }),
  Screen('prejoin-check-tone', '入室前チェック: 試し音を鳴らしている', (t) async {
    await _toPrejoin(t, _beforeStart);
    await _showWholePage(t);
    await tapText(t, 'スピーカーを試す');
  }),
  Screen(
    'prejoin-check-denied',
    '入室前チェック: 許可を断られた',
    (t) async {
      await _toPrejoin(t, _beforeStart);
      await _showWholePage(t);
    },
    media: () => FakeLocalMedia(
      camera: MediaDeviceStatus.denied,
      mic: MediaDeviceStatus.denied,
    ),
  ),
  Screen('prejoin-check-nodevice', '入室前チェック: カメラがない', (t) async {
    await _toPrejoin(t, _beforeStart);
    await _showWholePage(t);
  }, media: () => FakeLocalMedia(camera: MediaDeviceStatus.missing)),
  Screen('prejoin-check-ready', '入室前チェック: 開始時刻になった', (t) async {
    await _toPrejoin(t, _beforeStart);
    await _setNow(t, Fixtures.slot.startsAt);
    await _showWholePage(t);
  }),
  Screen(
    'prejoin-check-failed',
    '入室前チェック: 入室に失敗した',
    (t) async {
      await _toPrejoin(t, Fixtures.slot.startsAt);
      await tapText(t, '入室する');
      await _showWholePage(t);
    },
    api: () => _api(
      failures: {
        'startLiveLessonSession': const StudentApiException(
          statusCode: 409,
          error: ApiError(
            code: ErrorCode.slotNotStarted,
            message: 'slot has not started',
          ),
        ),
      },
    ),
  ),
  Screen('live-lesson', 'ビデオ通話', _toLiveLesson),
  Screen(
    'live-lesson-awaiting-coach',
    'ビデオ通話: コーチの入室を待っている',
    _toLiveLesson,
    api: () => _api()..liveSession = Fixtures.sessionAwaitingCoach,
  ),
  Screen('live-lesson-coach-joined', 'ビデオ通話: 待っているあいだにコーチが入室した', (t) async {
    await _toLiveLesson(t);
    // 待機のあいだの取り直し（getLiveLessonSession）でコーチの入室を知る
    final api = ProviderScope.containerOf(
      t.element(find.byType(StudentApp)),
    ).read(studentApiProvider) as FakeStudentApi;
    api.liveSession = Fixtures.sessionInProgress;
    await t.pump(liveLessonAwaitingCoachRefetchInterval);
  }, api: () => _api()..liveSession = Fixtures.sessionAwaitingCoach),
  Screen('live-lesson-back-confirm', 'ビデオ通話: 「戻る」で出す終了の確認', (t) async {
    await _toLiveLesson(t);
    // ブラウザー・端末の「戻る」（通話の画面にとどまり、通話を終えるかを確かめる。#1519）
    await t
        .widget<Router<Object>>(find.byType(Router<Object>))
        .routerDelegate
        .popRoute();
  }),
  Screen('video-submit', '動画を送る', (t) async {
    await _toConfirmed(t);
    await tapText(t, '動画を送って添削を受ける');
  }),
  Screen('lesson-completion', 'レッスンの完了', _toCompletion),
  // 動画の添削から来た完了の記録（記録前）。「添削結果を見る」の入口が出る（#1784）
  Screen('lesson-completion-async', 'レッスンの完了: 動画の添削から', (t) async {
    await _register(t);
    await tapText(t, '完了の記録へ進む');
  }, api: () => _api(nextActions: [Fixtures.nextRecordAsyncCompletion])),
  Screen('lesson-review', 'レッスンの評価', _toReview),
  // 月額契約の前の生徒（getMyEntitlement が 404）。プランを選ぶ画面
  Screen('subscription', '月額契約', (t) async {
    await _toReview(t);
    await tapText(t, '月額契約へ進む');
  }, api: () => _api(subscribed: false)),
  // サーバーの受講権が月額の生徒（別のタブなどで契約済み）。プランの欄を出さず今の契約を出す（ADR 0010。#1620）
  Screen('subscription-active', '月額契約: 契約済み', (t) async {
    await _toReview(t);
    await tapText(t, '月額契約へ進む');
  }),
  // 幅違い（360・402）。タイトルの出方と overflow（出ると撮影が失敗する）を、既定の 390 と並べて確かめる
  for (final width in [360.0, 402.0]) ...[
    Screen('coach-search-w${width.round()}', 'コーチを探す（幅 ${width.round()}）', (
      t,
    ) async {
      await _register(t);
      await tapText(t, 'コーチを探す');
    }, width: width),
    Screen(
      'subscription-w${width.round()}',
      '月額契約（幅 ${width.round()}）',
      (t) async {
        await _toReview(t);
        await tapText(t, '月額契約へ進む');
      },
      width: width,
      api: () => _api(subscribed: false),
    ),
  ],
  Screen('message-threads', 'チャット: スレッドの一覧', (t) async {
    await _register(t);
    await _tapTooltip(t, 'チャット');
  }),
  Screen('messages', 'チャット: メッセージ', (t) async {
    await _register(t);
    await _tapTooltip(t, 'チャット');
    await tapText(t, '担当コーチ');
  }),
  // チャットで送れず（月額契約の前）「月額契約へ進む」から始めた後の完了の画面（「チャットへ戻る」を出す。#1565）。
  // 契約の前の生徒にしないと、契約の画面に「月額契約を始める」が出ずにたどれない（#1630）
  Screen(
    'subscription-from-chat',
    '月額契約: チャットから始めた後',
    (t) async {
      await _register(t);
      await _tapTooltip(t, 'チャット');
      await tapText(t, '担当コーチ');
      await t.enterText(find.byType(TextField), 'フォームの相談です');
      await t.pump();
      await tapText(t, '送信する');
      await tapText(t, '月額契約へ進む');
      await tapText(t, '月額契約を始める');
    },
    api: () => _api(
      subscribed: false,
      failures: const {
        'sendMessage': StudentApiException(
          statusCode: 403,
          error: ApiError(
            code: ErrorCode.chatNotEntitled,
            message: 'not entitled',
          ),
        ),
      },
    ),
  ),
  // スロットを探す画面の「月額契約へ進む」から始めた後の完了の画面（「スロットを探す画面へ戻る」を出す。#1783）
  Screen(
    'subscription-from-slot-search',
    '月額契約: スロットを探す画面から始めた後',
    (t) async {
      await _register(t);
      await tapText(t, 'スロットを探して予約する');
      await tapText(t, '予約する');
      await tapText(t, '月額契約へ進む');
      await tapText(t, '月額契約を始める');
    },
    api: () => _api(
      subscribed: false,
      failures: const {
        'createBooking': StudentApiException(
          statusCode: 403,
          error: ApiError(
            code: ErrorCode.liveLessonNotEntitled,
            message: 'not entitled',
          ),
        ),
      },
    ),
  ),
  // 上の後に「スロットを探す画面へ戻る」を押して戻ったスロットを探す画面（断りと「月額契約へ進む」が消えている。#1783）
  Screen(
    'subscription-from-slot-search-back',
    '月額契約: スロットを探す画面へ戻ったあと',
    (t) async {
      await _register(t);
      await tapText(t, 'スロットを探して予約する');
      await tapText(t, '予約する');
      await tapText(t, '月額契約へ進む');
      await tapText(t, '月額契約を始める');
      await tapText(t, 'スロットを探す画面へ戻る');
      expect(find.text('月額契約へ進む'), findsNothing);
    },
    api: () => _api(
      subscribed: false,
      failures: const {
        'createBooking': StudentApiException(
          statusCode: 403,
          error: ApiError(
            code: ErrorCode.liveLessonNotEntitled,
            message: 'not entitled',
          ),
        ),
      },
    ),
  ),
  Screen('notifications', 'お知らせ', (t) async {
    await _register(t);
    await _tapTooltip(t, 'お知らせ');
  }),
  Screen('notification-settings', '通知の受け取り設定', (t) async {
    await _register(t);
    await _tapTooltip(t, '通知の設定');
  }),
  Screen('profile', 'プロフィール', (t) async {
    await _register(t);
    await _tapTooltip(t, 'プロフィール');
  }),
  Screen('my-bookings', '自分の予約', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    // 「これからの予約」と「これまでの予約」の両方の欄が出る見本（3 日後・12 時間後がこれから、キャンセル済み・2 日前がこれまで）
  }, api: () => _api(myBookings: Fixtures.myBookings)),
  // これからの予約の「キャンセルする」を押した確認（理由のチップは未選択）
  Screen('my-bookings-cancel-confirm', '自分の予約: キャンセルの確認', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    // キャンセルできる予約は 2 件あるので、いちばん上（次のレッスン）のボタンを押す
    final button = find.text('この予約をキャンセルする').first;
    await t.ensureVisible(button);
    await t.tap(button);
    await t.pumpAndSettle();
  }, api: () => _api(myBookings: Fixtures.myBookings)),
  // 「やりたいこと」の段（tk-144）: 記入済み（抜粋）・未記入（「—」と入口）・入口のない（境目を過ぎた）予約が並ぶ見本。
  // 保存した直後の成功の知らせは、S2 の「保存する」を押したあとの画面（下の lesson-goal-saved）で撮る
  Screen('my-bookings-lesson-goal', '自分の予約: やりたいことの段', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
  }, api: () => _api(myBookings: _lessonGoalBookings())),
  // 書く画面（未記入の入口から。空で「保存する」は無効）
  Screen('lesson-goal', 'やりたいことを書く', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    final button = find.text('やりたいことを書く').first;
    await t.ensureVisible(button);
    await t.tap(button);
    await t.pumpAndSettle();
  }, api: () => _api(myBookings: _lessonGoalBookings())),
  // 書き直し（記入済みの入口から。前に保存した文が入っている）
  Screen('lesson-goal-rewrite', 'やりたいことを書く（書き直し）', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    final button = find.text('書き直す').first;
    await t.ensureVisible(button);
    await t.tap(button);
    await t.pumpAndSettle();
  }, api: () => _api(myBookings: _lessonGoalBookings())),
  // 保存した直後の自分の予約（成功の知らせと、記入済みに変わった抜粋）
  Screen('lesson-goal-saved', '自分の予約: やりたいことを保存した後', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    final button = find.text('やりたいことを書く').first;
    await t.ensureVisible(button);
    await t.tap(button);
    await t.pumpAndSettle();
    await t.enterText(
      find.byType(TextField),
      'フォアハンドのフォームを見てほしい。\nサーブのトスが安定しない。',
    );
    await t.pump();
    await t.tap(find.text('保存する'));
    await t.pumpAndSettle();
  }, api: () => _api(myBookings: _lessonGoalBookings())),
  // 「次までの練習」の段（tk-151）: これからのカード（前の回の練習。まだ）の下と、これまでのカード（やった）の下
  Screen('my-bookings-practice', '自分の予約: 次までの練習の段', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
  }, api: () => _api(myBookings: _practiceBookings())),
  // 「やったと記録する」を押した直後（タグが「やった」に変わり、2 か所が同じ表示。成功の知らせをボタンの下に出す）
  Screen('my-bookings-practice-done', '自分の予約: 練習をやったと記録した後', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    final button = find.text('やったと記録する').first;
    await t.ensureVisible(button);
    await t.tap(button);
    await t.pumpAndSettle();
  }, api: () => _api(myBookings: _practiceBookings())),
  // 「遅れの知らせ」の段（tk-155・デザイン t-782 S1）: 知らせられる時間の中の予約（状態 1 の入口）と、知らせ済みの予約（状態 5 のタグ・時刻・「取り消す」）
  Screen('my-bookings-lateness', '自分の予約: 遅れの知らせの段', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
  }, api: () => _api(myBookings: _latenessBookings())),
  // 入口を押して時間のチップを開いた（状態 2。未選択）
  Screen('my-bookings-lateness-open', '自分の予約: 遅れの時間を選ぶ', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    await _tapLateness(t, '少し遅れると知らせる');
  }, api: () => _api(myBookings: _latenessBookings())),
  // 選ばずに「知らせる」を押した（状態 3。誤りの文）
  Screen('my-bookings-lateness-error', '自分の予約: 遅れの時間が選ばれていない', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    await _tapLateness(t, '少し遅れると知らせる');
    await _tapLateness(t, '知らせる');
  }, api: () => _api(myBookings: _latenessBookings())),
  // 10 分を選んで知らせた直後（状態 5。「コーチに知らせました」）
  Screen('my-bookings-lateness-notified', '自分の予約: 遅れを知らせた後', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    await _tapLateness(t, '少し遅れると知らせる');
    await _tapLateness(t, '10 分');
    await _tapLateness(t, '知らせる');
  }, api: () => _api(myBookings: _latenessBookings())),
  // 知らせを取り消した直後（状態 9。通常の段と「遅れの知らせを取り消しました」）
  Screen('my-bookings-lateness-withdrawn', '自分の予約: 遅れの知らせを取り消した後', (t) async {
    await _register(t);
    await _tapTooltip(t, '自分の予約');
    await _tapLateness(t, '遅れの知らせを取り消す');
  }, api: () => _api(myBookings: _latenessBookings())),
  // 取り消しが開始時刻を過ぎて断られた（状態 10。タグと時刻を残し「取り消す」を消す）
  Screen(
    'my-bookings-lateness-withdraw-started',
    '自分の予約: 遅れの知らせを取り消せない（開始後）',
    (t) async {
      await _register(t);
      await _tapTooltip(t, '自分の予約');
      await _tapLateness(t, '遅れの知らせを取り消す');
    },
    api: () => _api(myBookings: _latenessBookings())
      ..latenessFailures['booking-late-notified'] =
          Fixtures.bookingAlreadyStarted,
  ),
  // 知らせるが開始時刻を過ぎて断られた（入口を消し、案内の文と知らせだけ）
  Screen(
    'my-bookings-lateness-notify-started',
    '自分の予約: 遅れを知らせられない（開始後）',
    (t) async {
      await _register(t);
      await _tapTooltip(t, '自分の予約');
      await _tapLateness(t, '少し遅れると知らせる');
      await _tapLateness(t, '10 分');
      await _tapLateness(t, '知らせる');
    },
    api: () => _api(myBookings: _latenessBookings())
      ..latenessFailures['booking-late-open'] = Fixtures.bookingAlreadyStarted,
  ),
  Screen(
    'my-videos',
    '自分の動画',
    (t) async {
      await _register(t);
      await _tapTooltip(t, '自分の動画');
    },
    // 返却済み（添削が返ってきた動画の欄）と添削待ち（添削を待っている動画の欄）の両方が入る見本
    api: () => _api(myVideos: Fixtures.myVideos),
  ),
];

/// 「やりたいこと」の見本: 記入済み・未記入（どちらも書ける）・境目を過ぎて入口のない予約（開始の近い順に、未記入が先頭）
List<MyBooking> _lessonGoalBookings() => [
  Fixtures.myBooking(
    bookingId: 'booking-goal-unwritten',
    startsIn: const Duration(days: 2),
    lessonGoalEditableUntil: Fixtures.now.add(const Duration(days: 2)),
  ),
  Fixtures.myBooking(
    bookingId: 'booking-goal-written',
    startsIn: const Duration(days: 4),
    lessonGoal: BookingLessonGoal(
      body: 'バックハンドが安定しないので、打つ前の構え方を見てほしい。\n試合では、緊張するとラケットが振り切れなくなる。',
      updatedAt: Fixtures.now.subtract(const Duration(hours: 3)),
    ),
    lessonGoalEditableUntil: Fixtures.now.add(const Duration(days: 4)),
  ),
  Fixtures.myBooking(
    bookingId: 'booking-goal-closed',
    startsIn: const Duration(hours: 10),
    lessonGoalEditableUntil: Fixtures.now.subtract(const Duration(minutes: 1)),
  ),
];

/// 「次までの練習」の見本: これから（前の回の練習が付く。まだ）・これまで（残した回。まだ）・これまで（やった）
List<MyBooking> _practiceBookings() => [
  Fixtures.myBooking(
    bookingId: 'booking-practice-next',
    startsIn: const Duration(days: 3),
    previousPractice: Fixtures.previousPractice(
      bookingId: 'booking-practice-past',
      startsIn: const Duration(days: -4),
    ),
  ),
  Fixtures.myBooking(
    bookingId: 'booking-practice-past',
    startsIn: const Duration(days: -4),
    practice: Fixtures.practice(),
  ),
  Fixtures.myBooking(
    bookingId: 'booking-practice-done',
    startsIn: const Duration(days: -11),
    practice: Fixtures.practice(body: 'バックハンドの素振りを 30 回', done: true),
  ),
];

/// 「遅れの知らせ」の見本: 開始 1 時間後でまだ知らせていない予約（入口）と、開始 90 分後で 12 分前（11:48）に 10 分の遅れを知らせた予約。
/// どちらも確定済みで、知らせられる時間（開始の 2 時間前から開始時刻まで）の中
List<MyBooking> _latenessBookings() => [
  Fixtures.myBooking(
    bookingId: 'booking-late-open',
    startsIn: const Duration(hours: 1),
    latenessWindow: true,
  ),
  Fixtures.myBooking(
    bookingId: 'booking-late-notified',
    startsIn: const Duration(minutes: 90),
    latenessWindow: true,
    lateness: BookingLateness(
      minutes: 10,
      notifiedAt: Fixtures.now.subtract(const Duration(minutes: 12)),
    ),
  ),
];

/// 「遅れの知らせ」の段の中の [label]（ボタン・チップ）を、画面内に出してから押す（段は 1 画面に 1 つずつなので、最初のもの）
Future<void> _tapLateness(WidgetTester tester, String label) async {
  final finder = find.text(label).first;
  await tester.ensureVisible(finder);
  await tester.tap(finder);
  await tester.pumpAndSettle();
}

/// キャプチャ用の API のモック。既定の見本に、受講権とお知らせとお気に入りのコーチを足して画面を埋める。
/// [subscribed] を false にすると受講権を持たせない（月額契約の前。`getMyEntitlement` が 404）
FakeStudentApi _api({
  Map<String, StudentApiException> failures = const {},
  List<MyBooking>? myBookings,
  List<MyLessonCompletion>? lessonCompletions,
  bool subscribed = true,
  List<NextAction>? nextActions,
  List<MyVideo>? myVideos,
  List<CoachTimeOffNotice>? timeOffNotices,
}) => FakeStudentApi(
  failures: failures,
  coachTimeOffNotices: timeOffNotices,
  myVideos: myVideos,
  nextActions: nextActions,
  myBookings: myBookings,
  lessonCompletions: lessonCompletions,
  entitlement: subscribed ? Fixtures.subscriptionStarted.entitlement : null,
  favoriteCoaches: [Fixtures.favoriteCoach()],
  notifications: [
    ApiNotification(
      notificationId: '99999999-9999-4999-8999-999999999994',
      kind: NotificationKind.lessonReminder,
      body: '予約したレッスンが 1 時間以内に始まります',
      createdAt: Fixtures.now.subtract(const Duration(minutes: 30)),
      isRead: false,
      bookingId: Fixtures.bookingId,
    ),
    ApiNotification(
      notificationId: '99999999-9999-4999-8999-999999999991',
      kind: NotificationKind.bookingConfirmed,
      body: '10/28（水）12:00 の予約が確定しました。',
      createdAt: Fixtures.now.subtract(const Duration(hours: 2)),
      isRead: false,
    ),
    ApiNotification(
      notificationId: '99999999-9999-4999-8999-999999999993',
      kind: NotificationKind.bookingCancelledByHeadquarters,
      body: 'コーチのお休みで予約をキャンセルしました\n佐藤 コーチのお休みのため、10/30（金）19:00〜19:30 の予約を本部でキャンセルしました。今月のビデオ通話の枠は使いません。ほかの枠やコーチを探して予約できます。',
      createdAt: Fixtures.now.subtract(const Duration(hours: 5)),
      isRead: false,
    ),
    ApiNotification(
      notificationId: '99999999-9999-4999-8999-999999999992',
      kind: NotificationKind.videoReviewReturned,
      body: '佐藤 コーチが動画の添削を返しました。',
      createdAt: Fixtures.now.subtract(const Duration(days: 1)),
      isRead: true,
    ),
  ],
);

/// 撮った画像を SCREENSHOT_DIR に書くだけの比較役（matchesGoldenFile の描画をそのまま使う）。
class _WriteComparator extends GoldenFileComparator {
  _WriteComparator(this.dir);
  final Directory dir;

  @override
  Future<bool> compare(Uint8List imageBytes, Uri golden) async {
    await update(golden, imageBytes);
    return true;
  }

  @override
  Future<void> update(Uri golden, Uint8List imageBytes) async {
    await File('${dir.path}/${golden.path}').writeAsBytes(imageBytes);
  }
}

/// 日本語が四角にならないよう、日本語のフォントを既定の書体（Roboto）とテーマの書体（RallyTypography.family）として読み込む。
/// 日時と回数の数字は同梱の Barlow Condensed（RallyTypography.numericFamily）を読み込む。
/// アイコンは Flutter の SDK に入っている Material Icons を読み込む。
Future<void> _loadFonts() async {
  final candidates = [
    Platform.environment['SCREENSHOT_FONT'],
    '/usr/share/fonts/opentype/ipafont-gothic/ipagp.ttf',
    '/usr/share/fonts/truetype/fonts-japanese-gothic.ttf',
  ];
  final text = candidates
      .whereType<String>()
      .map(File.new)
      .where((f) => f.existsSync())
      .firstOrNull;
  if (text != null) {
    final bytes = ByteData.sublistView(text.readAsBytesSync());
    for (final family in ['Roboto', RallyTypography.family]) {
      await (FontLoader(family)..addFont(Future.value(bytes))).load();
    }
  }
  // 数字の書体（pubspec の fonts に同梱した Barlow Condensed）。flutter test は pubspec の fonts を読まないので、ここで読み込む
  final numeric = FontLoader(RallyTypography.numericFamily);
  for (final name in ['Bold', 'ExtraBold']) {
    final file = File('assets/fonts/BarlowCondensed-$name.ttf');
    if (file.existsSync()) {
      numeric.addFont(
        Future.value(ByteData.sublistView(file.readAsBytesSync())),
      );
    }
  }
  await numeric.load();
  final flutterRoot = Platform.environment['FLUTTER_ROOT'];
  final icons = File(
    '$flutterRoot/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf',
  );
  if (flutterRoot != null && icons.existsSync()) {
    final loader = FontLoader('MaterialIcons')
      ..addFont(Future.value(ByteData.sublistView(icons.readAsBytesSync())));
    await loader.load();
  }
}

void main() {
  final outPath = Platform.environment['SCREENSHOT_DIR'];
  final skip = outPath == null ? 'SCREENSHOT_DIR がないので撮らない' : null;
  final out = Directory(outPath ?? '.');

  setUpAll(() async {
    if (skip != null) return;
    out.createSync(recursive: true);
    // 右上の「DEBUG」の帯を出さない（アプリ側は消していないため）
    WidgetsApp.debugAllowBannerOverride = false;
    goldenFileComparator = _WriteComparator(out);
    await _loadFonts();
  });

  for (final screen in screens) {
    testWidgets(screen.id, skip: skip != null, (tester) async {
      final meta = File('${out.path}/${screen.id}.json');
      void writeMeta({required bool ok}) => meta.writeAsStringSync(
        jsonEncode({'id': screen.id, 'title': screen.title, 'ok': ok}),
      );
      writeMeta(ok: false);

      // スマートフォンの縦の画面（既定は論理 390×844、3 倍。幅は Screen.width で変える）
      tester.view.devicePixelRatio = 3;
      tester.view.physicalSize =
          Size(screen.width ?? _defaultWidth, _height) * 3;
      addTearDown(tester.view.reset);

      _now = Fixtures.now;
      await tester.pumpWidget(
        ProviderScope(
          overrides: [
            studentApiProvider.overrideWithValue((screen.api ?? _api)()),
            localMediaProvider.overrideWithValue(
              (screen.media ?? FakeLocalMedia.new)(),
            ),
            clockProvider.overrideWithValue(() => _now),
          ],
          child: StudentApp(home: screen.home ?? const StudentFlowScreen()),
        ),
      );
      await tester.pumpAndSettle();
      await screen.navigate(tester);
      await tester.pumpAndSettle();

      await expectLater(
        find.byType(StudentApp),
        matchesGoldenFile('${screen.id}.png'),
      );
      writeMeta(ok: true);
    });
  }
}
