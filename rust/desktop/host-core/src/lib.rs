//! Portable native host services. No browser, dialogs or calculation formulas.
pub mod persistence;

pub mod catalog;
pub mod catalog_scope;
mod files;
pub mod replay;

pub mod skill_store;

pub mod startup;

pub mod buff_order;
pub mod status_projection;

pub mod function_catalog;

pub mod damage_choices;
mod effect_description;
pub mod effect_projection;

pub mod preset_store;

pub mod cast_projection;

pub mod batch_migration;
pub mod calculation_projection;

pub mod roc_export;

pub mod analysis;
pub mod damage_baseline;
mod damage_worksheet;
pub mod defense_baseline;
pub mod defense_projection;
pub mod monster_api;
pub mod skill_allocation_view;

pub mod io_paths;

pub mod local_assets;

pub mod updater_shutdown;

pub mod updater_selection;

pub mod budget_trial;
pub mod updater;
