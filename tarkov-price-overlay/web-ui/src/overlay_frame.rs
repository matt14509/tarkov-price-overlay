use js_sys::Function;
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;
use web_sys::Element;
use yew::prelude::*;

use crate::panels::{emit, icon, label, Props, Text};

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    t: Text,
    labels: bool,
    hotkey: String,
    mouse_hotkey: bool,
    wide: bool,
    radar: bool,
    #[serde(default)]
    reference: bool,
    pinned: bool,
    taskbar: bool,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum HeaderAction {
    Drag,
    Reset,
    History,
    Radar,
    Reference,
    Wide,
    Settings,
    Hide,
}

fn header_button(props: &Props<Header>, control: (&str, &str, &str), action: HeaderAction, style: Classes, symbol: Html) -> Html {
    let (title, short, tour) = control;
    let action = {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, action))
    };
    html! {
        <button type="button" class={classes!("settings-btn", style)}
            title={label(&props.data.t, title)} data-tour={tour.to_owned()} onclick={action}>
            { symbol }
            if props.data.labels { <span class="hdr-lbl">{ label(&props.data.t, short) }</span> }
        </button>
    }
}

#[function_component]
pub fn OverlayHeader(props: &Props<Header>) -> Html {
    let header = &props.data;
    let t = &header.t;
    let mouse_down = {
        let pinned = header.pinned;
        let callback = props.action.clone();
        Callback::from(move |event: MouseEvent| {
            if pinned || event.button() != 0 || event.target()
                .and_then(|target| target.dyn_into::<Element>().ok())
                .is_some_and(|element| element.closest("button, input, select, a, textarea").ok().flatten().is_some()) {
                return;
            }
            match event.detail() {
                1 => emit(&callback, HeaderAction::Drag),
                2 => emit(&callback, HeaderAction::Reset),
                _ => {}
            }
        })
    };
    let hide = {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, HeaderAction::Hide))
    };
    let hide_hint = label(t, if header.taskbar { "hideToTaskbarTitle" } else { "hideToTrayTitle" });
    html! {
        <div class={classes!("header", header.labels.then_some("header-labels"))} onmousedown={mouse_down}>
            <span class="title" data-tour="drag">{ label(t, "title") }</span>
            <div class="header-actions">
                <span class="hotkey" data-tour="f2">
                    <span class="hotkey-icon" aria-hidden="true">
                        <svg class="ui-icon" viewBox="0 0 16 16" aria-hidden="true">
                            if header.mouse_hotkey {
                                <rect x="4.5" y="1.5" width="7" height="13" rx="3.5" />
                                <path d="M8 1.5v4" />
                            } else {
                                <rect x="1.5" y="4" width="13" height="8.5" rx="1.5" />
                                <path d="M4 7h.01M6.5 7h.01M9 7h.01M11.5 7h.01M4 9.5h.01M11.5 9.5h.01M6 9.5h4" />
                            }
                        </svg>
                    </span>
                    <span class="hotkey-key">{ &header.hotkey }</span>
                </span>
                { header_button(props, ("history", "hdrHistory", "hist"), HeaderAction::History, Classes::new(), html! {
                    <svg class="ui-icon" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6" /><path d="M8 4.6V8l2.4 1.5" /></svg>
                }) }
                if !header.wide {
                    { header_button(props, ("radarOpen", "hdrMap", "map"), HeaderAction::Radar, classes!(header.radar.then_some("active")),
                        icon("M1.5 3.5 6 1.5l4 2 4.5-2v11l-4.5 2-4-2-4.5 2zM6 1.5v11M10 3.5v11")) }
                }
                { header_button(props, ("refTitle", "refTitle", "reference"), HeaderAction::Reference, classes!(header.reference.then_some("active")),
                    icon("M2.5 2.5h4A1.5 1.5 0 0 1 8 4v9.5a1.5 1.5 0 0 0-1.5-1.5h-4zM13.5 2.5h-4A1.5 1.5 0 0 0 8 4v9.5a1.5 1.5 0 0 1 1.5-1.5h4z")) }
                { header_button(props, ("wideModeBtn", "hdrWide", "wide"), HeaderAction::Wide, classes!(header.wide.then_some("active")), html! {
                    <svg class="ui-icon ui-icon-wide" viewBox="0 0 36 16" aria-hidden="true">
                        <circle cx="6.5" cy="8" r="5.5" />
                        <path d="M5.6 11.5V5.2h1.7a1.6 1.6 0 0 1 0 3.2H4.6M4.6 10h3M15 8h4M17 6v4" />
                        <g transform="translate(20 1.5)">
                            <path d="M1 3 6 1l5 2 5-2v9l-5 2-5-2-5 2zM6 1v9M11 3v9" />
                        </g>
                    </svg>
                }) }
                { header_button(props, ("settings", "hdrSettings", "gear"), HeaderAction::Settings, classes!("settings-gear"), html! {
                    <svg class="ui-icon" viewBox="0 0 16 16" aria-hidden="true">
                        <g transform="scale(0.6667)" stroke-width="2.4">
                            <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.38a2 2 0 0 0-.73-2.73l-.15-.09a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
                            <circle cx="12" cy="12" r="3" />
                        </g>
                    </svg>
                }) }
                if header.pinned {
                    <span class="settings-btn pinned-badge" title={label(t, "pinnedBadgeTitle")} aria-label={label(t, "pinnedBadgeTitle")}>
                        { icon("M10 1.5l4.5 4.5-1.3 1.3-.9-.3-2.6 2.6.3 2.8-1.3 1.3L5.9 11 2 14.9l-.9-.9L5 10.1 2.2 7.3l1.3-1.3 2.8.3 2.6-2.6-.3-.9z") }
                    </span>
                } else {
                    <button type="button" class="settings-btn" aria-label={hide_hint.clone()} title={hide_hint} data-tour="hide" onclick={hide}>
                        { icon("M3.5 11.5h9") }
                    </button>
                }
            </div>
        </div>
    }
}

#[derive(Clone, PartialEq, Deserialize)]
struct Reply {
    id: f64,
    text: String,
    message: Option<String>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notices {
    t: Text,
    version: String,
    minimum_version: Option<String>,
    admin_needed: bool,
    admin_first: bool,
    consent_needed: bool,
    announcement: Option<String>,
    reply: Option<Reply>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Banner { Consent, Admin, Announcement, None }

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum NoticeAction {
    Downloads,
    AdminShown { first: bool },
    AnnouncementShown,
    AcceptConsent,
    Relaunch,
    DismissAdmin,
    Reply { id: f64 },
    AnnouncementLink { url: String },
    DismissAnnouncement,
}

fn notice_action(callback: &Function, action: NoticeAction) -> Callback<MouseEvent> {
    let callback = callback.clone();
    Callback::from(move |_| emit(&callback, action.clone()))
}

fn announcement_content(mut text: &str, t: &Text, callback: &Function) -> Html {
    const LINKS: &str = "https://tarkov.aquapado.com/";
    let mut content = Vec::new();
    while let Some(offset) = text.find(LINKS) {
        let (plain, next) = text.split_at(offset);
        let end = next.find(|ch: char| ch.is_whitespace() || ch == '\u{feff}').unwrap_or(next.len());
        let (url, remainder) = next.split_at(end);
        content.push(html! { <span>{ plain }</span> });
        content.push(html! {
            <button type="button" class="announce-link" data-href={url.to_owned()}
                onclick={notice_action(callback, NoticeAction::AnnouncementLink { url: url.to_owned() })}>
                { label(t, "announceOpenLink") }
            </button>
        });
        text = remainder;
    }
    content.push(html! { <span>{ text }</span> });
    html! { {for content} }
}

#[function_component]
pub fn OverlayNotices(props: &Props<Notices>) -> Html {
    let data = &props.data;
    let t = &data.t;
    let banner = if data.admin_first && data.admin_needed {
        Banner::Admin
    } else if data.consent_needed {
        Banner::Consent
    } else if data.admin_needed {
        Banner::Admin
    } else if data.announcement.as_ref().is_some_and(|text| !text.is_empty()) {
        Banner::Announcement
    } else {
        Banner::None
    };
    {
        let action = props.action.clone();
        use_effect_with((banner, data.admin_first), move |(banner, first)| {
            match banner {
                Banner::Admin => emit(&action, NoticeAction::AdminShown { first: *first }),
                Banner::Announcement => emit(&action, NoticeAction::AnnouncementShown),
                _ => {}
            }
        });
    }
    let click = |action| notice_action(&props.action, action);
    html! {
        <>
            if let Some(minimum) = &data.minimum_version {
                <div class="forced-update" role="dialog" aria-modal="true">
                    <div class="forced-update-title">{ icon("M13.5 8a5.5 5.5 0 0 1-9.6 3.7M2.5 8a5.5 5.5 0 0 1 9.6-3.7M12.5 2v2.8h-2.8M3.5 14v-2.8h2.8") }{ " " }{ label(t, "forcedUpdateTitle") }</div>
                    <div class="forced-update-body">{ label(t, "forcedUpdateBody").replacen("{cur}", &data.version, 1).replacen("{min}", minimum, 1) }</div>
                    <div class="forced-update-actions">
                        <button type="button" class="reset-btn update-btn" onclick={click(NoticeAction::Downloads)}>{ label(t, "updateOpenPage") }</button>
                    </div>
                </div>
            }
            if banner == Banner::Consent {
                <div class="consent-banner">
                    <div class="consent-opensource">{ label(t, "statsConsentOpenSource") }</div>
                    <div class="consent-text">{ label(t, "statsConsentBody") }</div>
                    <div class="consent-actions">
                        <button type="button" class="reset-btn consent-btn-accept" onclick={click(NoticeAction::AcceptConsent)}>{ label(t, "statsConsentAccept") }</button>
                    </div>
                </div>
            }
            if banner == Banner::Admin {
                <div class="admin-banner">
                    <span class="admin-text">{ icon("M8 2 1.5 13.5h13zM8 6.5v3.5M8 12h.01") }{ " " }{ label(t, "adminWarning") }</span>
                    <button type="button" class="settings-btn" title={label(t, "relaunchAsAdmin")} onclick={click(NoticeAction::Relaunch)}>
                        <svg class="ui-icon" viewBox="0 0 16 16" aria-hidden="true"><circle cx="5.5" cy="10.5" r="3" /><path d="M7.6 8.4 14 2M11 5l2 2M9 7l1.5 1.5" /></svg>
                        { " " }{ label(t, "relaunchAsAdmin") }
                    </button>
                    <button type="button" class="settings-btn" title={label(t, "adminDismiss")} onclick={click(NoticeAction::DismissAdmin)}>{ icon("M4 4l8 8M12 4l-8 8") }</button>
                </div>
            }
            if let Some(reply) = &data.reply {
                <div class="announce-banner reply-banner">
                    <div class="reply-body">
                        <div class="reply-title">{ label(t, "devReplyTitle") }</div>
                        if let Some(message) = reply.message.as_ref().filter(|message| !message.is_empty()) {
                            <div class="reply-about">{ label(t, "devReplyAbout").replacen("{msg}", message, 1) }</div>
                        }
                        <div class="reply-text">{ &reply.text }</div>
                    </div>
                    <button type="button" class="reset-btn reply-ok" onclick={click(NoticeAction::Reply { id: reply.id })}>{ label(t, "devReplyOk") }</button>
                </div>
            }
            if banner == Banner::Announcement {
                <div class="announce-banner">
                    <span class="announce-text">{ announcement_content(data.announcement.as_deref().unwrap_or_default(), t, &props.action) }</span>
                    <button type="button" class="settings-btn" title={label(t, "dismiss")} onclick={click(NoticeAction::DismissAnnouncement)}>{ icon("M4 4l8 8M12 4l-8 8") }</button>
                </div>
            }
        </>
    }
}
