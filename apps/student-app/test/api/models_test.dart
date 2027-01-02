import 'package:flutter_test/flutter_test.dart';
import 'package:rally_student_app/api/models.dart';

void main() {
  group('SendMessageRequest', () {
    test('2000 文字までの本文は作れる', () {
      final body = 'あ' * SendMessageRequest.maxBodyLength;
      expect(SendMessageRequest(body: body).toJson(), {'body': body});
    });

    test('空・空白だけの本文は ArgumentError', () {
      expect(() => SendMessageRequest(body: ''), throwsArgumentError);
      expect(() => SendMessageRequest(body: ' 　\n'), throwsArgumentError);
    });

    test('2000 文字を超える本文は ArgumentError（コードポイントで数える）', () {
      expect(() => SendMessageRequest(body: 'あ' * 2001), throwsArgumentError);
      // サロゲートペアの文字は 1 文字と数える
      expect(SendMessageRequest(body: '😀' * 2000).body, '😀' * 2000);
      expect(() => SendMessageRequest(body: '😀' * 2001), throwsArgumentError);
    });

    test('本文の代わりにスタンプを送る（本文は書かない）', () {
      final request = SendMessageRequest.stamp(StampId.niceShot);
      expect(request.toJson(), {'stamp_id': 'nice_shot'});
      expect(request.body, isNull);
      expect(SendMessageRequest(body: 'x').stampId, isNull);
    });
  });

  final message = {
    'message_id': 'm1',
    'thread_id': 't1',
    'sender_id': 'c1',
    'sender_role': 'coach',
    'kind': 'text',
    'body': 'こんにちは',
    'sent_at': '2026-10-26T03:00:00Z',
    'read_at': null,
  };

  group('Message の種類', () {
    test('本文は動画・添削を指さない', () {
      final parsed = Message.fromJson(message);
      expect(parsed.kind, MessageKind.text);
      expect(parsed.body, 'こんにちは');
      expect(parsed.videoId, isNull);
      expect(parsed.reviewId, isNull);
    });

    test('添削依頼は動画の ID、添削の返却は動画の ID と添削の ID を持つ', () {
      final request = Message.fromJson({
        ...message,
        'sender_id': 's1',
        'sender_role': 'student',
        'kind': 'video_review_request',
        'body': '動画の添削を依頼しました',
        'video_id': 'v1',
      });
      expect(request.kind, MessageKind.videoReviewRequest);
      expect(request.senderRole, MessageSenderRole.student);
      expect(request.videoId, 'v1');
      expect(request.reviewId, isNull);

      final returned = Message.fromJson({
        ...message,
        'kind': 'video_review_returned',
        'body': '動画の添削を返しました',
        'video_id': 'v1',
        'review_id': 'r1',
      });
      expect(returned.kind, MessageKind.videoReviewReturned);
      expect(returned.videoId, 'v1');
      expect(returned.reviewId, 'r1');
    });

    test('システムが流したメッセージを読む', () {
      final parsed = Message.fromJson({
        ...message,
        'sender_id': '00000000-0000-0000-0000-000000000000',
        'sender_role': 'system',
        'body': '年末年始はお休みです',
      });
      expect(parsed.senderRole, MessageSenderRole.system);
    });

    test('スタンプは種類とスタンプの ID と、古い版向けの本文の説明を読む', () {
      final parsed = Message.fromJson({
        ...message,
        'kind': 'stamp',
        'stamp_id': 'got_it',
        'body': 'スタンプ: 了解',
      });
      expect(parsed.kind, MessageKind.stamp);
      expect(parsed.stampId, StampId.gotIt);
      expect(parsed.body, 'スタンプ: 了解');
      expect(parsed.videoId, isNull);
      expect(Message.fromJson(message).stampId, isNull);
    });

    test('知らないスタンプの ID は null として読む（本文の説明は残る）', () {
      final parsed = Message.fromJson({
        ...message,
        'kind': 'stamp',
        'stamp_id': 'heart',
        'body': 'スタンプ: ハート',
      });
      expect(parsed.kind, MessageKind.stamp);
      expect(parsed.stampId, isNull);
      expect(parsed.body, 'スタンプ: ハート');
      for (final stamp in StampId.values) {
        expect(StampId.tryFromWire(stamp.wire), stamp);
      }
    });

    final unknown = {...message, 'message_id': 'm9', 'kind': 'sticker'};

    test('知らない種類のメッセージは読み飛ばさず、種類「その他」として本文（短い説明）ごと読む', () {
      final list = MessageList.fromJson({
        'thread_id': 't1',
        'messages': [message, unknown],
      });
      expect(list.messages.map((m) => m.messageId), ['m1', 'm9']);
      final parsed = Message.fromJson(unknown);
      expect(parsed.kind, MessageKind.other);
      expect(parsed.body, 'こんにちは');
    });

    test('契約にない種類だけが「その他」になる', () {
      for (final kind in MessageKind.values.where(
        (e) => e != MessageKind.other,
      )) {
        expect(MessageKind.fromWire(kind.wire), kind);
      }
      expect(MessageKind.fromWire(''), MessageKind.other);
    });

    test('最後のメッセージが知らない種類でも、種類「その他」として持つ', () {
      final thread = MessageThread.fromJson({
        'thread_id': 't1',
        'student_id': 's1',
        'coach_id': 'c1',
        'opened_at': '2026-10-26T02:00:00Z',
        'last_message': unknown,
        'unread_count': 1,
      });
      expect(thread.lastMessage?.kind, MessageKind.other);
      expect(thread.lastMessage?.body, 'こんにちは');
      expect(thread.unreadCount, 1);
    });
  });

  group('MessageThread の coach_display_name', () {
    Map<String, dynamic> json({String? name}) => {
      'thread_id': 't1',
      'student_id': 's1',
      'coach_id': 'c1',
      'opened_at': '2026-10-26T02:00:00Z',
      'last_message': null,
      'unread_count': 0,
      'coach_display_name': ?name,
    };

    test('あれば読む', () {
      expect(MessageThread.fromJson(json(name: '佐藤')).coachDisplayName, '佐藤');
    });

    test('項目ごと無ければ null（引けなかったスレッド・既読の応答）', () {
      expect(MessageThread.fromJson(json()).coachDisplayName, isNull);
    });
  });

  test('MessageThreadList.fromJson のスレッドは書き換えられない', () {
    final list = MessageThreadList.fromJson({
      'threads': [
        {
          'thread_id': 't1',
          'student_id': 's1',
          'coach_id': 'c1',
          'opened_at': '2026-10-26T02:00:00Z',
          'last_message': message,
          'unread_count': 1,
        },
      ],
    });

    expect(list.threads, hasLength(1));
    expect(() => list.threads.clear(), throwsUnsupportedError);
    expect(() => list.threads[0] = list.threads[0], throwsUnsupportedError);
  });

  test('MessageList.fromJson のメッセージは書き換えられない', () {
    final list = MessageList.fromJson({
      'thread_id': 't1',
      'messages': [message],
    });

    expect(list.messages, hasLength(1));
    expect(() => list.messages.add(list.messages[0]), throwsUnsupportedError);
    expect(() => list.messages[0] = list.messages[0], throwsUnsupportedError);
  });

  group('VideoReview.fromJson', () {
    final review = {
      'review_id': null,
      'video_id': 'v1',
      'student_id': 's1',
      'coach_id': 'c1',
      'status': 'in_progress',
      'comment': null,
      'returned_at': null,
    };

    test('AI の一次フィードバックを読む', () {
      final parsed = VideoReview.fromJson({
        ...review,
        'ai_feedback': {
          'comment': 'フォームは安定しています',
          'created_at': '2026-10-26T03:00:00Z',
        },
      });
      expect(parsed.aiFeedback?.comment, 'フォームは安定しています');
      expect(parsed.aiFeedback?.createdAt, DateTime.utc(2026, 10, 26, 3));
      expect(parsed.comment, isNull);
    });

    test('AI の一次フィードバックが null・項目がなければ null', () {
      expect(
        VideoReview.fromJson({...review, 'ai_feedback': null}).aiFeedback,
        isNull,
      );
      expect(VideoReview.fromJson(review).aiFeedback, isNull);
    });

    test('動画を送った時点のレッスンメニューを読み、null・項目がなければ null', () {
      final parsed = VideoReview.fromJson({
        ...review,
        'lesson_menu': {'lesson_menu_id': 'm1', 'name': 'サーブの動画添削'},
      });
      expect(parsed.lessonMenu?.lessonMenuId, 'm1');
      expect(parsed.lessonMenu?.name, 'サーブの動画添削');
      expect(
        VideoReview.fromJson({...review, 'lesson_menu': null}).lessonMenu,
        isNull,
      );
      expect(VideoReview.fromJson(review).lessonMenu, isNull);
    });
  });

  group('Video.fromJson', () {
    final video = {
      'video_id': 'v1',
      'student_id': 's1',
      'coach_id': 'c1',
      'sport': 'tennis',
      'status': 'awaiting_upload',
      'upload_url': 'https://objectstore.invalid/upload',
      'created_at': '2026-10-26T03:00:00Z',
    };

    test('動画を送った時点のレッスンメニューを読み、null・項目がなければ null', () {
      final parsed = Video.fromJson({
        ...video,
        'lesson_menu': {'lesson_menu_id': 'm1', 'name': 'サーブの動画添削'},
      });
      expect(parsed.lessonMenu?.lessonMenuId, 'm1');
      expect(parsed.lessonMenu?.name, 'サーブの動画添削');
      expect(
        Video.fromJson({...video, 'lesson_menu': null}).lessonMenu,
        isNull,
      );
      expect(Video.fromJson(video).lessonMenu, isNull);
    });
  });

  test('SubmitVideoRequest はメニューを選んだときだけ lesson_menu_id を書く', () {
    const request = SubmitVideoRequest(
      coachId: 'c1',
      sport: Sport.tennis,
      contentType: VideoContentType.mp4,
    );
    expect(request.toJson(), isNot(contains('lesson_menu_id')));
    expect(
      const SubmitVideoRequest(
        coachId: 'c1',
        sport: Sport.tennis,
        contentType: VideoContentType.mp4,
        lessonMenuId: 'm1',
      ).toJson()['lesson_menu_id'],
      'm1',
    );
  });

  group('CoachReview.fromJson', () {
    final review = {
      'review_id': 'r1',
      'lesson_id': 'l1',
      'rating': 5,
      'comment': '分かりやすかった',
      'submitted_at': '2026-10-26T03:00:00Z',
    };

    test('評価したレッスンのレッスンメニューを読み、null・項目がなければ null', () {
      final parsed = CoachReview.fromJson({
        ...review,
        'lesson_menu': {'lesson_menu_id': 'm1', 'name': 'サーブ集中レッスン'},
      });
      expect(parsed.lessonMenu?.lessonMenuId, 'm1');
      expect(parsed.lessonMenu?.name, 'サーブ集中レッスン');
      expect(
        CoachReview.fromJson({...review, 'lesson_menu': null}).lessonMenu,
        isNull,
      );
      expect(CoachReview.fromJson(review).lessonMenu, isNull);
    });

    test('評価されたコーチの返信を読み、null・項目がなければ null', () {
      final parsed = CoachReview.fromJson({
        ...review,
        'reply': {
          'comment': 'ありがとうございます',
          'replied_at': '2026-10-26T04:00:00Z',
        },
      });
      expect(parsed.reply?.comment, 'ありがとうございます');
      expect(parsed.reply?.repliedAt, DateTime.utc(2026, 10, 26, 4));
      expect(CoachReview.fromJson({...review, 'reply': null}).reply, isNull);
      expect(CoachReview.fromJson(review).reply, isNull);
    });
  });

  group('CoachTimeOffNotice.fromJson', () {
    final notice = {
      'notice_id': 'n1',
      'starts_on': '2026-05-12',
      'ends_on': '2026-05-18',
      'returns_on': '2026-05-19',
      'starts_at': '2026-05-11T15:00:00Z',
      'ends_at': '2026-05-18T15:00:00Z',
      'message': '体調を整えて戻ります',
    };

    test('ひとこと・期間・戻る日・始まりと終わりの時刻を読む', () {
      final parsed = CoachTimeOffNotice.fromJson(notice);
      expect(parsed.noticeId, 'n1');
      expect(parsed.message, '体調を整えて戻ります');
      expect(parsed.startsAt, DateTime.utc(2026, 5, 11, 15));
      expect(parsed.endsAt, DateTime.utc(2026, 5, 18, 15));
    });

    test('日付（starts_on・ends_on・returns_on）は暦の日付のまま読み、時刻や端末のタイムゾーンで 1 日ずれない', () {
      final parsed = CoachTimeOffNotice.fromJson(notice);
      for (final (date, y, m, d) in [
        (parsed.startsOn, 2026, 5, 12),
        (parsed.endsOn, 2026, 5, 18),
        (parsed.returnsOn, 2026, 5, 19),
      ]) {
        expect((date.year, date.month, date.day), (y, m, d));
      }
    });

    test('戻る日は returns_on をそのまま読む（ends_on + 1 日を数え直さない）', () {
      // 月をまたぐ・うるう日の前後でも、サーバーの値のまま
      final parsed = CoachTimeOffNotice.fromJson({
        ...notice,
        'starts_on': '2027-02-27',
        'ends_on': '2027-02-28',
        'returns_on': '2027-03-01',
      });
      expect(
        (parsed.returnsOn.year, parsed.returnsOn.month, parsed.returnsOn.day),
        (2027, 3, 1),
      );
      // 値がずれていても数え直さない
      final odd = CoachTimeOffNotice.fromJson({
        ...notice,
        'returns_on': '2026-05-25',
      });
      expect(odd.returnsOn.day, 25);
    });

    test('message が null・項目が無いときは null（ひとことなし）', () {
      expect(
        CoachTimeOffNotice.fromJson({...notice, 'message': null}).message,
        isNull,
      );
      final without = {...notice}..remove('message');
      expect(CoachTimeOffNotice.fromJson(without).message, isNull);
    });
  });

  group('CoachTimeOffNoticeList.fromJson', () {
    Map<String, Object?> notice(String id, String startsOn) => {
      'notice_id': id,
      'starts_on': startsOn,
      'ends_on': startsOn,
      'returns_on': '2026-06-01',
      'starts_at': '2026-05-31T15:00:00Z',
      'ends_at': '2026-06-01T15:00:00Z',
    };

    test('notices を返った順のまま読む', () {
      final list = CoachTimeOffNoticeList.fromJson({
        'notices': [notice('a', '2026-06-01'), notice('b', '2026-05-12')],
      });
      expect(list.notices.map((n) => n.noticeId), ['a', 'b']);
    });

    test('0 件は空の一覧（エラーにしない）', () {
      expect(
        CoachTimeOffNoticeList.fromJson({'notices': <Object>[]}).notices,
        isEmpty,
      );
    });
  });

  group('Slot.fromJson', () {
    final slot = {
      'slot_id': 's1',
      'coach_id': 'c1',
      'sport': 'tennis',
      'starts_at': '2026-11-01T10:00:00Z',
      'ends_at': '2026-11-01T11:00:00Z',
      'capacity': 1,
      'remaining_seats': 1,
    };

    test('コーチの表示名と自己紹介文を読む', () {
      final parsed = Slot.fromJson({
        ...slot,
        'coach_display_name': 'たなか',
        'coach_bio': 'テニス歴 20 年',
      });
      expect(parsed.coachDisplayName, 'たなか');
      expect(parsed.coachBio, 'テニス歴 20 年');
    });

    test('コーチの紹介の項目がなければ null', () {
      final parsed = Slot.fromJson(slot);
      expect(parsed.slotId, 's1');
      expect(parsed.coachDisplayName, isNull);
      expect(parsed.coachBio, isNull);
    });

    test('結びついたレッスンメニューの ID・名前・1 回の時間を読む', () {
      final parsed = Slot.fromJson({
        ...slot,
        'lesson_menu': {
          'lesson_menu_id': 'm1',
          'name': 'フォアハンドの基礎',
          'duration_minutes': 60,
        },
      });
      final menu = parsed.lessonMenu!;
      expect(menu.lessonMenuId, 'm1');
      expect(menu.name, 'フォアハンドの基礎');
      expect(menu.durationMinutes, 60);
    });

    test('非同期に直されたメニューは 1 回の時間が null', () {
      final parsed = Slot.fromJson({
        ...slot,
        'lesson_menu': {
          'lesson_menu_id': 'm1',
          'name': 'サーブの動画添削',
          'duration_minutes': null,
        },
      });
      expect(parsed.lessonMenu!.name, 'サーブの動画添削');
      expect(parsed.lessonMenu!.durationMinutes, isNull);
    });

    test('メニューが null か載っていなければ null', () {
      expect(Slot.fromJson({...slot, 'lesson_menu': null}).lessonMenu, isNull);
      expect(Slot.fromJson(slot).lessonMenu, isNull);
    });
  });

  test('MyBookingList.fromJson は予約とスロットを読み、一覧は書き換えられない', () {
    final list = MyBookingList.fromJson({
      'bookings': [
        {
          'booking': {
            'booking_id': 'b1',
            'slot_id': 's1',
            'student_id': 'st1',
            'coach_id': 'c1',
            'is_trial': true,
            'status': 'cancelled',
            'starts_at': '2026-11-01T10:00:00Z',
            'created_at': '2026-10-26T00:00:00Z',
            'confirmed_at': null,
            'cancelled_at': '2026-10-27T00:00:00Z',
          },
          'slot': {
            'slot_id': 's1',
            'coach_id': 'c1',
            'sport': 'tennis',
            'starts_at': '2026-11-01T10:00:00Z',
            'ends_at': '2026-11-01T11:00:00Z',
            'capacity': 1,
            'remaining_seats': 1,
            'coach_display_name': 'たなか',
          },
        },
      ],
    });

    expect(list.bookings, hasLength(1));
    final item = list.bookings[0];
    expect(item.booking.bookingId, 'b1');
    expect(item.booking.status, BookingStatus.cancelled);
    expect(item.slot.sport, Sport.tennis);
    expect(item.slot.endsAt, DateTime.utc(2026, 11, 1, 11));
    expect(item.slot.coachDisplayName, 'たなか');
    expect(item.slot.coachBio, isNull);
    expect(item.booking.lessonMenu, isNull);
    expect(() => list.bookings.clear(), throwsUnsupportedError);
    // trial_available の載っていない応答は null
    expect(list.trialAvailable, isNull);
  });

  group('MyBooking の「やりたいこと」と書ける境目（booking_lesson_goal）', () {
    final item = {
      'booking': {
        'booking_id': 'b1',
        'slot_id': 's1',
        'student_id': 'st1',
        'coach_id': 'c1',
        'is_trial': false,
        'status': 'confirmed',
        'starts_at': '2026-11-01T10:00:00Z',
        'created_at': '2026-10-26T00:00:00Z',
      },
      'slot': {
        'slot_id': 's1',
        'coach_id': 'c1',
        'sport': 'tennis',
        'starts_at': '2026-11-01T10:00:00Z',
        'ends_at': '2026-11-01T11:00:00Z',
        'capacity': 1,
        'remaining_seats': 0,
      },
    };

    test('載っていれば本文・書いた時刻・書ける境目を読む', () {
      final read = MyBooking.fromJson({
        ...item,
        'lesson_goal': {
          'body': 'バックハンドの打点を見てほしい\n腰の回し方も',
          'updated_at': '2026-10-30T09:00:00Z',
        },
        'lesson_goal_editable_until': '2026-11-01T10:00:00Z',
      });
      expect(read.lessonGoal?.body, 'バックハンドの打点を見てほしい\n腰の回し方も');
      expect(read.lessonGoal?.updatedAt, DateTime.utc(2026, 10, 30, 9));
      expect(read.lessonGoalEditableUntil, DateTime.utc(2026, 11, 1, 10));
    });

    test('null の項目と、載っていない応答（後から足した項目）は null', () {
      final nulls = MyBooking.fromJson({
        ...item,
        'lesson_goal': null,
        'lesson_goal_editable_until': null,
      });
      expect(nulls.lessonGoal, isNull);
      expect(nulls.lessonGoalEditableUntil, isNull);
      final absent = MyBooking.fromJson(item);
      expect(absent.lessonGoal, isNull);
      expect(absent.lessonGoalEditableUntil, isNull);
    });

    test('遅れの知らせと知らせられる境目の 3 項目は、載っていれば読む', () {
      final read = MyBooking.fromJson({
        ...item,
        'lateness': {'minutes': 15, 'notified_at': '2026-11-01T09:40:00Z'},
        'lateness_notifiable_from': '2026-11-01T08:00:00Z',
        'lateness_notifiable_until': '2026-11-01T10:00:00Z',
      });
      expect(read.lateness?.minutes, 15);
      expect(read.lateness?.notifiedAt, DateTime.utc(2026, 11, 1, 9, 40));
      expect(read.latenessNotifiableFrom, DateTime.utc(2026, 11, 1, 8));
      expect(read.latenessNotifiableUntil, DateTime.utc(2026, 11, 1, 10));
    });

    test('遅れの知らせの 3 項目は、null や載っていない応答で null', () {
      final nulls = MyBooking.fromJson({
        ...item,
        'lateness': null,
        'lateness_notifiable_from': null,
        'lateness_notifiable_until': null,
      });
      expect(nulls.lateness, isNull);
      expect(nulls.latenessNotifiableFrom, isNull);
      expect(nulls.latenessNotifiableUntil, isNull);
      final absent = MyBooking.fromJson(item);
      expect(absent.lateness, isNull);
      expect(absent.latenessNotifiableFrom, isNull);
      expect(absent.latenessNotifiableUntil, isNull);
    });
  });

  test('MyBookingList.fromJson はサーバーが判定した体験予約の可否 trial_available を読む', () {
    expect(
      MyBookingList.fromJson({'bookings': <dynamic>[], 'trial_available': true})
          .trialAvailable,
      isTrue,
    );
    expect(
      MyBookingList.fromJson({
        'bookings': <dynamic>[],
        'trial_available': false,
      }).trialAvailable,
      isFalse,
    );
  });

  test('MyVideoList をコンストラクタで直接作っても、渡した元を変えても一覧は変わらず、書き換えられない', () {
    final video = MyVideo(
      videoId: 'v1',
      coachId: 'c1',
      sport: Sport.tennis,
      submittedAt: DateTime.utc(2026, 10, 26),
      reviewStatus: VideoReviewStatus.inProgress,
    );
    final source = [video];
    final list = MyVideoList(videos: source);
    source.clear();
    expect(list.videos, [video]);
    expect(() => list.videos.clear(), throwsUnsupportedError);
    expect(() => list.videos.add(video), throwsUnsupportedError);
  });

  test('LiveLessonSession の予約の一覧は、コンストラクタで直接作っても渡した元を変えても変わらず、書き換えられない', () {
    const booking = LiveLessonSessionBooking(bookingId: 'b1', studentId: 's1');
    final source = [booking];
    final session = LiveLessonSession(
      sessionId: 'ls1',
      bookingId: 'b1',
      studentId: 's1',
      coachId: 'c1',
      status: LiveLessonSessionStatus.inProgress,
      startedAt: DateTime.utc(2026, 10, 28, 3),
      bookings: source,
    );
    source.clear();
    expect(session.bookings, [booking]);
    expect(() => session.bookings.clear(), throwsUnsupportedError);
    expect(() => session.bookings.add(booking), throwsUnsupportedError);
  });

  test('MyVideoList.fromJson は添削の状態と任意の項目を読み、一覧は書き換えられない', () {
    final list = MyVideoList.fromJson({
      'videos': [
        {
          'video_id': 'v1',
          'coach_id': 'c1',
          'coach_display_name': 'たなか',
          'sport': 'tennis',
          'submitted_at': '2026-10-26T00:00:00Z',
          'review_status': 'in_progress',
          'returned_at': null,
          'lesson_menu': {'lesson_menu_id': 'm1', 'name': 'サーブの動画添削'},
        },
        {
          'video_id': 'v2',
          'coach_id': 'c2',
          'sport': 'soccer',
          'submitted_at': '2026-10-25T00:00:00Z',
          'review_status': 'returned',
          'returned_at': '2026-10-25T12:00:00Z',
          'lesson_menu': null,
        },
      ],
    });

    expect(list.videos, hasLength(2));
    final waiting = list.videos[0];
    expect(waiting.videoId, 'v1');
    expect(waiting.coachDisplayName, 'たなか');
    expect(waiting.sport, Sport.tennis);
    expect(waiting.submittedAt, DateTime.utc(2026, 10, 26));
    expect(waiting.reviewStatus, VideoReviewStatus.inProgress);
    expect(waiting.returnedAt, isNull);
    expect(waiting.lessonMenu?.name, 'サーブの動画添削');
    final returned = list.videos[1];
    // コーチのアカウントが引けないときは表示名が載らない
    expect(returned.coachDisplayName, isNull);
    expect(returned.reviewStatus, VideoReviewStatus.returned);
    expect(returned.returnedAt, DateTime.utc(2026, 10, 25, 12));
    expect(returned.lessonMenu, isNull);
    expect(() => list.videos.clear(), throwsUnsupportedError);
  });

  test('MyLessonCompletionList.fromJson は通話と動画添削・任意の項目を読み、一覧は書き換えられない', () {
    final list = MyLessonCompletionList.fromJson({
      'lesson_completions': [
        {
          'lesson_id': 'l1',
          'coach_id': 'c1',
          'coach_display_name': '佐藤',
          'lesson_type': 'async_lesson',
          'session_id': null,
          'video_id': 'v1',
          'completed_at': '2026-10-26T00:00:00Z',
          'lesson_menu': {'lesson_menu_id': 'm1', 'name': 'サーブの動画添削'},
          'is_reviewed': false,
        },
        {
          'lesson_id': 'l2',
          'coach_id': 'c2',
          'lesson_type': 'live_lesson',
          'session_id': 'ls1',
          'video_id': null,
          'completed_at': '2026-10-25T00:00:00Z',
          'lesson_menu': null,
          'is_reviewed': true,
        },
      ],
    });

    expect(list.lessonCompletions, hasLength(2));
    final async = list.lessonCompletions[0];
    expect(async.lessonId, 'l1');
    expect(async.coachDisplayName, '佐藤');
    expect(async.lessonType, LessonType.asyncLesson);
    expect(async.sessionId, isNull);
    expect(async.videoId, 'v1');
    expect(async.completedAt, DateTime.utc(2026, 10, 26));
    expect(async.lessonMenu?.lessonMenuId, 'm1');
    expect(async.lessonMenu?.name, 'サーブの動画添削');
    expect(async.isReviewed, isFalse);
    final live = list.lessonCompletions[1];
    // コーチのアカウントが引けないときは表示名が載らない
    expect(live.coachDisplayName, isNull);
    expect(live.lessonType, LessonType.liveLesson);
    expect(live.sessionId, 'ls1');
    expect(live.videoId, isNull);
    expect(live.lessonMenu, isNull);
    expect(live.isReviewed, isTrue);
    expect(() => list.lessonCompletions.clear(), throwsUnsupportedError);
  });

  group('Booking のレッスンメニュー', () {
    final booking = {
      'booking_id': 'b1',
      'slot_id': 's1',
      'student_id': 'st1',
      'coach_id': 'c1',
      'is_trial': false,
      'status': 'confirmed',
      'starts_at': '2026-11-01T10:00:00Z',
      'created_at': '2026-10-26T00:00:00Z',
      'confirmed_at': '2026-10-26T00:01:00Z',
      'cancelled_at': null,
    };

    test('予約した時点のメニューの ID・名前・1 回の時間を読む', () {
      final menu = Booking.fromJson({
        ...booking,
        'lesson_menu': {
          'lesson_menu_id': 'm1',
          'name': 'フォアハンドの基礎',
          'duration_minutes': 60,
        },
      }).lessonMenu!;
      expect(menu.lessonMenuId, 'm1');
      expect(menu.name, 'フォアハンドの基礎');
      expect(menu.durationMinutes, 60);
    });

    test('予約した時点で非同期に直されていたメニューは 1 回の時間が null', () {
      final menu = Booking.fromJson({
        ...booking,
        'lesson_menu': {
          'lesson_menu_id': 'm1',
          'name': 'サーブの動画添削',
          'duration_minutes': null,
        },
      }).lessonMenu!;
      expect(menu.name, 'サーブの動画添削');
      expect(menu.durationMinutes, isNull);
    });

    test('メニューが null か載っていなければ null', () {
      expect(
        Booking.fromJson({...booking, 'lesson_menu': null}).lessonMenu,
        isNull,
      );
      expect(Booking.fromJson(booking).lessonMenu, isNull);
    });
  });

  group('Booking のスロットの終了時刻・スポーツ・コーチの表示名（#1573）', () {
    final booking = {
      'booking_id': 'b1',
      'slot_id': 's1',
      'student_id': 'st1',
      'coach_id': 'c1',
      'is_trial': true,
      'status': 'pending',
      'starts_at': '2026-11-01T10:00:00Z',
      'created_at': '2026-10-26T00:00:00Z',
    };

    test('載っていれば読む', () {
      final read = Booking.fromJson({
        ...booking,
        'ends_at': '2026-11-01T11:00:00Z',
        'sport': 'tennis',
        'coach_display_name': '山田コーチ',
      });
      expect(read.endsAt, DateTime.utc(2026, 11, 1, 11));
      expect(read.sport, Sport.tennis);
      expect(read.coachDisplayName, '山田コーチ');
    });

    test('載っていない応答（後から足した項目）も読めて null', () {
      final read = Booking.fromJson(booking);
      expect(read.endsAt, isNull);
      expect(read.sport, isNull);
      expect(read.coachDisplayName, isNull);
    });
  });

  group('契約プラン', () {
    test('StartSubscriptionRequest は plan を選んだときだけ送る', () {
      expect(
        const StartSubscriptionRequest(
          sport: Sport.tennis,
          paymentMethodToken: 'tok_mock',
        ).toJson(),
        {'sport': 'tennis', 'payment_method_token': 'tok_mock'},
      );
      expect(
        const StartSubscriptionRequest(
          sport: Sport.tennis,
          plan: SubscriptionPlan.plus,
          paymentMethodToken: 'tok_mock',
        ).toJson(),
        {'sport': 'tennis', 'plan': 'plus', 'payment_method_token': 'tok_mock'},
      );
    });

    test('Entitlement.fromJson はプランと暦月の上限を読み、ワンショットのプランは null', () {
      final plus = Entitlement.fromJson({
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
      });
      expect(plus.plan, SubscriptionPlan.plus);
      expect(plus.liveLessonQuota!.limit, 4);

      final oneShot = Entitlement.fromJson({
        'entitlement_id': 'e2',
        'student_id': 's2',
        'contract_type': 'one_shot',
        'sport': 'golf',
        'plan': null,
        'live_lesson_quota': null,
        'remaining_video_reviews': 1,
      });
      expect(oneShot.plan, isNull);
    });

    test('Subscription.fromJson はプランを読む', () {
      final subscription = Subscription.fromJson({
        'subscription_id': 'sub1',
        'student_id': 's1',
        'sport': 'tennis',
        'plan': 'standard',
        'status': 'active',
        'started_at': '2026-10-26T00:00:00Z',
      });
      expect(subscription.plan, SubscriptionPlan.standard);
    });
  });

  test('SubscriptionPlanList をコンストラクタで直接作っても、渡した元を変えても一覧は変わらず、書き換えられない', () {
    const standard = SubscriptionPlanDetail(
      plan: SubscriptionPlan.standard,
      liveLessonsPerMonth: 2,
    );
    final source = [standard];
    final list = SubscriptionPlanList(plans: source);
    source.clear();
    expect(list.plans, [standard]);
    expect(() => list.plans.clear(), throwsUnsupportedError);
    expect(() => list.plans.add(standard), throwsUnsupportedError);
  });

  test('SubscriptionPlanList.fromJson はプランと上限を読み、一覧は書き換えられない', () {
    final list = SubscriptionPlanList.fromJson({
      'plans': [
        {'plan': 'standard', 'live_lessons_per_month': 2},
        {'plan': 'plus', 'live_lessons_per_month': 4},
      ],
    });
    expect(list.plans.map((p) => p.plan), [
      SubscriptionPlan.standard,
      SubscriptionPlan.plus,
    ]);
    expect(list.plans.map((p) => p.liveLessonsPerMonth), [2, 4]);
    expect(() => list.plans.clear(), throwsUnsupportedError);
  });

  test('CoachListingList をコンストラクタで直接作っても、渡した元を変えても一覧は変わらず、書き換えられない', () {
    const coach = CoachListing(
      coachId: 'c1',
      displayName: '佐藤',
      sport: Sport.tennis,
      reviewCount: 0,
      averageRating: null,
      publishedLessonMenuCount: 0,
    );
    final source = [coach];
    final list = CoachListingList(coaches: source);
    source.clear();
    expect(list.coaches, [coach]);
    expect(() => list.coaches.clear(), throwsUnsupportedError);
    expect(() => list.coaches.add(coach), throwsUnsupportedError);
  });

  test('CoachListingList.fromJson の一覧は書き換えられない', () {
    final list = CoachListingList.fromJson({
      'coaches': [
        {
          'coach_id': 'c1',
          'display_name': '佐藤',
          'sport': 'tennis',
          'review_count': 0,
          'average_rating': null,
          'published_lesson_menu_count': 0,
        },
      ],
    });
    expect(list.coaches.single.coachId, 'c1');
    expect(() => list.coaches.clear(), throwsUnsupportedError);
  });

  test('SubscriptionPlanDetail は上限が 1 未満なら作れない（契約の minimum: 1）', () {
    for (final value in [0, -1]) {
      expect(
        () => SubscriptionPlanDetail.fromJson({
          'plan': 'plus',
          'live_lessons_per_month': value,
        }),
        throwsFormatException,
      );
      expect(
        () => SubscriptionPlanDetail(
          plan: SubscriptionPlan.plus,
          liveLessonsPerMonth: value,
        ),
        throwsA(isA<AssertionError>()),
      );
    }
  });

  test('SubscriptionPlanList.fromJson は項目が欠けた・型が違う応答を FormatException にする', () {
    for (final json in <Map<String, dynamic>>[
      {},
      {'plans': null},
      {'plans': 'standard'},
      {
        'plans': ['plus'],
      },
      {
        'plans': [
          {'plan': 'plus'},
        ],
      },
      {
        'plans': [
          {'live_lessons_per_month': 4},
        ],
      },
      {
        'plans': [
          {'plan': 'plus', 'live_lessons_per_month': '4'},
        ],
      },
      {
        'plans': [
          {'plan': 1, 'live_lessons_per_month': 4},
        ],
      },
    ]) {
      expect(() => SubscriptionPlanList.fromJson(json), throwsFormatException);
    }
  });

  group('NextActionList', () {
    test('サーバーの並びのまま読み、kind ごとの項目を写す', () {
      final list = NextActionList.fromJson({
        'next_actions': [
          {
            'kind': 'confirm_booking',
            'booking_id': 'b-1',
            'is_trial': true,
            'starts_at': '2026-10-28T03:00:00Z',
            'ends_at': '2026-10-28T03:30:00Z',
            'sport': 'tennis',
            'lesson_menu': {
              'lesson_menu_id': 'm-1',
              'name': 'フォアハンドの基礎',
              'duration_minutes': 30,
            },
            'coach_display_name': null,
          },
          {
            'kind': 'record_lesson_completion',
            'lesson_type': 'live_lesson',
            'session_id': 's-1',
            'starts_at': '2026-10-28T03:00:00Z',
            'ends_at': '2026-10-28T03:30:00Z',
            'coach_display_name': '山田 花子',
          },
          {'kind': 'start_subscription'},
        ],
      });

      expect(list.nextActions.map((a) => a.kind), [
        NextActionKind.confirmBooking,
        NextActionKind.recordLessonCompletion,
        NextActionKind.startSubscription,
      ]);
      final confirm = list.nextActions.first;
      expect(confirm.bookingId, 'b-1');
      expect(confirm.isTrial, isTrue);
      expect(confirm.sport, Sport.tennis);
      expect(confirm.lessonMenu?.durationMinutes, 30);
      expect(confirm.coachDisplayName, isNull);
      expect(confirm.completion, isNull);
      final completion = list.nextActions[1].completion;
      expect(completion, isA<LiveLessonCompletion>());
      expect((completion! as LiveLessonCompletion).sessionId, 's-1');
      expect(
        () => list.nextActions.add(list.nextActions.first),
        throwsUnsupportedError,
      );
    });

    test('このアプリの版が知らない kind の行は出さない', () {
      final list = NextActionList.fromJson({
        'next_actions': [
          {'kind': 'review_lesson', 'lesson_id': 'l-1'},
          {
            'kind': 'record_lesson_completion',
            'lesson_type': 'async_lesson',
            'video_id': 'v-1',
            'returned_at': '2026-10-29T00:30:00Z',
          },
        ],
      });

      expect(list.nextActions, hasLength(1));
      final completion = list.nextActions.single.completion;
      expect((completion! as AsyncLessonCompletion).videoId, 'v-1');
    });
  });
}
