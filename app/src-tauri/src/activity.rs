//! A bounded observation journal, independent of delivery and of the WebView.
use crate::model::{Observation, Result, id, valid_id};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Threshold,
    Exhausted,
    Recovery,
    CollectionFailed,
    CollectionRestored,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub id: String,
    pub source_id: String,
    pub account: Option<String>,
    pub at: DateTime<Utc>,
    pub kind: Kind,
    pub bucket: Option<String>,
    pub window: Option<String>,
    pub minutes: Option<u32>,
    pub used: Option<f64>,
    pub threshold: Option<f64>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    pub started_at: Option<DateTime<Utc>>,
    pub events: Vec<Event>,
    #[serde(default)]
    pub failed: Vec<String>,
}
impl Journal {
    pub fn is_empty(&self) -> bool {
        self.started_at.is_none()
    }
    pub fn validate(&self) -> Result<()> {
        if self.events.len() > 500
            || self.failed.len() > 32
            || self.failed.iter().any(|s| !valid_id(s))
            || self.events.iter().any(|e| {
                !valid_id(&e.id)
                    || !valid_id(&e.source_id)
                    || e.account.as_ref().is_some_and(|v| !valid_id(v))
                    || e.bucket.as_ref().is_some_and(|v| !valid_id(v))
                    || e.window.as_ref().is_some_and(|v| !valid_id(v))
                    || e.used
                        .is_some_and(|v| !v.is_finite() || !(0.0..=100.0).contains(&v))
                    || e.threshold
                        .is_some_and(|v| !v.is_finite() || v <= 0.0 || v > 100.0)
            })
        {
            return Err("Chronologie locale invalide ; original conservé.".into());
        }
        Ok(())
    }
    pub fn prune(&mut self, now: DateTime<Utc>) {
        self.events.retain(|e| e.at > now - Duration::days(30));
        let excess = self.events.len().saturating_sub(500);
        self.events.drain(..excess);
    }
    pub fn record(
        &mut self,
        source: &str,
        old: Option<&Observation>,
        new: Option<&Observation>,
        at: DateTime<Utc>,
        threshold: f64,
    ) {
        if new
            .zip(old)
            .is_some_and(|(n, o)| n.observed_at <= o.observed_at)
        {
            return;
        }
        self.started_at.get_or_insert(at);
        let failed = self.failed.iter().any(|s| s == source);
        let base = Event {
            id: id(),
            source_id: source.into(),
            account: new.or(old).map(|o| o.source_id.clone()),
            at,
            kind: Kind::CollectionFailed,
            bucket: None,
            window: None,
            minutes: None,
            used: None,
            threshold: None,
        };
        let Some(new) = new else {
            if !failed {
                self.events.push(base);
                self.failed.push(source.into());
            }
            self.prune(at);
            return;
        };
        if failed {
            self.failed.retain(|s| s != source);
            self.events.push(Event {
                kind: Kind::CollectionRestored,
                ..base.clone()
            });
        }
        for w in &new.windows {
            if w.resets_at.is_some_and(|t| t <= new.observed_at) {
                continue;
            }
            let previous = old
                .filter(|o| o.source_id == new.source_id && o.observed_at < new.observed_at)
                .and_then(|o| {
                    o.windows.iter().find(|p| {
                        p.bucket == w.bucket
                            && p.window == w.window
                            && p.window_minutes == w.window_minutes
                    })
                });
            let cycle = w.window_minutes.is_some() && previous.is_some_and(|p| matches!((p.resets_at, w.resets_at), (Some(a), Some(b)) if a <= new.observed_at && b - a >= Duration::minutes(i64::from(w.window_minutes.unwrap_or(1))) / 2));
            let kind = if w.used_percent == 100.0
                && (cycle || previous.is_none_or(|p| p.used_percent < 100.0))
            {
                Some(Kind::Exhausted)
            } else if w.used_percent >= threshold
                && (cycle || previous.is_none_or(|p| p.used_percent < threshold))
            {
                Some(Kind::Threshold)
            } else if w.used_percent < threshold
                && previous.is_some_and(|p| p.used_percent >= threshold)
            {
                Some(Kind::Recovery)
            } else {
                None
            };
            if let Some(kind) = kind {
                self.events.push(Event {
                    id: id(),
                    kind,
                    at: new.observed_at,
                    bucket: Some(w.bucket.clone()),
                    window: Some(w.window.clone()),
                    minutes: w.window_minutes,
                    used: Some(w.used_percent),
                    threshold: Some(threshold),
                    ..base.clone()
                });
            }
        }
        self.prune(at);
    }
}
