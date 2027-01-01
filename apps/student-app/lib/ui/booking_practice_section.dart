import 'package:flutter/material.dart';

import '../api/models.dart';
import 'components/notice.dart';
import 'components/rally_button.dart';
import 'components/status_tag.dart';
import 'labels.dart';
import 'theme/rally_tokens.dart';

/// 「次までの練習」の段（承認済みデザイン S3）。カードの下に、ラベル・本文（改行のまま全文）・
/// 「まだ」か「やった M/D（曜）」のタグ・ボタン（やったと記録する／記録を取り消す）を出し、
/// 押した結果（成功の知らせ・失敗の文言）をボタンの下に続ける。これからのカードでは [fromStartsAt]（前の回の開始）を
/// ラベルの行に「・M/D（曜）のレッスンから」と添える。
/// 押す先は呼び出し側（[onPressed]）。送信中（[loading]）はボタンを読み込み中にし、[busy] の間はどちらも押せない
class BookingPracticeSection extends StatelessWidget {
  const BookingPracticeSection({
    super.key,
    required this.practice,
    required this.busy,
    required this.loading,
    required this.onPressed,
    this.fromStartsAt,
    this.notice,
  });

  final BookingPractice practice;

  /// 前の回の開始（これからのカードのときだけ）
  final DateTime? fromStartsAt;

  /// 送信中の操作がある（どのボタンも押せない）
  final bool busy;

  /// この段のボタンが送信中
  final bool loading;

  final VoidCallback onPressed;

  /// ボタンの下に出す結果（成功か失敗か、文言）
  final ({bool success, String message})? notice;

  @override
  Widget build(BuildContext context) {
    final doneAt = practice.doneAt;
    final done = doneAt != null;
    final from = fromStartsAt;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: RallySpacing.sm),
        Text(
          from == null ? '次までの練習' : '次までの練習・${dayLabel(from)}のレッスンから',
          style: RallyTypography.caption.copyWith(color: RallyColors.textMuted),
        ),
        const SizedBox(height: RallySpacing.xs),
        Text(practice.body),
        const SizedBox(height: RallySpacing.sm),
        Align(
          alignment: Alignment.centerLeft,
          child: StatusTag(
            label: done ? 'やった ${dayLabel(doneAt)}' : 'まだ',
            status: done ? RallyStatus.success : RallyStatus.info,
          ),
        ),
        const SizedBox(height: RallySpacing.sm),
        RallyButton(
          label: done ? '記録を取り消す' : 'やったと記録する',
          variant: done
              ? RallyButtonVariant.text
              : RallyButtonVariant.secondary,
          loading: loading,
          onPressed: busy ? null : onPressed,
        ),
        if (notice case final n?) ...[
          const SizedBox(height: RallySpacing.sm),
          Notice(
            status: n.success ? RallyStatus.success : RallyStatus.danger,
            message: n.message,
          ),
        ],
      ],
    );
  }
}
