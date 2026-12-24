//! The names a user of the caller knows the settings of a check by. A message that asks for another
//! setting names it, and only the caller knows what its user has to change.

use std::fmt;

/// What the user of the caller knows each setting by, such as the options of the command. `None` for
/// the words of the library, which name the setting alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingNames {
    /// What sets [`CheckOptions::time_range`](crate::CheckOptions::time_range).
    pub time_range: Option<&'static str>,
    /// What sets [`CheckOptions::memory`](crate::CheckOptions::memory).
    pub memory: Option<&'static str>,
    /// What selects [`CheckOptions::rule_sets`](crate::CheckOptions::rule_sets).
    pub rule_sets: Option<&'static str>,
}

impl SettingNames {
    /// `reason`, why the time range can't be used, after what sets the range.
    pub(crate) fn about_the_time_range(self, reason: impl fmt::Display) -> String {
        match self.time_range {
            Some(name) => format!("{name}: {reason}"),
            None => reason.to_string(),
        }
    }

    /// The memory limit as the subject of a sentence.
    pub(crate) fn memory_limit(self) -> &'static str {
        self.memory.unwrap_or("the memory limit")
    }

    /// The memory limit set to `size`, as an example of a larger one.
    pub(crate) fn memory_limit_of(self, size: &str) -> String {
        match self.memory {
            Some(name) => format!("{name} {size}"),
            None => size.to_owned(),
        }
    }

    /// The remedy that asks for less memory.
    pub(crate) fn fewer_rule_sets(self) -> String {
        match self.rule_sets {
            Some(name) => format!("select fewer rule sets with {name}"),
            None => "select fewer rule sets".to_owned(),
        }
    }
}
