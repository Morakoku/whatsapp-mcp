//! Motor Rust de whatsapp-mcp.
//!
//! Portado desde la versión JavaScript (`lib.js`, `humanizer.js`, `i18n.js`, `campaign.js`,
//! `mcp-server.js`). El servidor MCP (JSON-RPC por stdio) está portado en `mcp.rs` y se
//! despacha en `dispatch.rs`; la versión JS de la raíz queda como referencia congelada.
//! Contrato: el binario se ejecuta con cwd = raíz del repo (donde viven `wa.ps1`,
//! `wa-config.json` y `audit/`).
//!
//! ## Convención de contratos (inspirada en Rattle)
//!
//! Sin adoptar Rattle como motor (veredicto: research preview solo Linux x86-64,
//! sin ecosistema Windows/UIA), las funciones críticas del núcleo puro documentan
//! su contrato en la doc (`/// — Requires:` / `/// — Ensures:`) y lo hacen cumplir
//! con `debug_assert!` en entradas/salidas: en builds de pruebas (`cargo test`)
//! cualquier violación revienta; en release las funciones siguen tolerando entrada
//! arbitraria (clamp, defaults, fail-closed en `state::load`). El riesgo real del
//! motor vive en la interfaz de WhatsApp (UIA), no en esta aritmética, por eso los
//! contratos solo cubren el núcleo puro: límites, cooldown, idempotencia, lotes,
//! cursores, percentiles y generación de copy.

pub mod assistant;
pub mod audit_crypto;
pub mod campaign;
pub mod campaign_run;
pub mod clients;
pub mod config;
pub mod dispatch;
pub mod humanizer;
pub mod i18n;
pub mod mcp;
pub mod messages;
pub mod metrics;
pub mod op;
pub mod runners;
pub mod schedule;
pub mod state;
pub mod tools;
pub mod uia_app;
pub mod util;
pub mod web;
