/// 通話 1 件の品質スコア（0〜100 の整数。高いほどよい）。admin-web の `CallQualitySession.score`。
///
/// 値は評価器（application の `analytics::kpi`）が `specs/analytics/kpi.yaml` の `call_quality_score` の式で出した生の値を、
/// 四捨五入（半分は切り上げ）した整数にしたもの。式はここに置かない（docs/adr/0018-call-quality-score-via-kpi-evaluator.md）。
/// ここが持つのは、生の値を API に出す整数にする丸めと、0〜100 の範囲だけ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CallQualityScore(u8);

impl CallQualityScore {
    /// スコアの上限。
    pub const MAX: u8 = 100;

    /// 評価器が出した生の値 `raw` を四捨五入した整数のスコア。0〜100 の外・NaN なら `None`（式が clamp するので、
    /// 外れるのは評価器か定義の誤り）。
    pub fn from_evaluated(raw: f64) -> Option<Self> {
        if !(0.0..=f64::from(Self::MAX)).contains(&raw) {
            return None;
        }
        // 0 以上なので round（0 から遠い側へ丸める）は半分の切り上げと同じ
        Some(Self(raw.round() as u8))
    }

    pub const fn value(&self) -> u8 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_half_up() {
        let score = |raw| CallQualityScore::from_evaluated(raw).unwrap().value();
        assert_eq!(score(99.5), 100);
        assert_eq!(score(99.4), 99);
        assert_eq!(score(98.5), 99);
        assert_eq!(score(0.0), 0);
        assert_eq!(score(0.4), 0);
        assert_eq!(score(100.0), 100);
    }

    #[test]
    fn out_of_range_or_nan_is_none() {
        assert_eq!(CallQualityScore::from_evaluated(-0.1), None);
        assert_eq!(CallQualityScore::from_evaluated(100.1), None);
        assert_eq!(CallQualityScore::from_evaluated(f64::NAN), None);
    }
}
