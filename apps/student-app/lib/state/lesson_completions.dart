import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/models.dart';
import '../api/student_api.dart';
import 'lesson_review.dart';
import 'student_flow.dart';

/// 受けたレッスン（生徒の完了したレッスン。glossary の lesson_completion）の画面の状態。画面の段（[FlowStep]）と、
/// API を呼んでいる間の印・直前の操作の失敗の文言はアプリ全体で 1 つなので、[StudentFlowState] の `step` / `busy` /
/// `errorMessage` を使う。一覧をコンストラクタで写して持つので const では作らない。
class LessonCompletionsState {
  LessonCompletionsState({
    List<MyLessonCompletion>? completions,
    this.failed = false,
    this.reviewing,
    this.coachId,
    // 渡した元のリストを後で変えても状態が変わらないよう、読み取り専用の写しを持つ
  }) : completions = completions == null
           ? null
           : List.unmodifiable(completions);

  /// 受けたレッスン（`listMyLessonCompletions`。サーバーの並び（完了した時刻の新しい順）のまま）。
  /// 読み込む前・読み込み中・読めなかったときは null
  final List<MyLessonCompletion>? completions;

  /// 一覧を読めなかったら true（画面にその旨と読み直しのボタンを出す）
  final bool failed;

  /// 一覧の行から評価の画面（[FlowStep.lessonCompletionReview]）に進んだ、評価する完了したレッスン
  final MyLessonCompletion? reviewing;

  /// 絞り込み中のコーチ（`MyLessonCompletion.coachId`）。null は「すべて」。画面を開き直すと null に戻る
  final String? coachId;
}

/// コーチの絞り込みの選択肢 1 つ。[number] は同じ呼び名のコーチが 2 人以上のときだけ付く通し番号（1 から）
typedef CoachFilterOption = ({
  String coachId,
  String? displayName,
  int? number,
});

final lessonCompletionsProvider =
    NotifierProvider<LessonCompletionsNotifier, LessonCompletionsState>(
      LessonCompletionsNotifier.new,
    );

/// 受けたレッスンの画面の操作。`listMyLessonCompletions` を呼ぶのはここだけ。段の移動と busy は [StudentFlowNotifier] に任せる
/// （[StudentFlowNotifier.moveTo] と [StudentFlowNotifier.run]）。評価を送る操作は [LessonReviewNotifier]。
class LessonCompletionsNotifier extends Notifier<LessonCompletionsState> {
  /// [initial] はテストで途中の画面から始めるときに渡す。
  LessonCompletionsNotifier([LessonCompletionsState? initial])
    : _initial = initial ?? LessonCompletionsState();

  final LessonCompletionsState _initial;

  @override
  LessonCompletionsState build() => _initial;

  StudentApi get _api => ref.read(studentApiProvider);

  StudentFlowNotifier get _flow => ref.read(studentFlowProvider.notifier);

  /// 受けたレッスンの画面の 2 つの欄。まだ評価していない（上）と評価した（下）に分ける。
  /// 評価済みの判定は API の `isReviewed` か、一覧を読んだあとにこの端末で評価したか（[LessonReviewState.isReviewed]）で、
  /// ここの 1 か所だけで決める（画面の「評価する」の出し分けも [sections] の欄で決め、判定を別に持たない）。
  /// 欄の中は `listMyLessonCompletions` の順（完了の新しい順）のまま並べ替えない
  /// 絞り込み中（[LessonCompletionsState.coachId]）なら、そのコーチのレッスンだけを分ける
  ({List<MyLessonCompletion> unreviewed, List<MyLessonCompletion> reviewed})
  sections() {
    final review = ref.read(lessonReviewProvider);
    final unreviewed = <MyLessonCompletion>[];
    final reviewed = <MyLessonCompletion>[];
    final coachId = state.coachId;
    for (final item in state.completions ?? const <MyLessonCompletion>[]) {
      if (coachId != null && item.coachId != coachId) continue;
      (item.isReviewed || review.isReviewed(item.lessonId)
              ? reviewed
              : unreviewed)
          .add(item);
    }
    return (unreviewed: unreviewed, reviewed: reviewed);
  }

  /// 絞り込みの選択肢（「すべて」は画面が先頭に足す）。コーチごとに 1 つで、並びは一覧の初めて出た順（最近受けた順）。
  /// 絞り込みを出すのは 2 人以上のときだけなので、1 人以下なら空にする。
  /// 呼び名（名前が無ければ「担当コーチ」）が同じコーチが 2 人以上いるときだけ、その呼び名に 1 から番号を付ける
  List<CoachFilterOption> coachOptions() {
    final names = <String, String?>{};
    for (final item in state.completions ?? const <MyLessonCompletion>[]) {
      names.putIfAbsent(item.coachId, () => item.coachDisplayName);
    }
    if (names.length < 2) return const [];
    final totals = <String?, int>{};
    for (final name in names.values) {
      totals[name] = (totals[name] ?? 0) + 1;
    }
    final seen = <String?, int>{};
    return [
      for (final e in names.entries)
        (
          coachId: e.key,
          displayName: e.value,
          number: totals[e.value]! > 1
              ? seen[e.value] = (seen[e.value] ?? 0) + 1
              : null,
        ),
    ];
  }

  /// コーチで絞る（null は「すべて」）。手元の一覧を絞るだけで API は呼ばない
  void selectCoach(String? coachId) {
    state = LessonCompletionsState(
      completions: state.completions,
      failed: state.failed,
      reviewing: state.reviewing,
      coachId: coachId,
    );
  }

  /// 受けたレッスンの画面を開き、一覧を読む（開くたびに読み直し、絞り込みは「すべて」に戻す）
  Future<void> open() {
    state = LessonCompletionsState();
    _flow.moveTo(FlowStep.lessonCompletions);
    return refresh();
  }

  /// ホームの「次のレッスンを予約する」の入口のために一覧を読む（[StudentFlowNotifier] がホームの欄と並べて呼ぶ）。
  /// 入口は完了したレッスンが 1 件でもあれば出す（初回かどうかはサーバーの記録が決めるので、アプリでは数え直さない。ADR 0006）。
  /// 読めなければ入口を出さないだけで、失敗の文言は出さない
  Future<void> loadForHome() async {
    try {
      final list = await _api.listMyLessonCompletions();
      if (!ref.mounted) return;
      state = LessonCompletionsState(completions: list.lessonCompletions);
    } on StudentApiException {
      if (!ref.mounted) return;
      state = LessonCompletionsState();
    }
  }

  /// 一覧を読み直す。読めなければ [LessonCompletionsState.failed] を立て、画面の一覧の欄にだけその旨を出す
  /// （失敗の文言は出さない）
  /// 絞り込みは読み直しても残す（読み直した一覧にそのコーチがいなければ「すべて」に戻す）
  Future<void> refresh() => _flow.run(() async {
    final coachId = state.coachId;
    state = LessonCompletionsState(coachId: coachId);
    try {
      final list = await _api.listMyLessonCompletions();
      if (!ref.mounted) return;
      state = LessonCompletionsState(
        completions: list.lessonCompletions,
        coachId: list.lessonCompletions.any((c) => c.coachId == coachId)
            ? coachId
            : null,
      );
    } on StudentApiException {
      if (!ref.mounted) return;
      state = LessonCompletionsState(failed: true, coachId: coachId);
    }
  });

  /// まだ評価していない行から、そのレッスンを評価する画面へ進む（評価の操作は [LessonReviewNotifier]）
  void review(MyLessonCompletion completion) {
    state = LessonCompletionsState(
      completions: state.completions,
      failed: state.failed,
      reviewing: completion,
      coachId: state.coachId,
    );
    _flow.moveTo(FlowStep.lessonCompletionReview);
  }

  /// 評価の画面から一覧に戻る（評価を付けたかを読み直す）
  Future<void> backFromReview() {
    _flow.moveTo(FlowStep.lessonCompletions);
    return refresh();
  }

  /// 動画添削の行から、その動画の添削結果を開く（読むだけ。閉じるとこの画面に戻る）。
  /// 読めなければこの画面に留まって失敗の文言を出す
  Future<void> openVideoReview(MyLessonCompletion completion) =>
      _flow.openMyVideoReview(completion.videoId!);
}
