use crate::Unavailable;

/// 生徒がコーチの休みの予告を読む（[`super::ListCoachTimeOffNoticesForStudent`]）ときの失敗。
#[derive(Debug)]
pub enum StudentCoachTimeOffError {
    /// コーチの紹介として読めない（`getCoachProfile` と同じ規則: コーチでない・無い・ゴルフだけを提供する）
    NotFound,
    /// 保存先の障害
    Unavailable(Unavailable),
}

impl From<Unavailable> for StudentCoachTimeOffError {
    fn from(error: Unavailable) -> Self {
        Self::Unavailable(error)
    }
}
