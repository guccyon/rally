use std::time::SystemTime;

use domain::scheduling::BookingId;

/// メモに添えるレッスン 1 件の日時（予約とスロットの開始・終了）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteLesson {
    pub booking_id: BookingId,
    pub starts_at: SystemTime,
    pub ends_at: SystemTime,
}
