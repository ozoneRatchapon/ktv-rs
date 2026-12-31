use dioxus::prelude::*;
use futures_util::StreamExt;
use crate::sync::{self, SyncCommand, SyncEvent, GUIDE_FRAME_ID, KARAOKE_FRAME_ID};
use crate::components::guide_timing::GuideTiming;
use crate::components::pitch_meter::PitchMeter;
use crate::components::timing_report::SendTiming;
use crate::components::tempo::click_in;
use crate::components::video_report::ReportVideo;
use crate::components::volume::VolumeControl;
use crate::browser;
use crate::components::practice::Practice;
use crate::score::TakeResult;
use crate::timing::SavedTiming;
use crate::types::{GuideTrack, QueueItem};

#[component]
pub fn Player(
    current_item: Option<QueueItem>,
    auto_skip_intro: bool,
    mut is_skipped: Signal<bool>,
    playback_speed: f32,
    /// Changes on every song start or replay (restarts the tuning score).
    take_started_at: f64,
    on_next_song: EventHandler<()>,
    on_replay_song: EventHandler<()>,
    on_video_ended: EventHandler<()>,
    show_timing_tools: bool,
    /// The current song's guide timing comes from this device, not the catalog.
    saved_timing: SavedTiming,
    on_save_guide: EventHandler<GuideTrack>,
    on_revert_guide: EventHandler<()>,
    on_take_end: EventHandler<TakeResult>,
    /// Booth volume 0-100 and what changes it (the slider in the controls row).
    volume: u32,
    on_volume: EventHandler<u32>,
    /// Two singers on one stereo mic receiver (Settings → Duet).
    #[props(default)]
    duet: bool,
    /// The spoken MC is on: the mic does not score while it talks.
    #[props(default)]
    mc_on: bool,
    /// The current song's guide was timed automatically (official audio), not by ear: say so next to the nudges.
    #[props(default)]
    auto_timed: bool,
    /// The player side is fullscreen: the button then says how to leave.
    #[props(default)]
    is_fullscreen: bool,
    /// The song is over and the next one waits: nothing to seek or pause.
    #[props(default)]
    resting: bool,
    /// Shown right under the video (the break between songs).
    children: Element,
) -> Element {
    let mut is_guide_vocal = use_signal(|| false);
    let mut is_guide_failed = use_signal(|| false);
    // Guide out of step (ad or stall): the sync core plays karaoke audio until it catches up
    let mut is_guide_lost = use_signal(|| false);
    let mut is_paused = use_signal(|| false);
    let mut current_playback_sec = use_signal(|| 0u64);
    // What the sync core was last loaded with: (queue id, intro skip, guide video) and the guide mapping
    let mut loaded = use_signal(|| None::<(u64, bool, Option<String>)>);
    let mut loaded_mapping = use_signal(|| (0.0f32, 1.0f32));

    // Sync core must exist before the effects below issue commands, so install during the first render
    use_hook(move || {
        let mut events = sync::install();
        spawn(async move {
            while let Some(msg) = events.next().await {
                match SyncEvent::parse(&msg) {
                    Some(SyncEvent::Ended) => on_video_ended.call(()),
                    Some(SyncEvent::Time(sec)) => current_playback_sec.set(sec),
                    Some(SyncEvent::Paused(paused)) => is_paused.set(paused),
                    Some(SyncEvent::GuideError(_)) => {
                        is_guide_vocal.set(false);
                        is_guide_failed.set(true);
                        is_guide_lost.set(false);
                    }
                    Some(SyncEvent::GuideLost(lost)) => is_guide_lost.set(lost),
                    None => {}
                }
            }
        });
    });

    // Reload the sync core only for a new song (or intro setting, or guide video). A key change or a saved
    // guide timing also rewrites current_item, and must keep the vocal choice and position.
    use_effect(use_reactive((&current_item, &auto_skip_intro), move |(item, auto_skip)| {
        let Some(it) = item else { return };
        let mapping = it.song.guide.as_ref().map_or((0.0, 1.0), |g| (g.offset_secs, g.rate));
        let identity = (it.queue_id, auto_skip, it.song.guide.as_ref().map(|g| g.video_id.clone()));
        if loaded.peek().as_ref() == Some(&identity) {
            if *loaded_mapping.peek() != mapping {
                loaded_mapping.set(mapping);
                let (offset_secs, rate) = mapping;
                SyncCommand::SetMapping { offset_secs, rate }.run();
            }
            return;
        }
        loaded.set(Some(identity));
        loaded_mapping.set(mapping);
        is_skipped.set(auto_skip);
        is_guide_vocal.set(false);
        is_guide_failed.set(false);
        is_guide_lost.set(false);
        current_playback_sec.set(it.start_at(auto_skip) as u64);
        let (offset_secs, rate) = mapping;
        SyncCommand::LoadSong { offset_secs, rate }.run();
        if let Some(slot) = &it.part {
            SyncCommand::SetPart { end: slot.span.end }.run();
            // On the beat (plan 004 M3): the part starts a bar early and its beats are clicked in over the join
            if let Some(plan) = slot.lead_in() {
                browser::prepare_clicks();
                spawn(async move { click_in(&plan).await });
            }
        }
    }));

    // Karaoke iframe remounts whenever its video or start second changes; keep the sync clock in step
    // The embed takes whole seconds: a medley part starts from the second its start falls in
    let start_sec = current_item
        .as_ref()
        .map(|it| it.start_at(is_skipped()).floor() as u64);
    // Keyed by queue entry too: the same song again from the same second (queued twice, or a medley repeating a
    // part) is a new player, not the one that already finished
    let mount = current_item.as_ref().map(|it| (it.queue_id, it.song.youtube_id.clone()));
    use_effect(use_reactive((&mount, &start_sec), move |(mount, sec)| {
        if let (Some(_), Some(sec)) = (mount, sec) {
            SyncCommand::SetStart(sec).run();
        }
    }));

    match current_item {
        Some(item) => {
            let medley_take = item.medley_take();
            let singer = item.singer.clone();
            let song = item.song;
            let timing_song = song.clone();
            let has_guide = song.guide.is_some();
            let active_video_id = song.youtube_id.clone();

            let start_sec = start_sec.unwrap_or_default();

            let iframe_src = format!(
                "https://www.youtube-nocookie.com/embed/{active_video_id}?autoplay=1&start={start_sec}&enablejsapi=1&rel=0&iv_load_policy=3&fs=0"
            );

            // Guide player stays loaded (muted, paused) so the vocal switch is instant
            let guide_iframe_src = song.guide.as_ref().map(|g| {
                let guide_id = &g.video_id;
                format!("https://www.youtube-nocookie.com/embed/{guide_id}?autoplay=0&mute=1&enablejsapi=1&controls=0&rel=0&iv_load_policy=3")
            });

            // YouTube embed policy: nothing may be drawn in front of either player, and a player may only play
            // while visible (>= 200x200). So the guide sits beside the karaoke video, and opens only while it plays.
            rsx! {
                div { class: "player-container",
                    div { class: "video-stage",
                        div { class: "video-frame-wrapper",
                            // A keyed list of one: Dioxus honours keys only in lists, and a new queue entry must get a
                            // new player even for the same video from the same second (a changed src alone reloads it)
                            for mount_key in [format!("{}_{active_video_id}_{start_sec}_{playback_speed}", item.queue_id)] {
                                iframe {
                                    key: "{mount_key}",
                                    id: KARAOKE_FRAME_ID,
                                    src: "{iframe_src}",
                                    title: "{song.title}",
                                    // One fullscreen only: YouTube's own (fs=0, no allowfullscreen) nested inside the
                                    // booth's made its collapse button land back in the booth's fullscreen, which
                                    // looked the same, so guests thought they could not leave
                                    allow: "accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture",
                                }
                            }
                        }

                        if let Some(guide_src) = guide_iframe_src {
                            div {
                                class: if is_guide_vocal() { "guide-pane open" } else { "guide-pane" },
                                aria_hidden: if !is_guide_vocal() { "true" },
                                iframe {
                                    key: "guide_{song.id}_{guide_src}",
                                    id: GUIDE_FRAME_ID,
                                    src: "{guide_src}",
                                    title: "Original singer vocal guide",
                                    tabindex: if !is_guide_vocal() { "-1" },
                                    allow: "autoplay; encrypted-media",
                                }
                                span { class: "guide-pane-label", "Original Singer Vocal" }
                            }
                        }
                    }

                    {children}

                    // Bottom Player Bar
                    div { class: "player-bottom-bar",
                        if let Some(slot) = &item.part {
                            div { class: "player-status-row",
                                div { class: "intro-banner medley-banner", role: "status",
                                    span { lang: "th", "{slot.label()}" }
                                    span { class: "medley-banner-span",
                                        "{format_time(slot.span.start as u64)} → {format_time(slot.span.end as u64)}"
                                    }
                                }
                            }
                        }
                        // Intro skip banner (karaoke mode only; a medley part starts where it was marked)
                        if !is_guide_vocal() && item.part.is_none() {
                            div { class: "player-status-row",
                                if is_skipped() {
                                    div { class: "intro-banner skipped",
                                        span { "Intro Skipped ({song.intro_skip_secs}s)" }
                                        button {
                                            class: "badge-action-btn",
                                            onclick: move |_| is_skipped.set(false),
                                            "Play Intro"
                                        }
                                    }
                                } else {
                                    div { class: "intro-banner playing-intro",
                                        span { "Playing Intro ({song.intro_skip_secs}s)" }
                                        button {
                                            class: "badge-action-btn primary",
                                            onclick: move |_| is_skipped.set(true),
                                            "Skip Intro"
                                        }
                                    }
                                }
                            }
                        }

                        // KTV Interactive Timeline Scrubber Row
                        div { class: "ktv-scrubber-container",
                            span { class: "time-text current-time", "{format_time(current_playback_sec())}" }
                            div { class: "slider-wrapper",
                                input {
                                    id: "playback_scrubber",
                                    name: "playback_scrubber",
                                    aria_label: "Playback position",
                                    class: "ktv-scrubber-slider",
                                    r#type: "range",
                                    min: "0",
                                    disabled: resting,
                                    max: "{u64::from(song.duration_secs)}",
                                    value: "{current_playback_sec()}",
                                    oninput: move |evt| {
                                        if let Ok(target) = evt.value().parse::<u64>() {
                                            current_playback_sec.set(target);
                                            SyncCommand::SeekTo(target as f64).run();
                                        }
                                    },
                                }
                            }
                            span { class: "time-text total-time", "{format_time(u64::from(song.duration_secs))}" }
                        }

                        Practice { song: song.clone(), queue_id: item.queue_id, fallback_sec: current_playback_sec() }

                        div { class: "player-main-controls-row",
                            div { class: "song-info",
                                div { class: "song-code-pill", "#{song.code}" }
                                div { class: "song-titles",
                                    h2 { class: "now-title", lang: "th", "{song.title}" }
                                    p { class: "now-artist", lang: "th", "{song.artist} • {song.channel}" }
                                    if let Some(name) = &singer {
                                        p { class: "now-singer", lang: "th", "🎤 {name}" }
                                    }
                                }
                            }

                            div { class: "player-quick-controls",
                                // Rewind -10s
                                button {
                                    class: "ctrl-btn jump-btn",
                                    disabled: resting,
                                    title: "Rewind 10 seconds",
                                    onclick: move |_| {
                                        let curr = current_playback_sec();
                                        let target = curr.saturating_sub(10);
                                        current_playback_sec.set(target);
                                        SyncCommand::SeekTo(target as f64).run();
                                    },
                                    "-10s"
                                }

                                // Forward +10s
                                button {
                                    class: "ctrl-btn jump-btn",
                                    disabled: resting,
                                    title: "Forward 10 seconds",
                                    onclick: move |_| {
                                        let curr = current_playback_sec();
                                        let target = (curr + 10).min(u64::from(song.duration_secs));
                                        current_playback_sec.set(target);
                                        SyncCommand::SeekTo(target as f64).run();
                                    },
                                    "+10s"
                                }

                                VolumeControl { volume, on_volume }

                                // Guide Vocal / Original Artist Switcher with Intro Offset Compensation
                                if has_guide {
                                    button {
                                        class: if is_guide_vocal() { "ctrl-btn action-btn guide-active" } else { "ctrl-btn action-btn" },
                                        disabled: is_guide_failed(),
                                        title: match (is_guide_failed(), is_guide_vocal()) {
                                            (true, _) => "Original vocal video is unavailable on YouTube",
                                            (false, true) => "Switch back to Karaoke",
                                            (false, false) => "Switch to Original Artist Vocal (in-sync)",
                                        },
                                        onclick: move |_| {
                                            // Karaoke video keeps playing (lyrics stay visible); only the audio source swaps
                                            let next = !is_guide_vocal();
                                            is_guide_vocal.set(next);
                                            is_guide_lost.set(false);
                                            SyncCommand::SwitchVocal { original: next }.run();
                                        },
                                        if is_guide_failed() {
                                            span { "Vocal: Unavailable" }
                                        } else if is_guide_vocal() {
                                            span { "Vocal: Original" }
                                        } else {
                                            span { "Vocal: Karaoke" }
                                        }
                                    }
                                }

                                if is_guide_vocal() && is_guide_lost() {
                                    span { class: "vocal-nudge-label", role: "status",
                                        "Original vocal is catching up (ad or buffering): karaoke audio for now"
                                    }
                                }

                                // Anyone can fix a guide that is a little off: ±0.5 s, saved on this device
                                if let (true, false, Some(guide)) = (is_guide_vocal(), is_guide_failed(), song.guide.clone()) {
                                    div { class: "vocal-nudge",
                                        span { class: "vocal-nudge-label",
                                            if auto_timed { "Auto-timed. Out of step?" } else { "Out of step?" }
                                        }
                                        button {
                                            class: "ctrl-btn practice-btn",
                                            title: "The singer comes before the music: hold the vocal back 0.5 s (saved on this device)",
                                            onclick: {
                                                let guide = guide.clone();
                                                move |_| on_save_guide.call(crate::timing::nudge(&guide, -0.5))
                                            },
                                            "Vocal ahead"
                                        }
                                        button {
                                            class: "ctrl-btn practice-btn",
                                            title: "The singer comes after the music: bring the vocal 0.5 s forward (saved on this device)",
                                            onclick: move |_| on_save_guide.call(crate::timing::nudge(&guide, 0.5)),
                                            "Vocal behind"
                                        }
                                        // A nudge made by mistake: back to the timing the song came with
                                        if saved_timing == SavedTiming::OverCatalog {
                                            button {
                                                class: "ctrl-btn practice-btn",
                                                title: "Undo the nudges saved on this device: back to the song's own timing",
                                                onclick: move |_| on_revert_guide.call(()),
                                                "Reset timing"
                                            }
                                        }
                                        // Lined up by ear (a nudge, or timed here for the first time): the owner can
                                        // give it to every screen
                                        if saved_timing != SavedTiming::None {
                                            SendTiming { song: song.clone() }
                                        }
                                    }
                                }

                                PitchMeter { take: take_started_at, song: song.clone(), medley: medley_take, singer: singer.clone(), duet, mc_on, resting, on_take_end }

                                // Play / Pause Toggle Button
                                button {
                                    class: if is_paused() { "ctrl-btn action-btn pause-active" } else { "ctrl-btn action-btn" },
                                    disabled: resting,
                                    title: if is_paused() { "Resume Playback (Space)" } else { "Pause Playback (Space)" },
                                    onclick: move |_| {
                                        SyncCommand::TogglePlayback.run();
                                    },
                                    if is_paused() {
                                        span { "Play" }
                                    } else {
                                        span { "Pause" }
                                    }
                                }

                                // Fullscreen Cinema Mode
                                button {
                                    class: "ctrl-btn action-btn",
                                    title: if is_fullscreen { "Leave fullscreen (Esc)" } else { "Toggle Fullscreen Cinema Mode" },
                                    onclick: move |_| crate::browser::toggle_fullscreen(".stage-player-side"),
                                    span { if is_fullscreen { "Exit Fullscreen" } else { "Fullscreen" } }
                                }

                                // Replay
                                button {
                                    class: "ctrl-btn action-btn",
                                    title: "Restart Song",
                                    onclick: move |_| {
                                        current_playback_sec.set(start_sec);
                                        is_paused.set(false);
                                        on_replay_song.call(());
                                    },
                                    span { "Replay" }
                                }

                                ReportVideo { song: song.clone() }

                            // Next Song / Skip
                            button {
                                class: "ctrl-btn action-btn primary-glow",
                                title: "Next Song",
                                onclick: move |_| on_next_song.call(()),
                                span { "Next Song" }
                            }
                        }
                    }

                    if show_timing_tools {
                        GuideTiming {
                            song: timing_song,
                            is_guide_vocal,
                            saved_timing,
                            on_save: on_save_guide,
                            on_revert: on_revert_guide,
                        }
                    }
                }
            }
        }
        }
        None => {
            rsx! {
                div { class: "player-container standby-mode",
                    div { class: "standby-content",
                        div { class: "standby-hub-box",
                            div { class: "standby-badge", "ROOM READY" }
                            h2 { class: "standby-title", "KTV STANDBY" }
                            p { class: "standby-desc", "Type any song name, artist, or 5-digit code on your keyboard to start" }

                            div { class: "standby-shortcuts-row",
                                span { class: "shortcut-pill", "Keypad: 5-digit code" }
                                span { class: "shortcut-pill", "Type to search" }
                                span { class: "shortcut-pill", "Space: Pause" }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn format_time(total_secs: u64) -> String {
    let m = total_secs / 60;
    let s = total_secs % 60;
    format!("{m:02}:{s:02}")
}
