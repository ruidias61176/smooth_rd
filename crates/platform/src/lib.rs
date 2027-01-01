//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod agents;
pub mod aimp;
pub mod apps;
pub mod arrange;
pub mod audio;
pub mod badges;
pub mod capture;
pub mod charge;
pub mod clipboard;
pub mod downloads;
pub mod fileops;
pub mod files;
pub mod folder;
pub mod image;
pub mod keys;
pub mod media;
pub mod menu;
pub mod net;
pub mod notify;
pub mod ocr;
pub mod power;
pub mod privacy;
pub mod sqlite;
pub mod stats;
pub mod tabs;
pub mod taskbar;
pub mod tray;
pub mod util;
pub mod wallpaper;
pub mod web;
pub mod webload;
pub mod wins;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use windows::core::{Error, Result};
