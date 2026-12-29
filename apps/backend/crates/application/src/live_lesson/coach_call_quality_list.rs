use std::collections::BTreeMap;

use domain::{identity::AccountId, live_lesson::CoachCallQualitySummary, profile::DisplayName};
use time::Date;

/// コーチ別の通話品質の集計（[`super::ListCoachCallQuality`] の結果。admin-web の `CoachCallQualityList`）。
#[derive(Debug, Clone, PartialEq)]
pub struct CoachCallQualityList {
    /// 使った期間の始まりの日付（日本時間。含む）
    pub from: Date,
    /// 使った期間の終わりの日付（日本時間。含む）
    pub to: Date,
    /// 低品質とするスコアのしきい値（未満が低品質）
    pub low_quality_threshold: u8,
    /// コーチごとの集計（集め方と並べ方は domain の [`domain::live_lesson::CallQualityCriteria::summarize_by_coach`]）
    pub coaches: Vec<CoachCallQualitySummary>,
    /// `coaches` のコーチの表示名（コーチの ID ごと）。引けないコーチは含まない
    pub coach_display_names: BTreeMap<AccountId, DisplayName>,
}
