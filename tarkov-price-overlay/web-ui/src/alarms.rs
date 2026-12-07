use js_sys::Math;
use serde::{Deserialize, Serialize};
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

use crate::panels::{emit, label, rubles, Props, Text};

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Direction {
    Above,
    Below,
}

impl Direction {
    fn text_key(self) -> &'static str {
        match self {
            Self::Above => "alarmAbove",
            Self::Below => "alarmBelow",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
struct AlarmId {
    id: String,
    mode: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Alarm {
    #[serde(flatten)]
    key: AlarmId,
    #[serde(default)]
    name: String,
    dir: Direction,
    price: f64,
    last: Option<f64>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Action {
    Set { alarm: Option<AlarmId>, dir: Direction, price: f64 },
    Delete { alarm: Option<AlarmId> },
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Line {
    t: Text,
    alarm: Option<Alarm>,
    current: Option<f64>,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct List {
    t: Text,
    alarms: Vec<Alarm>,
}

fn rounded_price(price: f64) -> String {
    rubles(Some(Math::round(price)))
}

#[derive(Properties, Clone, PartialEq)]
struct EditorProps {
    t: Text,
    direction: UseStateHandle<Direction>,
    amount: UseStateHandle<String>,
    on_save: Callback<(Direction, f64)>,
    on_cancel: Callback<()>,
    #[prop_or_default]
    autofocus: bool,
}

#[function_component]
fn Editor(props: &EditorProps) -> Html {
    let amount = props.amount.chars().filter(char::is_ascii_digit).collect::<String>().parse::<f64>().ok().filter(|price| price.is_finite() && *price > 0.0);
    let oninput = {
        let value = props.amount.clone();
        Callback::from(move |event: InputEvent| value.set(event.target_unchecked_into::<HtmlInputElement>().value()))
    };
    let onchange = {
        let direction = props.direction.clone();
        Callback::from(move |event: Event| {
            direction.set(if event.target_unchecked_into::<HtmlSelectElement>().value() == "below" { Direction::Below } else { Direction::Above });
        })
    };
    let save = {
        let on_save = props.on_save.clone();
        let dir = *props.direction;
        Callback::from(move |_| {
            if let Some(price) = amount {
                on_save.emit((dir, price));
            }
        })
    };
    let cancel = props.on_cancel.reform(|_: MouseEvent| ());
    html! {
        <>
            <input inputmode="numeric" value={(*props.amount).clone()} {oninput} aria-label={label(&props.t, "alarmPrice")} autofocus={props.autofocus} />
            <span>{ "₽" }</span>
            <select {onchange} aria-label={label(&props.t, "alarmDir")}>
                <option value="above" selected={*props.direction == Direction::Above}>{ label(&props.t, "alarmAbove") }</option>
                <option value="below" selected={*props.direction == Direction::Below}>{ label(&props.t, "alarmBelow") }</option>
            </select>
            <button type="button" class="reset-btn" disabled={amount.is_none()} onclick={save}>{ label(&props.t, "alarmSet") }</button>
            <button type="button" class="radar-link" onclick={cancel}>{ "✕" }</button>
        </>
    }
}

#[function_component]
pub fn AlarmLine(props: &Props<Line>) -> Html {
    let open = use_state(|| false);
    let direction = use_state(|| Direction::Above);
    let amount = use_state(String::new);
    let edit = {
        let open = open.clone();
        let direction = direction.clone();
        let amount = amount.clone();
        let alarm = props.data.alarm.clone();
        let new_price = props.data.current.filter(|price| *price != 0.0).map(|price| Math::round(price * 1.1 / 100.0) * 100.0);
        Callback::from(move |_| {
            if let Some(alarm) = &alarm {
                direction.set(alarm.dir);
                amount.set(alarm.price.to_string());
            } else {
                amount.set(new_price.map(|price| price.to_string()).unwrap_or_default());
            }
            open.set(true);
        })
    };
    let t = &props.data.t;
    if *open {
        let save = {
            let open = open.clone();
            let on_action = props.action.clone();
            Callback::from(move |(dir, price)| {
                emit(&on_action, Action::Set { alarm: None, dir, price });
                open.set(false);
            })
        };
        let cancel = Callback::from(move |()| open.set(false));
        return html! {
            <div class="alarm-line alarm-edit">
                <span>{ label(t, "flea") }</span>
                <Editor t={t.clone()} {direction} {amount} on_save={save} on_cancel={cancel} />
            </div>
        };
    }
    if let Some(alarm) = &props.data.alarm {
        let on_action = props.action.clone();
        let remove = Callback::from(move |_| emit(&on_action, Action::Delete { alarm: None }));
        let active = if alarm.dir == Direction::Above { "alarmActiveAbove" } else { "alarmActiveBelow" };
        return html! {
            <div class="alarm-line">
                { label(t, active).replacen("{p}", &rounded_price(alarm.price), 1) }{ " " }
                <button type="button" class="radar-link" onclick={edit}>{ label(t, "alarmEdit") }</button>{ " " }
                <button type="button" class="radar-link" onclick={remove}>{ label(t, "alarmDelete") }</button>
            </div>
        };
    }
    html! { <div class="alarm-line"><button type="button" class="radar-link" onclick={edit}>{ label(t, "alarmBtn") }</button></div> }
}

#[function_component]
pub fn AlarmList(props: &Props<List>) -> Html {
    let selected = use_state(|| None::<AlarmId>);
    let direction = use_state(|| Direction::Above);
    let amount = use_state(String::new);
    let t = &props.data.t;
    if props.data.alarms.is_empty() {
        return html! { <div class="settings-sub">{ label(t, "alarmNone") }</div> };
    }
    html! {
        <div class="alarm-list">
            {for props.data.alarms.iter().map(|alarm| {
                let key = format!("{}:{}", alarm.key.mode, alarm.key.id);
                if selected.as_ref() == Some(&alarm.key) {
                    let save = {
                        let alarm = alarm.key.clone();
                        let selected = selected.clone();
                        let on_action = props.action.clone();
                        Callback::from(move |(dir, price)| {
                            emit(&on_action, Action::Set { alarm: Some(alarm.clone()), dir, price });
                            selected.set(None);
                        })
                    };
                    let cancel = {
                        let selected = selected.clone();
                        Callback::from(move |()| selected.set(None))
                    };
                    return html! {
                        <div key={key} class="alarm-row alarm-edit">
                            <span class="alarm-name">{ &alarm.name }</span>
                            <Editor t={t.clone()} direction={direction.clone()} amount={amount.clone()} on_save={save} on_cancel={cancel} autofocus={true} />
                        </div>
                    };
                }
                let edit = {
                    let alarm = alarm.clone();
                    let selected = selected.clone();
                    let direction = direction.clone();
                    let amount = amount.clone();
                    Callback::from(move |_| {
                        direction.set(alarm.dir);
                        amount.set(alarm.price.to_string());
                        selected.set(Some(alarm.key.clone()));
                    })
                };
                let remove = {
                    let on_action = props.action.clone();
                    let key = alarm.key.clone();
                    Callback::from(move |_| emit(&on_action, Action::Delete { alarm: Some(key.clone()) }))
                };
                let last = rubles(alarm.last.filter(|price| *price != 0.0).map(Math::round));
                html! {
                    <div key={key} class="alarm-row">
                        <span class="alarm-name">{ &alarm.name }</span>
                        <button type="button" class="radar-link plan-via" title={label(t, "alarmEdit")} onclick={edit}>
                            { format!("{} {}", label(t, alarm.dir.text_key()), rounded_price(alarm.price)) }
                        </button>
                        <span class="plan-via" title={label(t, "alarmNow")}>{ last }</span>
                        <button type="button" class="radar-link" onclick={remove}>{ label(t, "alarmDelete") }</button>
                    </div>
                }
            })}
        </div>
    }
}
