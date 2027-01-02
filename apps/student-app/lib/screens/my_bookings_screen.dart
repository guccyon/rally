import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/models.dart';
import '../api/student_cancel_answer.dart';
import '../state/lateness_outcome.dart';
import '../state/student_flow.dart';
import '../ui/booking_lateness_section.dart';
import '../ui/booking_practice_section.dart';
import '../ui/cancel_booking_dialog.dart';
import '../ui/components/empty_state.dart';
import '../ui/components/notice.dart';
import '../ui/components/rally_button.dart';
import '../ui/components/rally_choice_chips.dart';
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

  /// 「遅れの知らせ」の入力を開いている予約の ID と、選んだ時間・選ばずに送った誤り（画面の見た目だけの値。「やめる」・成功・閉じる失敗で捨てる）
  final Set<String> _latenessOpen = {};
  final Map<String, int> _latenessSelected = {};
  final Set<String> _latenessChipError = {};

  /// 「遅れの知らせ」のボタンを押した予約（`my-booking-<ID>` の ID）と、その結果の知らせ（次の操作で消す）
  String? _latenessBlock;
  _LatenessNotice? _latenessNotice;

  /// 画面の上に出す知らせ（予約の状態が変わって知らせられなかった・取り消せなかったとき。次の操作で消す）
  String? _latenessTopNotice;

  /// 次の境目（入口を出す・消す時刻）に置く Timer 1 つ。まだ知らせていない予約の入口だけに効かせる
  Timer? _boundaryTimer;
  DateTime? _boundaryAt;

  /// 送信に失敗したキャンセルの理由の答え（予約の ID ごと。開き直したときの初期値。「やめる」・成功で捨てる）
  final Map<String, StudentCancelAnswer> _answers = {};

  @override
  void dispose() {
    _boundaryTimer?.cancel();
    super.dispose();
  }

  static const _loadFailedMessage = '予約を読み込めませんでした。「一覧を更新する」でもう一度読み込めます。';

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(studentFlowProvider);
    final notifier = ref.read(studentFlowProvider.notifier);
    final now = ref.watch(clockProvider)();
    final bookings = state.myBookings;
    final sections = notifier.myBookingSections();
    _armBoundaryTimer(state, notifier, sections.upcoming, now);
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
        if (_latenessTopNotice case final message?)
          Padding(
            padding: const EdgeInsets.only(bottom: RallySpacing.md),
            child: Notice(status: RallyStatus.warning, message: message),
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
            _upcoming(context, state, notifier, pending, item, index == 0, now),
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
                    ..._lateness(
                      state,
                      notifier,
                      pending,
                      item,
                      now: now,
                      past: true,
                    ),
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
    DateTime now,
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
          ..._lateness(state, notifier, pending, item, now: now),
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
      _clearNotices();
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

  static const _notifyKey = '__lateness_notify__';
  static const _withdrawKey = '__lateness_withdraw__';

  /// 「遅れの知らせ」の段。知らせた予約は、タグ・時刻と（[StudentFlowNotifier.canWithdrawLateness] が真なら）「取り消す」。
  /// まだ知らせていない予約は、入口が出せる（[StudentFlowNotifier.canNotifyLateness]）間と、断られた・送信中の間だけ出す。
  /// 開始を過ぎて「これまで」に移った予約は、一覧を読み直すまで知らせた形と押した結果・断られた文だけを残す（[past]）。キャンセル済みには出さない
  List<Widget> _lateness(
    StudentFlowState state,
    StudentFlowNotifier notifier,
    String? pending,
    MyBooking item, {
    required DateTime now,
    bool past = false,
  }) {
    if (item.booking.status == BookingStatus.cancelled) return const [];
    final id = item.booking.bookingId;
    final lateness = item.lateness;
    final rejected = state.latenessStartedRejected.contains(id);
    final canWithdraw = notifier.canWithdrawLateness(item);
    final entry = notifier.canNotifyLateness(item, now);
    final sending = state.busy && pending == '$_notifyKey$id';
    final withdrawing = state.busy && pending == '$_withdrawKey$id';
    final hasWindow =
        item.latenessNotifiableFrom != null &&
        item.latenessNotifiableUntil != null;
    final notice = _latenessNotice != null && _latenessBlock == id
        ? _latenessNotice
        : null;
    // 「まだ知らせられません」は、from を迎えるまでだけ
    final from = item.latenessNotifiableFrom;
    final notYet = notice?.notYet == true && from != null && now.isBefore(from);
    final visibleNotice = notice != null && (!notice.notYet || notYet)
        ? notice
        : null;
    final bool show;
    if (!hasWindow) {
      show = false;
    } else if (lateness != null) {
      show = !past || canWithdraw || rejected || visibleNotice != null;
    } else if (past) {
      // 409 booking_already_started で時計を直すと開始を過ぎて「これまで」に移る。読み直すまで断られた文を残す
      show = rejected || visibleNotice != null;
    } else {
      show = entry || sending || rejected || notYet;
    }
    if (!show) return const [];
    final open = entry && _latenessOpen.contains(id);
    return [
      BookingLatenessSection(
        lateness: lateness,
        showEntry: entry,
        canWithdraw: canWithdraw,
        open: open || sending,
        selected: _latenessSelected[id],
        chipError: _latenessChipError.contains(id) ? _notSelected : null,
        busy: state.busy,
        sending: sending,
        withdrawing: withdrawing,
        notice: visibleNotice == null
            ? null
            : (status: visibleNotice.status, message: visibleNotice.message),
        onOpen: () => setState(() {
          _clearNotices();
          _latenessOpen.add(id);
        }),
        onSelected: (minutes) => setState(() {
          _latenessSelected[id] = minutes;
          _latenessChipError.remove(id);
        }),
        onSend: () => _notifyLateness(id),
        onClose: () => setState(() {
          _clearNotices();
          _closeLatenessInput(id);
        }),
        onWithdraw: () => _withdrawLateness(id),
      ),
    ];
  }

  static final _notSelected = RallyChoiceChips.notSelectedMessage('遅れそうな時間');

  void _closeLatenessInput(String id) {
    _latenessOpen.remove(id);
    _latenessSelected.remove(id);
    _latenessChipError.remove(id);
  }

  /// 押した結果の知らせ（練習・遅れの知らせ）を全部消す。次の操作の頭で呼ぶ
  void _clearNotices() {
    _practiceNotice = null;
    _latenessNotice = null;
    _latenessTopNotice = null;
  }

  Future<void> _notifyLateness(String id) async {
    final minutes = _latenessSelected[id];
    if (minutes == null) {
      setState(() {
        _clearNotices();
        _latenessChipError.add(id);
      });
      return;
    }
    setState(() {
      _clearNotices();
      _pending = '$_notifyKey$id';
      _latenessBlock = id;
    });
    final notifier = ref.read(studentFlowProvider.notifier);
    final outcome = await notifier.notifyLateness(id, minutes);
    if (!mounted) return;
    final from = ref
        .read(studentFlowProvider)
        .myBookings
        ?.where((b) => b.booking.bookingId == id)
        .firstOrNull
        ?.latenessNotifiableFrom;
    setState(() {
      _pending = null;
      switch (outcome) {
        case LatenessOutcome.done:
          _closeLatenessInput(id);
          _latenessNotice = const _LatenessNotice(
            RallyStatus.success,
            'コーチに知らせました',
          );
        case LatenessOutcome.alreadyStarted:
          _closeLatenessInput(id);
          _latenessNotice = const _LatenessNotice(
            RallyStatus.danger,
            '開始時刻を過ぎたため、知らせられません。',
          );
        case LatenessOutcome.notYetNotifiable:
          _closeLatenessInput(id);
          if (from != null) {
            _latenessNotice = _LatenessNotice(
              RallyStatus.warning,
              'まだ知らせられません。${formatClockHHmm(from)} から知らせられます。',
              notYet: true,
            );
          }
        case LatenessOutcome.stateChanged:
          _closeLatenessInput(id);
          _latenessTopNotice = '予約の状態が変わったため、遅れを知らせられませんでした。';
        case LatenessOutcome.failed:
          _latenessNotice = const _LatenessNotice(
            RallyStatus.danger,
            '知らせられませんでした。「知らせる」をもう一度押してください。',
          );
        case LatenessOutcome.ignored:
          break;
      }
    });
  }

  Future<void> _withdrawLateness(String id) async {
    setState(() {
      _clearNotices();
      _pending = '$_withdrawKey$id';
      _latenessBlock = id;
    });
    final outcome = await ref
        .read(studentFlowProvider.notifier)
        .withdrawLateness(id);
    if (!mounted) return;
    setState(() {
      _pending = null;
      switch (outcome) {
        case LatenessOutcome.done:
          _latenessNotice = const _LatenessNotice(
            RallyStatus.success,
            '遅れの知らせを取り消しました',
          );
        case LatenessOutcome.alreadyStarted:
          _latenessNotice = const _LatenessNotice(
            RallyStatus.danger,
            '開始時刻を過ぎたため、取り消せません。',
          );
        case LatenessOutcome.stateChanged:
          _latenessTopNotice = '予約の状態が変わったため、遅れの知らせを取り消せませんでした。';
        case LatenessOutcome.failed || LatenessOutcome.notYetNotifiable:
          _latenessNotice = const _LatenessNotice(
            RallyStatus.danger,
            '取り消せませんでした。「遅れの知らせを取り消す」をもう一度押してください。',
          );
        case LatenessOutcome.ignored:
          break;
      }
    });
  }

  /// まだ知らせていない予約の次の境目（入口を出す `from`・消す `until`）に Timer を 1 つだけ置く。鳴ったら描き直すだけで、
  /// 入口を出すかは描き直しのたびに [StudentFlowNotifier.canNotifyLateness] が今の時刻と返った境目を比べて決める
  /// （端末の時計が進まないまま鳴っても、断られた予約の入口は戻らない）。知らせた予約の「取り消す」には効かせない
  void _armBoundaryTimer(
    StudentFlowState state,
    StudentFlowNotifier notifier,
    List<MyBooking> upcoming,
    DateTime now,
  ) {
    DateTime? next;
    for (final item in upcoming) {
      if (item.lateness != null ||
          item.booking.status == BookingStatus.cancelled ||
          state.latenessStartedRejected.contains(item.booking.bookingId)) {
        continue;
      }
      final from = item.latenessNotifiableFrom;
      final until = item.latenessNotifiableUntil;
      if (from == null || until == null) continue;
      final boundary = now.isBefore(from)
          ? from
          : now.isBefore(until)
          ? until
          : null;
      if (boundary != null && (next == null || boundary.isBefore(next))) {
        next = boundary;
      }
    }
    if (next == _boundaryAt && (next == null || _boundaryTimer != null)) return;
    _boundaryTimer?.cancel();
    _boundaryTimer = null;
    _boundaryAt = next;
    if (next == null) return;
    _boundaryTimer = Timer(next.difference(now), () {
      _boundaryTimer = null;
      _boundaryAt = null;
      if (mounted) setState(() {});
    });
  }

  Future<void> _refresh() async {
    setState(() {
      _pending = _refreshing;
      _clearNotices();
      _latenessOpen.clear();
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
      _clearNotices();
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

/// 「遅れの知らせ」のボタンの下に出す結果。[notYet] は「まだ知らせられません」で、`from` を迎えたら消す
class _LatenessNotice {
  const _LatenessNotice(this.status, this.message, {this.notYet = false});

  final RallyStatus status;
  final String message;
  final bool notYet;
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
