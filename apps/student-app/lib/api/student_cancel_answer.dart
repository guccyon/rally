import 'student_cancel_reason.dart';

/// キャンセルの確認での生徒の答え。答えなかったときは、これを持たず null で扱う。
/// [note]（`cancel_reason_note`）は [StudentCancelReason.other] のときだけ持ち、前後の空白を除いて空なら null。
class StudentCancelAnswer {
  StudentCancelAnswer({required this.reason, String? note})
    : note =
          reason == StudentCancelReason.other &&
              (note?.trim().isNotEmpty ?? false)
          ? note!.trim()
          : null;

  final StudentCancelReason reason;
  final String? note;

  /// `cancelBooking` の本文
  Map<String, dynamic> toJson() => {
    'cancel_reason': reason.wire,
    'cancel_reason_note': ?note,
  };
}
