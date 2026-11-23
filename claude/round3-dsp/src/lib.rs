//! Reference DSP for the four round-3 effects. Our own implementations (textbook algorithms:
//! feedback delay line, FDN reverb with Householder mixing, rule-based arpeggiator).
//! Parameter ranges match design/DESIGN-HANDOFF-3.md. Logic names are working names only.
pub mod arp;
pub mod flanger;
pub mod verb;
