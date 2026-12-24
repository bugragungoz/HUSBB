//! HUSBB - Hantek DSO2D15 USB Bridge: reads both channels of a Hantek DSO2D15 over USBTMC
//! (`:WAVeform:DATA:DISP?`, found by analysing the scope's firmware) and analyses them on the PC.

pub mod acquire;
pub mod awg;
pub mod bode;
pub mod card;
pub mod chart;
pub mod decode;
pub mod demo;
pub mod dsp;
pub mod export;
pub mod expr;
pub mod figure;
pub mod fit;
pub mod fonts;
pub mod formats;
pub mod graph_page;
pub mod harmonics;
pub mod limits;
pub mod mask;
pub mod measure;
pub mod pdf;
pub mod power;
pub mod props;
pub mod protocol;
pub mod record;
pub mod recording;
pub mod remote;
pub mod scope;
pub mod session;
pub mod setup;
pub mod single;
pub mod spectrum;
pub mod spice;
pub mod standards;
pub mod update;
pub mod visa;
