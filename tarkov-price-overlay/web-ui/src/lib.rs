#[cfg(target_arch = "wasm32")]
mod alarms;
#[cfg(target_arch = "wasm32")]
mod application_data;
#[cfg(target_arch = "wasm32")]
mod calculations;
#[cfg(target_arch = "wasm32")]
mod capture;
#[cfg(target_arch = "wasm32")]
mod capture_geometry;
#[cfg(target_arch = "wasm32")]
mod display_settings;
#[cfg(target_arch = "wasm32")]
mod history;
#[cfg(target_arch = "wasm32")]
mod item_panels;
#[cfg(target_arch = "wasm32")]
mod identity;
#[cfg(any(target_arch = "wasm32", test))]
mod lookup_state;
#[cfg(target_arch = "wasm32")]
mod loot_matching;
#[cfg(target_arch = "wasm32")]
mod loot_plan;
#[cfg(target_arch = "wasm32")]
mod map_controls;
#[cfg(target_arch = "wasm32")]
mod map_features;
#[cfg(target_arch = "wasm32")]
mod map_loot;
#[cfg(target_arch = "wasm32")]
mod map_loot_controls;
#[cfg(target_arch = "wasm32")]
mod map_markers;
#[cfg(target_arch = "wasm32")]
mod map_navigation;
#[cfg(target_arch = "wasm32")]
mod map_quests;
#[cfg(target_arch = "wasm32")]
mod map_scene;
#[cfg(target_arch = "wasm32")]
mod map_settings;
#[cfg(target_arch = "wasm32")]
mod map_terrain;
#[cfg(target_arch = "wasm32")]
mod map_toolbar;
#[cfg(any(target_arch = "wasm32", test))]
mod minimap_geometry;
#[cfg(target_arch = "wasm32")]
mod minimap_window;
#[cfg(target_arch = "wasm32")]
mod overlay_frame;
#[cfg(target_arch = "wasm32")]
mod panels;
#[cfg(target_arch = "wasm32")]
mod party_client;
#[cfg(target_arch = "wasm32")]
mod party_panel;
#[cfg(any(target_arch = "wasm32", test))]
mod party_quests;
#[cfg(target_arch = "wasm32")]
mod plan_overlay;
#[cfg(target_arch = "wasm32")]
mod prices;
#[cfg(target_arch = "wasm32")]
mod quest_state;
#[cfg(target_arch = "wasm32")]
mod raid_prep;
#[cfg(target_arch = "wasm32")]
mod route_planner;
#[cfg(target_arch = "wasm32")]
mod reference;
#[cfg(target_arch = "wasm32")]
mod screenshot;
#[cfg(target_arch = "wasm32")]
mod storage;
#[cfg(target_arch = "wasm32")]
mod settings;
#[cfg(target_arch = "wasm32")]
mod services;
#[cfg(target_arch = "wasm32")]
mod setup_check;
#[cfg(any(target_arch = "wasm32", test))]
mod shot_state;
#[cfg(target_arch = "wasm32")]
mod startup;
#[cfg(target_arch = "wasm32")]
mod tour;
#[cfg(target_arch = "wasm32")]
mod telemetry;
#[cfg(target_arch = "wasm32")]
mod valuation;
#[cfg(any(target_arch = "wasm32", test))]
mod window_layout;
