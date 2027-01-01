//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod backup;
pub mod calc;
pub mod charge;
pub mod codes;
pub mod config;
pub mod date;
pub mod devices;
pub mod downloads;
pub mod edit;
pub mod feeds;
pub mod folders;
pub mod groups;
pub mod i18n;
pub mod ics;
pub mod layout;
pub mod links;
pub mod lyrics;
pub mod mark;
pub mod note;
pub mod quickadd;
pub mod release;
pub mod remind;
pub mod removal;
pub mod search;
pub mod shots;
pub mod spaces;
pub mod stash;
pub mod store;
pub mod tabs;
pub mod tasks;
pub mod toast;
pub mod told;
pub mod tray_menu;
pub mod usage;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smooth";
