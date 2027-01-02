//! Finds music on YouTube with ytmusicapi and yt-dlp.

mod helper;
mod process;
mod tools;
mod yt_dlp_catalog;

pub use tools::{install_tools, python_in};
pub use yt_dlp_catalog::YtDlpCatalog;
