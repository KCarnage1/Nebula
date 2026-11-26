//! Shared HTTP client.

use reqwest::blocking::Client;
use std::sync::OnceLock;
use std::time::Duration;

pub fn client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(concat!("NebulaLauncher/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(120))
            .gzip(true)
            .build()
            .expect("failed to build HTTP client")
    })
}

pub fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> anyhow::Result<T> {
    let resp = client().get(url).send()?;
    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("{url} returned HTTP {status}");
    }
    Ok(resp.json()?)
}
