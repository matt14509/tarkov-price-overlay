use std::{cell::{Cell, RefCell}, rc::Rc};

use gloo_net::http::Request;
use js_sys::Date;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element, HtmlInputElement, UrlSearchParams};
use yew::prelude::*;

use crate::panels::{emit, icon, label, Props, Text};

#[path = "reference_raid.rs"]
mod raid;
#[path = "reference_saved.rs"]
mod saved;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind { Quest, Item, Key }

impl Kind {
    fn value(self) -> &'static str {
        match self { Self::Quest => "quest", Self::Item => "item", Self::Key => "key" }
    }

    fn label(self) -> &'static str {
        match self { Self::Quest => "refQuest", Self::Item => "refItem", Self::Key => "refKey" }
    }
}

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
struct Selection { id: String, kind: Kind }

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
struct OpenPage {
    #[serde(flatten)]
    selection: Selection,
    mode: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Entry {
    #[serde(flatten)]
    selection: Selection,
    name: String,
    english: Option<String>,
    #[serde(default)]
    aliases: Vec<String>,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
struct Location {
    map: String,
    map_name: String,
    name: String,
    p: [f64; 3],
}

#[derive(Clone, PartialEq, Deserialize)]
struct Objective { name: String, optional: bool }

#[derive(Clone, PartialEq, Deserialize)]
struct Use { entry: Entry, count: Option<f64>, fir: bool, progress: Option<String> }

#[derive(Clone, PartialEq, Deserialize)]
struct Article {
    #[serde(flatten)]
    entry: Entry,
    wiki: String,
    fetched: Option<String>,
    mode: String,
    trader: Option<String>,
    progress: Option<String>,
    level: Option<u32>,
    experience: Option<u32>,
    key_uses: Option<i32>,
    #[serde(default)]
    objectives: Vec<Objective>,
    #[serde(default)]
    items: Vec<Use>,
    #[serde(default)]
    keys: Vec<Vec<Entry>>,
    #[serde(default)]
    requirements: Vec<Entry>,
    #[serde(default)]
    unlocks: Vec<Entry>,
    #[serde(default)]
    locations: Vec<Location>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Index { entries: Vec<Entry>, partial: bool }

#[derive(Clone, PartialEq, Eq)]
struct Source { engine: String, lang: String, mode: String }

impl Source {
    async fn get<T: DeserializeOwned>(&self, resource: &str, filters: &[(&str, &str)]) -> Result<T, ()> {
        let params = UrlSearchParams::new().map_err(|_| ())?;
        params.set("lang", &self.lang);
        params.set("game_mode", &self.mode);
        for (key, value) in filters {
            params.set(key, value);
        }
        let url = format!("{}/reference/{resource}?{}", self.engine, params.to_string().as_string().unwrap_or_default());
        let response = Request::get(&url).send().await.map_err(|_| ())?;
        if !response.ok() { return Err(()); }
        response.json().await.map_err(|_| ())
    }
}

thread_local! {
    static CACHED_INDEX: RefCell<Option<(Source, f64, Rc<Index>)>> = const { RefCell::new(None) };
}

async fn index(source: Source) -> Result<Rc<Index>, ()> {
    if let Some(index) = CACHED_INDEX.with(|slot| {
        slot.borrow().as_ref().filter(|(key, at, _)| *key == source && Date::now() - at < 600_000.)
            .map(|(_, _, index)| index.clone())
    }) {
        return Ok(index);
    }
    let index = Rc::new(source.get::<Index>("index", &[]).await?);
    if !index.partial {
        CACHED_INDEX.with(|slot| *slot.borrow_mut() = Some((source, Date::now(), index.clone())));
    }
    Ok(index)
}

fn normalized(value: &str) -> String {
    value.to_lowercase().chars().map(|c| match c {
        'ё' => 'е',
        c if c.is_alphanumeric() => c,
        _ => ' ',
    }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn search<'a>(entries: &'a [Entry], query: &str, kind: Option<Kind>) -> Vec<&'a Entry> {
    let query = normalized(query);
    if query.is_empty() { return Vec::new(); }
    let words: Vec<_> = query.split_whitespace().collect();
    let mut hits: Vec<_> = entries.iter().filter(|entry| kind.is_none_or(|kind| kind == entry.selection.kind)).filter_map(|entry| {
        let rank = std::iter::once(entry.name.as_str()).chain(entry.english.as_deref()).chain(entry.aliases.iter().map(String::as_str))
            .filter_map(|name| {
                let name = normalized(name);
                if name == query { Some(0) }
                else if name.starts_with(&query) { Some(1) }
                else if name.contains(&query) { Some(2) }
                else if words.iter().all(|word| name.contains(word)) { Some(3) }
                else { None }
            }).min()?;
        Some((rank, entry))
    }).collect();
    hits.sort_unstable_by(|(a, left), (b, right)| a.cmp(b).then_with(|| left.name.cmp(&right.name)).then_with(|| left.selection.id.cmp(&right.selection.id)));
    hits.into_iter().take(40).map(|(_, entry)| entry).collect()
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Reference {
    t: Text,
    engine: String,
    lang: String,
    mode: String,
    initial: Option<Selection>,
    #[serde(default)]
    initial_raid: bool,
    initial_map: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Close,
    Wiki { url: String },
    Map { location: Location },
    MapOverview { map: String },
    Prices { id: String, name: String },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab { Search, Raid, Bookmarks, History }

fn progress(text: &Text, value: Option<&str>) -> Option<String> {
    let key = match value? {
        "started" => "refStarted",
        "completed" => "refCompleted",
        "failed" => "refFailed",
        _ => return None,
    };
    Some(label(text, key))
}

fn link(entry: &Entry, on_entry: &Callback<Selection>) -> Html {
    let selected = entry.selection.clone();
    let onclick = on_entry.reform(move |_: MouseEvent| selected.clone());
    html! { <button type="button" class="reference-link" {onclick}>{ &entry.name }</button> }
}

fn entry_button(t: &Text, name: &str, kind: Kind, onclick: Callback<MouseEvent>) -> Html {
    html! {
        <button type="button" {onclick}>
            <span>{ name }</span>
            <small>{ label(t, kind.label()) }</small>
        </button>
    }
}

fn article(
    props: &Props<Reference>,
    page: &Article,
    on_entry: &Callback<Selection>,
    library: &UseReducerHandle<saved::Library>,
) -> Html {
    let text = &props.data.t;
    let entry = &page.entry;
    let is_quest = entry.selection.kind == Kind::Quest;
    let click = |event: Action| {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, event.clone()))
    };
    let mode = match page.mode.as_str() { "pve" => "PvE", "pvp-season" => "PvP Seasonal", _ => "PvP" };
    let level = page.level.filter(|&level| level > 0).map(|level| format!("{} {level}", label(text, "refLevel")));
    let xp = page.experience.filter(|&xp| xp > 0).map(|xp| format!("{xp} XP"));
    let uses = page.key_uses.filter(|&uses| uses > 0).map(|uses| label(text, "refKeyUses").replace("{n}", &uses.to_string()));
    let info = [page.trader.clone(), level, xp, uses, progress(text, page.progress.as_deref())];
    let source = match &page.fetched {
        Some(date) => format!("Tarkov.dev · {mode} · {} {date}", label(text, "refFetched")),
        None => format!("Tarkov.dev · {mode}"),
    };
    let bookmarked = library.bookmarked(&entry.selection);
    let bookmark_label = label(text, if bookmarked { "refBookmarkRemove" } else { "refBookmarkAdd" });
    let bookmark = {
        let library = library.dispatcher();
        let card = saved::SavedCard::from(page);
        Callback::from(move |_| library.dispatch(saved::Change::ToggleBookmark(card.clone())))
    };
    html! {
        <article class="reference-article">
            <div class="reference-article-head">
                <div>
                    <span class="reference-type">{ label(text, entry.selection.kind.label()) }</span>
                    <h3>{ &entry.name }</h3>
                    if let Some(english) = entry.english.as_ref().filter(|name| **name != entry.name) {
                        <span class="reference-muted">{ english }</span>
                    }
                </div>
                <button type="button" class="reference-star" title={bookmark_label.clone()} aria-label={bookmark_label}
                    aria-pressed={bookmarked.to_string()} onclick={bookmark}>
                    <span aria-hidden="true">{ if bookmarked { "★" } else { "☆" } }</span>
                </button>
            </div>
            <p class="reference-muted">{ info.into_iter().flatten().collect::<Vec<_>>().join(" · ") }</p>
            <div class="reference-actions">
                <button type="button" onclick={click(Action::Wiki { url: page.wiki.clone() })}>
                    { "Tarkov Wiki ↗" }
                </button>
                if !is_quest {
                    <button type="button" onclick={click(Action::Prices { id: entry.selection.id.clone(), name: entry.name.clone() })}>{ label(text, "refPrices") }</button>
                }
            </div>
            if !page.objectives.is_empty() {
                <h4>{ label(text, "refObjectives") }</h4>
                <ul>{for page.objectives.iter().map(|objective| html! {
                    <li>{ &objective.name } if objective.optional { <span class="reference-muted">{ " · " }{ label(text, "refOptional") }</span> }</li>
                })}</ul>
            }
            if !page.keys.is_empty() {
                <h4>{ label(text, "refKeys") }</h4>
                <ul>{for page.keys.iter().map(|keys| html! {
                    <li>{for keys.iter().enumerate().map(|(i, key)| html! {
                        <>if i > 0 { { " " }{ label(text, "refOr") }{ " " } } { link(key, on_entry) }</>
                    })}</li>
                })}</ul>
            }
            if !page.items.is_empty() {
                <h4>{ label(text, if is_quest { "refItems" } else { "refUsedIn" }) }</h4>
                <ul>{for page.items.iter().map(|usage| html! {
                    <li>{ link(&usage.entry, on_entry) }
                        if let Some(count) = usage.count.filter(|n| *n > 0.) { { format!(" ×{count}") } }
                        if usage.fir { <span class="reference-muted">{ " · " }{ label(text, "refFound") }</span> }
                        if let Some(status) = progress(text, usage.progress.as_deref()) { <span class="reference-muted">{ " · " }{ status }</span> }
                    </li>
                })}</ul>
            }
            if !page.requirements.is_empty() {
                <h4>{ label(text, "refPrior") }</h4>
                <ul>{for page.requirements.iter().map(|entry| html! { <li>{ link(entry, on_entry) }</li> })}</ul>
            }
            if !page.unlocks.is_empty() {
                <h4>{ label(text, "refUnlocks") }</h4>
                <ul>{for page.unlocks.iter().map(|entry| html! { <li>{ link(entry, on_entry) }</li> })}</ul>
            }
            if !page.locations.is_empty() {
                <h4>{ label(text, "refLocations") }</h4>
                <div class="reference-locations">
                    {for page.locations.iter().map(|location| html! {
                        <button type="button" onclick={click(Action::Map { location: location.clone() })}>
                            { icon("M2 4 6 2l4 2 4-2v10l-4 2-4-2-4 2zM6 2v10M10 4v10") }
                            <span>{ &location.map_name } if location.name != entry.name { <small>{ &location.name }</small> }</span>
                        </button>
                    })}
                </div>
            }
            <p class="reference-muted">{ source }</p>
        </article>
    }
}

#[function_component]
pub fn ReferencePanel(props: &Props<Reference>) -> Html {
    let query = use_state(String::new);
    let filter = use_state(|| None::<Kind>);
    let stack = use_state(|| props.data.initial.clone().map(|selection| OpenPage {
        selection,
        mode: props.data.mode.clone(),
    }).into_iter().collect::<Vec<_>>());
    let current = stack.last().cloned();
    let tab = use_state(|| if props.data.initial_raid { Tab::Raid } else { Tab::Search });
    let library = use_reducer_eq(saved::Library::load);
    let catalog = use_state(|| None::<Result<Rc<Index>, ()>>);
    let page = use_state(|| None::<Result<Article, ()>>);
    let attempt = use_state(|| 0u32);
    let input = use_node_ref();
    let body = use_node_ref();
    use_effect_with(library.clone(), |library| library.save());
    {
        let body = body.clone();
        use_effect_with((current.clone(), *tab), move |_| {
            if let Some(body) = body.cast::<Element>() {
                body.set_scroll_top(0);
            }
        });
    }
    let source = Source { engine: props.data.engine.clone(), lang: props.data.lang.clone(), mode: props.data.mode.clone() };
    {
        let catalog = catalog.clone();
        let page = page.clone();
        let input = input.clone();
        let visits = library.dispatcher();
        use_effect_with((source.clone(), current.clone(), *tab, *attempt), move |(source, current, tab, _)| {
            let active = Rc::new(Cell::new(true));
            let pending = active.clone();
            let mut source = source.clone();
            if let Some(request) = current.clone() {
                source.mode = request.mode;
                let entry = request.selection;
                page.set(None);
                spawn_local(async move {
                    let result = source.get::<Article>("entry", &[("id", &entry.id), ("kind", entry.kind.value())]).await;
                    if pending.get() {
                        if let Ok(article) = &result {
                            if article.entry.selection.id == entry.id {
                                visits.dispatch(saved::Change::Visit(saved::SavedCard::from(article)));
                            }
                        }
                        page.set(Some(result));
                    }
                });
            } else if *tab == Tab::Search {
                catalog.set(None);
                if let Some(input) = input.cast::<HtmlInputElement>() { let _ = input.focus(); }
                spawn_local(async move {
                    let result = index(source).await;
                    if pending.get() { catalog.set(Some(result)); }
                });
            }
            move || active.set(false)
        });
    }
    let close = {
        let callback = props.action.clone();
        Callback::from(move |_: MouseEvent| emit(&callback, Action::Close))
    };
    let escape = {
        let callback = props.action.clone();
        Callback::from(move |event: KeyboardEvent| {
            if event.key() == "Escape" {
                event.stop_propagation();
                emit(&callback, Action::Close);
            }
        })
    };
    let open = {
        let stack = stack.clone();
        Callback::from(move |entry: OpenPage| {
            if stack.last() == Some(&entry) { return; }
            let mut next = (*stack).clone();
            next.push(entry);
            stack.set(next);
        })
    };
    let mode = current.as_ref().map_or_else(|| props.data.mode.clone(), |entry| entry.mode.clone());
    let select = open.reform(move |selection| OpenPage { selection, mode: mode.clone() });
    let back = {
        let stack = stack.clone();
        Callback::from(move |_| {
            let mut next = (*stack).clone();
            next.pop();
            stack.set(next);
        })
    };
    let editing = {
        let query = query.clone();
        Callback::from(move |event: InputEvent| query.set(event.target_unchecked_into::<HtmlInputElement>().value()))
    };
    let retry = {
        let attempt = attempt.clone();
        Callback::from(move |_| attempt.set(*attempt + 1))
    };
    let t = &props.data.t;
    let failed = html! {
        <div class="reference-notice" role="status">{ label(t, "refUnavailable") } <button type="button" onclick={retry}>{ label(t, "refRetry") }</button></div>
    };
    let loading = html! { <p class="reference-muted" role="status">{ label(t, "refLoading") }</p> };
    html! {
        <section class="reference" onkeydown={escape} aria-label={label(t, "refTitle")}>
            <header class="reference-head">
                if current.is_some() {
                    <button type="button" title={label(t, "refBack")} aria-label={label(t, "refBack")} onclick={back}>{ icon("M9 3 4 8l5 5M4 8h10") }</button>
                }
                <h2>{ label(t, "refTitle") }</h2>
                <button type="button" title={label(t, "refClose")} aria-label={label(t, "refClose")} onclick={close}>{ icon("M4 4l8 8M12 4l-8 8") }</button>
            </header>
            <div class="reference-body" ref={body}>
            if current.is_none() {
                <div class="reference-tabs" role="group" aria-label={label(t, "refTitle")}>
                    {for [(Tab::Search, "refCatalog"), (Tab::Raid, "refRaid"), (Tab::Bookmarks, "refBookmarks"), (Tab::History, "refHistory")].into_iter().map(|(target, key)| {
                        let tab_state = tab.clone();
                        let onclick = Callback::from(move |_| tab_state.set(target));
                        html! { <button type="button" aria-pressed={(*tab == target).to_string()} {onclick}>{ label(t, key) }</button> }
                    })}
                </div>
            }
            if *tab == Tab::Raid {
                <div hidden={current.is_some()}>
                    <raid::RaidPanel
                        t={props.data.t.clone()} source={source}
                        initial_map={props.data.initial_map.clone()} action={props.action.clone()} on_entry={select.clone()}
                    />
                </div>
            }
            if let Some(current) = current {
                {match &*page {
                    Some(Ok(page)) if page.entry.selection.id == current.selection.id => article(props, page, &select, &library),
                    Some(Err(())) => failed,
                    _ => loading,
                }}
            } else if matches!(*tab, Tab::Bookmarks | Tab::History) {
                { saved::list(t, &library, *tab == Tab::History, &open) }
            } else if *tab == Tab::Search {
                <input class="reference-search" ref={input} type="search" maxlength="120" value={(*query).clone()}
                    placeholder={label(t, "refSearch")} aria-label={label(t, "refSearch")} oninput={editing} />
                <div class="reference-filters">
                    {for [(None, "refAll"), (Some(Kind::Quest), "refQuests"), (Some(Kind::Item), "refItems"), (Some(Kind::Key), "refKeys")].into_iter().map(|(kind, key)| {
                        let onclick = { let filter = filter.clone(); Callback::from(move |_| filter.set(kind)) };
                        html! { <button type="button" aria-pressed={(*filter == kind).to_string()} {onclick}>{ label(t, key) }</button> }
                    })}
                </div>
                {match &*catalog {
                    Some(Ok(catalog)) => {
                        let results = search(&catalog.entries, &query, *filter);
                        html! {
                            <>
                            if catalog.partial { <p class="reference-muted" role="status">{ label(t, "refPartial") }</p> }
                            if query.trim().is_empty() {
                                <p class="reference-muted">{ label(t, "refSearchHint") }</p>
                            } else if results.is_empty() {
                                <p class="reference-muted" role="status">{ label(t, "refNoResults") }</p>
                            } else {
                                <ul class="reference-results">
                                    {for results.into_iter().map(|entry| {
                                        let chosen = entry.selection.clone();
                                        let onclick = select.reform(move |_: MouseEvent| chosen.clone());
                                        html! {
                                            <li key={format!("{}-{}", entry.selection.kind.value(), entry.selection.id)}>
                                                { entry_button(t, &entry.name, entry.selection.kind, onclick) }
                                            </li>
                                        }
                                    })}
                                </ul>
                            }
                            </>
                        }
                    }
                    Some(Err(())) => failed,
                    None => loading,
                }}
            }
            </div>
        </section>
    }
}
