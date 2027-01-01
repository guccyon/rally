import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/models.dart';
import '../api/student_cancel_answer.dart';
import '../state/student_flow.dart';
import '../ui/booking_practice_section.dart';
import '../ui/cancel_booking_dialog.dart';
import '../ui/components/empty_state.dart';
import '../ui/components/notice.dart';
import '../ui/components/rally_button.dart';
import '../ui/components/section_loading.dart';
import '../ui/flow_scaffold.dart';
import '../ui/labels.dart';
import '../ui/my_booking_card.dart';
import '../ui/theme/rally_tokens.dart';

/// 自分の予約の一覧（`listMyBookings`）とキャンセル（`cancelBooking`）。
/// 「これからの予約」（開始の近い順。先頭が次のレッスンで、上に日時の 1 文を出す）と「これまでの予約」（キャンセル済み・始まったもの。操作なし）の
/// 2 つの欄に分ける。分け方と並べ方は [StudentFlowNotifier.myBookingSections] の 1 か所で決める（ホームの「これからの予約」と同じ）。
/// まだ始まっていない確定待ちの予約には「内容を確かめて確定する」を出し、押すと予約の ID で予約の確定待ちの画面を開く（確定はその画面で押す）。
/// まだ始まっていない予約にだけキャンセルのボタンと、枠を使わずにキャンセルできる境目か、今キャンセルすると
/// 枠を使うことを出し（`listMyBookings` の `free_cancel_until` / `cancel_consumes_quota`）、押したら確認してからキャンセルする。
/// 押したボタンは [_pending] に覚え、送信中はそのボタンだけを読み込み中にする。
class MyBookingsScreen extends ConsumerStatefulWidget {
  const MyBookingsScreen({super.key});

  @override
  ConsumerState<MyBookingsScreen> createState() => _MyBookingsScreenState();
}

class _MyBookingsScreenState extends ConsumerState<MyBookingsScreen> {
  /// 送信中に押したボタン（[_refreshing]＝「一覧を更新する」、そうでなければキャンセル中の予約の ID）。画面の見た目だけの値
  String? _pending;

  static const _refreshing = '__refresh__';

  /// 「次までの練習」のボタンを押したカード（`my-booking-<ID>` の ID）と、その結果の知らせ（次の操作で消す。画面の見た目だけの値）
  String? _practiceBlock;
  ({bool success, String message})? _practiceNotice;

  /// 送信に失敗したキャンセルの理由の答え（予約の ID ごと。開き直したときの初期値。「やめる」・成功で捨てる）
  final Map<String, StudentCancelAnswer> _answers = {};

  static const _loadFailedMessage = '予約を読み込めませんでした。「一覧を更新する」でもう一度読み込めます。';

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(studentFlowProvider);
    final notifier = ref.read(studentFlowProvider.notifier);
    final bookings = state.myBookings;
    final sections = notifier.myBookingSections();
    final pending = state.busy ? _pending : null;
    final loadingFirst =
        bookings == null && state.busy && !state.myBookingsLoadFailed;
    return FlowScaffold(
      title: '自分の予約',
      leading: IconButton(
        tooltip: '自分の予約を閉じる',
        icon: const Icon(Icons.close),
        onPressed: state.busy ? null : notifier.closeMyBookings,
      ),
      children: [
        if (state.myBookingsLoadFailed)
          const Padding(
            padding: EdgeInsets.only(bottom: RallySpacing.md),
            child: Notice(
              status: RallyStatus.danger,
              message: _loadFailedMessage,
            ),
          ),
        if (state.lessonGoalSaved)
          const Padding(
            padding: EdgeInsets.only(bottom: RallySpacing.md),
            child: Notice(
              status: RallyStatus.success,
              message: 'やりたいことを保存しました。コーチはレッスンの前に読めます。',
            ),
          ),
        if (loadingFirst) const _DelayedSectionLoading(),
        if (bookings != null && bookings.isEmpty)
          EmptyState(
            message: 'まだ予約はありません。スロットを探して予約すると、ここに出ます。',
            actionLabel: 'スロットを探す',
            onAction: state.busy ? null : notifier.goToSlotSearch,
          ),
        if (bookings != null && bookings.isNotEmpty) ...[
          if (sections.upcoming.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(bottom: RallySpacing.md),
              child: Text(
                nextLessonLabel(
                  sections.upcoming.first.slot.startsAt,
                  sections.upcoming.first.slot.endsAt,
                ),
              ),
            ),
          const _SectionTitle('これからの予約'),
          if (sections.upcoming.isEmpty)
            Padding(
              padding: const EdgeInsets.only(bottom: RallySpacing.lg),
              child: EmptyState(
                variant: EmptyStateVariant.section,
                message: 'まだこれからの予約はありません。コーチを探して始めましょう',
                actionLabel: 'スロットを探す',
                onAction: state.busy ? null : notifier.goToSlotSearch,
              ),
            ),
          for (final (index, item) in sections.upcoming.indexed)
            _upcoming(context, state, notifier, pending, item, index == 0),
          if (sections.past.isNotEmpty) ...[
            const _SectionTitle('これまでの予約'),
            for (final item in sections.past)
              Padding(
                key: ValueKey('my-booking-${item.booking.bookingId}'),
                padding: const EdgeInsets.only(bottom: RallySpacing.sm),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    MyBookingCard(item),
                    ..._practice(state, pending, item),
                  ],
                ),
              ),
          ],
        ],
        const SizedBox(height: RallySpacing.sm),
        RallyButton(
          label: '一覧を更新する',
          variant: RallyButtonVariant.secondary,
          loading: pending == _refreshing,
          onPressed: state.busy ? null : _refresh,
        ),
      ],
    );
  }

  /// これからの予約の 1 件。カードの下に今の操作（確定・キャンセル規定の文・キャンセル）を続けて置く
  Widget _upcoming(
    BuildContext context,
    StudentFlowState state,
    StudentFlowNotifier notifier,
    String? pending,
    MyBooking item,
    bool next,
  ) {
    final id = item.booking.bookingId;
    return Padding(
      key: ValueKey('my-booking-$id'),
      padding: const EdgeInsets.only(bottom: RallySpacing.lg),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          MyBookingCard(item, next: next),
          ..._lessonGoal(state, notifier, item),
          ..._practice(state, pending, item),
          if (notifier.canConfirm(item.booking)) ...[
            const SizedBox(height: RallySpacing.sm),
            RallyButton(
              label: '内容を確かめて確定する',
              variant: RallyButtonVariant.text,
              onPressed: state.busy ? null : () => notifier.openBooking(id),
            ),
          ],
          if (notifier.canCancel(item.booking)) ...[
            const SizedBox(height: RallySpacing.sm),
            if (notifier.cancellationUsesQuota(item))
              const Text(cancelConsumesQuotaNotice)
            else if (item.freeCancelUntil case final until?)
              Text(freeCancelUntilLabel(until)),
            const SizedBox(height: RallySpacing.sm),
            RallyButton(
              label: 'この予約をキャンセルする',
              variant: RallyButtonVariant.secondary,
              loading: pending == id,
              onPressed: state.busy ? null : () => _confirmCancel(item),
            ),
          ],
        ],
      ),
    );
  }

  /// 「やりたいこと」の段（ラベル・抜粋・入口）。ラベルと抜粋（未記入は「—」）はこれからの予約にいつも出し、
  /// 入口だけ、サーバーが決めた境目より前（[StudentFlowNotifier.canWriteLessonGoal]）のときに出す
  List<Widget> _lessonGoal(
    StudentFlowState state,
    StudentFlowNotifier notifier,
    MyBooking item,
  ) {
    final goal = item.lessonGoal;
    return [
      const SizedBox(height: RallySpacing.sm),
      Text(
        'やりたいこと',
        style: RallyTypography.caption.copyWith(color: RallyColors.textMuted),
      ),
      const SizedBox(height: RallySpacing.xs),
      if (goal == null)
        const Text('—', style: TextStyle(color: RallyColors.textMuted))
      else
        Text(
          goal.body.replaceAll(RegExp(r'\s*[\r\n]+\s*'), ' '),
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
        ),
      if (notifier.canWriteLessonGoal(item)) ...[
        const SizedBox(height: RallySpacing.xs),
        RallyButton(
          label: goal == null ? 'やりたいことを書く' : '書き直す',
          variant: RallyButtonVariant.text,
          onPressed: state.busy ? null : () => notifier.openLessonGoal(item),
        ),
      ],
    ];
  }

  /// 「次までの練習」の段。これまでのカードは自分の `practice`、これからのカードは前の回の `previous_practice` を出す
  /// （記録の宛先はどちらも練習を残した回の予約の ID）。練習が無い・載っていないカードには何も出さない
  List<Widget> _practice(
    StudentFlowState state,
    String? pending,
    MyBooking item,
  ) {
    final previous = item.previousPractice;
    final practice = previous?.practice ?? item.practice;
    if (practice == null) return const [];
    final blockId = item.booking.bookingId;
    final targetId = previous?.bookingId ?? blockId;
    final mine = _practiceBlock == blockId;
    return [
      BookingPracticeSection(
        practice: practice,
        fromStartsAt: previous?.startsAt,
        busy: state.busy,
        loading: state.busy && mine && pending == _practiceKey,
        notice: mine ? _practiceNotice : null,
        onPressed: () =>
            _setPractice(blockId, targetId, practice.doneAt == null),
      ),
    ];
  }

  static const _practiceKey = '__practice__';

  /// 記録（[done] が true）・取り消し。押した所のボタンだけを読み込み中にし、結果の知らせを押した所のボタンの下に出す
  Future<void> _setPractice(String blockId, String targetId, bool done) async {
    setState(() {
      _pending = _practiceKey;
      _practiceBlock = blockId;
      _practiceNotice = null;
    });
    final ok = await ref
        .read(studentFlowProvider.notifier)
        .setPracticeDone(targetId, done: done);
    if (!mounted) return;
    setState(() {
      _pending = null;
      _practiceNotice = ok
          ? (success: true, message: done ? 'やったと記録しました' : '記録を取り消しました')
          : (
              success: false,
              message: done
                  ? '記録できませんでした。「やったと記録する」をもう一度押してください。'
                  : '記録を取り消せませんでした。「記録を取り消す」をもう一度押してください。',
            );
    });
  }

  Future<void> _refresh() async {
    setState(() {
      _pending = _refreshing;
      _practiceNotice = null;
    });
    await ref.read(studentFlowProvider.notifier).refreshMyBookings();
    if (mounted) setState(() => _pending = null);
  }

  /// キャンセルしてよいかを確かめ、よければ `cancelBooking`。
  /// 今キャンセルすると今月のビデオ通話の枠を使うなら、そのことを添える。
  /// すばやい二度押しの 2 回目（画面の読み上げや Web 版のセマンティクスの要素からの押下は、開いたダイアログの下のボタンにも届く）は、
  /// もう確認が上に出ているので何もしない。2 枚目を重ねると、1 枚目でキャンセルしたあとに残った 2 枚目が
  /// 409 invalid_booking_state を返し、自分の操作のあとなのに状態が変わったと知らせてしまう（#1583）
  Future<void> _confirmCancel(MyBooking item) async {
    if (!(ModalRoute.of(context)?.isCurrent ?? true)) return;
    final notifier = ref.read(studentFlowProvider.notifier);
    final usesQuota = notifier.cancellationUsesQuota(item);
    final bookingId = item.booking.bookingId;
    final result = await showCancelBookingDialog(
      context,
      body:
          '${formatTimeRange(item.slot.startsAt, item.slot.endsAt)} の'
          '${sportLabel(item.slot.sport)}の予約をキャンセルします。',
      notice: usesQuota ? cancelConsumesQuotaNotice : null,
      initial: _answers[bookingId],
    );
    if (!mounted) return;
    if (!result.confirmed) {
      // 「やめる」で閉じたら、選んでいた理由は捨てる
      _answers.remove(bookingId);
      return;
    }
    // 送信に失敗したら開き直したときに残すため、成功するまで覚えておく
    final answer = result.answer;
    if (answer == null) {
      _answers.remove(bookingId);
    } else {
      _answers[bookingId] = answer;
    }
    setState(() {
      _pending = bookingId;
      _practiceNotice = null;
    });
    await notifier.cancelBooking(item.booking, answer: answer);
    final cancelled =
        ref
            .read(studentFlowProvider)
            .myBookings
            ?.any(
              (b) =>
                  b.booking.bookingId == bookingId &&
                  b.booking.status == BookingStatus.cancelled,
            ) ??
        false;
    if (cancelled) _answers.remove(bookingId);
    if (mounted) setState(() => _pending = null);
  }
}

/// 欄の見出し（ホームの欄の見出しと同じ title の段）
class _SectionTitle extends StatelessWidget {
  const _SectionTitle(this.text);

  final String text;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: RallySpacing.sm),
    child: Text(text, style: Theme.of(context).textTheme.titleMedium),
  );
}

/// 読み込み中の一文。300ms 以上かかったときだけ出す（すぐ読めたときにちらつかせない）。画面から外れるとタイマーも止める
class _DelayedSectionLoading extends StatefulWidget {
  const _DelayedSectionLoading();

  @override
  State<_DelayedSectionLoading> createState() => _DelayedSectionLoadingState();
}

class _DelayedSectionLoadingState extends State<_DelayedSectionLoading> {
  bool _visible = false;
  late final Timer _timer;

  @override
  void initState() {
    super.initState();
    _timer = Timer(const Duration(milliseconds: 300), () {
      if (mounted) setState(() => _visible = true);
    });
  }

  @override
  void dispose() {
    _timer.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _visible
      ? const Padding(
          padding: EdgeInsets.only(bottom: RallySpacing.md),
          child: SectionLoading(message: '予約を読み込んでいます…'),
        )
      : const SizedBox.shrink();
}
