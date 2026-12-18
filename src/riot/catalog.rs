use crate::riot::constants::{agent_color_hex, content_tier_style, weapon_category_label};
use reqwest::Client;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct AgentMeta {
    pub name: String,
    pub icon: Option<String>,
    pub color: String,
}

#[derive(Debug, Clone)]
pub struct MapMeta {
    pub name: String,
    pub splash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SkinCatalogItem {
    pub uuid: String,
    pub display_name: String,
    pub rarity_name: String,
    pub rarity_color: String,
    pub icon_url: Option<String>,
    pub chromas: HashMap<String, Option<String>>,
}

#[derive(Debug, Clone)]
pub struct WeaponMeta {
    pub uuid: String,
    pub name: String,
    pub category: String,
    pub default_icon: Option<String>,
    pub skin_uuids: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BuddyMeta {
    pub name: String,
    pub icon: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SprayMeta {
    pub name: String,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ValorantCatalog {
    pub loaded: bool,
    pub agents: HashMap<String, AgentMeta>,
    pub maps_by_url: HashMap<String, MapMeta>,
    pub weapons_by_uuid: HashMap<String, WeaponMeta>,
    pub weapons_by_name: HashMap<String, String>,
    pub skins_by_uuid: HashMap<String, SkinCatalogItem>,
    pub buddies: HashMap<String, BuddyMeta>,
    pub sprays: HashMap<String, SprayMeta>,
    pub player_cards: HashMap<String, String>,
    pub player_titles: HashMap<String, String>,
    pub rank_icons: HashMap<u32, String>,
}

impl ValorantCatalog {
    pub async fn fetch_all() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| Client::new());

        let (agents_v, maps_v, weapons_v, skins_v, buddies_v, sprays_v, cards_v, titles_v, tiers_v) = tokio::join!(
            fetch_json(&client, "https://valorant-api.com/v1/agents?isPlayableCharacter=true"),
            fetch_json(&client, "https://valorant-api.com/v1/maps"),
            fetch_json(&client, "https://valorant-api.com/v1/weapons"),
            fetch_json(&client, "https://valorant-api.com/v1/weapons/skins"),
            fetch_json(&client, "https://valorant-api.com/v1/buddies"),
            fetch_json(&client, "https://valorant-api.com/v1/sprays"),
            fetch_json(&client, "https://valorant-api.com/v1/playercards"),
            fetch_json(&client, "https://valorant-api.com/v1/playertitles"),
            fetch_json(&client, "https://valorant-api.com/v1/competitivetiers"),
        );

        let mut catalog = Self::default();
        catalog.parse_agents(agents_v);
        catalog.parse_maps(maps_v);
        catalog.parse_skins(skins_v);
        catalog.parse_weapons(weapons_v);
        catalog.parse_buddies(buddies_v);
        catalog.parse_sprays(sprays_v);
        catalog.parse_cards(cards_v);
        catalog.parse_titles(titles_v);
        catalog.parse_tiers(tiers_v);
        catalog.loaded = !catalog.agents.is_empty() || !catalog.weapons_by_uuid.is_empty();
        catalog
    }

    fn parse_agents(&mut self, val: Option<Value>) {
        let Some(items) = val.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) else {
            return;
        };
        for item in items {
            let Some(uuid) = item.get("uuid").and_then(Value::as_str) else { continue };
            let Some(name) = item.get("displayName").and_then(Value::as_str) else { continue };
            let icon = item
                .get("displayIcon")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            self.agents.insert(
                uuid.to_ascii_lowercase(),
                AgentMeta {
                    name: name.to_string(),
                    icon,
                    color: agent_color_hex(name).to_string(),
                },
            );
        }
    }

    fn parse_maps(&mut self, val: Option<Value>) {
        let Some(items) = val.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) else {
            return;
        };
        for item in items {
            let Some(map_url) = item.get("mapUrl").and_then(Value::as_str) else { continue };
            let Some(name) = item.get("displayName").and_then(Value::as_str) else { continue };
            let splash = item
                .get("splash")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            self.maps_by_url.insert(
                map_url.to_ascii_lowercase(),
                MapMeta {
                    name: name.to_string(),
                    splash,
                },
            );
        }
    }

    fn parse_skins(&mut self, val: Option<Value>) {
        let Some(items) = val.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) else {
            return;
        };
        for item in items {
            let Some(uuid) = item.get("uuid").and_then(Value::as_str) else { continue };
            let Some(name) = item.get("displayName").and_then(Value::as_str) else { continue };
            let tier_uuid = item.get("contentTierUuid").and_then(Value::as_str);
            let (rarity_name, rarity_color) = content_tier_style(tier_uuid);

            let mut icon_url = item
                .get("displayIcon")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            if icon_url.is_none() {
                icon_url = item
                    .get("levels")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(|l| l.get("displayIcon"))
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
            }

            let mut chromas = HashMap::new();
            if let Some(chroma_arr) = item.get("chromas").and_then(Value::as_array) {
                for c in chroma_arr {
                    if let Some(c_uuid) = c.get("uuid").and_then(Value::as_str) {
                        let c_icon = c
                            .get("displayIcon")
                            .and_then(Value::as_str)
                            .or_else(|| c.get("fullRender").and_then(Value::as_str))
                            .map(ToString::to_string);
                        chromas.insert(c_uuid.to_ascii_lowercase(), c_icon);
                    }
                }
            }

            self.skins_by_uuid.insert(
                uuid.to_ascii_lowercase(),
                SkinCatalogItem {
                    uuid: uuid.to_ascii_lowercase(),
                    display_name: name.to_string(),
                    rarity_name: rarity_name.to_string(),
                    rarity_color: rarity_color.to_string(),
                    icon_url,
                    chromas,
                },
            );
        }
    }

    fn parse_weapons(&mut self, val: Option<Value>) {
        let Some(items) = val.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) else {
            return;
        };
        for item in items {
            let Some(uuid) = item.get("uuid").and_then(Value::as_str) else { continue };
            let Some(name) = item.get("displayName").and_then(Value::as_str) else { continue };
            let raw_cat = item.get("category").and_then(Value::as_str).unwrap_or("");
            let category = weapon_category_label(raw_cat, name).to_string();
            let default_icon = item
                .get("displayIcon")
                .and_then(Value::as_str)
                .map(ToString::to_string);

            let mut skin_uuids = Vec::new();
            if let Some(skins) = item.get("skins").and_then(Value::as_array) {
                for s in skins {
                    if let Some(s_uuid) = s.get("uuid").and_then(Value::as_str) {
                        let key = s_uuid.to_ascii_lowercase();
                        skin_uuids.push(key.clone());
                        if let Some(existing) = self.skins_by_uuid.get_mut(&key) {
                            if existing.icon_url.is_none() {
                                existing.icon_url = default_icon.clone();
                            }
                        }
                    }
                }
            }

            let lower_uuid = uuid.to_ascii_lowercase();
            self.weapons_by_name
                .insert(name.to_ascii_lowercase(), lower_uuid.clone());
            self.weapons_by_uuid.insert(
                lower_uuid.clone(),
                WeaponMeta {
                    uuid: lower_uuid,
                    name: name.to_string(),
                    category,
                    default_icon,
                    skin_uuids,
                },
            );
        }
    }

    fn parse_buddies(&mut self, val: Option<Value>) {
        let Some(items) = val.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) else {
            return;
        };
        for item in items {
            let Some(uuid) = item.get("uuid").and_then(Value::as_str) else { continue };
            let Some(name) = item.get("displayName").and_then(Value::as_str) else { continue };
            let icon = item
                .get("displayIcon")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            self.buddies.insert(
                uuid.to_ascii_lowercase(),
                BuddyMeta {
                    name: name.to_string(),
                    icon,
                },
            );
        }
    }

    fn parse_sprays(&mut self, val: Option<Value>) {
        let Some(items) = val.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) else {
            return;
        };
        for item in items {
            let Some(uuid) = item.get("uuid").and_then(Value::as_str) else { continue };
            let Some(name) = item.get("displayName").and_then(Value::as_str) else { continue };
            let icon = item
                .get("fullTransparentIcon")
                .and_then(Value::as_str)
                .or_else(|| item.get("displayIcon").and_then(Value::as_str))
                .map(ToString::to_string);
            self.sprays.insert(
                uuid.to_ascii_lowercase(),
                SprayMeta {
                    name: name.to_string(),
                    icon,
                },
            );
        }
    }

    fn parse_cards(&mut self, val: Option<Value>) {
        let Some(items) = val.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) else {
            return;
        };
        for item in items {
            let Some(uuid) = item.get("uuid").and_then(Value::as_str) else { continue };
            let art = item
                .get("largeArt")
                .and_then(Value::as_str)
                .or_else(|| item.get("wideArt").and_then(Value::as_str))
                .or_else(|| item.get("smallArt").and_then(Value::as_str));
            if let Some(url) = art {
                self.player_cards
                    .insert(uuid.to_ascii_lowercase(), url.to_string());
            }
        }
    }

    fn parse_titles(&mut self, val: Option<Value>) {
        let Some(items) = val.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) else {
            return;
        };
        for item in items {
            let Some(uuid) = item.get("uuid").and_then(Value::as_str) else { continue };
            if let Some(text) = item.get("titleText").and_then(Value::as_str) {
                self.player_titles
                    .insert(uuid.to_ascii_lowercase(), text.to_string());
            }
        }
    }

    fn parse_tiers(&mut self, val: Option<Value>) {
        let Some(items) = val.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) else {
            return;
        };
        let Some(latest) = items.last() else { return };
        let Some(tiers) = latest.get("tiers").and_then(Value::as_array) else { return };
        for tier in tiers {
            if let (Some(num), Some(icon)) = (
                tier.get("tier").and_then(Value::as_u64),
                tier.get("smallIcon")
                    .and_then(Value::as_str)
                    .or_else(|| tier.get("largeIcon").and_then(Value::as_str)),
            ) {
                self.rank_icons.insert(num as u32, icon.to_string());
            }
        }
    }
}

async fn fetch_json(client: &Client, url: &str) -> Option<Value> {
    client.get(url).send().await.ok()?.json::<Value>().await.ok()
}
