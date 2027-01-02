import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:rally_student_app/api/error_message.dart';
import 'package:rally_student_app/api/http_student_api.dart';
import 'package:rally_student_app/api/models.dart';
import 'package:rally_student_app/api/student_api.dart';
import 'package:rally_student_app/api/student_cancel_answer.dart';
import 'package:rally_student_app/api/student_cancel_reason.dart';

void main() {
  late List<http.Request> sent;

  HttpStudentApi apiReplying(
    int status,
    Object? body, {
    String? token = 'mock.student.x',
  }) {
    sent = [];
    return HttpStudentApi(
      baseUrl: Uri.parse('http://api.test'),
      accessToken: () => token,
      client: MockClient((request) async {
        sent.add(request);
        return http.Response.bytes(
          body == null ? [] : utf8.encode(jsonEncode(body)),
          status,
          headers: {'content-type': 'application/json'},
        );
      }),
    );
  }

  test('registerAccount はトークンを付けずに POST /accounts へ送る', () async {
    final api = apiReplying(201, {
      'student': {
        'student_id': 's1',
        'display_name': '山田',
        'sport': 'tennis',
        'created_at': '2026-10-26T03:00:00Z',
      },
      'access_token': 'mock.student.s1',
    });

    final response = await api.registerAccount(
      const RegisterAccountRequest(
        email: 'a@example.com',
        displayName: '山田',
        sport: Sport.tennis,
      ),
    );

    expect(sent.single.method, 'POST');
    expect(sent.single.url.toString(), 'http://api.test/accounts');
    expect(sent.single.headers.containsKey('Authorization'), isFalse);
    expect(jsonDecode(sent.single.body), {
      'email': 'a@example.com',
      'display_name': '山田',
      'sport': 'tennis',
    });
    expect(response.accessToken, 'mock.student.s1');
    expect(response.student.displayName, '山田');
  });

  test('searchSlots は sport で絞り、Bearer トークンを付け、枠のレッスンメニューを読む', () async {
    final api = apiReplying(200, {
      'items': [
        {
          'slot_id': 'sl1',
          'coach_id': 'c1',
          'sport': 'soccer',
          'starts_at': '2026-10-28T03:00:00Z',
          'ends_at': '2026-10-28T04:00:00Z',
          'capacity': 1,
          'remaining_seats': 1,
          'lesson_menu': {
            'lesson_menu_id': 'm1',
            'name': 'シュートの基礎',
            'duration_minutes': 60,
          },
        },
        {
          'slot_id': 'sl2',
          'coach_id': 'c1',
          'sport': 'soccer',
          'starts_at': '2026-10-29T03:00:00Z',
          'ends_at': '2026-10-29T04:00:00Z',
          'capacity': 1,
          'remaining_seats': 1,
          'lesson_menu': null,
        },
      ],
      'next_cursor': null,
    });

    final page = await api.searchSlots(sport: Sport.soccer);

    expect(sent.single.method, 'GET');
    expect(sent.single.url.toString(), 'http://api.test/slots?sport=soccer');
    expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
    expect(page.items.map((s) => s.sport), [Sport.soccer, Sport.soccer]);
    expect(page.items.first.lessonMenu!.lessonMenuId, 'm1');
    expect(page.items.first.lessonMenu!.name, 'シュートの基礎');
    expect(page.items.first.lessonMenu!.durationMinutes, 60);
    expect(page.items.last.lessonMenu, isNull);
    expect(page.nextCursor, isNull);
  });

  test('searchSlots は coach_id を渡せばそのコーチで絞る', () async {
    await apiReplying(200, {
      'items': <Object>[],
      'next_cursor': null,
    }).searchSlots(sport: Sport.tennis, coachId: 'c1');

    expect(sent.single.url.queryParameters, {
      'sport': 'tennis',
      'coach_id': 'c1',
    });
  });

  test(
    'getCoachProfile は GET /coaches/{coach_id} へ送り、自己紹介文がなければ null で読む',
    () async {
      final profile = await apiReplying(200, {
        'coach_id': 'c1',
        'display_name': '佐藤',
        'bio': 'テニス歴 20 年',
        'sports': ['tennis', 'soccer'],
        'is_favorite': true,
      }).getCoachProfile('c1');
      expect(sent.single.method, 'GET');
      expect(sent.single.url.path, '/coaches/c1');
      expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
      expect(profile.coachId, 'c1');
      expect(profile.displayName, '佐藤');
      expect(profile.bio, 'テニス歴 20 年');
      expect(profile.sports, [Sport.tennis, Sport.soccer]);
      expect(profile.isFavorite, isTrue);

      final noBio = await apiReplying(200, {
        'coach_id': 'c2',
        'display_name': '高橋',
        'bio': null,
        'sports': ['tennis'],
      }).getCoachProfile('c2');
      expect(noBio.bio, isNull);
      // is_favorite のない応答（足す前のサーバー）は false で読む
      expect(noBio.isFavorite, isFalse);
    },
  );

  group('cancelBooking の答え（任意の理由）', () {
    final cancelled = {
      'booking_id': 'b1',
      'slot_id': 'sl1',
      'student_id': 's1',
      'coach_id': 'c1',
      'is_trial': true,
      'status': 'cancelled',
      'starts_at': '2026-10-28T03:00:00Z',
      'created_at': '2026-10-26T03:00:00Z',
      'confirmed_at': null,
      'cancelled_at': '2026-10-27T03:00:00Z',
    };

    Future<Object?> bodyFor(StudentCancelAnswer? answer) async {
      final api = apiReplying(200, cancelled);
      await api.cancelBooking('b1', answer: answer);
      expect(sent.single.method, 'POST');
      expect(sent.single.url.path, '/bookings/b1/cancel');
      final body = sent.single.body;
      return body.isEmpty ? null : jsonDecode(body);
    }

    test('answer が null なら今までどおり本文を送らない', () async {
      expect(await bodyFor(null), isNull);
    });

    test('answer があれば cancel_reason を JSON の本文で送る（契約の値）', () async {
      expect(
        await bodyFor(
          StudentCancelAnswer(reason: StudentCancelReason.scheduleConflict),
        ),
        {'cancel_reason': 'schedule_conflict'},
      );
      expect(
        await bodyFor(
          StudentCancelAnswer(reason: StudentCancelReason.illnessOrInjury),
        ),
        {'cancel_reason': 'illness_or_injury'},
      );
      expect(
        await bodyFor(
          StudentCancelAnswer(reason: StudentCancelReason.coachMismatch),
        ),
        {'cancel_reason': 'coach_mismatch'},
      );
      expect(
        await bodyFor(
          StudentCancelAnswer(reason: StudentCancelReason.appTrouble),
        ),
        {'cancel_reason': 'app_trouble'},
      );
      expect(
        await bodyFor(StudentCancelAnswer(reason: StudentCancelReason.other)),
        {'cancel_reason': 'other'},
      );
    });

    test('other の一言は cancel_reason_note に（前後の空白を除いて）送り、空白だけなら送らない', () async {
      expect(
        await bodyFor(
          StudentCancelAnswer(
            reason: StudentCancelReason.other,
            note: ' 引っ越し ',
          ),
        ),
        {'cancel_reason': 'other', 'cancel_reason_note': '引っ越し'},
      );
      expect(
        await bodyFor(
          StudentCancelAnswer(
            reason: StudentCancelReason.other,
            note: ' \u3000\n ',
          ),
        ),
        {'cancel_reason': 'other'},
      );
    });

    test('other 以外の一言は送らない', () async {
      expect(
        await bodyFor(
          StudentCancelAnswer(
            reason: StudentCancelReason.appTrouble,
            note: 'つながらない',
          ),
        ),
        {'cancel_reason': 'app_trouble'},
      );
    });
  });

  test('操作ごとのパス', () async {
    final booking = {
      'booking_id': 'b1',
      'slot_id': 'sl1',
      'student_id': 's1',
      'coach_id': 'c1',
      'is_trial': true,
      'status': 'confirmed',
      'starts_at': '2026-10-28T03:00:00Z',
      'created_at': '2026-10-26T03:00:00Z',
      'confirmed_at': '2026-10-26T03:01:00Z',
      'cancelled_at': null,
    };
    expect(
      (await apiReplying(200, booking).confirmBooking('b1')).status,
      BookingStatus.confirmed,
    );
    expect(sent.single.url.path, '/bookings/b1/confirm');

    expect(
      (await apiReplying(200, {
        ...booking,
        'status': 'cancelled',
        'cancelled_at': '2026-10-27T03:00:00Z',
      }).cancelBooking('b1')).status,
      BookingStatus.cancelled,
    );
    expect(sent.single.method, 'POST');
    expect(sent.single.url.path, '/bookings/b1/cancel');
    expect(sent.single.body, isEmpty);

    final myBookings = await apiReplying(200, {
      'bookings': [
        {
          'booking': booking,
          'slot': {
            'slot_id': 'sl1',
            'coach_id': 'c1',
            'sport': 'tennis',
            'starts_at': '2026-10-28T03:00:00Z',
            'ends_at': '2026-10-28T04:00:00Z',
            'capacity': 1,
            'remaining_seats': 1,
            'coach_display_name': '佐藤',
          },
        },
      ],
    }).listMyBookings();
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/bookings/me');
    expect(myBookings.bookings.single.slot.coachDisplayName, '佐藤');
    expect(myBookings.bookings.single.booking.lessonMenu, isNull);

    final withMenu = await apiReplying(200, {
      'bookings': [
        {
          'booking': {
            ...booking,
            'lesson_menu': {
              'lesson_menu_id': 'm1',
              'name': 'フォアハンドの基礎',
              'duration_minutes': 60,
            },
          },
          'slot': {
            'slot_id': 'sl1',
            'coach_id': 'c1',
            'sport': 'tennis',
            'starts_at': '2026-10-28T03:00:00Z',
            'ends_at': '2026-10-28T04:00:00Z',
            'capacity': 1,
            'remaining_seats': 1,
            'lesson_menu': null,
          },
        },
      ],
    }).listMyBookings();
    final menu = withMenu.bookings.single.booking.lessonMenu!;
    expect(menu.name, 'フォアハンドの基礎');
    expect(menu.durationMinutes, 60);

    final session = {
      'session_id': 'ls1',
      'booking_id': 'b1',
      'student_id': 's1',
      'coach_id': 'c1',
      'status': 'ended',
      'started_at': '2026-10-28T03:00:00Z',
      'ended_at': '2026-10-28T03:30:00Z',
      'duration_sec': 1800,
      'room_token': null,
    };
    expect(
      (await apiReplying(200, session).endLiveLessonSession('ls1')).durationSec,
      1800,
    );
    expect(sent.single.url.path, '/live-lesson-sessions/ls1/end');

    final waiting = await apiReplying(200, {
      ...session,
      'status': 'in_progress',
      'ended_at': null,
      'duration_sec': null,
      'coach_joined_at': null,
      'bookings': [
        {
          'booking_id': 'b1',
          'student_id': 's1',
          'student_joined_at': '2026-10-28T03:00:00Z',
        },
      ],
    }).getLiveLessonSession('ls1');
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/live-lesson-sessions/ls1');
    expect(waiting.awaitingCoach, isTrue);
    expect(
      waiting.bookings.single.studentJoinedAt,
      DateTime.utc(2026, 10, 28, 3),
    );
    final joined = await apiReplying(200, {
      ...session,
      'status': 'in_progress',
      'ended_at': null,
      'duration_sec': null,
      'coach_joined_at': '2026-10-28T03:02:00Z',
    }).getLiveLessonSession('ls1');
    expect(
      () => waiting.bookings.add(waiting.bookings.single),
      throwsUnsupportedError,
    );
    expect(joined.coachJoinedAt, DateTime.utc(2026, 10, 28, 3, 2));
    expect(joined.awaitingCoach, isFalse);
    // 入室の項目のない（古いサーバーの）応答は、コーチの入室の記録がないものとして読む
    final old = await apiReplying(200, session).getLiveLessonSession('ls1');
    expect(old.coachJoinedAt, isNull);
    expect(old.bookings, isEmpty);

    final myVideos = await apiReplying(200, {
      'videos': [
        {
          'video_id': 'v1',
          'coach_id': 'c1',
          'coach_display_name': '佐藤',
          'sport': 'tennis',
          'submitted_at': '2026-10-28T03:00:00Z',
          'review_status': 'returned',
          'returned_at': '2026-10-29T03:00:00Z',
          'lesson_menu': {'lesson_menu_id': 'm1', 'name': 'サーブの動画添削'},
        },
      ],
    }).listMyVideos();
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/videos/me');
    expect(myVideos.videos.single.coachDisplayName, '佐藤');
    expect(myVideos.videos.single.lessonMenu?.name, 'サーブの動画添削');

    final completions = await apiReplying(200, {
      'lesson_completions': [
        {
          'lesson_id': 'l1',
          'coach_id': 'c1',
          'coach_display_name': '佐藤',
          'lesson_type': 'live_lesson',
          'session_id': 'ls1',
          'video_id': null,
          'completed_at': '2026-10-28T03:30:00Z',
          'lesson_menu': {'lesson_menu_id': 'm1', 'name': 'フォアハンドの基礎'},
          'is_reviewed': false,
        },
      ],
    }).listMyLessonCompletions();
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/lessons/completions/me');
    expect(completions.lessonCompletions.single.lessonId, 'l1');
    expect(completions.lessonCompletions.single.lessonMenu?.name, 'フォアハンドの基礎');

    final review = {
      'review_id': null,
      'video_id': 'v1',
      'student_id': 's1',
      'coach_id': 'c1',
      'status': 'in_progress',
      'comment': null,
      'returned_at': null,
    };
    expect(
      (await apiReplying(200, review).getVideoReview('v1')).status,
      VideoReviewStatus.inProgress,
    );
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/videos/v1/review');

    final lesson = {
      'lesson_id': 'l1',
      'student_id': 's1',
      'coach_id': 'c1',
      'lesson_type': 'async_lesson',
      'session_id': null,
      'video_id': 'v1',
      'is_first_lesson': true,
      'completed_at': '2026-10-28T03:30:00Z',
    };
    final recorded = await apiReplying(
      201,
      lesson,
    ).recordLessonCompletion(const AsyncLessonCompletion(videoId: 'v1'));
    expect(sent.single.url.path, '/lessons/completions');
    expect(jsonDecode(sent.single.body), {
      'lesson_type': 'async_lesson',
      'video_id': 'v1',
    });
    expect(recorded.isFirstLesson, isTrue);
  });

  test('submitLessonReview は POST /lesson-reviews へ送り、評価を変換する', () async {
    final review =
        await apiReplying(201, {
          'review_id': 'r1',
          'lesson_id': 'l1',
          'student_id': 's1',
          'coach_id': 'c1',
          'rating': 4,
          'comment': '丁寧でした',
          'submitted_at': '2026-10-28T04:00:00Z',
        }).submitLessonReview(
          const SubmitLessonReviewRequest(
            lessonId: 'l1',
            rating: 4,
            comment: '丁寧でした',
          ),
        );

    expect(sent.single.method, 'POST');
    expect(sent.single.url.path, '/lesson-reviews');
    expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
    expect(jsonDecode(sent.single.body), {
      'lesson_id': 'l1',
      'rating': 4,
      'comment': '丁寧でした',
    });
    expect(review.coachId, 'c1');
    expect(review.rating, 4);
    expect(review.submittedAt, DateTime.utc(2026, 10, 28, 4));

    final error =
        await apiReplying(409, {
              'code': 'lesson_already_reviewed',
              'message': 'already reviewed',
            })
            .submitLessonReview(
              const SubmitLessonReviewRequest(
                lessonId: 'l1',
                rating: 4,
                comment: '丁寧でした',
              ),
            )
            .then<Object?>((_) => null, onError: (Object e) => e);
    expect(
      (error as StudentApiException).error!.code,
      ErrorCode.lessonAlreadyReviewed,
    );
  });

  test('コーチの評価の件数と平均・一覧は GET /coaches/{coach_id}/… へ送り、変換する', () async {
    final summary = await apiReplying(200, {
      'coach_id': 'c1',
      'review_count': 3,
      'average_rating': 4,
    }).getCoachReviewSummary('c1');
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/coaches/c1/review-summary');
    expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
    expect(summary.coachId, 'c1');
    expect(summary.reviewCount, 3);
    // JSON の整数でも小数として読む
    expect(summary.averageRating, 4.0);

    final empty = await apiReplying(200, {
      'coach_id': 'c2',
      'review_count': 0,
      'average_rating': null,
    }).getCoachReviewSummary('c2');
    expect(empty.reviewCount, 0);
    expect(empty.averageRating, isNull);

    final list = await apiReplying(200, {
      'coach_id': 'c1',
      'reviews': [
        {
          'review_id': 'r2',
          'lesson_id': 'l2',
          'rating': 5,
          'comment': '丁寧でした',
          'submitted_at': '2026-10-28T04:00:00Z',
        },
        {
          'review_id': 'r1',
          'lesson_id': 'l1',
          'rating': 3,
          'comment': 'ふつう',
          'submitted_at': '2026-10-27T04:00:00Z',
        },
      ],
    }).listCoachReviews('c1');
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/coaches/c1/reviews');
    expect(list.coachId, 'c1');
    // 返った順（新しい順）のまま
    expect(list.reviews.map((r) => r.reviewId), ['r2', 'r1']);
    expect(list.reviews.first.rating, 5);
    expect(list.reviews.first.comment, '丁寧でした');
    expect(list.reviews.first.submittedAt, DateTime.utc(2026, 10, 28, 4));

    final none = await apiReplying(200, {
      'coach_id': 'c2',
      'reviews': <Object>[],
    }).listCoachReviews('c2');
    expect(none.reviews, isEmpty);
  });

  group('listCoachTimeOffNotices', () {
    final body = {
      'notices': [
        {
          'notice_id': 'n1',
          'starts_on': '2026-05-12',
          'ends_on': '2026-05-18',
          'returns_on': '2026-05-19',
          'starts_at': '2026-05-11T15:00:00Z',
          'ends_at': '2026-05-18T15:00:00Z',
          'message': '体調を整えて戻ります',
        },
        {
          'notice_id': 'n2',
          'starts_on': '2026-06-01',
          'ends_on': '2026-06-02',
          'returns_on': '2026-06-03',
          'starts_at': '2026-05-31T15:00:00Z',
          'ends_at': '2026-06-02T15:00:00Z',
          'message': null,
        },
      ],
    };

    test('GET /coaches/{coach_id}/time-off-notices へ生徒のトークンで送り、返った順の一覧にする', () async {
      final list = await apiReplying(200, body).listCoachTimeOffNotices('c1');

      expect(sent.single.method, 'GET');
      expect(sent.single.url.path, '/coaches/c1/time-off-notices');
      expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
      expect(list.notices.map((n) => n.noticeId), ['n1', 'n2']);
      expect(list.notices.first.message, '体調を整えて戻ります');
      expect(list.notices.first.returnsOn.day, 19);
      expect(list.notices.first.startsAt, DateTime.utc(2026, 5, 11, 15));
      expect(list.notices.last.message, isNull);
    });

    test('0 件の一覧は空で返る', () async {
      final list = await apiReplying(200, {
        'notices': <Object>[],
      }).listCoachTimeOffNotices('c1');
      expect(list.notices, isEmpty);
    });

    for (final (status, code, expected) in [
      (401, 'unauthorized', ErrorCode.unauthorized),
      (404, 'not_found', ErrorCode.notFound),
    ]) {
      test('$status $code は StudentApiException にする（空の一覧にしない）', () async {
        final error = await apiReplying(status, {'code': code, 'message': code})
            .listCoachTimeOffNotices('c1')
            .then<Object?>((_) => null, onError: (Object e) => e);

        expect(error, isA<StudentApiException>());
        expect((error as StudentApiException).statusCode, status);
        expect(error.error!.code, expected);
      });
    }

    test('500 も StudentApiException にする', () async {
      final error = await apiReplying(500, null)
          .listCoachTimeOffNotices('c1')
          .then<Object?>((_) => null, onError: (Object e) => e);
      expect(error, isA<StudentApiException>());
      expect((error as StudentApiException).statusCode, 500);
    });
  });

  test('お気に入りのコーチの一覧・入れる・外すのパスと、行の変換', () async {
    final rated = {
      'coach_id': 'c1',
      'display_name': '佐藤',
      'sports': ['tennis', 'soccer'],
      'review_count': 12,
      'average_rating': 4,
      'favorited_at': '2026-10-26T03:00:00Z',
    };
    final unrated = {
      ...rated,
      'coach_id': 'c2',
      'display_name': '高橋',
      'sports': ['tennis'],
      'review_count': 0,
      'average_rating': null,
    };
    final body = {
      'favorite_coaches': [rated, unrated],
    };

    final list = await apiReplying(200, body).listFavoriteCoaches();
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/favorite-coaches');
    expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
    // 返った順のまま
    expect(list.favoriteCoaches.map((c) => c.coachId), ['c1', 'c2']);
    final first = list.favoriteCoaches.first;
    expect(first.displayName, '佐藤');
    expect(first.sports, [Sport.tennis, Sport.soccer]);
    expect(first.reviewCount, 12);
    expect(first.averageRating, 4.0);
    expect(first.favoritedAt, DateTime.utc(2026, 10, 26, 3));
    expect(list.favoriteCoaches.last.averageRating, isNull);

    final added = await apiReplying(200, body).addFavoriteCoach('c1');
    expect(sent.single.method, 'PUT');
    expect(sent.single.url.path, '/favorite-coaches/c1');
    // 本文は送らない
    expect(sent.single.body, isEmpty);
    expect(added.favoriteCoaches, hasLength(2));

    final removed = await apiReplying(200, {
      'favorite_coaches': <Object>[],
    }).removeFavoriteCoach('c1');
    expect(sent.single.method, 'DELETE');
    expect(sent.single.url.path, '/favorite-coaches/c1');
    expect(sent.single.body, isEmpty);
    expect(removed.favoriteCoaches, isEmpty);
  });

  test('お気に入りのコーチの契約に反する応答は StudentApiException に包み直す', () async {
    final valid = {
      'coach_id': 'c1',
      'display_name': '佐藤',
      'sports': ['tennis'],
      'review_count': 0,
      'average_rating': null,
      'favorited_at': '2026-10-26T03:00:00Z',
    };
    final broken = [
      // 契約にないスポーツ（FormatException）
      {
        'favorite_coaches': [
          {
            ...valid,
            'sports': ['golf'],
          },
        ],
      },
      // 必須の項目がない（TypeError）
      {
        'favorite_coaches': [
          {...valid}..remove('display_name'),
        ],
      },
    ];
    for (final body in broken) {
      for (final call in <Future<FavoriteCoachList> Function(HttpStudentApi)>[
        (api) => api.listFavoriteCoaches(),
        (api) => api.addFavoriteCoach('c1'),
        (api) => api.removeFavoriteCoach('c1'),
      ]) {
        await expectLater(
          call(apiReplying(200, body)),
          throwsA(
            isA<StudentApiException>().having(
              (e) => e.statusCode,
              'statusCode',
              200,
            ),
          ),
        );
      }
    }
  });

  test('listCoachesForStudent のパスとスポーツの絞り込み、コーチの行の変換', () async {
    final rated = {
      'coach_id': 'c1',
      'display_name': '佐藤',
      'sport': 'tennis',
      'review_count': 12,
      'average_rating': 4,
      'published_lesson_menu_count': 2,
      'is_favorite': true,
    };
    final unrated = {
      ...rated,
      'coach_id': 'c2',
      'display_name': '高橋',
      'review_count': 0,
      'average_rating': null,
      'published_lesson_menu_count': 0,
      'is_favorite': false,
    };
    final list = await apiReplying(200, {
      'coaches': [rated, unrated],
    }).listCoachesForStudent();
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/coaches');
    expect(sent.single.url.queryParameters, isEmpty);
    // 返った順のまま
    expect(list.coaches.map((c) => c.coachId), ['c1', 'c2']);
    expect(list.coaches.map((c) => c.isFavorite), [true, false]);
    final first = list.coaches.first;
    expect(first.displayName, '佐藤');
    expect(first.sport, Sport.tennis);
    expect(first.reviewCount, 12);
    expect(first.averageRating, 4.0);
    expect(first.publishedLessonMenuCount, 2);
    expect(list.coaches.last.averageRating, isNull);

    final none = await apiReplying(200, {
      'coaches': <Object>[],
    }).listCoachesForStudent(sport: Sport.swimming);
    expect(sent.single.url.queryParameters, {'sport': 'swimming'});
    expect(none.coaches, isEmpty);
  });

  test('listCoachLessonMenus のパスとスポーツの絞り込み、レッスンメニューの変換', () async {
    final live = {
      'lesson_menu_id': 'm1',
      'coach_id': 'c1',
      'sport': 'tennis',
      'lesson_type': 'live_lesson',
      'name': 'フォア改善',
      'description': '初心者向け',
      'duration_minutes': 45,
      'is_published': true,
      'created_at': '2026-10-30T01:00:00Z',
    };
    final asyncMenu = {
      ...live,
      'lesson_menu_id': 'm2',
      'lesson_type': 'async_lesson',
      'name': 'フォームの添削',
      'description': '',
      'duration_minutes': null,
    };
    final list = await apiReplying(200, {
      'coach_id': 'c1',
      'lesson_menus': [live, asyncMenu],
    }).listCoachLessonMenus('c1');
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/coaches/c1/lesson-menus');
    expect(sent.single.url.queryParameters, isEmpty);
    expect(list.coachId, 'c1');
    // 返った順のまま
    expect(list.lessonMenus.map((m) => m.lessonMenuId), ['m1', 'm2']);
    final first = list.lessonMenus.first;
    expect(first.sport, Sport.tennis);
    expect(first.lessonType, LessonType.liveLesson);
    expect(first.name, 'フォア改善');
    expect(first.description, '初心者向け');
    expect(first.durationMinutes, 45);
    expect(first.isPublished, isTrue);
    expect(first.createdAt, DateTime.utc(2026, 10, 30, 1));
    expect(list.lessonMenus.last.lessonType, LessonType.asyncLesson);
    expect(list.lessonMenus.last.durationMinutes, isNull);

    final none = await apiReplying(200, {
      'coach_id': 'c1',
      'lesson_menus': <Object>[],
    }).listCoachLessonMenus('c1', sport: Sport.swimming);
    expect(sent.single.url.path, '/coaches/c1/lesson-menus');
    expect(sent.single.url.queryParameters, {'sport': 'swimming'});
    expect(none.lessonMenus, isEmpty);
  });

  test('チャットの操作のパスと、メッセージ・スレッドの変換', () async {
    final coachMessage = {
      'message_id': 'm1',
      'thread_id': 't1',
      'sender_id': 'c1',
      'sender_role': 'coach',
      'kind': 'text',
      'body': 'こんにちは',
      'sent_at': '2026-10-26T03:00:00Z',
      'read_at': null,
    };
    final thread = {
      'thread_id': 't1',
      'student_id': 's1',
      'coach_id': 'c1',
      'opened_at': '2026-10-26T02:00:00Z',
      'last_message': coachMessage,
      'unread_count': 1,
    };

    final threads = await apiReplying(200, {
      'threads': [
        thread,
        {...thread, 'thread_id': 't2', 'last_message': null},
      ],
    }).listMessageThreads();
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/message-threads');
    expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
    expect(
      threads.threads.first.lastMessage!.senderRole,
      MessageSenderRole.coach,
    );
    expect(threads.threads.first.unreadCount, 1);
    expect(threads.threads.last.lastMessage, isNull);

    final list = await apiReplying(200, {
      'thread_id': 't1',
      'messages': [coachMessage],
    }).listMessages('t1');
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/message-threads/t1/messages');
    expect(list.messages.single.readAt, isNull);

    final message = await apiReplying(201, {
      ...coachMessage,
      'message_id': 'm2',
      'sender_id': 's1',
      'sender_role': 'student',
      'body': 'よろしく',
    }).sendMessage('t1', SendMessageRequest(body: 'よろしく'));
    expect(sent.single.method, 'POST');
    expect(sent.single.url.path, '/message-threads/t1/messages');
    expect(jsonDecode(sent.single.body), {'body': 'よろしく'});
    expect(message.senderRole, MessageSenderRole.student);

    final stamp = await apiReplying(201, {
      ...coachMessage,
      'sender_id': 's1',
      'sender_role': 'student',
      'kind': 'stamp',
      'stamp_id': 'thanks',
      'body': 'スタンプ: ありがとう',
    }).sendMessage('t1', SendMessageRequest.stamp(StampId.thanks));
    expect(sent.single.url.path, '/message-threads/t1/messages');
    expect(jsonDecode(sent.single.body), {'stamp_id': 'thanks'});
    expect(stamp.kind, MessageKind.stamp);
    expect(stamp.stampId, StampId.thanks);

    final read = await apiReplying(200, {
      ...thread,
      'last_message': {...coachMessage, 'read_at': '2026-10-26T03:05:00Z'},
      'unread_count': 0,
    }).markMessageThreadRead('t1');
    expect(sent.single.method, 'POST');
    expect(sent.single.url.path, '/message-threads/t1/read');
    expect(read.unreadCount, 0);
    expect(read.lastMessage!.readAt, DateTime.utc(2026, 10, 26, 3, 5));
  });

  test('通知の受け取り設定の操作のパスと、書いた種類だけを送る変更', () async {
    final settings = {
      'student_id': 's1',
      'booking_confirmed': true,
      'booking_cancelled_by_headquarters': true,
      'video_review_returned': true,
      'message_received': true,
      'announcement': true,
    };

    final read = await apiReplying(200, settings).getMyNotificationSettings();
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/notification-settings/me');
    expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
    expect(read.studentId, 's1');
    expect(NotificationKind.values.map(read.receives), everyElement(isTrue));

    final updated =
        await apiReplying(200, {
          ...settings,
          'video_review_returned': false,
        }).updateMyNotificationSettings(
          UpdateNotificationSettingsRequest.only(
            NotificationKind.videoReviewReturned,
            false,
          ),
        );
    expect(sent.single.method, 'PUT');
    expect(sent.single.url.path, '/notification-settings/me');
    expect(jsonDecode(sent.single.body), {'video_review_returned': false});
    expect(updated.videoReviewReturned, isFalse);
    expect(updated.bookingConfirmed, isTrue);
    expect(updated.bookingCancelledByHeadquarters, isTrue);
    expect(updated.messageReceived, isTrue);
    // 契約で任意の lesson_reminder は、載っていなければ既定の true、載っていればその値
    expect(updated.lessonReminder, isTrue);
    final withoutReminder = await apiReplying(200, {
      ...settings,
      'lesson_reminder': false,
    }).getMyNotificationSettings();
    expect(withoutReminder.receives(NotificationKind.lessonReminder), isFalse);
    expect(
      UpdateNotificationSettingsRequest.only(
        NotificationKind.lessonReminder,
        false,
      ).toJson(),
      {'lesson_reminder': false},
    );
  });

  test('レッスン後のフォローの受け取り設定は、載っていなければ true・載っていればその値で、null なら送らない', () async {
    final settings = {
      'student_id': 's1',
      'booking_confirmed': true,
      'booking_cancelled_by_headquarters': true,
      'video_review_returned': true,
      'message_received': true,
      'announcement': true,
    };
    // 古いサーバーの応答（項目なし）は true
    final omitted = NotificationSettings.fromJson(settings);
    expect(omitted.firstLessonFollowup, isTrue);
    expect(omitted.receives(NotificationKind.firstLessonFollowup), isTrue);
    expect(
      NotificationSettings.fromJson({
        ...settings,
        'first_lesson_followup': false,
      }).firstLessonFollowup,
      isFalse,
    );
    expect(
      NotificationSettings.fromJson({
        ...settings,
        'first_lesson_followup': true,
      }).firstLessonFollowup,
      isTrue,
    );
    // 書いた種類だけを送る
    expect(
      UpdateNotificationSettingsRequest.only(
        NotificationKind.firstLessonFollowup,
        false,
      ).toJson(),
      {'first_lesson_followup': false},
    );
    expect(
      const UpdateNotificationSettingsRequest(lessonReminder: false)
          .toJson()
          .containsKey('first_lesson_followup'),
      isFalse,
    );
    expect(const UpdateNotificationSettingsRequest().toJson(), isEmpty);
  });

  test('お知らせの開く先は、型どおりに読み、無い・知らない値は null にして例外にしない', () async {
    Map<String, dynamic> notification(Object? destination, {String? kind}) => {
      'notification_id': 'n1',
      'kind': kind ?? 'first_lesson_followup',
      'body': 'レッスンはいかがでしたか。',
      'created_at': '2026-10-26T03:00:00Z',
      'is_read': false,
      'destination': ?destination,
    };
    final list = await apiReplying(200, {
      'notifications': [
        notification(null, kind: 'booking_confirmed'),
        notification({'kind': 'slot_search', 'sport': 'tennis'}),
        notification({
          'kind': 'coach_profile',
          'coach_id': '3f2b8c1e-0000-4000-8000-000000000001',
        }),
        notification({'kind': 'something_new'}),
      ],
    }).listMyNotifications();
    final n = list.notifications;
    expect(n[0].destination, isNull);
    expect(n[1].kind, NotificationKind.firstLessonFollowup);
    expect(n[1].destination!.kind, NotificationDestinationKind.slotSearch);
    expect(n[1].destination!.sport, Sport.tennis);
    expect(n[1].destination!.coachId, isNull);
    expect(n[2].destination!.kind, NotificationDestinationKind.coachProfile);
    expect(n[2].destination!.coachId, '3f2b8c1e-0000-4000-8000-000000000001');
    // 知らない開く先の種類は「開く先なし」
    expect(n[3].destination, isNull);
    expect(NotificationDestinationKind.tryFromWire('something_new'), isNull);
    expect(
      NotificationDestinationKind.tryFromWire('slot_search'),
      NotificationDestinationKind.slotSearch,
    );
    expect(NotificationDestination.tryFromJson({'kind': 'x'}), isNull);
    expect(NotificationDestination.tryFromJson(null), isNull);
  });

  test('お知らせの一覧と既読にする操作のパスと、知らない種類のお知らせ', () async {
    final listed = {
      'notifications': [
        {
          'notification_id': 'n1',
          'kind': 'booking_confirmed',
          'body': '予約が確定しました',
          'created_at': '2026-10-26T03:00:00Z',
          'is_read': false,
        },
        {
          'notification_id': 'n2',
          'kind': 'something_new',
          'body': '新しいお知らせ',
          'created_at': '2026-10-26T02:00:00Z',
          'is_read': true,
        },
        {
          'notification_id': 'n3',
          'kind': 'lesson_reminder',
          'body': '明日はレッスンの日です',
          'created_at': '2026-10-26T01:00:00Z',
          'is_read': false,
          'booking_id': 'b1',
        },
      ],
    };

    final list = await apiReplying(200, listed).listMyNotifications();
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/notifications/me');
    expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
    expect(list.notifications.map((n) => n.notificationId), ['n1', 'n2', 'n3']);
    final first = list.notifications.first;
    expect(first.kind, NotificationKind.bookingConfirmed);
    expect(first.bookingId, isNull);
    expect(first.body, '予約が確定しました');
    expect(first.createdAt, DateTime.utc(2026, 10, 26, 3));
    expect(first.isRead, isFalse);
    // 契約で増えうる種類は読み飛ばさず、種類だけを null にする
    expect(list.notifications[1].kind, isNull);
    expect(list.notifications[1].body, '新しいお知らせ');
    // リマインドは結び付く予約を持つ
    expect(list.notifications.last.kind, NotificationKind.lessonReminder);
    expect(list.notifications.last.bookingId, 'b1');
    expect(() => list.notifications.clear(), throwsUnsupportedError);

    final read = await apiReplying(200, {
      'notifications': [
        {...(listed['notifications']!.first), 'is_read': true},
      ],
    }).markMyNotificationsRead();
    expect(sent.single.method, 'POST');
    expect(sent.single.url.path, '/notifications/me/read');
    expect(sent.single.body, isEmpty);
    expect(read.notifications.single.isRead, isTrue);
  });

  test('自分のプロフィールの照会と表示名の変更のパスと、書いたとおりに送る表示名', () async {
    final student = {
      'student_id': 's1',
      'display_name': '山田',
      'sport': 'tennis',
      'created_at': '2026-10-26T03:00:00Z',
    };

    final read = await apiReplying(200, student).getMyStudentProfile();
    expect(sent.single.method, 'GET');
    expect(sent.single.url.path, '/me/profile');
    expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
    expect(read.displayName, '山田');

    final updated =
        await apiReplying(200, {
          ...student,
          'display_name': ' やまだ ',
        }).updateMyStudentProfile(
          const UpdateStudentProfileRequest(displayName: ' やまだ '),
        );
    expect(sent.single.method, 'PATCH');
    expect(sent.single.url.path, '/me/profile');
    expect(jsonDecode(sent.single.body), {'display_name': ' やまだ '});
    expect(updated.displayName, ' やまだ ');
    expect(updated.sport, Sport.tennis);
  });

  test('表示名の変更の 422 はサーバーの文言を出し、それ以外の失敗は ErrorCode の文言', () async {
    final rejected =
        apiReplying(422, {
          'code': 'validation_failed',
          'message': '表示名は 50 文字まで',
        }).updateMyStudentProfile(
          UpdateStudentProfileRequest(displayName: 'あ' * 51),
        );
    final error = await rejected.then<Object>(
      (_) => 'ok',
      onError: (Object e) => e,
    );
    expect(profileErrorMessageOf(error), '表示名は 50 文字まで');
    // ほかの画面の 422 はこれまでどおりサーバーの文言を出さない
    expect(errorMessageOf(error), '入力内容を確かめてください。');

    final emptyMessage = StudentApiException(
      statusCode: 422,
      error: ApiError(code: ErrorCode.validationFailed, message: ' '),
    );
    expect(profileErrorMessageOf(emptyMessage), '入力内容を確かめてください。');
    expect(
      profileErrorMessageOf(const StudentApiException()),
      'サーバーにつながりませんでした。通信状態を確かめてください。',
    );
  });

  test(
    'listSubscriptionPlans は GET /subscription-plans でプランと暦月の上限を返った順のまま読む',
    () async {
      final list = await apiReplying(200, {
        'plans': [
          {'plan': 'standard', 'live_lessons_per_month': 2},
          {'plan': 'plus', 'live_lessons_per_month': 4},
        ],
      }).listSubscriptionPlans();
      expect(sent.single.method, 'GET');
      expect(sent.single.url.path, '/subscription-plans');
      expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
      expect(list.plans.map((p) => p.plan), [
        SubscriptionPlan.standard,
        SubscriptionPlan.plus,
      ]);
      expect(list.plans.map((p) => p.liveLessonsPerMonth), [2, 4]);
    },
  );

  test('listSubscriptionPlans は契約に反する応答を StudentApiException にする', () async {
    for (final body in <Map<String, dynamic>>[
      for (final plan in <Object?>[
        {'plan': 'plus', 'live_lessons_per_month': 0},
        {'plan': 'premium', 'live_lessons_per_month': 4},
        // 項目の欠落・型違い
        {'plan': 'plus'},
        {'live_lessons_per_month': 4},
        {'plan': 'plus', 'live_lessons_per_month': '4'},
        {'plan': 1, 'live_lessons_per_month': 4},
        'plus',
        null,
      ])
        {
          'plans': [plan],
        },
      <String, dynamic>{},
      {'plans': null},
      {'plans': 'standard'},
    ]) {
      final error = await apiReplying(200, body)
          .listSubscriptionPlans()
          .then<Object?>((_) => null, onError: (Object e) => e);
      expect(error, isA<StudentApiException>());
      expect((error as StudentApiException).statusCode, 200);
      expect(error.error, isNull);
    }
  });

  test(
    'getMyEntitlement は GET /entitlements/me で受講権を読み、受講権がなければ 404',
    () async {
      final entitlement = await apiReplying(200, {
        'entitlement_id': 'e1',
        'student_id': 's1',
        'contract_type': 'subscription',
        'sport': 'tennis',
        'plan': 'plus',
        'unlimited_video_and_chat': true,
        'live_lesson_quota': {
          'month': '2026-10',
          'limit': 4,
          'used': 1,
          'remaining': 3,
        },
        'remaining_video_reviews': null,
      }).getMyEntitlement();
      expect(sent.single.method, 'GET');
      expect(sent.single.url.path, '/entitlements/me');
      expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
      expect(entitlement.plan, SubscriptionPlan.plus);
      expect(entitlement.liveLessonQuota!.remaining, 3);

      final error = await apiReplying(
        404,
        {'code': 'not_found', 'message': 'entitlement not found'},
      ).getMyEntitlement().then<Object?>((_) => null, onError: (Object e) => e);
      expect((error as StudentApiException).statusCode, 404);
      expect(error.error!.code, ErrorCode.notFound);
    },
  );

  test('契約の Error を StudentApiException にし、画面の文言に変える', () async {
    final api = apiReplying(409, {
      'code': 'live_lesson_quota_exceeded',
      'message': 'quota exceeded',
    });

    final error = await api
        .confirmBooking('b1')
        .then<Object?>((_) => null, onError: (Object e) => e);

    expect(error, isA<StudentApiException>());
    final exception = error as StudentApiException;
    expect(exception.statusCode, 409);
    expect(exception.error!.code, ErrorCode.liveLessonQuotaExceeded);
    expect(errorMessageOf(exception), '今月のビデオ通話の枠を使い切っています。');
  });

  test('枠の開始より前の通話の開始（409 slot_not_started）は開始時刻を待つ文言にする', () async {
    final api = apiReplying(409, {
      'code': 'slot_not_started',
      'message': 'before the slot starts',
    });

    final error = await api
        .startLiveLessonSession(
          const StartLiveLessonSessionRequest(bookingId: 'b1'),
        )
        .then<Object?>((_) => null, onError: (Object e) => e);

    expect(
      (error as StudentApiException).error!.code,
      ErrorCode.slotNotStarted,
    );
    expect(
      errorMessageOf(error),
      'この予約の開始時刻になっていないため、ビデオ通話を始められません。開始時刻になってから、もう一度始めてください。',
    );
  });

  test('知らない ErrorCode は汎用のエラーとして扱う', () async {
    final api = apiReplying(409, {'code': 'something_new', 'message': '...'});

    final error = await api
        .confirmBooking('b1')
        .then<Object?>((_) => null, onError: (Object e) => e);

    expect((error as StudentApiException).error!.code, ErrorCode.unknown);
    expect(errorMessageOf(error), 'エラーが起きました。時間をおいてやり直してください。');
  });

  group('応答の Date ヘッダーから、サーバーの時計とのずれを出す', () {
    /// 端末の時計は送った時刻が 10:00:00.000、受け取った時刻が 10:00:01.000（中間は 10:00:00.500）
    HttpStudentApi apiWithDate(int status, Object body, String? date) {
      final device = [
        DateTime.utc(2026, 11, 10, 10),
        DateTime.utc(2026, 11, 10, 10, 0, 1),
      ];
      return HttpStudentApi(
        baseUrl: Uri.parse('http://api.test'),
        accessToken: () => 'mock.student.x',
        deviceNow: () => device.removeAt(0),
        client: MockClient(
          (request) async => http.Response(
            jsonEncode(body),
            status,
            headers: {'content-type': 'application/json', 'date': ?date},
          ),
        ),
      );
    }

    test(
      'listMyBookings の応答に、Date と送った・受け取った時刻の中間とのずれを添える（端末が 2 分遅れ）',
      () async {
        final api = apiWithDate(200, {
          'bookings': [],
        }, 'Tue, 10 Nov 2026 10:02:00 GMT');

        final list = await api.listMyBookings();

        expect(
          list.clockOffset,
          const Duration(minutes: 2) - const Duration(milliseconds: 500),
        );
      },
    );

    test('端末の時計が進んでいれば、ずれは負', () async {
      final api = apiWithDate(200, {
        'bookings': [],
      }, 'Tue, 10 Nov 2026 09:58:00 GMT');

      final list = await api.listMyBookings();

      expect(
        list.clockOffset,
        const Duration(minutes: -2) - const Duration(milliseconds: 500),
      );
    });

    test('409 slot_not_started の失敗にも、その応答の Date から出したずれを添える', () async {
      final api = apiWithDate(409, {
        'code': 'slot_not_started',
        'message': 'before the slot starts',
      }, 'Tue, 10 Nov 2026 10:02:00 GMT');

      final error = await api
          .startLiveLessonSession(
            const StartLiveLessonSessionRequest(bookingId: 'b1'),
          )
          .then<Object?>((_) => null, onError: (Object e) => e);

      final exception = error as StudentApiException;
      expect(exception.error!.code, ErrorCode.slotNotStarted);
      expect(
        exception.clockOffset,
        const Duration(minutes: 2) - const Duration(milliseconds: 500),
      );
    });

    test('Date がない・読めないときは、ずれを添えない（端末の時計のまま）', () async {
      expect(
        (await apiWithDate(200, {
          'bookings': [],
        }, null).listMyBookings()).clockOffset,
        isNull,
      );
      expect(
        (await apiWithDate(200, {
          'bookings': [],
        }, 'not a date').listMyBookings()).clockOffset,
        isNull,
      );
    });
  });

  group('saveMyBookingLessonGoal（PUT /bookings/{booking_id}/lesson-goal。tk-144）', () {
    test(
      '本文を JSON の body で PUT し、Bearer を付け、保存した内容（body・updated_at）を読む',
      () async {
        final api = apiReplying(200, {
          'body': 'サーブを見てほしい\nトスが安定しない',
          'updated_at': '2026-10-26T03:00:00Z',
        });

        final goal = await api.saveMyBookingLessonGoal(
          'b1',
          'サーブを見てほしい\nトスが安定しない',
        );

        expect(sent.single.method, 'PUT');
        expect(
          sent.single.url.toString(),
          'http://api.test/bookings/b1/lesson-goal',
        );
        expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
        expect(jsonDecode(sent.single.body), {'body': 'サーブを見てほしい\nトスが安定しない'});
        expect(goal.body, 'サーブを見てほしい\nトスが安定しない');
        expect(goal.updatedAt, DateTime.utc(2026, 10, 26, 3));
      },
    );

    for (final (status, code, expected) in [
      (409, 'booking_already_started', ErrorCode.bookingAlreadyStarted),
      (409, 'invalid_booking_state', ErrorCode.invalidBookingState),
      (422, 'validation_failed', ErrorCode.validationFailed),
      (404, 'not_found', ErrorCode.notFound),
    ]) {
      test(
        '$status $code は StudentApiException にし、契約のコードを取り違えない（409 の 2 種は別のコード）',
        () async {
          final api = apiReplying(status, {'code': code, 'message': code});

          final error = await api
              .saveMyBookingLessonGoal('b1', '書く')
              .then<Object?>((_) => null, onError: (Object e) => e);

          expect(error, isA<StudentApiException>());
          expect((error as StudentApiException).statusCode, status);
          expect(error.error!.code, expected);
        },
      );
    }

    test('listMyBookings は lesson_goal と lesson_goal_editable_until を読み、載っていない予約は null のまま（古い backend）', () async {
      final booking = {
        'booking_id': 'b1',
        'slot_id': 'sl1',
        'student_id': 's1',
        'coach_id': 'c1',
        'is_trial': false,
        'status': 'confirmed',
        'starts_at': '2026-10-28T03:00:00Z',
        'created_at': '2026-10-26T03:00:00Z',
        'confirmed_at': '2026-10-26T03:00:00Z',
        'cancelled_at': null,
      };
      final slot = {
        'slot_id': 'sl1',
        'coach_id': 'c1',
        'sport': 'tennis',
        'starts_at': '2026-10-28T03:00:00Z',
        'ends_at': '2026-10-28T04:00:00Z',
        'capacity': 1,
        'remaining_seats': 1,
      };
      final list = await apiReplying(200, {
        'bookings': [
          {
            'booking': booking,
            'slot': slot,
            'lesson_goal': {
              'body': '書いた',
              'updated_at': '2026-10-26T04:00:00Z',
            },
            'lesson_goal_editable_until': '2026-10-28T03:00:00Z',
          },
          {'booking': booking, 'slot': slot},
        ],
      }).listMyBookings();

      expect(list.bookings[0].lessonGoal!.body, '書いた');
      expect(
        list.bookings[0].lessonGoalEditableUntil,
        DateTime.utc(2026, 10, 28, 3),
      );
      expect(list.bookings[1].lessonGoal, isNull);
      expect(list.bookings[1].lessonGoalEditableUntil, isNull);
    });
  });

  group('markMyBookingPracticeDone・unmarkMyBookingPracticeDone（PUT・DELETE /bookings/{booking_id}/practice/done。tk-151）', () {
    final practiceJson = {
      'body': 'サーブのトスを 20 回\nフォアの素振り 50 回',
      'updated_at': '2026-10-26T03:00:00Z',
      'done_at': '2026-10-30T09:00:00Z',
    };

    test(
      'PUT は本文なしで Bearer を付け、応答の BookingPractice（body・updated_at・done_at）を読む',
      () async {
        final api = apiReplying(200, practiceJson);

        final practice = await api.markMyBookingPracticeDone('b1');

        expect(sent.single.method, 'PUT');
        expect(
          sent.single.url.toString(),
          'http://api.test/bookings/b1/practice/done',
        );
        expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
        expect(sent.single.body, isEmpty);
        expect(practice.body, 'サーブのトスを 20 回\nフォアの素振り 50 回');
        expect(practice.updatedAt, DateTime.utc(2026, 10, 26, 3));
        expect(practice.doneAt, DateTime.utc(2026, 10, 30, 9));
      },
    );

    test('DELETE は本文なしで Bearer を付け、done_at が null の応答を読む', () async {
      final api = apiReplying(200, {...practiceJson, 'done_at': null});

      final practice = await api.unmarkMyBookingPracticeDone('b1');

      expect(sent.single.method, 'DELETE');
      expect(
        sent.single.url.toString(),
        'http://api.test/bookings/b1/practice/done',
      );
      expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
      expect(sent.single.body, isEmpty);
      expect(practice.doneAt, isNull);
      expect(practice.body, 'サーブのトスを 20 回\nフォアの素振り 50 回');
    });

    test('予約の ID は URL の 1 区切りとして送る（記録の宛先を取り違えない）', () async {
      final api = apiReplying(200, practiceJson);

      await api.markMyBookingPracticeDone('booking-with-id');

      expect(sent.single.url.path, '/bookings/booking-with-id/practice/done');
    });

    for (final (status, code, expected) in [
      (404, 'not_found', ErrorCode.notFound),
      (401, 'unauthorized', ErrorCode.unauthorized),
    ]) {
      for (final unmark in [false, true]) {
        test(
          '$status $code は StudentApiException にする（${unmark ? 'DELETE' : 'PUT'}）',
          () async {
            final api = apiReplying(status, {'code': code, 'message': code});

            final error =
                await (unmark
                        ? api.unmarkMyBookingPracticeDone('b1')
                        : api.markMyBookingPracticeDone('b1'))
                    .then<Object?>((_) => null, onError: (Object e) => e);

            expect(error, isA<StudentApiException>());
            expect((error as StudentApiException).statusCode, status);
            expect(error.error!.code, expected);
          },
        );
      }
    }

    test('listMyBookings は practice と previous_practice（booking_id・starts_at・practice）を読み、キーが無い・null の予約は null（D7）', () async {
      final booking = {
        'booking_id': 'b1',
        'slot_id': 'sl1',
        'student_id': 's1',
        'coach_id': 'c1',
        'is_trial': false,
        'status': 'confirmed',
        'starts_at': '2026-10-28T03:00:00Z',
        'created_at': '2026-10-26T03:00:00Z',
        'confirmed_at': '2026-10-26T03:00:00Z',
        'cancelled_at': null,
      };
      final slot = {
        'slot_id': 'sl1',
        'coach_id': 'c1',
        'sport': 'tennis',
        'starts_at': '2026-10-28T03:00:00Z',
        'ends_at': '2026-10-28T04:00:00Z',
        'capacity': 1,
        'remaining_seats': 1,
      };
      final list = await apiReplying(200, {
        'bookings': [
          {'booking': booking, 'slot': slot, 'practice': practiceJson},
          {
            'booking': booking,
            'slot': slot,
            'previous_practice': {
              'booking_id': 'b0',
              'starts_at': '2026-10-21T03:00:00Z',
              'practice': {...practiceJson, 'done_at': null},
            },
          },
          {
            'booking': booking,
            'slot': slot,
            'practice': null,
            'previous_practice': null,
          },
          {'booking': booking, 'slot': slot},
        ],
      }).listMyBookings();

      expect(list.bookings[0].practice!.body, contains('フォアの素振り'));
      expect(list.bookings[0].practice!.doneAt, DateTime.utc(2026, 10, 30, 9));
      expect(list.bookings[0].previousPractice, isNull);
      expect(list.bookings[1].practice, isNull);
      expect(list.bookings[1].previousPractice!.bookingId, 'b0');
      expect(
        list.bookings[1].previousPractice!.startsAt,
        DateTime.utc(2026, 10, 21, 3),
      );
      expect(list.bookings[1].previousPractice!.practice.doneAt, isNull);
      for (final i in [2, 3]) {
        expect(list.bookings[i].practice, isNull, reason: '$i');
        expect(list.bookings[i].previousPractice, isNull, reason: '$i');
      }
    });
  });

  group('notifyMyBookingLateness・withdrawMyBookingLateness（PUT・DELETE /bookings/{booking_id}/lateness。tk-155）', () {
    Future<Object?> notify(HttpStudentApi api, String id, int minutes) =>
        api.notifyMyBookingLateness(id, minutes).then<Object?>((v) => v);
    Future<Object?> withdraw(HttpStudentApi api, String id) =>
        api.withdrawMyBookingLateness(id).then<Object?>((v) => v);
    Future<Object?> failureOf(Future<Object?> call) =>
        call.then<Object?>((_) => null, onError: (Object e) => e);

    final latenessJson = {'minutes': 10, 'notified_at': '2026-10-26T02:48:00Z'};

    test('PUT は本文 {"minutes": N} を JSON で送り、Bearer を付け、応答の BookingLateness（minutes・notified_at）を読む', () async {
      final api = apiReplying(200, latenessJson);

      final lateness = await notify(api, 'b1', 10) as BookingLateness;

      expect(sent.single.method, 'PUT');
      expect(
        sent.single.url.toString(),
        'http://api.test/bookings/b1/lateness',
      );
      expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
      expect(
        sent.single.headers['Content-Type'],
        startsWith('application/json'),
      );
      expect(jsonDecode(sent.single.body), {'minutes': 10});
      expect(lateness.minutes, 10);
      expect(lateness.notifiedAt, DateTime.utc(2026, 10, 26, 2, 48));
    });

    test('選んだ分（5・30 の端も）をそのまま minutes に載せ、宛先の予約の ID をパスに入れる', () async {
      for (final minutes in [5, 30]) {
        final api = apiReplying(200, {...latenessJson, 'minutes': minutes});
        await notify(api, 'booking-with-id', minutes);
        expect(sent.single.url.path, '/bookings/booking-with-id/lateness');
        expect(jsonDecode(sent.single.body), {'minutes': minutes});
      }
    });

    test('DELETE は本文なしで Bearer を付けて送り、204（本体なし）を失敗にせず終える', () async {
      final api = apiReplying(204, null);

      final error = await failureOf(withdraw(api, 'b1'));

      expect(error, isNull);
      expect(sent.single.method, 'DELETE');
      expect(
        sent.single.url.toString(),
        'http://api.test/bookings/b1/lateness',
      );
      expect(sent.single.headers['Authorization'], 'Bearer mock.student.x');
      expect(sent.single.body, isEmpty);
    });

    for (final (status, code, expected) in [
      (409, 'booking_already_started', ErrorCode.bookingAlreadyStarted),
      (409, 'lateness_not_yet_notifiable', ErrorCode.latenessNotYetNotifiable),
      (409, 'invalid_booking_state', ErrorCode.invalidBookingState),
      (422, 'validation_failed', ErrorCode.validationFailed),
      (404, 'not_found', ErrorCode.notFound),
      (401, 'unauthorized', ErrorCode.unauthorized),
    ]) {
      test(
        '知らせるの $status $code は StudentApiException にし、契約のコードを取り違えない',
        () async {
          final api = apiReplying(status, {'code': code, 'message': code});

          final error = await failureOf(notify(api, 'b1', 10));

          expect(error, isA<StudentApiException>());
          expect((error as StudentApiException).statusCode, status);
          expect(error.error!.code, expected);
        },
      );
    }

    for (final (status, code, expected) in [
      (409, 'booking_already_started', ErrorCode.bookingAlreadyStarted),
      (409, 'invalid_booking_state', ErrorCode.invalidBookingState),
      (404, 'not_found', ErrorCode.notFound),
      (401, 'unauthorized', ErrorCode.unauthorized),
    ]) {
      test(
        '取り消すの $status $code は StudentApiException にし、契約のコードを取り違えない',
        () async {
          final api = apiReplying(status, {'code': code, 'message': code});

          final error = await failureOf(withdraw(api, 'b1'));

          expect(error, isA<StudentApiException>());
          expect((error as StudentApiException).statusCode, status);
          expect(error.error!.code, expected);
        },
      );
    }

    test('通信の失敗は、契約の Error も状態コードも無い StudentApiException にする', () async {
      final api = HttpStudentApi(
        baseUrl: Uri.parse('http://api.test'),
        accessToken: () => 'mock.student.x',
        client: MockClient((_) async => throw http.ClientException('offline')),
      );

      for (final call in [notify(api, 'b1', 10), withdraw(api, 'b1')]) {
        final error = await failureOf(call);
        expect(error, isA<StudentApiException>());
        expect((error as StudentApiException).statusCode, isNull);
        expect(error.error, isNull);
      }
    });

    group('失敗の応答の Date から出した時計のずれ（clockOffset）を添える', () {
      /// 端末の時計は送った時刻が 10:00:00.000、受け取った時刻が 10:00:01.000（中間は 10:00:00.500）
      HttpStudentApi apiWithDate(int status, Object body, String? date) {
        final device = [
          DateTime.utc(2026, 11, 10, 10),
          DateTime.utc(2026, 11, 10, 10, 0, 1),
        ];
        return HttpStudentApi(
          baseUrl: Uri.parse('http://api.test'),
          accessToken: () => 'mock.student.x',
          deviceNow: () => device.removeAt(0),
          client: MockClient(
            (request) async => http.Response(
              jsonEncode(body),
              status,
              headers: {'content-type': 'application/json', 'date': ?date},
            ),
          ),
        );
      }

      for (final code in [
        'booking_already_started',
        'lateness_not_yet_notifiable',
      ]) {
        test('知らせるの 409 $code に、その応答の Date から出したずれを添える（端末が 2 分遅れ）', () async {
          final api = apiWithDate(409, {
            'code': code,
            'message': code,
          }, 'Tue, 10 Nov 2026 10:02:00 GMT');

          final error = await failureOf(notify(api, 'b1', 10));

          final exception = error as StudentApiException;
          expect(exception.error!.code.wire, code);
          expect(
            exception.clockOffset,
            const Duration(minutes: 2) - const Duration(milliseconds: 500),
          );
        });
      }

      test(
        '取り消すの 409 booking_already_started にも、ずれを添える（端末が 2 分進んでいれば負）',
        () async {
          final api = apiWithDate(409, {
            'code': 'booking_already_started',
            'message': 'started',
          }, 'Tue, 10 Nov 2026 09:58:00 GMT');

          final error = await failureOf(withdraw(api, 'b1'));

          expect(
            (error as StudentApiException).clockOffset,
            const Duration(minutes: -2) - const Duration(milliseconds: 500),
          );
        },
      );

      test('Date が無い 409 は、ずれを null にする（呼ぶ側は時計を今のままにする）', () async {
        final api = apiWithDate(409, {
          'code': 'booking_already_started',
          'message': 'started',
        }, null);

        final error = await failureOf(notify(api, 'b1', 10));

        expect((error as StudentApiException).clockOffset, isNull);
        expect(error.error!.code, ErrorCode.bookingAlreadyStarted);
      });
    });
  });
}
