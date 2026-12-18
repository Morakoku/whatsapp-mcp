//! Motor Rust de whatsapp-mcp.
//!
//! Portado desde la versión JavaScript (`lib.js`, `humanizer.js`, `i18n.js`, `campaign.js`,
//! `mcp-server.js`). El servidor MCP (JSON-RPC por stdio) está portado en `mcp.rs` y se
//! despacha en `dispatch.rs`; la versión JS de la raíz queda como referencia congelada.
//! Contrato: el binario se ejecuta con cwd = raíz del repo (donde viven `wa.ps1`,
//! `wa-config.json` y `audit/`).

pub mod assistant;
pub mod audit_crypto;
pub mod campaign;
pub mod config;
pub mod dispatch;
pub mod humanizer;
pub mod i18n;
pub mod mcp;
pub mod metrics;
pub mod runners;
pub mod state;
pub mod tools;
pub mod uia_app;
pub mod util;
pub mod web;
