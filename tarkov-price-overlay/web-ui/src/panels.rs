use std::collections::HashMap;

use js_sys::{Array, Function, Intl::NumberFormat, Object};
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::prelude::*;
use web_sys::Element;
use yew::prelude::*;
use yew::AppHandle;

use crate::{alarms, capture, display_settings, history, item_panels, loot_plan, map_controls, map_features, map_loot, map_loot_controls, map_markers, map_quests, map_terrain, map_toolbar, party_panel, plan_overlay, prices, raid_prep, settings, tour};
use crate::{map_settings, overlay_frame, screenshot};
use crate::reference;

pub type Text = HashMap<String, String>;

pub fn label(text: &Text, key: &str) -> String {
    text.get(key).cloned().unwrap_or_default()
}

pub fn icon(path: &'static str) -> Html {
    html! { <svg class="ui-icon" viewBox="0 0 16 16" aria-hidden="true"><path d={path} /></svg> }
}

thread_local! {
    static MONEY: NumberFormat = NumberFormat::new(&Array::new(), &Object::new());
}

pub fn rubles(price: Option<f64>) -> String {
    price.map_or_else(|| "—".to_owned(), |price| {
        let formatted = MONEY.with(|format| format.format().call1(&JsValue::UNDEFINED, &JsValue::from_f64(price)).ok().and_then(|value| value.as_string())).unwrap_or_else(|| price.to_string());
        format!("{formatted} ₽")
    })
}

#[derive(Properties, Clone, PartialEq)]
pub struct Props<T: Clone + PartialEq + 'static> {
    pub data: T,
    pub action: Function,
}

pub fn emit(action: &Function, event: impl Serialize) {
    let _ = act(action, event);
}

pub fn act(action: &Function, event: impl Serialize) -> Result<JsValue, JsValue> {
    let value = event.serialize(&serde_wasm_bindgen::Serializer::new().serialize_missing_as_null(true))?;
    action.call1(&JsValue::UNDEFINED, &value)
}

trait View {
    fn update(&mut self, data: JsValue) -> Result<(), JsValue>;
    fn destroy(self: Box<Self>);
}

struct YewView<C: BaseComponent> {
    handle: AppHandle<C>,
    action: Function,
}

impl<C, T> View for YewView<C>
where
    C: BaseComponent<Properties = Props<T>>,
    T: Clone + PartialEq + DeserializeOwned + 'static,
{
    fn update(&mut self, data: JsValue) -> Result<(), JsValue> {
        self.handle.update(Props { data: serde_wasm_bindgen::from_value(data)?, action: self.action.clone() });
        Ok(())
    }

    fn destroy(self: Box<Self>) {
        self.handle.destroy();
    }
}

#[wasm_bindgen]
pub struct Panel {
    view: Option<Box<dyn View>>,
}

impl Panel {
    fn new<C, T>(host: Element, data: JsValue, action: Function) -> Result<Self, JsValue>
    where
        C: BaseComponent<Properties = Props<T>>,
        T: Clone + PartialEq + DeserializeOwned + 'static,
    {
        let data = serde_wasm_bindgen::from_value(data)?;
        let handle = yew::Renderer::<C>::with_root_and_props(host, Props { data, action: action.clone() }).render();
        Ok(Self { view: Some(Box::new(YewView { handle, action })) })
    }
}

#[wasm_bindgen]
impl Panel {
    pub fn update(&mut self, data: JsValue) -> Result<(), JsValue> {
        if let Some(view) = &mut self.view {
            view.update(data)?;
        }
        Ok(())
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        if let Some(view) = self.view.take() {
            view.destroy();
        }
    }
}

#[wasm_bindgen]
pub fn mount_panel(name: &str, host: Element, data: JsValue, action: Function) -> Result<Panel, JsValue> {
    match name {
        "alarm-line" => Panel::new::<alarms::AlarmLine, _>(host, data, action),
        "alarm-list" => Panel::new::<alarms::AlarmList, _>(host, data, action),
        "capture" => Panel::new::<capture::CaptureDialog, _>(host, data, action),
        "display-settings" => Panel::new::<display_settings::DisplaySettings, _>(host, data, action),
        "ammo-matrix" => Panel::new::<item_panels::AmmoMatrix, _>(host, data, action),
        "hideout-levels" => Panel::new::<item_panels::HideoutLevels, _>(host, data, action),
        "history" => Panel::new::<history::History, _>(host, data, action),
        "map-share" => Panel::new::<settings::MapShare, _>(host, data, action),
        "map-settings" => Panel::new::<map_settings::MapSettings, _>(host, data, action),
        "map-picker" => Panel::new::<map_controls::MapPicker, _>(host, data, action),
        "map-chips" => Panel::new::<map_controls::MapChips, _>(host, data, action),
        "map-features" => Panel::new::<map_features::MapFeatures, _>(host, data, action),
        "map-loot" => Panel::new::<map_loot::MapLoot, _>(host, data, action),
        "map-loot-controls" => Panel::new::<map_loot_controls::MapLootControls, _>(host, data, action),
        "map-markers" => Panel::new::<map_markers::MapMarkers, _>(host, data, action),
        "map-quests" => Panel::new::<map_quests::MapQuests, _>(host, data, action),
        "map-terrain" => Panel::new::<map_terrain::MapTerrain, _>(host, data, action),
        "map-toolbar" => Panel::new::<map_toolbar::MapToolbar, _>(host, data, action),
        "map-selection" => Panel::new::<map_toolbar::MapSelection, _>(host, data, action),
        "mini-controls" => Panel::new::<map_controls::MiniControls, _>(host, data, action),
        "overlay-header" => Panel::new::<overlay_frame::OverlayHeader, _>(host, data, action),
        "overlay-notices" => Panel::new::<overlay_frame::OverlayNotices, _>(host, data, action),
        "arrow-picker" => Panel::new::<map_controls::ArrowPicker, _>(host, data, action),
        "party" => Panel::new::<party_panel::PartyPanel, _>(host, data, action),
        "plan-overlay" => Panel::new::<plan_overlay::PlanOverlay, _>(host, data, action),
        "prices" => Panel::new::<prices::Prices, _>(host, data, action),
        "loot-plan" => Panel::new::<loot_plan::PlanPanel, _>(host, data, action),
        "raid-prep" => Panel::new::<raid_prep::RaidPrep, _>(host, data, action),
        "reference" => Panel::new::<reference::ReferencePanel, _>(host, data, action),
        "safety-note" => Panel::new::<settings::SafetyNote, _>(host, data, action),
        "screenshot-settings" => Panel::new::<screenshot::ScreenshotSettings, _>(host, data, action),
        "auto-shot-button" => Panel::new::<screenshot::AutoShotButton, _>(host, data, action),
        "tour" => Panel::new::<tour::Tour, _>(host, data, action),
        _ => Err(JsValue::from_str("Unknown Rust web panel")),
    }
}
