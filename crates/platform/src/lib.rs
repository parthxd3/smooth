//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod agents;
pub mod apps;
pub mod audio;
pub mod clean;
pub mod clipboard;
pub mod fileops;
pub mod files;
pub mod gpu;
pub mod guide;
pub mod haul;
pub mod image;
pub mod ink;
pub mod jumps;
pub mod keys;
pub mod landing;
pub mod lights;
pub mod media;
pub mod net;
pub mod notify;
pub mod phone;
pub mod power;
pub mod privacy;
pub mod record;
pub mod remote;
pub mod secret;
pub mod sqlite;
pub mod startup;
pub mod stats;
pub mod taskbar;
pub mod transfer;
pub mod tray;
pub mod tweaks;
pub mod usb;
pub mod util;
pub mod wallpaper;
pub mod web;
pub mod wins;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use windows::core::{Error, Result};
