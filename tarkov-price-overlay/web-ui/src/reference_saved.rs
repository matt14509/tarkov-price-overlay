use std::rc::Rc;

use serde::{Deserialize, Serialize};
use web_sys::Storage;
use yew::prelude::*;

use crate::panels::{label, Text};

use super::{entry_button, Article, OpenPage, Selection};

const STORAGE_KEY: &str = "tarkov.reference.saved";
const HISTORY_LIMIT: usize = 50;

#[derive(Clone, PartialEq, Deserialize, Serialize)]
pub(super) struct SavedCard {
    #[serde(flatten)]
    page: OpenPage,
    name: String,
}

impl From<&Article> for SavedCard {
    fn from(article: &Article) -> Self {
        Self {
            page: OpenPage {
                selection: article.entry.selection.clone(),
                mode: article.mode.clone(),
            },
            name: article.entry.name.clone(),
        }
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Library {
    pub bookmarks: Vec<SavedCard>,
    pub history: Vec<SavedCard>,
}

pub(super) enum Change {
    Visit(SavedCard),
    ToggleBookmark(SavedCard),
    RemoveBookmark(Selection),
    ClearHistory,
}

fn storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

impl Library {
    pub fn load() -> Self {
        storage().and_then(|store| store.get_item(STORAGE_KEY).ok().flatten())
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let (Some(store), Ok(raw)) = (storage(), serde_json::to_string(self)) {
            let _ = store.set_item(STORAGE_KEY, &raw);
        }
    }

    pub fn bookmarked(&self, selection: &Selection) -> bool {
        self.bookmarks.iter().any(|card| card.page.selection == *selection)
    }
}

impl Reducible for Library {
    type Action = Change;

    fn reduce(self: Rc<Self>, action: Change) -> Rc<Self> {
        let mut next = (*self).clone();
        match action {
            Change::Visit(card) => {
                next.history.retain(|visit| visit.page.selection != card.page.selection);
                next.history.insert(0, card);
                next.history.truncate(HISTORY_LIMIT);
            }
            Change::ToggleBookmark(card) => {
                if next.bookmarked(&card.page.selection) {
                    next.bookmarks.retain(|saved| saved.page.selection != card.page.selection);
                } else {
                    next.bookmarks.insert(0, card);
                }
            }
            Change::RemoveBookmark(selection) => {
                next.bookmarks.retain(|saved| saved.page.selection != selection);
            }
            Change::ClearHistory => next.history.clear(),
        }
        Rc::new(next)
    }
}

pub(super) fn list(
    t: &Text,
    library: &UseReducerHandle<Library>,
    history: bool,
    open: &Callback<OpenPage>,
) -> Html {
    let cards = if history { &library.history } else { &library.bookmarks };
    if cards.is_empty() {
        let empty = if history { "refHistoryEmpty" } else { "refBookmarksEmpty" };
        return html! { <p class="reference-muted">{ label(t, empty) }</p> };
    }
    let clear = {
        let library = library.dispatcher();
        Callback::from(move |_| library.dispatch(Change::ClearHistory))
    };
    html! {
        <div class="reference-saved">
            if history {
                <div class="reference-saved-tools">
                    <button type="button" onclick={clear}>{ label(t, "refHistoryClear") }</button>
                </div>
            }
            <ul class="reference-results">
                {for cards.iter().map(|card| {
                    let selection = &card.page.selection;
                    let page = card.page.clone();
                    let onclick = open.reform(move |_| page.clone());
                    let remove = {
                        let library = library.dispatcher();
                        let selection = selection.clone();
                        Callback::from(move |_| library.dispatch(Change::RemoveBookmark(selection.clone())))
                    };
                    html! {
                        <li key={format!("{}-{}", selection.kind.value(), selection.id)}
                            class={classes!((!history).then_some("reference-saved-row"))}>
                            { entry_button(t, &card.name, selection.kind, onclick) }
                            if !history {
                                <button class="reference-star" type="button" onclick={remove}
                                    title={label(t, "refBookmarkRemove")}
                                    aria-label={label(t, "refBookmarkRemoveItem").replace("{name}", &card.name)}>
                                    <span aria-hidden="true">{ "★" }</span>
                                </button>
                            }
                        </li>
                    }
                })}
            </ul>
        </div>
    }
}
