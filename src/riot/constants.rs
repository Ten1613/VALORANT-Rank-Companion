pub struct RankMeta {
    pub name: &'static str,
    pub short_name: &'static str,
    pub color: &'static str,
}

pub const RANK_TABLE: [RankMeta; 28] = [
    RankMeta { name: "Unranked", short_name: "UnR", color: "#64748B" },
    RankMeta { name: "Unranked", short_name: "UnR", color: "#64748B" },
    RankMeta { name: "Unranked", short_name: "UnR", color: "#64748B" },
    RankMeta { name: "Iron 1", short_name: "Iron 1", color: "#7B7872" },
    RankMeta { name: "Iron 2", short_name: "Iron 2", color: "#7B7872" },
    RankMeta { name: "Iron 3", short_name: "Iron 3", color: "#7B7872" },
    RankMeta { name: "Bronze 1", short_name: "Bron 1", color: "#BB8F5A" },
    RankMeta { name: "Bronze 2", short_name: "Bron 2", color: "#BB8F5A" },
    RankMeta { name: "Bronze 3", short_name: "Bron 3", color: "#BB8F5A" },
    RankMeta { name: "Silver 1", short_name: "Silv 1", color: "#AEB2B2" },
    RankMeta { name: "Silver 2", short_name: "Silv 2", color: "#AEB2B2" },
    RankMeta { name: "Silver 3", short_name: "Silv 3", color: "#AEB2B2" },
    RankMeta { name: "Gold 1", short_name: "Gold 1", color: "#E2C644" },
    RankMeta { name: "Gold 2", short_name: "Gold 2", color: "#E2C644" },
    RankMeta { name: "Gold 3", short_name: "Gold 3", color: "#E2C644" },
    RankMeta { name: "Platinum 1", short_name: "Plat 1", color: "#22C1D6" },
    RankMeta { name: "Platinum 2", short_name: "Plat 2", color: "#22C1D6" },
    RankMeta { name: "Platinum 3", short_name: "Plat 3", color: "#22C1D6" },
    RankMeta { name: "Diamond 1", short_name: "Dia 1", color: "#D864C7" },
    RankMeta { name: "Diamond 2", short_name: "Dia 2", color: "#D864C7" },
    RankMeta { name: "Diamond 3", short_name: "Dia 3", color: "#D864C7" },
    RankMeta { name: "Ascendant 1", short_name: "Asc 1", color: "#27B872" },
    RankMeta { name: "Ascendant 2", short_name: "Asc 2", color: "#27B872" },
    RankMeta { name: "Ascendant 3", short_name: "Asc 3", color: "#27B872" },
    RankMeta { name: "Immortal 1", short_name: "Imm 1", color: "#E84D5B" },
    RankMeta { name: "Immortal 2", short_name: "Imm 2", color: "#E84D5B" },
    RankMeta { name: "Immortal 3", short_name: "Imm 3", color: "#E84D5B" },
    RankMeta { name: "Radiant", short_name: "Rad", color: "#FFF8B8" },
];

pub fn rank_meta(tier: u32) -> &'static RankMeta {
    RANK_TABLE.get(tier as usize).unwrap_or(&RANK_TABLE[0])
}

pub const BEFORE_ASCENDANT_SEASONS: [&str; 17] = [
    "0df5adb9-4dcb-6899-1306-3e9860661dd3",
    "3f61c772-4560-cd3f-5d3f-a7ab5abda6b3",
    "0530b9c4-4980-f2ee-df5d-09864cd00542",
    "46ea6166-4573-1128-9cea-60a15640059b",
    "fcf2c8f4-4324-e50b-2e23-718e4a3ab046",
    "97b6e739-44cc-ffa7-49ad-398ba502ceb0",
    "ab57ef51-4e59-da91-cc8d-51a5a2b9b8ff",
    "52e9749a-429b-7060-99fe-4595426a0cf7",
    "71c81c67-4fae-ceb1-844c-aab2bb8710fa",
    "2a27e5d2-4d30-c9e2-b15a-93b8909a442c",
    "4cb622e1-4244-6da3-7276-8daaf1c01be2",
    "a16955a5-4ad0-f761-5e9e-389df1c892fb",
    "97b39124-46ce-8b55-8fd1-7cbf7ffe173f",
    "573f53ac-41a5-3a7d-d9ce-d6a6298e5704",
    "d929bc38-4ab6-7da4-94f0-ee84f8ac141e",
    "3e47230a-463c-a301-eb7d-67bb60357d4f",
    "808202d6-4f2b-a8ff-1feb-b3a0590ad79f",
];

pub fn is_before_ascendant_season(season_id: &str) -> bool {
    BEFORE_ASCENDANT_SEASONS
        .iter()
        .any(|id| id.eq_ignore_ascii_case(season_id))
}

pub const SOCKET_SKIN: &str = "bcef87d6-209b-46c6-8b19-fbe40bd95abc";
pub const SOCKET_SKIN_CHROMA: &str = "3ad1b2b2-acdb-4524-852f-954a76ddae0a";
pub const SOCKET_SKIN_BUDDY: &str = "77258665-71d1-4623-bc72-44db9bd5b3b3";
pub const SPRAY_TYPE_ID: &str = "d5f120f8-ff8c-4aac-92ea-f2b5acbe9475";

pub fn content_tier_style(uuid: Option<&str>) -> (&'static str, &'static str) {
    match uuid.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("0cebb8be-46d7-c12a-d306-e9907bfc5a25") => ("Deluxe", "#009587"),
        Some("e046854e-406c-37f4-6607-19a9ba8426fc") => ("Exclusive", "#F1B82D"),
        Some("60bca009-4182-7998-dee7-b8a2558dc369") => ("Premium", "#D1548D"),
        Some("12683d76-48d7-84a3-4e09-6985794f0445") => ("Select", "#5A9FE2"),
        Some("411e4a55-4e59-7757-41f0-86a53f101bb5") => ("Ultra", "#EFEB65"),
        _ => ("Standard", "#7B8A9E"),
    }
}

pub const PARTY_COLORS: [&str; 7] = [
    "#E34343", "#D843E3", "#4346E3", "#43E3D0", "#5EE343", "#E2ED39", "#D452CF",
];

pub const WEAPONS: [&str; 19] = [
    "Vandal",
    "Phantom",
    "Operator",
    "Sheriff",
    "Ghost",
    "Classic",
    "Spectre",
    "Marshal",
    "Outlaw",
    "Guardian",
    "Bulldog",
    "Stinger",
    "Shorty",
    "Frenzy",
    "Bucky",
    "Judge",
    "Ares",
    "Odin",
    "Melee",
];

pub fn gamemode_name(queue_id: Option<&str>) -> &'static str {
    match queue_id.unwrap_or("").to_ascii_lowercase().as_str() {
        "newmap" => "New Map",
        "competitive" => "Competitive",
        "unrated" => "Unrated",
        "swiftplay" => "Swiftplay",
        "spikerush" => "Spike Rush",
        "deathmatch" => "Deathmatch",
        "ggteam" => "Escalation",
        "onefa" => "Replication",
        "hurm" => "Team Deathmatch",
        "snowball" => "Snowball Fight",
        "valaram" => "All Random One Site",
        "custom" | "" => "Custom",
        _ => "Match",
    }
}

pub fn agent_color_hex(agent_name: &str) -> &'static str {
    match agent_name.to_ascii_lowercase().as_str() {
        "astra" => "#712AE8",
        "breach" => "#C76B3B",
        "brimstone" => "#D1691F",
        "cypher" => "#E6D9C5",
        "chamber" => "#B89A46",
        "deadlock" => "#6677B0",
        "fade" => "#7A8291",
        "jett" => "#9ADEFF",
        "kay/o" => "#85929C",
        "killjoy" => "#FFD91F",
        "omen" => "#5B6BBF",
        "phoenix" => "#FE8266",
        "raze" => "#FFA400",
        "reyna" => "#B565B5",
        "sage" => "#26C8AF",
        "skye" => "#C0E69E",
        "sova" => "#3BA0E5",
        "neon" => "#00CFFF",
        "viper" => "#38C659",
        "yoru" => "#3F67E8",
        "harbor" => "#00A3A3",
        "gekko" => "#A8E65E",
        "vyse" => "#7C86B2",
        "iso" => "#6A5CE0",
        "clove" => "#F28FD0",
        "tejo" => "#FFB761",
        "veto" => "#4B76A8",
        "waylay" => "#82C3EB",
        "miks" => "#FACB73",
        _ => "#8A97AB",
    }
}

/// Parse a Riot GamePodID (e.g. `aresriot.aws-ape1-prod.ap-gp-hongkong-1`) into a readable server name.
pub fn format_server_name(game_pod_id: &str) -> String {
    let trimmed = game_pod_id.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let raw_city = trimmed
        .split("-gp-")
        .nth(1)
        .unwrap_or_else(|| trimmed.rsplit('.').next().unwrap_or(trimmed));

    let city_key = raw_city
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '-')
        .to_ascii_lowercase();

    match city_key.as_str() {
        "hongkong" => "HongKong".to_string(),
        "tokyo" => "Tokyo".to_string(),
        "singapore" => "Singapore".to_string(),
        "sydney" => "Sydney".to_string(),
        "seoul" => "Seoul".to_string(),
        "mumbai" => "Mumbai".to_string(),
        "frankfurt" => "Frankfurt".to_string(),
        "paris" => "Paris".to_string(),
        "stockholm" => "Stockholm".to_string(),
        "london" => "London".to_string(),
        "warsaw" => "Warsaw".to_string(),
        "madrid" => "Madrid".to_string(),
        "bahrain" => "Bahrain".to_string(),
        "oregon" => "Oregon".to_string(),
        "california" => "N. California".to_string(),
        "virginia" => "N. Virginia".to_string(),
        "illinois" => "Illinois".to_string(),
        "texas" => "Texas".to_string(),
        "atlanta" => "Atlanta".to_string(),
        "miami" => "Miami".to_string(),
        "saopaulo" => "Sao Paulo".to_string(),
        "santiago" => "Santiago".to_string(),
        "mexico" => "Mexico City".to_string(),
        "bogota" => "Bogota".to_string(),
        "" => trimmed.to_string(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => trimmed.to_string(),
            }
        }
    }
}

pub fn weapon_category_label(category: &str, weapon_name: &str) -> &'static str {
    let lower_cat = category.to_ascii_lowercase();
    let lower_name = weapon_name.to_ascii_lowercase();
    if lower_cat.contains("melee") || lower_name == "melee" {
        "近戰"
    } else if lower_cat.contains("rifle") {
        "步槍"
    } else if lower_cat.contains("sniper") {
        "狙擊"
    } else if lower_cat.contains("sidearm") {
        "手槍"
    } else if lower_cat.contains("smg") || lower_cat.contains("shotgun") {
        "衝鋒/霰彈"
    } else if lower_cat.contains("heavy") {
        "重武"
    } else {
        "其他"
    }
}
