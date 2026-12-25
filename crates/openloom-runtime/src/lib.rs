pub mod chat;
pub mod engine;
pub mod events;
pub mod gateway;
pub mod hardware;
pub mod hub;
pub mod logging;
pub mod store;
pub mod studio;

pub use chat::ChatService;
pub use engine::controller::RuntimeController;
pub use engine::{ActiveProcessSlot, EngineRegistry, FailureKind, InferenceEngine};
pub use events::{EventSink, NoopEventSink};
pub use gateway::GatewayServer;
pub use hardware::{create_hardware_probe, get_top_memory_processes, HardwareProbe};
pub use logging::{init_logging, resolve_logs_dir};
pub use store::Store;
pub use studio::StudioService;
