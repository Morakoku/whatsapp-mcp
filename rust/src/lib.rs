//! Motor Rust de whatsapp-mcp.
//!
//! Portado desde la versión JavaScript (`lib.js`, `humanizer.js`, `i18n.js`, `campaign.js`).
//! El servidor MCP (JSON-RPC por stdio) y el control de WhatsApp se añaden en las
//! siguientes fases; la versión JS se mantiene como referencia hasta completar el port.

pub mod util;
pub mod humanizer;
pub mod i18n;
pub mod campaign;
pub mod tools;
pub mod mcp;
pub mod config;
pub mod state;
pub mod runners;
pub mod dispatch;
