use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub logo: String,
    pub group: String,
    pub stream_url: String,
    /// Request headers the stream needs, from `#EXTVLCOPT` lines.
    #[serde(default)]
    pub headers: Vec<(String, String)>,
}
