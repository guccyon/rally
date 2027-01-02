import 'package:flutter/material.dart';

import '../api/models.dart';
import 'components/description_list.dart';
import 'components/notice.dart';
import 'components/rally_button.dart';
import 'components/rally_card.dart';
import 'components/section_loading.dart';
import 'labels.dart';
import 'theme/rally_tokens.dart';

/// コーチの紹介の「お休みの予定」の欄（ストーリー student-sees-coach-time-off）。
/// [notices]（始まりの早い順）のうち、今 [now]（サーバーに合わせた今）が `ends_at` 以降のものは出さない。
/// 出すものが 0 件なら欄ごと出さない。`starts_at <= 今 < ends_at` のものは「お休み中」、それより前のものは「これから」。
/// 日付は暦の日付のまま出し、戻る日は `returns_on` をそのまま使う（足し引きしない）。
/// [notices] が null のうちは読み込み中、[failed] なら欄の中に旨と「もう一度読み込む」（[onReload]）を出す
class CoachTimeOffSection extends StatelessWidget {
  const CoachTimeOffSection({
    super.key,
    required this.notices,
    required this.failed,
    required this.now,
    required this.busy,
    required this.onReload,
  });

  final List<CoachTimeOffNotice>? notices;
  final bool failed;
  final DateTime now;

  /// API を呼んでいる間（読み直しのボタンを押せない）
  final bool busy;
  final VoidCallback onReload;

  static const heading = 'お休みの予定';
  static const bookingsUnchanged = 'すでに入っている予約は変わりません。';
  static const loadingMessage = 'お休みの予定を読み込んでいます…';
  static const failedMessage = 'お休みの予定を読み込めませんでした。「もう一度読み込む」で読み直せます。';

  @override
  Widget build(BuildContext context) {
    final list = notices;
    final Widget body;
    if (failed) {
      body = Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const Notice(message: failedMessage, status: RallyStatus.danger),
          Align(
            alignment: Alignment.centerLeft,
            child: RallyButton(
              label: 'もう一度読み込む',
              variant: RallyButtonVariant.text,
              onPressed: busy ? null : onReload,
            ),
          ),
        ],
      );
    } else if (list == null) {
      body = const SectionLoading(message: loadingMessage);
    } else {
      final shown = [
        for (final n in list)
          if (now.isBefore(n.endsAt)) n,
      ];
      if (shown.isEmpty) return const SizedBox.shrink();
      body = Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: RallySpacing.sm,
        children: [
          for (final n in shown) _NoticeCard(notice: n, now: now),
          const Text(bookingsUnchanged),
        ],
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.only(top: 16, bottom: 4),
          child: Text(heading, style: Theme.of(context).textTheme.titleMedium),
        ),
        body,
      ],
    );
  }
}

class _NoticeCard extends StatelessWidget {
  const _NoticeCard({required this.notice, required this.now});

  final CoachTimeOffNotice notice;
  final DateTime now;

  @override
  Widget build(BuildContext context) {
    final during = !now.isBefore(notice.startsAt);
    final from = calendarDayLabel(notice.startsOn);
    final to = calendarDayLabel(notice.endsOn);
    final returns = calendarDayLabel(notice.returnsOn);
    final message = notice.message;
    return RallyCard(
      children: [
        Text(
          during ? '今はお休み中です。$returnsから再開します。' : '$fromから $toまでお休みです。',
          style: RallyTypography.body.copyWith(fontWeight: FontWeight.w700),
        ),
        DescriptionList(
          variant: DescriptionListVariant.stacked,
          items: [
            DescriptionItem('期間', text: '$from〜$to'),
            DescriptionItem('戻る日', text: returns),
            if (message != null && message.isNotEmpty)
              DescriptionItem('ひとこと', text: message),
          ],
        ),
      ],
    );
  }
}
