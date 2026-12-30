import 'package:flutter/material.dart';

import '../api/student_cancel_answer.dart';
import '../api/student_cancel_reason.dart';
import 'components/rally_button.dart';
import 'labels.dart';
import 'pop_once.dart';
import 'theme/rally_tokens.dart';

/// 確認の結果。[confirmed] が false なら「やめる」（[answer] は null）。[answer] が null で [confirmed] なら、理由を答えずに進んだ
typedef CancelDialogResult = ({bool confirmed, StudentCancelAnswer? answer});

/// 一言の字数の上限（契約の `cancel_reason_note`）
const _noteMaxLength = 500;

/// 予約のキャンセルの確認（confirm_dialog の決まり: 左に「やめる」、右に danger の確定）に、答えなくても進める理由のチップを足したもの。
/// 部品のカタログには載せない。[notice] は本文の下に添える注意の文（回数を使うことなど）。
/// [initial] があれば、その選択と一言を入れて開く（送信に失敗して開き直したとき）。外を押す・戻るは「やめる」と同じ。
Future<CancelDialogResult> showCancelBookingDialog(
  BuildContext context, {
  String title = '予約をキャンセルしますか？',
  required String body,
  String confirmLabel = 'キャンセルする',
  String? notice,
  StudentCancelAnswer? initial,
}) async {
  final result = await showDialog<CancelDialogResult>(
    context: context,
    barrierColor: RallyColors.scrim,
    builder: (context) => _CancelBookingDialog(
      title: title,
      body: body,
      confirmLabel: confirmLabel,
      notice: notice,
      initial: initial,
    ),
  );
  return result ?? (confirmed: false, answer: null);
}

class _CancelBookingDialog extends StatefulWidget {
  const _CancelBookingDialog({
    required this.title,
    required this.body,
    required this.confirmLabel,
    required this.notice,
    required this.initial,
  });

  final String title;
  final String body;
  final String confirmLabel;
  final String? notice;
  final StudentCancelAnswer? initial;

  @override
  State<_CancelBookingDialog> createState() => _CancelBookingDialogState();
}

class _CancelBookingDialogState extends State<_CancelBookingDialog> {
  late StudentCancelReason? _reason = widget.initial?.reason;
  late final TextEditingController _note = TextEditingController(
    text: widget.initial?.note ?? '',
  );

  @override
  void dispose() {
    _note.dispose();
    super.dispose();
  }

  StudentCancelAnswer? get _answer => switch (_reason) {
    null => null,
    final reason => StudentCancelAnswer(reason: reason, note: _note.text),
  };

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      constraints: const BoxConstraints(maxWidth: 400),
      contentPadding: const EdgeInsets.fromLTRB(
        RallySpacing.lg,
        RallySpacing.md,
        RallySpacing.lg,
        RallySpacing.lg,
      ),
      semanticLabel: widget.title,
      title: Text(widget.title),
      // 縦に動かせる（キーボードを出したとき・大きい文字のとき）
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(widget.body),
            if (widget.notice case final notice?) ...[
              const SizedBox(height: RallySpacing.sm),
              Text(notice),
            ],
            const SizedBox(height: RallySpacing.md),
            Text(
              '理由を教えてください（答えなくても進めます）',
              style: Theme.of(context).textTheme.titleSmall,
            ),
            const SizedBox(height: RallySpacing.sm),
            Wrap(
              spacing: RallySpacing.sm,
              runSpacing: RallySpacing.sm,
              children: [
                for (final reason in StudentCancelReason.values)
                  ConstrainedBox(
                    constraints: const BoxConstraints(
                      minHeight: RallySpacing.touchTarget,
                    ),
                    child: ChoiceChip(
                      label: Text(studentCancelReasonLabel(reason)),
                      selected: _reason == reason,
                      // もう一度押すと外れる
                      onSelected: (selected) =>
                          setState(() => _reason = selected ? reason : null),
                    ),
                  ),
              ],
            ),
            if (_reason == StudentCancelReason.other) ...[
              const SizedBox(height: RallySpacing.md),
              TextField(
                controller: _note,
                maxLength: _noteMaxLength,
                maxLines: 3,
                minLines: 1,
                decoration: const InputDecoration(
                  labelText: 'ご自由にどうぞ',
                  helperText: '本部だけが読みます。500 字まで。',
                ),
              ),
            ],
          ],
        ),
      ),
      actions: [
        RallyButton(
          label: 'やめる',
          variant: RallyButtonVariant.secondary,
          onPressed: () => popOnce<CancelDialogResult>(context, (
            confirmed: false,
            answer: null,
          )),
        ),
        RallyButton(
          label: widget.confirmLabel,
          variant: RallyButtonVariant.danger,
          onPressed: () => popOnce<CancelDialogResult>(context, (
            confirmed: true,
            answer: _answer,
          )),
        ),
      ],
    );
  }
}
