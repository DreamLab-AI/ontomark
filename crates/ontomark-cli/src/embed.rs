//! The embedder transport for `--with-rvdb`: Xinference's OpenAI-compatible
//! `/v1/embeddings` endpoint. The record shape, batching, normalisation and the
//! width check live in `ontomark_compile::build::records`; this file only
//! moves bytes, which is why it is in the CLI and not the compile crate.

use ontomark_compile::build::records::{Embedder, MODEL_ID};
use serde_json::{json, Value};

/// The endpoint without a setting: Xinference on this machine, at its own port.
pub const DEFAULT_ENDPOINT: &str = "http://localhost:9997/v1/embeddings";

/// What went wrong and how to set the endpoint. The URL is left out, and with it
/// `ureq`'s own message, which repeats it: it can carry a password or a key.
fn failed(error: &ureq::Error) -> anyhow::Error {
    let what = match error {
        ureq::Error::Status(code, _) => format!("HTTP status {code}"),
        ureq::Error::Transport(e) => e.kind().to_string(),
    };
    anyhow::anyhow!(
        "embedding request failed: {what}. Set the endpoint with --embed-endpoint or \
         ONTOMARK_EMBED_ENDPOINT; without either it is on this machine"
    )
}

/// Xinference over HTTP.
#[derive(Debug, Clone)]
pub struct Xinference {
    endpoint: String,
    timeout: std::time::Duration,
}

impl Xinference {
    /// Point at an endpoint.
    #[must_use]
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            timeout: std::time::Duration::from_secs(120),
        }
    }
}

impl Embedder for Xinference {
    fn embed(&self, texts: &[String]) -> anyhow::Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let response: Value = ureq::AgentBuilder::new()
            .timeout(self.timeout)
            .build()
            .post(&self.endpoint)
            .send_json(json!({ "model": MODEL_ID, "input": texts }))
            .map_err(|e| failed(&e))?
            .into_json()
            .map_err(|e| anyhow::anyhow!("embedding response was not JSON: {e}"))?;
        let data = response["data"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("embedding response has no `data` array"))?;
        data.iter()
            .map(|item| {
                item["embedding"]
                    .as_array()
                    .ok_or_else(|| anyhow::anyhow!("embedding is not an array"))
                    .map(|a| {
                        a.iter()
                            .map(|n| {
                                #[allow(clippy::cast_possible_truncation)]
                                let v = n.as_f64().unwrap_or(0.0) as f32;
                                v
                            })
                            .collect()
                    })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_endpoint_is_on_this_machine() {
        assert_eq!(DEFAULT_ENDPOINT, "http://localhost:9997/v1/embeddings");
    }
}
