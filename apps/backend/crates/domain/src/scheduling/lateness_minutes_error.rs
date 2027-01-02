/// [`super::LatenessMinutes::new`] の違反（5・10・15・20・30 分のどれでもない）。
/// 利用者に見せる文言と HTTP の状態は境界（interface）が決める。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatenessMinutesError;
