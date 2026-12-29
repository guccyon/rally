use std::{
    cmp::Reverse,
    collections::BTreeMap,
    time::{Duration, SystemTime},
};

use super::{CallQualityScore, CoachCallQualitySummary, LiveLessonSession, ScoredCallSession};
use crate::DomainError;

/// 本部が見る通話品質の条件（admin-web の `listCallQualitySessions`・`listCoachCallQuality`。しきい値・期間・並べ方・上限の正本は
/// `specs/contracts/api/admin-web/openapi.yaml` の 2 操作の説明）。
///
/// 終了の時刻が [`Self::starts_at`]（含む）から [`Self::ends_at`]（含まない）までの、終了して指標のあるセッションだけを選ぶ
/// （[`Self::matches`]。通話中と本部が終わらせたセッションは指標がないので入らない）。日付から時刻への変換（タイムゾーン）と、
/// 日付を省いたときの決め方は application が決め、ここは期間の長さの規則（0 より長く [`Self::MAX_DAYS`] 日まで）と、
/// 低品質の判定（スコアが [`Self::LOW_QUALITY_THRESHOLD`] 未満）・一覧の並べ方と上限（[`Self::rank`]）・コーチ別の集計
/// （[`Self::summarize_by_coach`]）を持つ。スコアの式は持たない（[`CallQualityScore`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallQualityCriteria {
    starts_at: SystemTime,
    ends_at: SystemTime,
}

impl CallQualityCriteria {
    /// 1 日の長さ（日本時間に夏時間はないので、どの日も 24 時間）
    pub const DAY: Duration = Duration::from_secs(24 * 3600);
    /// 期間の日数の上限（始まりの日と終わりの日を含めて 31 日）
    pub const MAX_DAYS: u16 = 31;
    /// 日付を省いたときの期間の日数（今日を含む 30 日など）
    pub const DEFAULT_DAYS: u16 = 30;
    /// 低品質とするスコアのしきい値（未満が低品質）。重みと一緒に見直す（ADR 0018 の決定 4）
    pub const LOW_QUALITY_THRESHOLD: u8 = 80;
    /// 一覧の件数の上限
    pub const LIMIT: usize = 100;

    /// 終了が開始より後でなければ [`DomainError::SessionPeriodEndsBeforeItStarts`]、[`Self::MAX_DAYS`] 日より
    /// 長ければ [`DomainError::SessionPeriodTooLong`]（本部が見る通話セッションの記録の一覧と同じ違反）。
    pub fn new(starts_at: SystemTime, ends_at: SystemTime) -> Result<Self, DomainError> {
        let length = match ends_at.duration_since(starts_at) {
            Ok(length) if !length.is_zero() => length,
            _ => return Err(DomainError::SessionPeriodEndsBeforeItStarts),
        };
        if length > Self::DAY * u32::from(Self::MAX_DAYS) {
            return Err(DomainError::SessionPeriodTooLong {
                max_days: Self::MAX_DAYS,
            });
        }
        Ok(Self { starts_at, ends_at })
    }

    pub const fn starts_at(&self) -> SystemTime {
        self.starts_at
    }

    pub const fn ends_at(&self) -> SystemTime {
        self.ends_at
    }

    /// `session` が終了して指標があり、終了の時刻が期間に入る（始まりを含み、終わりを含まない）か。
    pub fn matches(&self, session: &LiveLessonSession) -> bool {
        session.quality().is_some()
            && session
                .ended_at()
                .is_some_and(|ended_at| self.starts_at <= ended_at && ended_at < self.ends_at)
    }

    /// スコア `score` が低品質（[`Self::LOW_QUALITY_THRESHOLD`] 未満）か。
    pub const fn is_low_quality(score: CallQualityScore) -> bool {
        score.value() < Self::LOW_QUALITY_THRESHOLD
    }

    /// `sessions` のうち低品質のものの数。
    pub fn low_quality_count(sessions: &[ScoredCallSession]) -> usize {
        sessions
            .iter()
            .filter(|s| Self::is_low_quality(s.score()))
            .count()
    }

    /// `sessions` をスコアの昇順（同じスコアは終了の新しい順、さらに同じならセッションの ID の順）に並べ、先頭の
    /// [`Self::LIMIT`] 件だけを残す。
    pub fn rank(mut sessions: Vec<ScoredCallSession>) -> Vec<ScoredCallSession> {
        sessions.sort_by_key(|s| {
            (
                s.score(),
                Reverse(s.session().ended_at()),
                s.session().id(),
            )
        });
        sessions.truncate(Self::LIMIT);
        sessions
    }

    /// `sessions` をコーチごとに集計する（セッションが 0 件のコーチは載らない）。並べ方は低品質の割合の降順、同じ割合は
    /// セッションの数の降順、さらに同じならコーチの ID の順。割合は整数の掛け算で比べる（浮動小数の誤差で順が揺れないように）。
    pub fn summarize_by_coach(sessions: &[ScoredCallSession]) -> Vec<CoachCallQualitySummary> {
        let mut by_coach = BTreeMap::new();
        for scored in sessions {
            let coach_id = scored.session().coach_id();
            by_coach
                .entry(coach_id)
                .or_insert_with(|| CoachCallQualitySummary::empty(coach_id))
                .add(scored.score().value(), Self::is_low_quality(scored.score()));
        }
        let mut summaries: Vec<CoachCallQualitySummary> = by_coach.into_values().collect();
        summaries.sort_by(|a, b| {
            let rate = |x: &CoachCallQualitySummary, y: &CoachCallQualitySummary| {
                u64::from(x.low_quality_count()) * u64::from(y.session_count())
            };
            rate(b, a)
                .cmp(&rate(a, b))
                .then_with(|| b.session_count().cmp(&a.session_count()))
                .then_with(|| a.coach_id().cmp(&b.coach_id()))
        });
        summaries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        identity::AccountId,
        live_lesson::{ConnectionQuality, SessionId},
        scheduling::BookingId,
    };

    const HOUR: Duration = Duration::from_secs(3600);

    fn at(hours: u32) -> SystemTime {
        SystemTime::UNIX_EPOCH + HOUR * hours
    }

    fn ended(id: u128, coach: u128, ended_at: SystemTime) -> LiveLessonSession {
        LiveLessonSession::restore(
            SessionId::from_u128(id),
            BookingId::from_u128(100 + id),
            AccountId::from_u128(1),
            AccountId::from_u128(coach),
            vec![],
            ended_at - HOUR,
            Some((ended_at, ConnectionQuality::new(0.0, 0, 0, 0).unwrap())),
        )
        .unwrap()
    }

    fn scored(id: u128, coach: u128, ended_at: SystemTime, score: f64) -> ScoredCallSession {
        ScoredCallSession::new(
            ended(id, coach, ended_at),
            CallQualityScore::from_evaluated(score).unwrap(),
        )
    }

    #[test]
    fn the_period_is_one_day_to_max_days() {
        let start = at(10);
        assert!(CallQualityCriteria::new(start, start + CallQualityCriteria::DAY).is_ok());
        assert!(CallQualityCriteria::new(start, start + CallQualityCriteria::DAY * 31).is_ok());
        assert_eq!(
            CallQualityCriteria::new(start, start + CallQualityCriteria::DAY * 32),
            Err(DomainError::SessionPeriodTooLong { max_days: 31 })
        );
        assert_eq!(
            CallQualityCriteria::new(start, start),
            Err(DomainError::SessionPeriodEndsBeforeItStarts)
        );
        assert_eq!(
            CallQualityCriteria::new(start, start - HOUR),
            Err(DomainError::SessionPeriodEndsBeforeItStarts)
        );
    }

    #[test]
    fn matches_ended_sessions_with_quality_by_ended_at() {
        let criteria = CallQualityCriteria::new(at(10), at(20)).unwrap();
        assert!(criteria.matches(&ended(1, 7, at(10))), "始まりを含む");
        assert!(!criteria.matches(&ended(1, 7, at(20))), "終わりを含まない");
        assert!(!criteria.matches(&ended(1, 7, at(9))));
        // 期間の前に始まって期間の中に終わった通話は入る
        let crossing = LiveLessonSession::restore(
            SessionId::from_u128(2),
            BookingId::from_u128(102),
            AccountId::from_u128(1),
            AccountId::from_u128(7),
            vec![],
            at(5),
            Some((at(11), ConnectionQuality::new(0.0, 0, 0, 0).unwrap())),
        )
        .unwrap();
        assert!(criteria.matches(&crossing));
        // 通話中・本部が終わらせた（指標がない）は入らない
        let mut open = LiveLessonSession::restore(
            SessionId::from_u128(3),
            BookingId::from_u128(103),
            AccountId::from_u128(1),
            AccountId::from_u128(7),
            vec![],
            at(11),
            None,
        )
        .unwrap();
        assert!(!criteria.matches(&open));
        open.end_by_headquarters(AccountId::from_u128(9), at(12))
            .unwrap();
        assert!(!criteria.matches(&open));
    }

    #[test]
    fn low_quality_is_below_80() {
        let score = |v| CallQualityScore::from_evaluated(v).unwrap();
        assert!(CallQualityCriteria::is_low_quality(score(79.0)));
        assert!(!CallQualityCriteria::is_low_quality(score(80.0)));
    }

    #[test]
    fn ranks_by_score_then_newest_ended_then_id_and_caps() {
        let ranked = CallQualityCriteria::rank(vec![
            scored(1, 7, at(1), 90.0),
            scored(2, 7, at(2), 50.0),
            scored(4, 7, at(3), 50.0),
            scored(3, 7, at(3), 50.0),
        ]);
        let ids: Vec<u128> = ranked.iter().map(|s| s.session().id().as_u128()).collect();
        assert_eq!(ids, [3, 4, 2, 1]);

        let many: Vec<_> = (1..=105).map(|id| scored(id, 7, at(1), 50.0)).collect();
        assert_eq!(CallQualityCriteria::low_quality_count(&many), 105);
        assert_eq!(CallQualityCriteria::rank(many).len(), CallQualityCriteria::LIMIT);
    }

    #[test]
    fn summarizes_by_coach_ordered_by_rate_then_count_then_id() {
        let sessions = vec![
            // コーチ 7: 2 件中 1 件（0.5）
            scored(1, 7, at(1), 100.0),
            scored(2, 7, at(2), 60.0),
            // コーチ 8: 1 件中 1 件（1.0）
            scored(3, 8, at(3), 0.0),
            // コーチ 6: 4 件中 2 件（0.5。件数が多いので 7 より前）
            scored(4, 6, at(1), 99.0),
            scored(5, 6, at(1), 79.0),
            scored(6, 6, at(1), 79.0),
            scored(7, 6, at(1), 100.0),
            // コーチ 5: 2 件中 1 件（0.5。7 と同じ割合・件数なので ID の順で 7 より前）
            scored(8, 5, at(1), 0.0),
            scored(9, 5, at(1), 100.0),
        ];
        let summaries = CallQualityCriteria::summarize_by_coach(&sessions);
        let coaches: Vec<u128> = summaries.iter().map(|s| s.coach_id().as_u128()).collect();
        assert_eq!(coaches, [8, 6, 5, 7]);
        let six = summaries[1];
        assert_eq!(six.session_count(), 4);
        assert_eq!(six.low_quality_count(), 2);
        assert_eq!(six.low_quality_rate(), 0.5);
        assert_eq!(six.average_score(), (99.0 + 79.0 + 79.0 + 100.0) / 4.0);
        assert!(CallQualityCriteria::summarize_by_coach(&[]).is_empty());
    }
}
