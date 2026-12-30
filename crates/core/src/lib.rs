//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod ask;
pub mod auto;
pub mod binds;
pub mod bubble;
pub mod calc;
pub mod clip;
pub mod codes;
pub mod config;
pub mod convert;
pub mod date;
pub mod edit;
pub mod emoji;
pub mod feeds;
pub mod filename;
pub mod hosts;
pub mod i18n;
pub mod ics;
pub mod landed;
pub mod layout;
pub mod light;
pub mod looks;
pub mod meet;
pub mod plug;
pub mod qr;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod search;
pub mod sftp;
pub mod spaces;
pub mod stash;
pub mod store;
pub mod tasks;
pub mod telnet;
pub mod terminal;
pub mod tidy;
pub mod toast;
pub mod tray_menu;
pub mod typed;
pub mod usage;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smooth";
