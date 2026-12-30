//! The pages. Each one is an entity that owns its inputs and hands its contents
//! over as parts; the skins only arrange those.

pub mod info;
pub mod processing;
pub mod recorder;
pub mod recovery;
pub mod settings;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::{AnyElement, App, SharedString};

use crate::problem::Problem;
use crate::strings::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Recorder,
    Processing,
    Recovery,
    Settings,
    Info,
}

impl Page {
    pub const ALL: [Self; 5] = [
        Self::Recorder,
        Self::Processing,
        Self::Recovery,
        Self::Settings,
        Self::Info,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Recorder => "page-recorder",
            Self::Processing => "page-processing",
            Self::Recovery => "page-recovery",
            Self::Settings => "page-settings",
            Self::Info => "page-info",
        }
    }

    pub fn name(self, cx: &App) -> SharedString {
        t(
            cx,
            match self {
                Self::Recorder => "sidebar_recorder",
                Self::Processing => "sidebar_processing",
                Self::Recovery => "sidebar_output_recovery",
                Self::Settings => "sidebar_settings",
                Self::Info => "sidebar_info",
            },
        )
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Recorder => IconName::Mic,
            Self::Processing => IconName::SlidersHorizontal,
            Self::Recovery => IconName::RotateCcw,
            Self::Settings => IconName::Settings,
            Self::Info => IconName::Info,
        }
    }
}

/// What a page is made of.
pub struct Parts {
    pub title: SharedString,
    pub subtitle: SharedString,
    /// Why the last action did not start. It stands beside the actions.
    pub trouble: Option<Problem>,
    /// The action the page is for.
    pub main: Option<Button>,
    /// What else can be done, before the main action.
    pub others: Vec<AnyElement>,
    pub cards: Vec<Card>,
}

pub struct Card {
    pub title: SharedString,
    /// Something small at the end of the card's head.
    pub aside: Option<AnyElement>,
    pub body: AnyElement,
}
