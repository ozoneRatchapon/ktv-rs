use dioxus::prelude::*;
use crate::catalog::{channels, youtube_search_url, CATEGORIES};
use crate::library::Library;
use crate::picks::{top_hits, Picks, Shelf};
use crate::search;
use crate::types::Song;

/// Song cards rendered at first, and added per "Show more".
const PAGE_SIZE: usize = 60;

#[component]
pub fn CatalogView(
    catalog: Vec<Song>,
    /// The full library (empty until it has loaded).
    library: Library,
    mut search_query: Signal<String>,
    on_play_song: EventHandler<Song>,
    on_queue_song: EventHandler<Song>,
    on_queue_next_song: EventHandler<Song>,
    picks: Picks,
    on_toggle_favourite: EventHandler<String>,
    /// Opens the Add URL tab (offered when a search finds nothing close).
    on_add_url: EventHandler<()>,
    /// Labels left out on this device (Settings).
    hidden_channels: Vec<String>,
) -> Element {
    let mut shelf = use_signal(|| Shelf::All);
    // One label only (None: every label not hidden)
    let mut label = use_signal(|| None::<String>);
    let shelves: Vec<Shelf> = [Shelf::All, Shelf::Hits, Shelf::Rising, Shelf::MostSung, Shelf::Favourites, Shelf::Recent, Shelf::Duets]
        .into_iter()
        .filter(|s| *s != Shelf::Rising || library.has_rising())
        .chain(CATEGORIES.into_iter().map(Shelf::Category))
        .collect();

    // Cards rendered: the library has thousands of songs, so the list grows on demand
    let mut limit = use_signal(|| PAGE_SIZE);
    use_effect(move || {
        let _ = (search_query.read(), shelf.read(), label.read());
        limit.set(PAGE_SIZE);
    });

    let labels: Vec<String> =
        channels(catalog.iter().chain(library.songs())).into_iter().filter(|c| !hidden_channels.contains(c)).collect();
    let mut on_shelf = picks.shelf(&catalog, library, &shelf());
    on_shelf.retain(|s| !hidden_channels.contains(&s.channel) && label.read().as_ref().is_none_or(|l| &s.channel == l));
    // Places on the Top hits shelf: a label picked above gets its own top list, and a search keeps the numbers
    let top: std::collections::HashMap<&str, usize> = match shelf() {
        Shelf::Hits | Shelf::Rising => {
            on_shelf = top_hits(on_shelf);
            on_shelf.iter().enumerate().map(|(i, s)| (s.id.as_str(), i + 1)).collect()
        }
        _ => Default::default(),
    };
    let hits = search::search(on_shelf.iter().copied(), library, &search_query());
    let total = hits.songs.len();
    let shown = total.min(limit());

    rsx! {
        div { class: "catalog-container",
            // Search and Category Bar
            div { class: "catalog-filter-bar",
                div { class: "search-input-wrapper",
                    input {
                        id: "song_search",
                        name: "song_search",
                        aria_label: "Search songs",
                        class: "search-input",
                        r#type: "text",
                        placeholder: "Search by title, artist, or 5-digit code...",
                        value: "{search_query()}",
                        oninput: move |evt| search_query.set(evt.value()),
                    }
                    if !search_query().is_empty() {
                        button {
                            class: "clear-search-btn",
                            onclick: move |_| search_query.set(String::new()),
                            "✕"
                        }
                    }
                }

                // Category chips, then one label
                div { class: "category-chips",
                    select {
                        id: "label_filter",
                        name: "label_filter",
                        class: if label().is_some() { "chip label-select active" } else { "chip label-select" },
                        aria_label: "Label",
                        onchange: move |evt| {
                            let value = evt.value();
                            label.set((!value.is_empty()).then_some(value));
                        },
                        option { value: "", selected: label().is_none(), "All labels" }
                        for name in labels {
                            option { key: "{name}", value: "{name}", selected: label().as_deref() == Some(name.as_str()), "{name}" }
                        }
                    }
                    for choice in shelves {
                        button {
                            key: "{choice.label()}",
                            class: if shelf() == choice { "chip active" } else { "chip" },
                            aria_pressed: "{shelf() == choice}",
                            onclick: {
                                let choice = choice.clone();
                                move |_| shelf.set(choice.clone())
                            },
                            "{choice.label()}"
                        }
                    }
                }
            }

            // Song list count
            div { class: "catalog-meta-row",
                span { class: "count-text",
                    match total {
                        1 => "1 Song".to_string(),
                        n => format!("{n} Songs"),
                    }
                }
                if total == 0 && search_query().is_empty() {
                    match shelf() {
                        Shelf::Favourites => rsx! { span { class: "shelf-hint", "Tap ☆ on a song to keep it here." } },
                        Shelf::MostSung => rsx! { span { class: "shelf-hint", "Songs sung here for at least half their length are counted, on this device only." } },
                        Shelf::Recent => rsx! { span { class: "shelf-hint", "Songs you sing for 30 seconds or more show up here." } },
                        Shelf::Hits => rsx! { span { class: "shelf-hint", "The list is still loading, or this label has no view counts." } },
                        _ => rsx! {},
                    }
                }
                if shelf() == Shelf::Rising && total > 0 {
                    span { class: "shelf-hint", "Karaoke whose YouTube views grew fastest lately" }
                }
                if shelf() == Shelf::Hits && total > 0 {
                    span { class: "shelf-hint", "Most viewed karaoke on YouTube, up to {crate::picks::MAX_PER_ARTIST} songs per artist" }
                }
                if let Some(retyped) = &hits.retyped {
                    span { class: "retyped-text", role: "status",
                        "Keyboard was on the other layout: showing results for "
                        strong { lang: "th", "{retyped}" }
                    }
                }
                if hits.fuzzy {
                    span { class: "retyped-text", role: "status", "No exact match: showing the closest (a typo or two)" }
                }
            }
            if !search_query().trim().is_empty() && (total == 0 || hits.fuzzy) {
                div { class: "missing-song", role: "note",
                    span { "Not in the songbook?" }
                    a {
                        class: "ctrl-btn",
                        href: youtube_search_url(&search_query()),
                        target: "_blank",
                        rel: "noopener",
                        "Find it on YouTube ↗"
                    }
                    button { class: "ctrl-btn", onclick: move |_| on_add_url.call(()), "Add URL" }
                    span { class: "shelf-hint", "Copy the video's link, then paste it in Add URL to sing it now." }
                    crate::components::song_request::SongRequest { catalog: catalog.clone(), library }
                }
            }

            // Song list grid
            div { class: "songs-grid",
                for song in hits.songs.iter().copied().take(shown) {
                    div { key: "{song.id}", class: "song-card",
                        div { class: "card-left",
                            div { class: "song-code-tag", "#{song.code}" }
                            div { class: "song-details",
                                h3 { class: "song-title", lang: "th", "{song.title}" }
                                p { class: "song-artist", lang: "th", "{song.artist} • {song.channel}" }
                                div { class: "song-badges",
                                    if let Some(number) = top.get(song.id.as_str()) {
                                        span { class: "genre-badge hit-badge", "No. {number}" }
                                    }
                                    if shelf() == Shelf::MostSung {
                                        span { class: "genre-badge sung-badge",
                                            match picks.times_sung(&song.id) {
                                                1 => "Sung once".to_string(),
                                                n => format!("Sung {n} times"),
                                            }
                                        }
                                    }
                                    if !song.category.is_empty() {
                                        span { class: "genre-badge", "{song.category}" }
                                    }
                                    if crate::library::is_unofficial(&song.channel) {
                                        span {
                                            class: "unofficial-badge",
                                            title: "A fan or MIDI karaoke upload, not the label's: no official karaoke of this song yet",
                                            "Unofficial"
                                        }
                                    }
                                    if crate::library::is_mv_only(&song.channel) {
                                        span {
                                            class: "unofficial-badge mv-badge",
                                            title: "Only the official MV so far: the singer's voice is on it, and often no lyrics. Play it to ask for a karaoke version",
                                            "MV · no karaoke yet"
                                        }
                                    }
                                    if song.intro_skip_secs > 0 {
                                        span { class: "intro-badge", "Intro: {song.intro_skip_secs}s" }
                                    }
                                }
                            }
                        }

                        div { class: "card-actions",
                            button {
                                class: if picks.is_favourite(&song.id) { "card-btn fav-btn on" } else { "card-btn fav-btn" },
                                title: if picks.is_favourite(&song.id) { "Remove from favourites" } else { "Add to favourites" },
                                aria_label: "Favourite",
                                aria_pressed: "{picks.is_favourite(&song.id)}",
                                onclick: {
                                    let id = song.id.clone();
                                    move |_| on_toggle_favourite.call(id.clone())
                                },
                                if picks.is_favourite(&song.id) { "★" } else { "☆" }
                            }
                            button {
                                class: "card-btn play-now",
                                title: "Play immediately",
                                onclick: {
                                    let s = song.clone();
                                    move |_| on_play_song.call(s.clone())
                                },
                                span { "Play" }
                            }
                            button {
                                class: "card-btn queue-next",
                                title: "Insert as next song",
                                onclick: {
                                    let s = song.clone();
                                    move |_| on_queue_next_song.call(s.clone())
                                },
                                span { "Insert" }
                            }
                            button {
                                class: "card-btn queue-add",
                                title: "Add to end of queue",
                                onclick: {
                                    let s = song.clone();
                                    move |_| on_queue_song.call(s.clone())
                                },
                                span { "Queue" }
                            }
                        }
                    }
                }
            }
            if shown < total {
                div { class: "catalog-more-row",
                    span { class: "count-text", "Showing {shown} of {total}. Type to narrow it down, or" }
                    button {
                        class: "chip",
                        onclick: move |_| limit += PAGE_SIZE,
                        "Show {PAGE_SIZE.min(total - shown)} more"
                    }
                }
            }
        }
    }
}
