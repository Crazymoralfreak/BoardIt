//! The «System» canvas: one product made of boards, microcontrollers, parts and services,
//! joined by wires (pin to pin) and links (USB, Wi-Fi, Bluetooth, MQTT, Ethernet).
//!
//! * [`model`] — the saved system (`*.boardit-system.json`) and what changed between versions;
//! * [`parts`] — the parts library: boards generated from BoardIt's pin tables, components
//!   and services from `parts/parts.json`, and the user's own parts;
//! * [`nets`] — which pins are joined;
//! * [`check`] — electrical and logic checks (5 V on a 3.3 V pin, shorts, I2C clashes…);
//! * [`sim`] — pin-logic emulation with rules, MQTT and a timeline;
//! * [`codegen`] — a program for every controller from the wiring and the rules;
//! * [`bom`] — the parts list; [`templates`] — ready systems.

pub mod bom;
pub mod check;
pub mod codegen;
pub mod edit;
pub mod fix;
pub mod model;
pub mod nets;
pub mod parts;
pub mod sim;
pub mod store;
pub mod templates;
pub mod wokwi;

pub use model::System;
