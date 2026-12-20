//! ESP microcontrollers next to the computer and on the network.
//!
//! * [`ports`] — serial ports and which ones are ESP boards or their USB adapters;
//! * [`image`] — what an ESP firmware image is for, before it goes to a chip;
//! * [`flash`] — chip details, flashing, erasing and flash backups through `espflash`;
//! * [`repl`] — the MicroPython raw REPL: run code, files, pins;
//! * [`pins`] — GPIO of ESP32, ESP32-S3 and ESP32-C3 with the pins never to drive;
//! * [`panic`] — backtraces in the serial log;
//! * [`net`] — ESPHome, Arduino OTA and Tasmota devices found over mDNS;
//! * [`ota`] — Arduino OTA (the `espota` protocol);
//! * [`build`] — Arduino CLI and PlatformIO projects on this computer;
//! * [`webrepl`] — MicroPython WebREPL: a file over the network and a restart;
//! * [`saved`] — the user's own ESP boards, remembered by MAC.
//!
//! Opening an ESP's serial port can reset it (the DTR and RTS lines are wired to its
//! reset and boot pins on most boards), so callers ask the user first.

pub mod build;
pub mod flash;
pub mod image;
pub mod micropython;
pub mod net;
pub mod ota;
pub mod panic;
pub mod pins;
pub mod ports;
pub mod repl;
pub mod saved;
pub mod webrepl;
