use domain::{DomainError, live_lesson::CallQualityCriteria};
use time::{Date, Duration};

use crate::scheduling::calendar_day;

/// 本部が見る通話品質の照会の期間（admin-web の `listCallQualitySessions`・`listCoachCallQuality` の `from`・`to`。どちらも任意）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CallQualityQuery {
    /// 終了した期間の始まりの日付（日本時間。含む）
    pub from: Option<Date>,
    /// 終了した期間の終わりの日付（日本時間。含む）
    pub to: Option<Date>,
}

impl CallQualityQuery {
    /// 使う `from`・`to` と条件。両方省けば `today` を含む [`CallQualityCriteria::DEFAULT_DAYS`] 日（`to` が今日）、`from`
    /// だけなら `from` から、`to` だけなら `to` までの同じ日数（契約の説明の規則）。日付は日本時間の 0 時で区切る
    /// （[`calendar_day`]）。期間の規則の違反は [`CallQualityCriteria::new`] の [`DomainError`]。
    pub(crate) fn resolve(
        &self,
        today: impl FnOnce() -> Date,
    ) -> Result<(Date, Date, CallQualityCriteria), DomainError> {
        let span = Duration::days(i64::from(CallQualityCriteria::DEFAULT_DAYS) - 1);
        let (from, to) = match (self.from, self.to) {
            (Some(from), Some(to)) => (from, to),
            (Some(from), None) => (from, from.saturating_add(span)),
            (None, to) => {
                let to = to.unwrap_or_else(today);
                (to.saturating_sub(span), to)
            }
        };
        let criteria =
            CallQualityCriteria::new(calendar_day::start(from), calendar_day::end(to))?;
        Ok((from, to, criteria))
    }
}

#[cfg(test)]
mod tests {
    use time::Month;

    use super::*;

    fn date(month: Month, day: u8) -> Date {
        Date::from_calendar_date(2026, month, day).unwrap()
    }

    fn today() -> Date {
        date(Month::November, 30)
    }

    #[test]
    fn omitted_dates_are_30_days() {
        let resolve = |from, to| {
            let (from, to, _) = CallQualityQuery { from, to }.resolve(today).unwrap();
            (from, to)
        };
        assert_eq!(
            resolve(None, None),
            (date(Month::November, 1), date(Month::November, 30))
        );
        assert_eq!(
            resolve(Some(date(Month::November, 5)), None),
            (date(Month::November, 5), date(Month::December, 4))
        );
        assert_eq!(
            resolve(None, Some(date(Month::December, 10))),
            (date(Month::November, 11), date(Month::December, 10))
        );
    }

    #[test]
    fn the_period_is_up_to_31_days() {
        let query = |from, to| CallQualityQuery {
            from: Some(from),
            to: Some(to),
        };
        assert!(
            query(date(Month::October, 1), date(Month::October, 31))
                .resolve(today)
                .is_ok()
        );
        assert_eq!(
            query(date(Month::October, 1), date(Month::November, 1))
                .resolve(today)
                .unwrap_err(),
            DomainError::SessionPeriodTooLong { max_days: 31 }
        );
        assert_eq!(
            query(date(Month::October, 2), date(Month::October, 1))
                .resolve(today)
                .unwrap_err(),
            DomainError::SessionPeriodEndsBeforeItStarts
        );
    }
}
