import 'package:flutter/material.dart';

import '../api/models.dart';
import 'components/notice.dart';
import 'components/rally_button.dart';
import 'components/rally_choice_chips.dart';
import 'components/status_tag.dart';
import 'labels.dart';
import 'theme/rally_tokens.dart';

/// 知らせられる遅れの見込み（分）。契約の enum（5・10・15・20・30）と同じ
const latenessMinuteChoices = [5, 10, 15, 20, 30];

/// 「遅れの知らせ」の段（承認済みデザイン S1）。カードの「次までの練習」の段の後に置く。
/// まだ知らせていないとき（[lateness] が null）: ラベル・案内の文と、入口「少し遅れると知らせる」（[showEntry]）。
/// 入口を押すと（[open]）同じ段に 5 つのチップ（[selected]。初めは未選択）・「知らせる」・「やめる」が開く。
/// 知らせたあと: タグ「遅れます・N 分ほど」・「HH:mm に知らせました」・「遅れの知らせを取り消す」（[canWithdraw] のときだけ）。
/// 押した結果（[notice]）はボタンの下に続ける。押す先は呼び出し側。[sending]・[withdrawing] はそのボタンが送信中、
/// [busy] の間はどのボタンもチップも押せない（「やめる」は text のまま押せなくする）
class BookingLatenessSection extends StatelessWidget {
  const BookingLatenessSection({
    super.key,
    required this.lateness,
    required this.showEntry,
    required this.canWithdraw,
    required this.open,
    required this.selected,
    required this.busy,
    required this.sending,
    required this.withdrawing,
    required this.onOpen,
    required this.onSelected,
    required this.onSend,
    required this.onClose,
    required this.onWithdraw,
    this.chipError,
    this.notice,
  });

  final BookingLateness? lateness;

  /// 入口を出せる（知らせていなくて、知らせられる時間の中）
  final bool showEntry;

  /// 「遅れの知らせを取り消す」を出せる
  final bool canWithdraw;

  /// 時間の選択を開いている
  final bool open;

  final int? selected;
  final String? chipError;
  final bool busy;
  final bool sending;
  final bool withdrawing;
  final VoidCallback onOpen;
  final ValueChanged<int> onSelected;
  final VoidCallback onSend;
  final VoidCallback onClose;
  final VoidCallback onWithdraw;

  /// ボタンの下に出す結果（状態と文言）
  final ({RallyStatus status, String message})? notice;

  static const _guideFull =
      '遅れそうなときは、コーチに知らせられます。知らせなくても、今までどおりレッスンを受けられます。'
      'レッスンの時間と料金は変わりません。';
  static const _guideTail = '知らせなくても、今までどおりレッスンを受けられます。レッスンの時間と料金は変わりません。';

  @override
  Widget build(BuildContext context) {
    final lateness = this.lateness;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: RallySpacing.sm),
        Text(
          '遅れの知らせ',
          style: RallyTypography.caption.copyWith(color: RallyColors.textMuted),
        ),
        const SizedBox(height: RallySpacing.xs),
        if (lateness != null) ..._notified(lateness) else ..._notNotified(),
        if (notice case final n?) ...[
          const SizedBox(height: RallySpacing.sm),
          Notice(status: n.status, message: n.message),
        ],
      ],
    );
  }

  List<Widget> _notified(BookingLateness lateness) => [
    Align(
      alignment: Alignment.centerLeft,
      child: StatusTag(
        label: '遅れます・${lateness.minutes} 分ほど',
        status: RallyStatus.warning,
      ),
    ),
    const SizedBox(height: RallySpacing.xs),
    Text(
      '${formatClockHHmm(lateness.notifiedAt)} に知らせました',
      style: RallyTypography.caption.copyWith(color: RallyColors.textMuted),
    ),
    if (canWithdraw) ...[
      const SizedBox(height: RallySpacing.sm),
      RallyButton(
        label: '遅れの知らせを取り消す',
        variant: RallyButtonVariant.text,
        loading: withdrawing,
        onPressed: busy ? null : onWithdraw,
      ),
    ],
  ];

  List<Widget> _notNotified() => [
    Text(open ? _guideTail : _guideFull),
    if (open) ...[
      const SizedBox(height: RallySpacing.sm),
      RallyChoiceChips<int>(
        label: '遅れそうな時間',
        options: [
          for (final m in latenessMinuteChoices)
            RallyChipOption<int>(m, '$m 分'),
        ],
        selected: selected,
        onSelected: onSelected,
        disabled: busy,
        error: chipError,
      ),
      const SizedBox(height: RallySpacing.sm),
      RallyButton(
        label: '知らせる',
        loading: sending,
        onPressed: busy ? null : onSend,
      ),
      const SizedBox(height: RallySpacing.xs),
      RallyButton(
        label: 'やめる',
        variant: RallyButtonVariant.text,
        onPressed: busy ? null : onClose,
      ),
    ] else if (showEntry) ...[
      const SizedBox(height: RallySpacing.sm),
      RallyButton(
        label: '少し遅れると知らせる',
        variant: RallyButtonVariant.secondary,
        onPressed: busy ? null : onOpen,
      ),
    ],
  ];
}
