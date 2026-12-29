use domain::DomainError;

use crate::Unavailable;

/// 本部が見る通話品質の照会（[`super::ListCallQualitySessions`]・[`super::ListCoachCallQuality`]）の失敗。
#[derive(Debug)]
pub enum ListCallQualityError {
    /// 期間が規則を満たさない（[`domain::live_lesson::CallQualityCriteria::new`] の違反）
    Invalid(DomainError),
    /// 保存先の障害か、評価器がスコアを出せない（定義か評価器の誤り）
    Unavailable(Unavailable),
}

impl From<DomainError> for ListCallQualityError {
    fn from(error: DomainError) -> Self {
        Self::Invalid(error)
    }
}

impl From<Unavailable> for ListCallQualityError {
    fn from(error: Unavailable) -> Self {
        Self::Unavailable(error)
    }
}
