use std::time::SystemTime;

use domain::identity::AccountId;

/// コーチの生徒 1 人と、その生徒との直近の接点の時刻（予約のスロットの開始時刻と、動画を送った時刻のうち最も遅いもの）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoachStudentContact {
    pub student_id: AccountId,
    pub last_contact_at: SystemTime,
}
