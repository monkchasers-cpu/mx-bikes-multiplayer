//! Master server client for server discovery

use mxbikes_shared::types::*;
use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use anyhow::Result;
use reqwest::Client;
use tokio::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerInfo {
    pub address: String,
    pub name: String,
    pub map: String,
    pub players: u32,
    pub max_players: u32,
    pub ping: u32,
    pub version: String,
    pub mod_version: String,
    pub password_protected: bool,
    pub dedicated: bool,
    pub region: String,
    pub game_mode: String,
    pub last_seen: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterServerResponse {
    pub servers: Vec<ServerInfo>,
    pub total: u32,
}

pub struct MasterServerClient {
    client: Client,
    base_url: String,
}

impl MasterServerClient {
    pub fn new(base_url: String) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap();

        Self { client, base_url }
    }

    pub async fn fetch_server_list(&self) -> Result<Vec<ServerInfo>> {
        let url = format!("{}/api/servers", self.base_url);
        let response = self.client.get(&url).send().await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!("Master server error: {}", response.status()));
        }

        let data: MasterServerResponse = response.json().await?;
        Ok(data.servers)
    }

    pub async fn register_server(&self, server_info: &ServerInfo, token: &str) -> Result<()> {
        let url = format!("{}/api/servers/register", self.base_url);
        let _response = self.client
            .post(&url)
            .bearer_auth(token)
            .json(server_info)
            .send()
            .await?;

        Ok(())
    }

    pub async fn heartbeat(&self, server_address: &str, token: &str) -> Result<()> {
        let url = format!("{}/api/servers/heartbeat", self.base_url);
        let _response = self.client
            .post(&url)
            .bearer_auth(token)
            .json(&serde_json::json!({ "address": server_address }))
            .send()
            .await?;

        Ok(())
    }

    pub async fn get_server_details(&self, address: &str) -> Result<Option<ServerInfo>> {
        let url = format!("{}/api/servers/{}", self.base_url, address);
        let response = self.client.get(&url).send().await?;

        if response.status() == 404 {
            return Ok(None);
        }

        let server: ServerInfo = response.json().await?;
        Ok(Some(server))
    }
}