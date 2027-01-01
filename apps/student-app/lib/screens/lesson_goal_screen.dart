import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../api/models.dart';
import '../state/student_flow.dart';
import '../ui/character_count.dart';
import '../ui/components/confirm_dialog.dart';
import '../ui/components/description_list.dart';
import '../ui/components/notice.dart';
import '../ui/components/rally_button.dart';
import '../ui/flow_scaffold.dart';
import '../ui/labels.dart';
import '../ui/theme/rally_tokens.dart';

/// 「やりたいことを書く」（S2。`saveMyBookingLessonGoal`）。自分の予約の 1 件の入口から開き、保存すると自分の予約に戻る
/// （成功の知らせは自分の予約が出す）。書き直しは保存済みの文を入れて開く。
/// 空・空白だけのときは「保存する」を無効にして理由を出す。書きかけで戻る（アプリバーの戻る・端末の戻る）と確認を出す
/// （[leaveLessonGoal]）。保存のときに 409 が返ったら書けなくなった状態にし、入れた文は残して読むだけにする
/// （始まった・キャンセルされたで文を分ける）。開いた予約は [StudentFlowState.lessonGoalBookingId]、書きかけは
/// [StudentFlowState.lessonGoalDraft] にも写す（端末の戻るが確認を要るか知るため）。
class LessonGoalScreen extends ConsumerStatefulWidget {
  const LessonGoalScreen({super.key});

  @override
  ConsumerState<LessonGoalScreen> createState() => _LessonGoalScreenState();
}

/// 契約の `SaveBookingLessonGoalRequest.body` の maxLength
const _maxLength = 300;

const _startedMessage =
    'レッスンが始まったため、やりたいことを保存できませんでした。伝えたいことは、レッスンの中でコーチに話してください。';
const _cancelledMessage =
    'この予約はキャンセルされたため、やりたいことを保存できませんでした。「自分の予約」に戻って、予約を確かめてください。';
const _failedMessage = '保存できませんでした。通信を確かめて、もう一度「保存する」を押してください。';

class _LessonGoalScreenState extends ConsumerState<LessonGoalScreen> {
  late final TextEditingController _controller;

  @override
  void initState() {
    super.initState();
    _controller = TextEditingController(
      text: ref.read(studentFlowProvider).lessonGoalDraft,
    );
    _controller.addListener(_changed);
  }

  void _changed() {
    setState(() {});
    ref.read(studentFlowProvider.notifier).editLessonGoal(_controller.text);
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.watch(studentFlowProvider);
    final notifier = ref.read(studentFlowProvider.notifier);
    final item = state.myBookings
        ?.where((b) => b.booking.bookingId == state.lessonGoalBookingId)
        .firstOrNull;
    if (item == null) return const SizedBox.shrink();
    final failure = state.lessonGoalFailure;
    final locked = failure?.locked ?? false;
    final empty = _controller.text.trim().isEmpty;
    final busy = state.busy;
    return FlowScaffold(
      title: 'やりたいことを書く',
      showNavigation: false,
      leading: IconButton(
        tooltip: '自分の予約に戻る',
        icon: const Icon(Icons.arrow_back),
        onPressed: busy ? null : () => leaveLessonGoal(context, notifier),
      ),
      children: [
        if (failure != null)
          Padding(
            padding: const EdgeInsets.only(bottom: RallySpacing.md),
            child: Notice(
              status: RallyStatus.danger,
              message: switch (failure) {
                LessonGoalFailure.started => _startedMessage,
                LessonGoalFailure.cancelled => _cancelledMessage,
                LessonGoalFailure.other => _failedMessage,
              },
            ),
          ),
        DescriptionList(
          variant: DescriptionListVariant.stacked,
          items: [
            DescriptionItem(
              'レッスン',
              text: formatTimeRange(item.slot.startsAt, item.slot.endsAt),
            ),
            DescriptionItem('コーチ', text: item.slot.coachDisplayName),
            if (item.booking.lessonMenu case final menu?)
              DescriptionItem('メニュー', text: _menuText(menu)),
          ],
        ),
        const SizedBox(height: RallySpacing.md),
        TextField(
          controller: _controller,
          enabled: !busy,
          readOnly: locked,
          minLines: 5,
          maxLines: null,
          maxLength: _maxLength,
          keyboardType: TextInputType.multiline,
          decoration: withCharacterCount(
            const InputDecoration(
              labelText: 'やりたいこと・困っていること',
              helperText: '書かなくてもレッスンは受けられます。コーチがレッスンの前に読みます。',
              helperMaxLines: 3,
              alignLabelWithHint: true,
            ),
            text: _controller.text,
            maxLength: _maxLength,
          ),
        ),
        if (!locked) ...[
          const SizedBox(height: RallySpacing.md),
          RallyButton(
            label: '保存する',
            loading: busy,
            onPressed: busy || empty
                ? null
                : () => notifier.saveLessonGoal(_controller.text),
          ),
          if (empty && !busy)
            Padding(
              padding: const EdgeInsets.only(top: RallySpacing.sm),
              child: Text(
                '1 字以上書くと保存できます。',
                style: RallyTypography.small.copyWith(
                  color: RallyColors.textMuted,
                ),
              ),
            ),
        ],
      ],
    );
  }

  static String _menuText(BookingLessonMenu menu) =>
      switch (menu.durationMinutes) {
        final minutes? => '${menu.name} $minutes 分',
        null => menu.name,
      };
}

/// 「やりたいことを書く」から自分の予約へ戻る（アプリバーの戻る・端末の戻る）。
/// 保存した文から変わっていれば、捨ててよいかを確かめる（「書いた内容を捨てる」で戻り、「やめる」で書き続ける）
Future<void> leaveLessonGoal(
  BuildContext context,
  StudentFlowNotifier notifier,
) async {
  if (notifier.lessonGoalNeedsConfirm) {
    final discard = await showConfirmDialog(
      context,
      title: '書いた内容を捨てますか？',
      body: '保存していない内容は消えます。予約はそのまま残ります。',
      confirmLabel: '書いた内容を捨てる',
      danger: true,
    );
    if (!discard) return;
  }
  notifier.closeLessonGoal();
}
