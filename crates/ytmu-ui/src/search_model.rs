use std::sync::Arc;

use gpui_kit::{AppContext, Context, Task};
use ytmu_core::{MusicCatalog, Track};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchState {
    /// Nothing has been searched for yet.
    Idle,
    Searching,
    /// Can be empty, if nothing matched.
    Found(Vec<Track>),
    Failed(String),
}

/// Runs searches, and tells views when the results change.
pub struct SearchModel {
    catalog: Arc<dyn MusicCatalog>,
    state: SearchState,
    /// The search in progress. Replacing it cancels it, so results always
    /// belong to the latest query.
    search: Option<Task<()>>,
}

impl SearchModel {
    pub fn new(catalog: Arc<dyn MusicCatalog>) -> Self {
        Self {
            catalog,
            state: SearchState::Idle,
            search: None,
        }
    }

    pub fn state(&self) -> &SearchState {
        &self.state
    }

    pub fn search(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.trim().to_owned();
        if query.is_empty() {
            return;
        }

        let found = cx.background_spawn({
            let catalog = Arc::clone(&self.catalog);
            async move { catalog.search(&query).await }
        });
        self.search = Some(cx.spawn(async move |this, cx| {
            let result = found.await;
            // An error means the model is gone, so nobody needs the result.
            let _ = this.update(cx, |this, cx| {
                this.state = match result {
                    Ok(tracks) => SearchState::Found(tracks),
                    Err(error) => SearchState::Failed(error.to_string()),
                };
                cx.notify();
            });
        }));

        self.state = SearchState::Searching;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Entity, TestAppContext};
    use ytmu_core::CatalogError;

    use super::*;
    use crate::fakes::{Fakes, track};

    fn state(model: &Entity<SearchModel>, cx: &TestAppContext) -> SearchState {
        model.read_with(cx, |model, _| model.state().clone())
    }

    #[gpui_kit::test]
    fn shows_results_for_the_latest_query_only(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.search_model(cx);

        model.update(cx, |model, cx| model.search("first", cx));
        cx.run_until_parked();
        model.update(cx, |model, cx| model.search(" second ", cx));
        cx.run_until_parked();
        assert_eq!(state(&model, cx), SearchState::Searching);

        fakes.finish_search("second", Ok(vec![track("b")]));
        cx.run_until_parked();
        fakes.finish_search("first", Ok(vec![track("a")]));
        cx.run_until_parked();

        assert_eq!(state(&model, cx), SearchState::Found(vec![track("b")]));
    }

    #[gpui_kit::test]
    fn reports_a_failed_search(cx: &mut TestAppContext) {
        let fakes = Fakes::new();
        let model = fakes.search_model(cx);
        model.update(cx, |model, cx| model.search("a", cx));

        fakes.finish_search("a", Err(CatalogError::Connection("offline".into())));
        cx.run_until_parked();

        assert!(matches!(
            state(&model, cx),
            SearchState::Failed(reason) if reason.contains("offline")
        ));
    }

    #[gpui_kit::test]
    fn ignores_an_empty_query(cx: &mut TestAppContext) {
        let model = Fakes::new().search_model(cx);

        model.update(cx, |model, cx| model.search("   ", cx));

        assert_eq!(state(&model, cx), SearchState::Idle);
    }
}
