//! The data horin shows: accounts, calendars and events, as sent to the frontend and to MCP
//! clients (see SPEC.md §4). Times are milliseconds since the Unix epoch.

use serde::{Deserialize, Serialize};

/// An `EKSource`: one account with its calendars.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Account {
    pub id: String,
    pub title: String,
    /// `caldav`, `exchange`, `icloud`, `local`, `subscribed`, `birthdays` or `other`.
    pub kind: String,
    pub calendars: Vec<Calendar>,
}

/// An `EKCalendar` plus horin's own visibility setting.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Calendar {
    pub id: String,
    pub title: String,
    /// `#rrggbb`
    pub color: String,
    pub writable: bool,
    /// Shown in the sidebar and the views: not hidden there nor turned off in Settings.
    pub visible: bool,
    /// Turned off in Settings → Accounts: left out of the sidebar.
    pub excluded: bool,
    pub account_id: String,
    pub account: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Participant {
    pub name: String,
    pub email: String,
    /// `unknown`, `pending`, `accepted`, `declined`, `tentative`, `delegated`, …
    pub status: String,
    /// `required`, `optional`, `chair`, `non-participant`, `unknown`
    pub role: String,
    pub me: bool,
}

/// One occurrence of an event.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct Event {
    /// `calendarItemIdentifier` + `@` + occurrence start (seconds): one occurrence of a series.
    pub id: String,
    pub external_id: String,
    pub title: String,
    pub start: i64,
    /// Exclusive. For all-day events, local midnight after the last day.
    pub end: i64,
    pub all_day: bool,
    pub calendar_id: String,
    pub calendar: String,
    pub color: String,
    pub writable: bool,
    pub location: String,
    pub url: String,
    pub notes: String,
    /// `busy`, `free`, `tentative`, `unavailable`
    pub availability: String,
    /// `none`, `confirmed`, `tentative`, `cancelled`
    pub status: String,
    /// The current user's reply, when invited: `pending`, `accepted`, `declined`, `tentative`.
    pub my_status: Option<String>,
    pub organizer: Option<Participant>,
    pub attendees: Vec<Participant>,
    /// Whether the user organizes the event (or it has no organizer).
    pub i_organize: bool,
    /// Whether there are guests other than the user.
    pub has_guests: bool,
    pub recurring: bool,
    /// Human summary of the repeat rule, e.g. "Weekly on Monday".
    pub repeat: Option<Repeat>,
    pub repeat_summary: String,
    /// Minutes before the start; 0 = at the time.
    pub alarms: Vec<i64>,
    pub conference: Option<String>,
    /// IANA name of the event's time zone; empty for floating events.
    pub time_zone: String,
    /// When the event was created (ms); 0 when the calendar doesn't say.
    pub created: i64,
}

impl Event {
    pub fn declined(&self) -> bool {
        self.my_status.as_deref() == Some("declined")
    }

    pub fn cancelled(&self) -> bool {
        self.status == "cancelled"
    }

    pub fn free(&self) -> bool {
        self.availability == "free"
    }

    /// The fields needed to create this event again (undo of a delete, duplicate).
    pub fn to_draft(&self) -> Draft {
        Draft {
            title: self.title.clone(),
            start: self.start,
            end: self.end,
            all_day: self.all_day,
            calendar_id: Some(self.calendar_id.clone()),
            location: self.location.clone(),
            url: self.url.clone(),
            notes: self.notes.clone(),
            alerts: Some(self.alarms.clone()),
            repeat: self.repeat.clone(),
            availability: Some(if self.free() { "free" } else { "busy" }.into()),
        }
    }
}

/// Simple repeat rule horin can create (SPEC.md §8.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repeat {
    /// `daily`, `weekdays`, `weekly`, `biweekly` (every two weeks), `monthly`, `yearly`
    pub freq: String,
    /// Last day the series may occur on (ms, local midnight), if it ends.
    #[serde(default)]
    pub until: Option<i64>,
}

/// A new event.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub title: String,
    pub start: i64,
    /// Exclusive; for all-day events the midnight after the last day.
    pub end: i64,
    pub all_day: bool,
    /// Default calendar when missing.
    pub calendar_id: Option<String>,
    pub location: String,
    pub url: String,
    pub notes: String,
    /// Minutes before the start of each alert (negative = after it, as all-day events use);
    /// `None` or empty = no alerts.
    pub alerts: Option<Vec<i64>>,
    pub repeat: Option<Repeat>,
    /// `busy` or `free`
    pub availability: Option<String>,
}

/// Changes to an event; missing fields stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Patch {
    pub title: Option<String>,
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub all_day: Option<bool>,
    pub calendar_id: Option<String>,
    pub location: Option<String>,
    pub url: Option<String>,
    pub notes: Option<String>,
    /// Replaces the alerts: minutes before the start of each; empty clears them.
    pub alerts: Option<Vec<i64>>,
    /// `freq = "never"` removes the rule.
    pub repeat: Option<Repeat>,
    pub availability: Option<String>,
}

impl Patch {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the patch changes the repeat rule (which always applies to future events).
    pub fn changes_repeat(&self) -> bool {
        self.repeat.is_some()
    }

    /// The values `event` has for the fields this patch sets: applying it undoes the patch.
    pub fn inverse(&self, event: &Event) -> Patch {
        Patch {
            title: self.title.as_ref().map(|_| event.title.clone()),
            start: self.start.map(|_| event.start),
            end: self.end.map(|_| event.end),
            all_day: self.all_day.map(|_| event.all_day),
            calendar_id: self.calendar_id.as_ref().map(|_| event.calendar_id.clone()),
            location: self.location.as_ref().map(|_| event.location.clone()),
            url: self.url.as_ref().map(|_| event.url.clone()),
            notes: self.notes.as_ref().map(|_| event.notes.clone()),
            alerts: self.alerts.as_ref().map(|_| event.alarms.clone()),
            repeat: self.repeat.as_ref().map(|_| {
                event.repeat.clone().unwrap_or(Repeat {
                    freq: "never".into(),
                    until: None,
                })
            }),
            availability: self
                .availability
                .as_ref()
                .map(|_| if event.free() { "free" } else { "busy" }.into()),
        }
    }
}

/// `this` (`EKSpan.thisEvent`) or `future` (`EKSpan.futureEvents`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Span {
    #[default]
    This,
    Future,
}

/// Calendar access state (SPEC.md §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    NotDetermined,
    Denied,
    Restricted,
    WriteOnly,
    Granted,
}

#[cfg(test)]
pub mod tests_support {
    use super::Event;

    pub fn event() -> Event {
        Event {
            id: "a@1".into(),
            external_id: String::new(),
            title: "Standup".into(),
            start: 1000,
            end: 2000,
            all_day: false,
            calendar_id: "work".into(),
            calendar: "Work".into(),
            color: "#ff0000".into(),
            writable: true,
            location: "Room".into(),
            url: String::new(),
            notes: String::new(),
            availability: "busy".into(),
            status: "none".into(),
            my_status: None,
            organizer: None,
            attendees: vec![],
            i_organize: true,
            has_guests: false,
            recurring: false,
            repeat: None,
            repeat_summary: String::new(),
            alarms: vec![10],
            conference: None,
            time_zone: String::new(),
            created: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::tests_support::event;

    #[test]
    fn inverse_patch_restores_only_touched_fields() {
        let patch = Patch {
            title: Some("New".into()),
            start: Some(5),
            alerts: Some(vec![]),
            ..Patch::default()
        };
        let inverse = patch.inverse(&event());
        assert_eq!(inverse.title.as_deref(), Some("Standup"));
        assert_eq!(inverse.start, Some(1000));
        assert_eq!(inverse.alerts, Some(vec![10]));
        assert_eq!(inverse.end, None);
        assert_eq!(inverse.location, None);
    }

    #[test]
    fn inverse_of_repeat_change_on_single_event_is_never() {
        let patch = Patch {
            repeat: Some(Repeat {
                freq: "daily".into(),
                until: None,
            }),
            ..Patch::default()
        };
        assert_eq!(patch.inverse(&event()).repeat.unwrap().freq, "never");
    }

    #[test]
    fn draft_carries_fields() {
        let d = event().to_draft();
        assert_eq!(d.title, "Standup");
        assert_eq!(d.calendar_id.as_deref(), Some("work"));
        assert_eq!(d.alerts, Some(vec![10]));
        assert_eq!(d.availability.as_deref(), Some("busy"));
    }

    #[test]
    fn span_parses_lowercase() {
        let s: Span = serde_json::from_str("\"future\"").unwrap();
        assert_eq!(s, Span::Future);
    }
}
