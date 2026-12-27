use std::{error::Error, fmt};

/// 行動イベントを読み戻せなかった。原因は [`Error::source`] で辿れる。内部の事情が載るので、クライアントに出さない。
#[derive(Debug)]
pub struct BehaviorEventLogError {
    source: Box<dyn Error + Send + Sync>,
}

impl BehaviorEventLogError {
    pub fn new(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self {
            source: source.into(),
        }
    }
}

impl fmt::Display for BehaviorEventLogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "behavior event log unavailable: {}", self.source)
    }
}

impl Error for BehaviorEventLogError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.source.as_ref())
    }
}
