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
    AudioPlayer, AudioSource, CatalogError, MusicCatalog, PlayerError, PlayerEvent, Track, TrackId,
    Volume,
};

use crate::PlayerModel;

type LookupResult = Result<AudioSource, CatalogError>;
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

    pub fn model(&self, cx: &mut TestAppContext) -> Entity<PlayerModel> {
        let player = Box::new(FakePlayer(Rc::clone(&self.commands)));
        let (catalog, events) = (self.catalog.clone(), self.events.1.clone());
        cx.new(|cx| PlayerModel::new(catalog, player, events, cx))
    }

    /// Lookups wait until this is called for their track.
    pub fn finish_lookup(&self, id: &str, result: LookupResult) {
        let (sender, _) = self.catalog.lookup(id);
        sender.try_send(result).expect("lookup channel is open");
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
    }
}

#[derive(Default)]
struct FakeCatalog(Mutex<HashMap<String, Channel<LookupResult>>>);

impl FakeCatalog {
    fn lookup(&self, id: &str) -> Channel<LookupResult> {
        let mut lookups = self.0.lock().unwrap();
        lookups
            .entry(id.into())
            .or_insert_with(async_channel::unbounded)
            .clone()
    }
}

#[async_trait]
impl MusicCatalog for FakeCatalog {
    async fn resolve(&self, id: &TrackId) -> LookupResult {
        let (_, result) = self.lookup(id.as_str());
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
