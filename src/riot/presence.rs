use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default)]
pub struct PresenceFields {
    pub known_structure: bool,
    pub session_state: Option<String>,
    pub match_map: String,
    pub queue_id: Option<String>,
    pub party_id: Option<String>,
    pub party_size: u32,
    pub ally_score: Option<u32>,
    pub enemy_score: Option<u32>,
    pub account_level: u32,
}

pub fn decode_private_presence(raw: &Value) -> Option<Value> {
    let encoded = raw.as_str()?;
    if encoded.is_empty() || encoded.contains('{') {
        return None;
    }
    let bytes = BASE64.decode(encoded).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    serde_json::from_str::<Value>(&text).ok()
}

pub fn extract_presence_fields(val: &Value) -> PresenceFields {
    let Some(obj) = val.as_object() else {
        return PresenceFields::default();
    };

    let match_data = obj.get("matchPresenceData").and_then(Value::as_object);
    let party_data = obj.get("partyPresenceData").and_then(Value::as_object);
    let player_data = obj.get("playerPresenceData").and_then(Value::as_object);

    let has_nested = match_data.is_some() || party_data.is_some();
    let has_flat = obj.contains_key("sessionLoopState")
        || obj.contains_key("partyState")
        || obj.contains_key("partyId");

    let session_state = match_data
        .and_then(|m| m.get("sessionLoopState"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            obj.get("sessionLoopState")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            party_data
                .and_then(|p| p.get("partyOwnerSessionLoopState"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        })
        .map(ToString::to_string);

    let match_map = match_data
        .and_then(|m| m.get("matchMap"))
        .or_else(|| obj.get("matchMap"))
        .or_else(|| party_data.and_then(|p| p.get("partyOwnerMatchMap")))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let queue_id = match_data
        .and_then(|m| m.get("queueId"))
        .or_else(|| obj.get("queueId"))
        .and_then(Value::as_str)
        .map(ToString::to_string);

    let party_id = party_data
        .and_then(|p| p.get("partyId"))
        .or_else(|| obj.get("partyId"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let party_size = party_data
        .and_then(|p| p.get("partySize"))
        .or_else(|| obj.get("partySize"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;

    let ally_score = party_data
        .and_then(|p| p.get("partyOwnerMatchScoreAllyTeam"))
        .or_else(|| obj.get("partyOwnerMatchScoreAllyTeam"))
        .and_then(Value::as_u64)
        .map(|v| v as u32);

    let enemy_score = party_data
        .and_then(|p| p.get("partyOwnerMatchScoreEnemyTeam"))
        .or_else(|| obj.get("partyOwnerMatchScoreEnemyTeam"))
        .and_then(Value::as_u64)
        .map(|v| v as u32);

    let account_level = player_data
        .and_then(|p| p.get("accountLevel"))
        .or_else(|| obj.get("accountLevel"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;

    PresenceFields {
        known_structure: has_nested || has_flat,
        session_state,
        match_map,
        queue_id,
        party_id,
        party_size,
        ally_score,
        enemy_score,
        account_level,
    }
}

pub fn find_self_presence(presences: &[Value], self_puuid: &str) -> Option<PresenceFields> {
    for p in presences {
        let puuid = p.get("puuid").and_then(Value::as_str).unwrap_or("");
        if !puuid.eq_ignore_ascii_case(self_puuid) {
            continue;
        }
        let product = p.get("product").and_then(Value::as_str);
        if product == Some("riot_client") {
            continue;
        }
        if p.get("championId").is_some() || product == Some("league_of_legends") {
            return None;
        }
        let Some(decoded) = p.get("private").and_then(decode_private_presence) else {
            continue;
        };
        return Some(extract_presence_fields(&decoded));
    }
    None
}

/// Group PUUIDs that share a party_id with size > 1 (filtered to >=2 players in match).
pub fn compute_party_groups(
    match_puuids: &[String],
    presences: &[Value],
) -> HashMap<String, usize> {
    let target_set: HashSet<String> = match_puuids.iter().map(|s| s.to_ascii_lowercase()).collect();
    let mut by_party: HashMap<String, Vec<String>> = HashMap::new();

    for p in presences {
        let Some(puuid) = p.get("puuid").and_then(Value::as_str) else { continue };
        let lower = puuid.to_ascii_lowercase();
        if !target_set.contains(&lower) {
            continue;
        }
        let Some(decoded) = p.get("private").and_then(decode_private_presence) else {
            continue;
        };
        if decoded.get("isValid").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let fields = extract_presence_fields(&decoded);
        if fields.party_size > 1 {
            if let Some(pid) = fields.party_id {
                by_party.entry(pid).or_default().push(lower);
            }
        }
    }

    let mut result = HashMap::new();
    let mut group_idx = 0usize;
    let mut party_entries: Vec<(String, Vec<String>)> = by_party
        .into_iter()
        .filter(|(_, members)| members.len() > 1)
        .collect();
    party_entries.sort_by(|a, b| a.0.cmp(&b.0));

    for (_, members) in party_entries {
        for puuid in members {
            result.insert(puuid, group_idx);
        }
        group_idx += 1;
    }
    result
}
