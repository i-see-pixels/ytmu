//! Stand-ins for YouTube and mpv that tests control completely.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_channel::{Receiver, Sender};
use async_trait::async_trait;
use gpui_kit::{AppContext, Entity, TestAppContext};
use ytmu_core::{
    AudioPlayer, AudioSource, CatalogError, CollectionId, Lyrics, MusicCatalog, PlayerError,
    PlayerEvent, Shelf, Track, TrackId, Volume,
};

use crate::{PlayerModel, SearchModel, lookups::Lookups};

type LookupResult = Result<AudioSource, CatalogError>;
type SearchResult = Result<Vec<Track>, CatalogError>;
type HomeResult = Result<Vec<Shelf>, CatalogError>;
type LyricsResult = Result<Option<Lyrics>, CatalogError>;
type Channel<T> = (Sender<T>, Receiver<T>);

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Load(String),
    Stop,
    SetPaused(bool),
    Seek(Duration),
    SetVolume(Volume),
}

pub struct Fakes {
    catalog: Arc<FakeCatalog>,
    commands: Rc<RefCell<Vec<Command>>>,
    events: Channel<PlayerEvent>,
}

impl Fakes {
    pub fn new() -> Self {
        Self {
            catalog: Arc::default(),
            commands: Rc::default(),
            events: async_channel::unbounded(),
        }
    }

    pub fn catalog(&self) -> Arc<dyn MusicCatalog> {
        self.catalog.clone()
    }

    pub fn search_model(&self, cx: &mut TestAppContext) -> Entity<SearchModel> {
        let catalog = self.catalog.clone();
        cx.new(|_| SearchModel::new(catalog))
    }

    pub fn player_model(&self, cx: &mut TestAppContext) -> Entity<PlayerModel> {
        let player = Box::new(FakePlayer(Rc::clone(&self.commands)));
        let (catalog, events) = (self.catalog.clone(), self.events.1.clone());
        cx.new(|cx| PlayerModel::new(catalog, player, events, cx))
    }

    pub fn lookups(&self) -> Lookups {
        Lookups::new(self.catalog.clone())
    }

    /// Every lookup that was started, in order.
    pub fn looked_up(&self) -> Vec<String> {
        self.catalog.looked_up.lock().unwrap().clone()
    }

    /// Lookups wait until this is called for their track.
    pub fn finish_lookup(&self, id: &str, result: LookupResult) {
        let (sender, _) = channel(&self.catalog.lookups, id);
        sender.try_send(result).expect("lookup channel is open");
    }

    /// Searches wait until this is called for their query.
    pub fn finish_search(&self, query: &str, result: SearchResult) {
        let (sender, _) = channel(&self.catalog.searches, query);
        sender.try_send(result).expect("search channel is open");
    }

    /// Recommendations wait until this is called for the track they are for.
    pub fn finish_similar(&self, id: &str, result: SearchResult) {
        let (sender, _) = channel(&self.catalog.recommendations, id);
        sender.try_send(result).expect("channel is open");
    }

    /// Loading the home page waits until this is called.
    pub fn finish_home(&self, result: HomeResult) {
        let (sender, _) = channel(&self.catalog.home, "");
        sender.try_send(result).expect("channel is open");
    }

    /// Loading an album or playlist waits until this is called for it.
    pub fn finish_tracks(&self, id: &str, result: SearchResult) {
        let (sender, _) = channel(&self.catalog.collections, id);
        sender.try_send(result).expect("channel is open");
    }

    /// Loading lyrics waits until this is called for their track.
    pub fn finish_lyrics(&self, id: &str, result: LyricsResult) {
        let (sender, _) = channel(&self.catalog.lyrics, id);
        sender.try_send(result).expect("channel is open");
    }

    pub fn send(&self, event: PlayerEvent) {
        self.events
            .0
            .try_send(event)
            .expect("event channel is open");
    }

    pub fn last_command(&self) -> Command {
        self.commands.borrow().last().expect("a command").clone()
    }

    pub fn loaded(&self) -> Vec<String> {
        let commands = self.commands.borrow();
        let loads = commands.iter().filter_map(|command| match command {
            Command::Load(location) => Some(location.clone()),
            _ => None,
        });
        loads.collect()
    }
}

pub fn track(id: &str) -> Track {
    Track {
        id: TrackId::new(id),
        title: format!("Title of {id}"),
        artist: "Someone".into(),
        album: None,
        duration: None,
        artwork_url: None,
        large_artwork_url: None,
    }
}

type Channels<T> = Mutex<HashMap<String, Channel<T>>>;

#[derive(Default)]
struct FakeCatalog {
    lookups: Channels<LookupResult>,
    searches: Channels<SearchResult>,
    recommendations: Channels<SearchResult>,
    home: Channels<HomeResult>,
    collections: Channels<SearchResult>,
    lyrics: Channels<LyricsResult>,
    looked_up: Mutex<Vec<String>>,
}

/// The channel for a key, created by whichever side asks for it first.
fn channel<T>(channels: &Channels<T>, key: &str) -> Channel<T> {
    let mut channels = channels.lock().unwrap();
    channels
        .entry(key.into())
        .or_insert_with(async_channel::unbounded)
        .clone()
}

#[async_trait]
impl MusicCatalog for FakeCatalog {
    async fn search(&self, query: &str) -> SearchResult {
        let (_, result) = channel(&self.searches, query);
        result.recv().await.expect("search channel is open")
    }

    async fn home(&self) -> HomeResult {
        let (_, result) = channel(&self.home, "");
        result.recv().await.expect("channel is open")
    }

    async fn tracks(&self, id: &CollectionId) -> SearchResult {
        let (_, result) = channel(&self.collections, id.as_str());
        result.recv().await.expect("channel is open")
    }

    async fn similar(&self, id: &TrackId) -> SearchResult {
        let (_, result) = channel(&self.recommendations, id.as_str());
        result.recv().await.expect("channel is open")
    }

    async fn lyrics(&self, id: &TrackId) -> LyricsResult {
        let (_, result) = channel(&self.lyrics, id.as_str());
        result.recv().await.expect("channel is open")
    }

    async fn resolve(&self, id: &TrackId) -> LookupResult {
        self.looked_up.lock().unwrap().push(id.as_str().into());
        let (_, result) = channel(&self.lookups, id.as_str());
        result.recv().await.expect("lookup channel is open")
    }
}

struct FakePlayer(Rc<RefCell<Vec<Command>>>);

impl FakePlayer {
    fn record(&self, command: Command) -> Result<(), PlayerError> {
        self.0.borrow_mut().push(command);
        Ok(())
    }
}

impl AudioPlayer for FakePlayer {
    fn load(&self, source: &AudioSource) -> Result<(), PlayerError> {
        self.record(Command::Load(source.location().into()))
    }

    fn stop(&self) -> Result<(), PlayerError> {
        self.record(Command::Stop)
    }

    fn set_paused(&self, paused: bool) -> Result<(), PlayerError> {
        self.record(Command::SetPaused(paused))
    }

    fn seek(&self, to: Duration) -> Result<(), PlayerError> {
        self.record(Command::Seek(to))
    }

    fn set_volume(&self, volume: Volume) -> Result<(), PlayerError> {
        self.record(Command::SetVolume(volume))
    }
}
