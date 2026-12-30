pub mod http_segmented;
pub mod media_ytdlp;

#[derive(Debug, Clone)]
pub enum EngineOutcome {
    Completed,
    Paused,
    Error(String),
}
