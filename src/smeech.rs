//! 斯米奇解鎖：等級 9 時啟動 9 個以上「非獨特」羈絆（獨特羈絆沒有階段門檻）。
//! 從目前棋盤出發，試著下掉幾隻低費牌，再用 beam search 找出補哪些英雄可以達成。

use crate::board::Board;
use crate::model::Statics;
use std::collections::{HashMap, HashSet};

pub const GOAL: usize = 9;
/// 最多下掉幾隻
const MAX_REMOVE: usize = 3;
const BEAM: usize = 150;
const MAX_RESULTS: usize = 8;

#[derive(Clone, Copy, PartialEq)]
pub struct Params {
    /// 人口（場上最多幾隻）
    pub slots: usize,
    /// 只能下掉這個費用以下的牌（0 = 不下掉）
    pub max_remove_cost: u8,
    /// 是否可以補需要解鎖的英雄
    pub allow_unlockable: bool,
}

impl Default for Params {
    fn default() -> Self {
        Params { slots: 9, max_remove_cost: 3, allow_unlockable: false }
    }
}

#[derive(Clone, Debug)]
pub struct Solution {
    /// 要下掉的棋盤格
    pub remove: Vec<usize>,
    pub add: Vec<String>,
    /// 達成後啟動的非獨特羈絆數
    pub active: usize,
}

/// 這個羈絆算不算數（獨特羈絆沒有階段門檻）
fn counted(st: &Statics, t: &str) -> bool {
    st.entry(t).is_some_and(|e| !e.tiers.is_empty())
}

/// 目前棋盤啟動了幾個非獨特羈絆
pub fn active_count(st: &Statics, board: &Board) -> usize {
    crate::board::count_traits(st, board).iter().filter(|t| t.active > 0 && counted(st, &t.id)).count()
}

struct Ctx {
    /// 羈絆 → 啟動門檻
    first: Vec<u8>,
}

impl Ctx {
    fn active(&self, counts: &[u8]) -> usize {
        counts.iter().zip(&self.first).filter(|(c, f)| *c >= *f).count()
    }
    /// 越接近目標分數越高；未啟動的羈絆依進度給部分分數
    fn score(&self, counts: &[u8], added_cost: u32) -> i64 {
        let mut s = 0i64;
        for (c, f) in counts.iter().zip(&self.first) {
            if c >= f {
                s += 1000;
            } else if *c > 0 {
                s += 600 * *c as i64 / *f as i64;
            }
        }
        s - added_cost as i64 * 5
    }
}

pub fn solve(st: &Statics, board: &Board, pool: &[String], p: &Params) -> Vec<Solution> {
    // 只看算數的羈絆
    let mut tidx: HashMap<String, usize> = HashMap::new();
    let mut first: Vec<u8> = Vec::new();
    let mut index = |t: &str| -> Option<usize> {
        if !counted(st, t) {
            return None;
        }
        if let Some(&i) = tidx.get(t) {
            return Some(i);
        }
        let i = first.len();
        tidx.insert(t.to_string(), i);
        first.push(st.entry(t).map(|e| e.tiers[0]).unwrap_or(1).max(1));
        Some(i)
    };

    // 棋盤上的牌：(格子, id, 費用, 本身羈絆, 徽章羈絆)
    struct Placed {
        cell: usize,
        id: String,
        cost: u8,
        own: Vec<usize>,
        emblem: Vec<usize>,
    }
    let mut placed: Vec<Placed> = Vec::new();
    for (cell, u) in board.cells.iter().enumerate() {
        let Some(u) = u else { continue };
        let own_ids = st.unit_traits(&u.id);
        let own: Vec<usize> = own_ids.iter().filter_map(|t| index(t)).collect();
        let mut emblem: Vec<usize> = Vec::new();
        for it in &u.items {
            if let Some(t) = st.emblem_trait(it) {
                if !own_ids.contains(&t) {
                    if let Some(i) = index(&t) {
                        if !emblem.contains(&i) {
                            emblem.push(i);
                        }
                    }
                }
            }
        }
        placed.push(Placed { cell, id: u.id.clone(), cost: st.cost(&u.id), own, emblem });
    }

    // 可以補的英雄
    let on_board: HashSet<&str> = placed.iter().map(|u| u.id.as_str()).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut cands: Vec<(String, u8, Vec<usize>)> = Vec::new();
    for id in pool {
        let lower = id.to_ascii_lowercase();
        if on_board.contains(id.as_str()) || !seen.insert(lower) || st.cost(id) == 0 {
            continue;
        }
        if !p.allow_unlockable && st.is_unlockable(id) {
            continue;
        }
        let ts: Vec<usize> = st.unit_traits(id).iter().filter_map(|t| index(t)).collect();
        if !ts.is_empty() {
            cands.push((id.clone(), st.cost(id), ts));
        }
    }
    let ctx = Ctx { first };
    let nt = ctx.first.len();

    // 可以下掉的牌（低費優先，最多看 8 隻）
    let mut removable: Vec<usize> = (0..placed.len()).filter(|&i| placed[i].cost <= p.max_remove_cost).collect();
    removable.sort_by_key(|&i| placed[i].cost);
    removable.truncate(8);

    let mut out: Vec<Solution> = Vec::new();
    for r in 0..=MAX_REMOVE.min(removable.len()) {
        for subset in combinations(&removable, r) {
            let kept: Vec<&Placed> = placed.iter().enumerate().filter(|(i, _)| !subset.contains(i)).map(|(_, u)| u).collect();
            if kept.len() > p.slots {
                continue;
            }
            // 同一隻英雄只算一次；徽章每隻都算
            let mut counts = vec![0u8; nt];
            let mut ids: HashSet<&str> = HashSet::new();
            for u in &kept {
                if ids.insert(&u.id) {
                    for &t in &u.own {
                        counts[t] += 1;
                    }
                }
                for &t in &u.emblem {
                    counts[t] += 1;
                }
            }
            let remove: Vec<usize> = subset.iter().map(|&i| placed[i].cell).collect();
            if ctx.active(&counts) >= GOAL {
                out.push(Solution { remove, add: Vec::new(), active: ctx.active(&counts) });
                continue;
            }
            let free = p.slots - kept.len();
            for add in beam(&ctx, &cands, &counts, free) {
                let mut c = counts.clone();
                for &a in &add {
                    for &t in &cands[a].2 {
                        c[t] += 1;
                    }
                }
                out.push(Solution { remove: remove.clone(), add: add.iter().map(|&a| cands[a].0.clone()).collect(), active: ctx.active(&c) });
            }
        }
    }

    // 改動越少越好；再來是下掉的牌越便宜、補的牌越便宜
    let cost_of = |ids: &mut dyn Iterator<Item = u8>| ids.map(|c| c as u32).sum::<u32>();
    let removed_cost = |s: &Solution| cost_of(&mut s.remove.iter().map(|&c| board.cells[c].as_ref().map_or(0, |u| st.cost(&u.id))));
    let added_cost = |s: &Solution| cost_of(&mut s.add.iter().map(|id| st.cost(id)));
    out.sort_by(|a, b| {
        (a.remove.len() + a.add.len())
            .cmp(&(b.remove.len() + b.add.len()))
            .then(removed_cost(a).cmp(&removed_cost(b)))
            .then(added_cost(a).cmp(&added_cost(b)))
            .then(b.active.cmp(&a.active))
    });
    // 去掉重複、以及「多下掉了不必要的牌」的解
    let mut kept: Vec<Solution> = Vec::new();
    for s in out {
        let dominated = kept.iter().any(|k| k.add == s.add && k.remove.iter().all(|c| s.remove.contains(c)));
        if !dominated {
            kept.push(s);
        }
        if kept.len() >= MAX_RESULTS {
            break;
        }
    }
    kept
}

/// 在 free 個空位內補英雄，回傳最少補幾隻就能達成的組合（候選的索引）
fn beam(ctx: &Ctx, cands: &[(String, u8, Vec<usize>)], base: &[u8], free: usize) -> Vec<Vec<usize>> {
    let mut states: Vec<(Vec<usize>, Vec<u8>, u32)> = vec![(Vec::new(), base.to_vec(), 0)];
    for _ in 0..free {
        let mut next: Vec<(Vec<usize>, Vec<u8>, u32)> = Vec::new();
        let mut seen: HashSet<Vec<usize>> = HashSet::new();
        let mut found: Vec<Vec<usize>> = Vec::new();
        for (chosen, counts, cost) in &states {
            for (ci, (_, c_cost, ts)) in cands.iter().enumerate() {
                if chosen.contains(&ci) {
                    continue;
                }
                let mut key = chosen.clone();
                key.push(ci);
                key.sort_unstable();
                if !seen.insert(key.clone()) {
                    continue;
                }
                let mut c = counts.clone();
                for &t in ts {
                    c[t] += 1;
                }
                if ctx.active(&c) >= GOAL {
                    found.push(key);
                } else {
                    next.push((key, c, cost + *c_cost as u32));
                }
            }
        }
        if !found.is_empty() {
            return found;
        }
        next.sort_by_cached_key(|(_, c, cost)| -ctx.score(c, *cost));
        next.truncate(BEAM);
        states = next;
    }
    Vec::new()
}

fn combinations(items: &[usize], k: usize) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    fn go(items: &[usize], k: usize, start: usize, cur: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if cur.len() == k {
            out.push(cur.clone());
            return;
        }
        for i in start..items.len() {
            cur.push(items[i]);
            go(items, k, i + 1, cur, out);
            cur.pop();
        }
    }
    go(items, k, 0, &mut cur, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::BoardUnit;

    #[test]
    fn removes_unique_unit_to_make_room() {
        use crate::model::StaticEntry;
        let mut st = Statics::default();
        for i in 0..9 {
            st.map.insert(format!("DA_T{i}19"), StaticEntry { tiers: vec![1], ..Default::default() });
            st.map.insert(format!("DA_U{i}19"), StaticEntry { cost: 2, traits: vec![format!("DA_T{i}19")], ..Default::default() });
        }
        // 獨特羈絆（沒有門檻）的 1 費牌
        st.map.insert("DA_Solo19_UniqueTrait".into(), StaticEntry::default());
        st.map.insert("DA_X19".into(), StaticEntry { cost: 1, traits: vec!["DA_Solo19_UniqueTrait".into()], ..Default::default() });
        let mut b = Board::default();
        for i in 0..6 {
            b.cells[i] = Some(BoardUnit { id: format!("DA_U{i}19"), star: 1, items: vec![] });
        }
        b.cells[6] = Some(BoardUnit { id: "DA_X19".into(), star: 1, items: vec![] });
        b.cells[7] = Some(BoardUnit { id: "DA_U019".into(), star: 1, items: vec![] }); // 重複的牌
        assert_eq!(active_count(&st, &b), 6);
        let pool: Vec<String> = (0..9).map(|i| format!("DA_U{i}19")).chain(["DA_X19".to_string()]).collect();
        let sols = solve(&st, &b, &pool, &Params { slots: 9, max_remove_cost: 2, allow_unlockable: false });
        let best = &sols[0];
        assert_eq!(best.active, 9);
        assert_eq!(best.add.len(), 3);
        assert_eq!(best.remove.len(), 2); // 下掉獨特羈絆的牌和重複的牌
        // 兩隻重複的 U0 下掉哪一隻都可以
        assert!(best.remove.contains(&6) && (best.remove.contains(&0) || best.remove.contains(&7)));
    }

    /// 用真實資料計時：先開過一次程式讓快取有新版靜態資料
    #[test]
    #[ignore]
    fn real_data_timing() {
        let st: Statics = crate::cache::load("statics.bin").expect("statics");
        let pool: Vec<String> = st.map.keys().filter(|k| crate::data::set_of(k) == Some(19) && st.cost(k) > 0).cloned().collect();
        let mut b = Board::default();
        for (i, id) in ["DA_Bard19", "DA_Galio19", "DA_Swain19", "DA_Alistar19", "DA_Aurora19", "DA_Locke19", "DA_Olaf19", "DA_Varus19"].iter().enumerate() {
            b.cells[i] = Some(BoardUnit { id: id.to_string(), star: 1, items: vec![] });
        }
        println!("now {}", active_count(&st, &b));
        println!("unlockable {}", st.unlockable.len());
        for p in [Params::default(), Params { max_remove_cost: 4, ..Default::default() }, Params { slots: 10, max_remove_cost: 4, allow_unlockable: true }] {
        let t = std::time::Instant::now();
        let sols = solve(&st, &b, &pool, &p);
        println!("{:?} {} sols", t.elapsed(), sols.len());
        for s in &sols {
            let rm: Vec<&str> = s.remove.iter().map(|&c| st.name(&b.cells[c].as_ref().unwrap().id)).collect();
            let add: Vec<String> = s.add.iter().map(|a| format!("{}{}", st.name(a), st.cost(a))).collect();
            println!("-{rm:?} +{add:?} => {}", s.active);
        }
        }
    }
}
