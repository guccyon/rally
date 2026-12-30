/// 生徒がキャンセルの理由として選べる値（契約の `cancel_reason`）。契約の文字列はここだけに置く
enum StudentCancelReason {
  scheduleConflict('schedule_conflict'),
  illnessOrInjury('illness_or_injury'),
  coachMismatch('coach_mismatch'),
  appTrouble('app_trouble'),
  other('other');

  const StudentCancelReason(this.wire);

  /// 契約（`cancel_reason`）の値
  final String wire;
}
