//! Everything ytmu shows on screen.

mod app_view;
mod artwork;
mod assets;
mod bar_command;
mod collection_page;
mod format;
mod home_page;
mod lookups;
mod lyrics_view;
mod media_session;
mod now_playing_page;
mod page;
mod player_bar;
mod player_model;
mod queue_panel;
mod search_model;
mod search_results;
mod spinner;
mod start_view;
mod theme;
mod title_bar;
mod track_list;

#[cfg(test)]
mod fakes;

pub use app_view::AppView;
pub use assets::Assets;
pub use media_session::connect_media_controls;
pub use player_bar::PlayerBar;
pub use player_model::PlayerModel;
pub use queue_panel::QueuePanel;
pub use search_model::SearchModel;
pub use search_results::SearchResults;
pub use start_view::StartView;
pub use theme::init;
