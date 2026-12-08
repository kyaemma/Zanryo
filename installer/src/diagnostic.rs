use crate::lang::{ErrorKind, Recovery, UiError};
use anyhow::{Error, Result};
use std::fmt;

#[derive(Debug)]
pub struct Diagnostic {
    pub kind: ErrorKind,
    pub recovery: Option<Recovery>,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.ui().message())
    }
}

impl std::error::Error for Diagnostic {}

impl Diagnostic {
    pub fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            recovery: None,
        }
    }

    pub fn ui(&self) -> UiError {
        UiError {
            kind: self.kind,
            recovery: self.recovery,
        }
    }
}

pub fn kind(error: &Error, fallback: ErrorKind) -> ErrorKind {
    error
        .downcast_ref::<Diagnostic>()
        .map(|e| e.kind)
        .unwrap_or_else(|| {
            if error.chain().any(|e| {
                e.downcast_ref::<std::io::Error>()
                    .is_some_and(|io| matches!(io.raw_os_error(), Some(32 | 33)))
            }) {
                ErrorKind::Locked
            } else {
                fallback
            }
        })
}

pub fn wrap<T>(result: Result<T>, fallback: ErrorKind) -> Result<T> {
    result.map_err(|error| {
        if error.downcast_ref::<Diagnostic>().is_some() {
            return error;
        }
        let kind = kind(&error, fallback);
        error.context(Diagnostic::new(kind))
    })
}

pub fn recovery(error: Error, fallback: ErrorKind, recovery: Recovery) -> Error {
    let kind = kind(&error, fallback);
    error.context(Diagnostic {
        kind,
        recovery: Some(recovery),
    })
}

pub fn ui(error: &Error) -> UiError {
    error
        .downcast_ref::<Diagnostic>()
        .map(Diagnostic::ui)
        .unwrap_or_else(|| Diagnostic::new(kind(error, ErrorKind::Unexpected)).ui())
}

pub fn ui_recovery<T>(result: &Result<T>) -> Option<Recovery> {
    result.as_ref().err().and_then(|e| ui(e).recovery)
}
