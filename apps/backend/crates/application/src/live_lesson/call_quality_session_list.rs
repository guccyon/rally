use std::collections::BTreeMap;

use domain::{identity::AccountId, live_lesson::ScoredCallSession, profile::DisplayName};
use time::Date;

/// 通話品質の低い順のセッションの一覧（[`super::ListCallQualitySessions`] の結果。admin-web の `CallQualitySessionList`）。
#[derive(Debug, Clone, PartialEq)]
pub struct CallQualitySessionList {
    /// 使った期間の始まりの日付（日本時間。含む）
    pub from: Date,
    /// 使った期間の終わりの日付（日本時間。含む）
    pub to: Date,
    /// 低品質とするスコアのしきい値（未満が低品質）
    pub low_quality_threshold: u8,
    /// `sessions` の件数の上限
    pub limit: usize,
    /// 期間の対象のセッションの数（上限をかける前）
    pub total_count: usize,
    /// そのうち低品質のセッションの数（上限をかける前）
    pub low_quality_count: usize,
    /// スコアの低い順のセッション（並べ方と上限は domain の [`domain::live_lesson::CallQualityCriteria::rank`]）
    pub sessions: Vec<ScoredCallSession>,
    /// `sessions` のコーチの表示名（コーチの ID ごと）。引けないコーチは含まない
    pub coach_display_names: BTreeMap<AccountId, DisplayName>,
    /// `sessions` を開始した予約（代表の予約）の生徒の表示名（生徒の ID ごと）。引けない生徒は含まない
    pub student_display_names: BTreeMap<AccountId, DisplayName>,
}
