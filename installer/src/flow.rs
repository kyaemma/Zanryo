//! Actual installer stages; progress is driven by worker events.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Welcome,
    Download,
    Verify,
    Install,
    Done,
    Error,
}
impl Stage {
    pub fn busy(self) -> bool {
        matches!(self, Self::Download | Self::Verify | Self::Install)
    }
}
