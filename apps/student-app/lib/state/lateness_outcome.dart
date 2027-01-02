/// 遅れの知らせを知らせる・取り消した結果（設計書 t-781 §6 の 2 つの表の行。画面が出す文と段の状態をこれで決める）
enum LatenessOutcome {
  /// 成功（200・204）
  done,

  /// 409 `booking_already_started`
  alreadyStarted,

  /// 409 `lateness_not_yet_notifiable`（知らせるだけ）
  notYetNotifiable,

  /// 409 `invalid_booking_state`・404。一覧は読み直した（読み直しの失敗は [StudentFlowState.myBookingsLoadFailed]）
  stateChanged,

  /// もう一度押せば通りうる失敗（通信・5xx・想定外の 422 など）
  failed,

  /// 401（共通の帯に任せる）・送信中で何もしなかった
  ignored,
}
