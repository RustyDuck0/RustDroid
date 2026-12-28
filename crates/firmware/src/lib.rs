#![forbid(unsafe_code)]
pub mod catalog;
pub mod download;
pub mod ipsw;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network: {0}")]
    Network(#[from] reqwest::Error),
    #[error("disk: {0}")]
    Io(#[from] std::io::Error),
    #[error("catalog: {0}")]
    Plist(#[from] plist::Error),
    #[error("unexpected catalog layout")]
    Layout,
    #[error("URL is not an allowed Apple HTTPS host")]
    ForbiddenUrl,
    #[error("invalid SHA-1 in metadata")]
    BadMetadata,
    #[error("server sent no Content-Length")]
    NoLength,
    #[error("all {0} catalog entries failed validation")]
    Rejected(usize),
    #[error("HTTP status {0}")]
    Status(u16),
    #[error("transfer interrupted")]
    Interrupted,
    #[error("cancelled")]
    Cancelled,
    #[error("not enough storage: need {0} more bytes")]
    NoSpace(u64),
    #[error("SHA-1 mismatch, partial file deleted")]
    Checksum,
}
