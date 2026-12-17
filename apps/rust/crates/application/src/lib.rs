//! Camada de aplicação: ports (traits) e use cases. Depende só de `domain` e de `std`.

pub mod ports;
pub mod usecases;

pub use usecases::{App, KnowledgeSearchOutput, PriceSimulationOutput, RuntimeInfo};
