//! 處理過的緊湊資料結構。UI 執行緒只碰這些，不碰 JSON。

use serde::{Deserialize, Serialize};

/// 篩選條件：模式、牌位、版本。
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Filter {
    pub game_type: u16,
    pub rank_group: u8,
    pub patch: u32,
}

impl Default for Filter {
    fn default() -> Self {
        Self { game_type: 1100, rank_group: 1, patch: crate::net::KNOWN_PATCHES[0] }
    }
}

pub const GAME_TYPES: [(u16, &str); 2] = [(1100, "積分"), (1160, "雙人作戰")];
pub const RANK_GROUPS: [(u8, &str); 5] =
    [(4, "宗師以上"), (0, "大師以上"), (1, "鑽石以上"), (2, "翡翠以上"), (3, "白金以上")];

pub fn patch_label(p: u32) -> String {
    let major = p / 1000;
    let minor = (p % 1000) / 10;
    let sub = p % 10;
    if sub == 0 { format!("{major}.{minor}") } else { format!("{major}.{minor}.{sub}") }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UnitRow {
    pub id: String,
    pub count: u32,
    pub place: f32,
    pub top4: f32,
    pub won: f32,
    pub top_items: Vec<String>,
    pub star_count: u32,
    pub star_place: f32,
    pub star_top4: f32,
    pub star_won: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ItemRow {
    pub id: String,
    pub count: u32,
    pub place: f32,
    pub top4: f32,
    pub won: f32,
    /// (英雄 id, 名次差)；越負代表給這隻英雄越好
    pub top_users: Vec<(String, f32)>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TraitRow {
    pub id: String,
    /// 1 起算的階段索引（對應 CDragon effects[tier-1]）
    pub tier: u8,
    pub count: u32,
    pub place: f32,
    pub top4: f32,
    pub won: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct StatsData {
    pub total_entries: u64,
    pub last_updated: u64,
    pub units: Vec<UnitRow>,
    pub items: Vec<ItemRow>,
    pub traits: Vec<TraitRow>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CompRow {
    pub count: u32,
    pub place: f32,
    /// 百分比
    pub top4: f32,
    /// 百分比
    pub win: f32,
    pub lp_delta: f32,
    pub carries: Vec<String>,
    /// (羈絆 id, 階段)，依出現率排序
    pub traits: Vec<(String, u8)>,
    pub detail: CompDetail,
}

/// 點進陣容後顯示的詳細資料。
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct CompDetail {
    /// 出場率：平均每場對局（8 人）有幾位玩家使用
    pub play_rate: f32,
    /// 核心英雄（和 tactics.tools 相同：最常見的 5 種站位都有的英雄）：(id, 出現率)
    pub core: Vec<(String, f32)>,
    /// 彈性英雄（代表站位扣掉核心）：(id, 出現率)
    pub flex: Vec<(String, f32)>,
    /// 升星分數：(id, 3 星對 2 星, 2 星對 1 星)，畫面上依費用判斷要不要標星
    pub star_scores: Vec<(String, Option<f32>, Option<f32>)>,
    /// 每隻英雄最好的裝備：(英雄, [裝備])
    pub unit_items: Vec<(String, Vec<String>)>,
    /// 裝備排行（名次差越負越好）：(裝備, [適合的英雄], 名次差)
    pub item_tiers: Vec<(String, Vec<String>, f32)>,
    /// 主力英雄權重
    pub carries: Vec<(String, f32)>,
    /// 等級分布：(標籤, 佔比 0~1, 平均名次)
    pub levels: Vec<(String, f32, f32)>,
    /// 1~8 名的佔比 0~1
    pub placements: Vec<f32>,
    /// 勝利條件：(英雄, 星級, 出現率 0~1, 平均名次)
    pub win_cons: Vec<(String, u8, f32, f32)>,
    /// 羈絆：(id, 階段, 出現率 0~1, 平均名次)
    pub traits: Vec<(String, u8, f32, f32)>,
    pub variants: Vec<Variant>,
    pub lvl9: Vec<Variant>,
    /// (伺服器, 玩家名稱)
    pub top_players: Vec<(String, String)>,
    /// 遊戲內陣容規劃器可匯入的代碼
    pub code: String,
    /// 標籤用：7/8/9 級的 (場數, 名次總和)
    pub lv789: [(f32, f32); 3],
    /// 三星英雄出現次數：(英雄, 次數)，多的在前
    pub three_stars: Vec<(String, f32)>,
    /// 特性標籤（TAG_*）
    pub tags: Vec<u8>,
}

pub const TAG_CONSISTENT: u8 = 0;
pub const TAG_HIGH_WIN: u8 = 1;
pub const TAG_EMBLEMS: u8 = 3;
pub const TAG_ITEMS: u8 = 4;

/// 打法標籤（tactics.tools 的 Level 5/6/7 Reroll、Fast Level 8、Fast Level 8+）
pub fn style_label(s: u8) -> &'static str {
    match s {
        0 => "5 級賭",
        1 => "6 級賭",
        2 => "7 級賭",
        3 => "速 8",
        _ => "速 8 衝 9",
    }
}

pub fn tag_label(t: u8) -> &'static str {
    match t {
        TAG_CONSISTENT => "穩定前四",
        TAG_HIGH_WIN => "吃雞率高",
        TAG_EMBLEMS => "吃轉職",
        TAG_ITEMS => "吃裝備",
        _ => "吃海克斯",
    }
}

impl CompDetail {
    /// 打法，和 tactics.tools 網頁相同的算法：0 5 級賭、1 6 級賭、2 7 級賭、3 速 8、4 速 8 衝 9。
    /// 1、2、3 費三星的出現量（相對於 7~9 級的場數）夠多就是賭陣；
    /// 否則看 9 級比 8 級好多少，決定是速 8 還是速 8 衝 9。
    pub fn play_style(&self, st: &Statics) -> Option<u8> {
        let [(n7, s7), (n8, s8), (n9, s9)] = self.lv789;
        let j = n7 + n8 + n9;
        if j <= 0.0 {
            return None;
        }
        let mut by_cost = [0.0f32; 4];
        for (u, n) in &self.three_stars {
            let c = st.cost(u) as usize;
            if (1..=3).contains(&c) {
                by_cost[c] += n;
            }
        }
        let (q, w, g) = (by_cost[1] / j, by_cost[2] / j, by_cost[3] / j * 2.0);
        let p = (s7 + s8 + s9) / j;
        let r = (s8 / n8 - p) / (1.0 - n8 / j);
        let z = (s9 / n9 - p) / (1.0 - n9 / j);
        Some(if w >= 0.75 || q >= 1.0 {
            if w > q { 1 } else { 0 }
        } else if g >= 1.0 {
            2
        } else if z - r < -5.0 {
            4
        } else {
            3
        })
    }

    /// 畫面上的標籤：打法 + 特性，最多 3 個（和網頁相同）
    pub fn labels(&self, st: &Statics) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = self.play_style(st).map(style_label).into_iter().collect();
        v.extend(self.tags.iter().map(|&t| tag_label(t)));
        v.truncate(3);
        v
    }

    /// 卡片上要標的星級（和 tactics.tools 相同）：Some((星級, 是否金色＝優先追)）
    pub fn star_of(&self, id: &str, cost: u8) -> Option<(u8, bool)> {
        let (_, s32, s21) = self.star_scores.iter().find(|s| s.0 == id)?;
        let u = if cost != 5 { (*s32)? } else { (*s21)? };
        let (prio, other) = match cost {
            4 => (11.5, 11.25),
            1..=3 => (0.25, 0.15),
            _ => (10.5, 0.93),
        };
        let level = if cost == 5 { 2 } else { 3 };
        if u > prio {
            Some((level, true))
        } else if u > other {
            Some((level, false))
        } else {
            None
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Variant {
    pub units: Vec<String>,
    pub spat: Vec<String>,
    pub count: u32,
    pub place: f32,
    pub top4: f32,
    pub win: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct CompsData {
    pub total: u32,
    pub comps: Vec<CompRow>,
}

/// 英雄／裝備／羈絆的中文名稱與圖示。
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct StaticEntry {
    pub name: String,
    pub cost: u8,
    pub icon: String,
    /// 羈絆各階段所需人數；非羈絆為空
    pub tiers: Vec<u8>,
    /// 英雄的羈絆（中文名稱）
    pub traits: Vec<String>,
    /// 裝備的合成材料（id）
    pub parts: Vec<String>,
    /// 英文名稱（搜尋用）
    pub en: String,
    /// 遊戲內陣容規劃器用的英雄代碼（3 碼十六進位，來自 tactics.tools）
    pub code: String,
}

/// 裝備類別（從 id 判斷）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemCat {
    Normal,
    Radiant,
    Artifact,
    Emblem,
}

pub const ITEM_CATS: [(ItemCat, &str); 4] =
    [(ItemCat::Normal, "一般"), (ItemCat::Radiant, "聖光"), (ItemCat::Artifact, "神化"), (ItemCat::Emblem, "徽章")];

pub fn item_cat(id: &str) -> ItemCat {
    if id.contains("Radiant") {
        ItemCat::Radiant
    } else if id.contains("Artifact") {
        ItemCat::Artifact
    } else if id.contains("Emblem") {
        ItemCat::Emblem
    } else {
        ItemCat::Normal
    }
}

// ---------- 英雄／裝備詳細資料 ----------

/// 基本表現數據
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default)]
pub struct Perf {
    pub count: u32,
    pub place: f32,
    pub top4: f32,
    pub won: f32,
}

/// 搭配對象（英雄／羈絆／裝備）與名次差（越負越好）
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Rel {
    pub id: String,
    /// 羈絆階段；其他為 0
    pub tier: u8,
    pub perf: Perf,
    pub delta: f32,
}

/// 出裝組合
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Build {
    pub items: Vec<String>,
    pub perf: Perf,
    pub delta: f32,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug)]
pub struct EntityKey {
    pub is_item: bool,
    pub filter: Filter,
    pub id: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct EntityDetail {
    pub base: Perf,
    /// 平均每場對局出現幾次
    pub rate: f32,
    /// 1~8 名佔比
    pub placements: Vec<f32>,
    /// 星級 → 表現
    pub stars: Vec<(u8, Perf)>,
    /// 裝備數量 → 表現
    pub item_counts: Vec<(u8, Perf)>,
    pub builds1: Vec<Build>,
    pub builds2: Vec<Build>,
    pub builds3: Vec<Build>,
    pub units: Vec<Rel>,
    pub traits: Vec<Rel>,
    pub items: Vec<Rel>,
    pub regions: Vec<(String, Perf)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Statics {
    pub fetched_at: u64,
    pub map: std::collections::HashMap<String, StaticEntry>,
    /// 需要達成條件才會出現的英雄（id 小寫）
    pub unlockable: std::collections::HashSet<String>,
}

impl Statics {
    pub fn name<'a>(&'a self, id: &'a str) -> &'a str {
        match self.map.get(id) {
            Some(e) if !e.name.is_empty() => &e.name,
            _ => pretty_id(id),
        }
    }
    pub fn icon(&self, id: &str) -> Option<&str> {
        self.map.get(id).map(|e| e.icon.as_str()).filter(|s| !s.is_empty())
    }
    pub fn cost(&self, id: &str) -> u8 {
        self.map.get(id).map(|e| e.cost).unwrap_or(0)
    }
    /// 英文名稱；沒有時用 id 去掉前綴
    pub fn en<'a>(&'a self, id: &'a str) -> &'a str {
        match self.map.get(id) {
            Some(e) if !e.en.is_empty() => &e.en,
            _ => pretty_id(id),
        }
    }
    /// 遊戲內陣容規劃器的代碼，格式和 tactics.tools 相同：
    /// "02" + 每隻英雄 3 碼（最多 10 隻，依費用排序）+ 空位補 "000" + "TFTSet<賽季>"。
    /// 有英雄沒有代碼時回傳 None。
    pub fn team_code(&self, units: &[&str]) -> Option<String> {
        let mut units: Vec<&str> = units.iter().copied().take(10).collect();
        if units.is_empty() {
            return None;
        }
        units.sort_by_key(|u| self.cost(u)); // 穩定排序，同費用維持原順序
        let mut out = String::from("02");
        for u in &units {
            let c = &self.entry(u)?.code;
            if c.len() != 3 {
                return None;
            }
            out.push_str(&c.to_ascii_lowercase());
        }
        out.push_str(&"000".repeat(10 - units.len()));
        let set = units.iter().find_map(|u| crate::data::set_of(u))?;
        out.push_str(&format!("TFTSet{set}"));
        Some(out)
    }

    pub fn entry(&self, id: &str) -> Option<&StaticEntry> {
        self.map.get(id)
    }

    pub fn is_unlockable(&self, id: &str) -> bool {
        self.unlockable.contains(&id.to_ascii_lowercase())
    }

    /// 英雄的羈絆 id。Community Dragon 存的是中文名稱，新賽季（tactics.tools）存的是 id，這裡統一成 id。
    pub fn unit_traits(&self, unit: &str) -> Vec<String> {
        let Some(e) = self.map.get(unit) else { return Vec::new() };
        let set = crate::data::set_of(unit);
        e.traits
            .iter()
            .filter_map(|t| {
                if self.map.contains_key(t) {
                    return Some(t.clone());
                }
                // 用中文名稱找同賽季的羈絆
                let mut found: Option<&String> = None;
                for (k, v) in &self.map {
                    if v.name == *t && !v.tiers.is_empty() && v.cost == 0 && !k.contains("Emblem") {
                        if crate::data::set_of(k) == set {
                            return Some(k.clone());
                        }
                        found.get_or_insert(k);
                    }
                }
                found.cloned()
            })
            .collect()
    }

    /// 徽章（轉職）給的羈絆 id：先用英文名稱「XXX Emblem」對羈絆英文名稱，
    /// 再用 id 去掉 Emblem／Item 後比對（`DA_Oceansong19_Emblem` → `DA_OceanSong19`）。
    pub fn emblem_trait(&self, item: &str) -> Option<String> {
        if item_cat(item) != ItemCat::Emblem {
            return None;
        }
        // 新賽季的裝備和羈絆都可能有 tiers（從說明解析），用 id 排除徽章本身
        let is_trait = |k: &str, e: &StaticEntry| !e.tiers.is_empty() && e.cost == 0 && e.parts.is_empty() && !k.contains("Emblem");
        let set = crate::data::set_of(item);
        let same_set = |k: &str| set.is_none() || crate::data::set_of(k) == set;
        let en = self.map.get(item).map(|e| e.en.as_str()).unwrap_or("");
        if let Some(name) = en.strip_suffix(" Emblem") {
            let hit = self.map.iter().find(|(k, e)| is_trait(k, e) && same_set(k) && e.en.eq_ignore_ascii_case(name));
            if let Some((k, _)) = hit {
                return Some(k.clone());
            }
        }
        let norm = |s: &str| s.to_ascii_lowercase().replace("emblem", "").replace("item", "").replace('_', "");
        let want = norm(item);
        self.map.iter().find(|(k, e)| is_trait(k, e) && norm(k) == want).map(|(k, _)| k.clone())
    }
    /// 羈絆階段 → 人數（找不到時回傳 None）
    pub fn trait_units(&self, id: &str, tier: u8) -> Option<u8> {
        let e = self.map.get(id)?;
        e.tiers.get((tier as usize).checked_sub(1)?).copied().filter(|&n| n > 0)
    }
}

/// 沒有中文名稱時，把 `DA_18_Teemo` 簡化成 `Teemo`。
pub fn pretty_id(id: &str) -> &str {
    id.rsplit('_').next().unwrap_or(id)
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod team_code_tests {
    use super::*;

    fn st(units: &[(&str, u8, &str)]) -> Statics {
        let mut s = Statics::default();
        for (id, cost, code) in units {
            s.map.insert(id.to_string(), StaticEntry { cost: *cost, code: code.to_string(), ..Default::default() });
        }
        s
    }

    #[test]
    fn encodes_like_tactics_tools() {
        let s = st(&[("DA_Gnar19", 1, "402"), ("DA_Olaf19", 1, "447"), ("DA_Vayne19", 2, "437"), ("DA_Zac19", 4, "442")]);
        // 依費用排序、補 000 到 10 格
        assert_eq!(
            s.team_code(&["DA_Zac19", "DA_Vayne19", "DA_Gnar19", "DA_Olaf19"]).unwrap(),
            format!("02402447437442{}TFTSet19", "000".repeat(6))
        );
        // 有英雄沒有代碼 → None（改用 API 的代碼）
        assert!(s.team_code(&["DA_Gnar19", "DA_Unknown19"]).is_none());
        assert!(s.team_code(&[]).is_none());
    }
}



