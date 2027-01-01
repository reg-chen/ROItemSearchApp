//! Local transactional updater. Network transport and Windows process
//! ownership belong to the native adapter; no renderer-controlled URL/path.
pub mod download;
pub mod manifest;
pub mod service;
pub mod transaction;
