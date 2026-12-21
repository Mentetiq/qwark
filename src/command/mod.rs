//! Deterministic command routing: everything that should work instantly and
//! offline is parsed here into a typed `Intent`; unknown phrases fall through to
//! the LLM and never reach native actions.

pub mod calc;
pub mod datetime;
pub mod parser;

pub use parser::parse;

use crate::command::calc::CalcError;
use crate::models::{Recurrence, ScheduleKind};

#[derive(Debug, Clone, PartialEq)]
pub enum RandomKind {
    Coin,
    Die,
    Number { min: i64, max: i64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppAlias {
    Notepad,
    Calculator,
    Explorer,
    Paint,
    Browser,
    Terminal,
    TaskManager,
    Settings,
}

impl AppAlias {
    pub fn label(self) -> &'static str {
        match self {
            Self::Notepad => "Notepad",
            Self::Calculator => "Calculator",
            Self::Explorer => "File Explorer",
            Self::Paint => "Paint",
            Self::Browser => "Browser",
            Self::Terminal => "Terminal",
            Self::TaskManager => "Task Manager",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchEngine {
    Google,
    Yandex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Shutdown,
    Reboot,
    Lock,
}

impl PowerAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shutdown => "shutdown",
            Self::Reboot => "reboot",
            Self::Lock => "lock",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "shutdown" => Some(Self::Shutdown),
            "reboot" => Some(Self::Reboot),
            "lock" => Some(Self::Lock),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GithubAction {
    WhoAmI,
    Repos,
    Issues,
    PullRequests,
    Notifications,
    SearchRepos { query: String },
    CreateIssue { repo: Option<String>, title: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReminderWhen {
    InSeconds(i64),
    At {
        hour: u32,
        minute: u32,
        tomorrow: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Intent {
    Greeting,
    Help,
    WhoAreYou,
    Stop,
    Farewell,
    Dismiss,
    NothingToCancel,
    Time,
    Date,
    Calculate {
        outcome: Result<f64, CalcError>,
    },
    Random {
        kind: RandomKind,
    },
    TimerCreate {
        seconds: i64,
    },
    AlarmCreate {
        hour: u32,
        minute: u32,
        recurrence: Recurrence,
    },
    ReminderCreate {
        when: ReminderWhen,
        text: String,
    },
    SchedulesList {
        kind: Option<ScheduleKind>,
    },
    ScheduleCancel {
        kind: Option<ScheduleKind>,
        all: bool,
    },
    Remember {
        content: String,
    },
    Recall,
    ForgetAll,
    Forget {
        query: String,
    },
    OpenUrl {
        url: String,
    },
    WebSearch {
        engine: SearchEngine,
        query: String,
    },
    OpenApp {
        app: AppAlias,
    },
    ClipboardGet,
    ClipboardSet {
        text: String,
    },
    Weather {
        city: Option<String>,
    },
    Github {
        action: GithubAction,
    },
    Power {
        action: PowerAction,
    },
}
