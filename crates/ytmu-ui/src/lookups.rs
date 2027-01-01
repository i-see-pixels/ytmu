use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, SystemTime},
};

use futures_util::{FutureExt, future::Shared};
use gpui_kit::{App, AppContext, Task};
use ytmu_core::{AudioSource, CatalogError, MusicCatalog, TrackId};

/// Sources aren't used this close to their expiry, so that one can't run out
/// while it is still loading.
const EXPIRY_MARGIN: Duration = Duration::from_secs(10 * 60);

/// A lookup that several tasks can wait for. All of them get the same result.
pub type Lookup = Shared<Task<Result<AudioSource, CatalogError>>>;

/// Finds audio for tracks, and remembers what it found.
pub struct Lookups {
    catalog: Arc<dyn MusicCatalog>,
    /// In progress or finished. Dropping an unfinished one cancels it.
    lookups: HashMap<TrackId, Lookup>,
}

impl Lookups {
    pub fn new(catalog: Arc<dyn MusicCatalog>) -> Self {
        Self {
            catalog,
            lookups: HashMap::new(),
        }
    }

    /// Joins the lookup for a track if there is one, and otherwise starts it.
    /// A lookup that failed is tried again.
    pub fn get(&mut self, id: &TrackId, cx: &App) -> Lookup {
        let known = self.lookups.get(id).filter(|lookup| match lookup.peek() {
            None => true, // in progress
            Some(Ok(source)) => is_fresh(source),
            Some(Err(_)) => false,
        });
        if let Some(lookup) = known {
            return lookup.clone();
        }

        // This takes seconds, so keep it off the UI thread.
        let lookup = cx
            .background_spawn({
                let catalog = Arc::clone(&self.catalog);
                let id = id.clone();
                async move { catalog.resolve(&id).await }
            })
            .shared();
        self.lookups.insert(id.clone(), lookup.clone());
        lookup
    }

    /// Whether a track can play without waiting for a lookup.
    pub fn is_ready(&self, id: &TrackId) -> bool {
        matches!(self.peek(id), Some(Ok(source)) if is_fresh(source))
    }

    /// Whether looking up a track early is worthwhile. One that failed isn't
    /// tried again until somebody wants to play it.
    pub fn is_wanted(&self, id: &TrackId) -> bool {
        match self.peek(id) {
            Some(Ok(source)) => !is_fresh(source),
            Some(Err(_)) => false,
            None => !self.lookups.contains_key(id),
        }
    }

    pub fn forget(&mut self, id: &TrackId) {
        self.lookups.remove(id);
    }

    fn peek(&self, id: &TrackId) -> Option<&Result<AudioSource, CatalogError>> {
        self.lookups.get(id)?.peek()
    }
}

fn is_fresh(source: &AudioSource) -> bool {
    source
        .expires()
        .is_none_or(|expires| SystemTime::now() + EXPIRY_MARGIN < expires)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::fakes::Fakes;

    /// Looks up "a", with a source that expires after `lifetime`.
    fn look_up(fakes: &Fakes, lifetime: Duration, cx: &mut TestAppContext) -> Lookups {
        let mut lookups = fakes.lookups();
        let id = TrackId::new("a");
        let source = AudioSource::new("a").expiring(SystemTime::now() + lifetime);

        let lookup = cx.update(|cx| lookups.get(&id, cx));
        fakes.finish_lookup("a", Ok(source));
        cx.run_until_parked();
        assert!(lookup.now_or_never().is_some());
        lookups
    }

    #[gpui_kit::test]
    fn a_found_source_is_reused(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let mut lookups = look_up(&fakes, Duration::from_secs(6 * 3600), cx);
        let id = TrackId::new("a");

        assert!(lookups.is_ready(&id) && !lookups.is_wanted(&id));
        let _again = cx.update(|cx| lookups.get(&id, cx));
        cx.run_until_parked();

        assert_eq!(fakes.looked_up(), ["a"]);
    }

    #[gpui_kit::test]
    fn a_source_about_to_expire_is_looked_up_again(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let mut lookups = look_up(&fakes, Duration::from_secs(60), cx);
        let id = TrackId::new("a");

        assert!(!lookups.is_ready(&id) && lookups.is_wanted(&id));
        let _again = cx.update(|cx| lookups.get(&id, cx));
        cx.run_until_parked();

        assert_eq!(fakes.looked_up(), ["a", "a"]);
    }
}
