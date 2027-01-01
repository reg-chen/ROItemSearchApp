//! Format-specific translation into typed project/catalog inputs.
//! Does not execute effect formulas or own the Core calculation contract.
pub mod enchant_routes;
pub mod migrate;
pub mod names;
pub mod plan;

pub mod compatibility;
mod repair_slots;

pub mod legacy_attachment_evidence;

pub mod calculation_facade;
pub mod calculation_inputs;

pub mod project_calculation;
pub mod project_diagnostics;

pub mod project_comparison;

pub mod rrf_project;
