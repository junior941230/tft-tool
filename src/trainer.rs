//! 斯米奇訓練：隨機給 5～6 隻固定的牌，玩家補到 9 隻以內湊出 9 個非獨特羈絆就過關。
//! 每一題都先用解法搜尋確認有解。

use crate::board::{Board, BoardUnit, COLS, ROWS};
use crate::model::Statics;
use crate::smeech::{self, Params};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// 等級 9：場上最多 9 隻
pub const SLOTS: usize = 9;
const TRIES: usize = 400;

pub struct Trainer {
    /// 題目給的牌所在的格子（不能移除）
    pub locked: Vec<usize>,
    pub started: Instant,
    pub finished: Option<Duration>,
    /// 其中一種解法：要補的英雄
    pub answer: Vec<String>,
    /// 已經顯示幾隻提示
    pub hints: usize,
    pub show_answer: bool,
}

/// xorshift64：出題用，不需要密碼學等級的亂數
struct Rng(u64);

impl Rng {
    fn seeded() -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Rng(t | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// 出題用的英雄：商店會出現的（1～5 費、不用解鎖）
pub fn puzzle_pool(st: &Statics, pool: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    pool.iter()
        .filter(|id| {
            let c = st.cost(id);
            (1..=5).contains(&c) && !st.is_unlockable(id) && !st.unit_traits(id).is_empty()
        })
        .filter(|id| seen.insert(id.to_ascii_lowercase()))
        .cloned()
        .collect()
}

/// 出一題：隨機抽 given 隻放上棋盤，確認補到 9 隻以內有解，而且不會太簡單
pub fn new_puzzle(st: &Statics, pool: &[String], given: usize) -> Option<(Board, Trainer)> {
    let cands = puzzle_pool(st, pool);
    if cands.len() < SLOTS + 2 {
        return None;
    }
    let mut rng = Rng::seeded();
    let params = Params { slots: SLOTS, max_remove_cost: 0, allow_unlockable: false };
    for _ in 0..TRIES {
        let mut picked: Vec<usize> = Vec::new();
        while picked.len() < given {
            let k = rng.below(cands.len());
            if !picked.contains(&k) {
                picked.push(k);
            }
        }
        // 放在隨機的格子
        let mut cells: Vec<usize> = Vec::new();
        while cells.len() < given {
            let c = rng.below(ROWS * COLS);
            if !cells.contains(&c) {
                cells.push(c);
            }
        }
        let mut b = Board::default();
        for (&c, &k) in cells.iter().zip(&picked) {
            b.cells[c] = Some(BoardUnit { id: cands[k].clone(), star: 1, items: Vec::new() });
        }
        if smeech::active_count(st, &b) + 2 > smeech::GOAL {
            continue; // 差一兩個就到，太簡單
        }
        let Some(best) = smeech::solve(st, &b, &cands, &params).into_iter().next() else { continue };
        // 至少要補到只剩一格空位，才有挑戰
        if best.add.len() + 1 < SLOTS - given {
            continue;
        }
        let t = Trainer { locked: cells, started: Instant::now(), finished: None, answer: best.add, hints: 0, show_answer: false };
        return Some((b, t));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puzzle_is_solvable() {
        use crate::model::StaticEntry;
        let mut st = Statics::default();
        let mut pool = Vec::new();
        for i in 0..12 {
            st.map.insert(format!("DA_T{i}19"), StaticEntry { tiers: vec![1], ..Default::default() });
            st.map.insert(format!("DA_U{i}19"), StaticEntry { cost: 1 + (i % 5) as u8, traits: vec![format!("DA_T{i}19")], ..Default::default() });
            pool.push(format!("DA_U{i}19"));
        }
        for given in [5, 6] {
            let (b, t) = new_puzzle(&st, &pool, given).expect("puzzle");
            assert_eq!(t.locked.len(), given);
            assert!(t.locked.iter().all(|&c| b.cells[c].is_some()));
            assert_eq!(b.units().count(), given);
            assert!(given + t.answer.len() <= SLOTS);
            let mut b2 = b.clone();
            for a in &t.answer {
                let i = b2.cells.iter().position(|c| c.is_none()).unwrap();
                b2.cells[i] = Some(BoardUnit { id: a.clone(), star: 1, items: vec![] });
            }
            assert!(smeech::active_count(&st, &b2) >= smeech::GOAL);
        }
    }

    /// 用真實資料計時、看出題結果：先開過一次程式讓快取有靜態資料
    #[test]
    #[ignore]
    fn real_data_puzzles() {
        let st: Statics = crate::cache::load("statics.bin").expect("statics");
        let pool: Vec<String> = st.map.keys().filter(|k| crate::data::set_of(k) == Some(19)).cloned().collect();
        for given in [6, 5, 5, 6, 5] {
            let t = std::time::Instant::now();
            let r = new_puzzle(&st, &pool, given);
            let Some((b, tr)) = r else {
                println!("given {given}: no puzzle ({:?})", t.elapsed());
                continue;
            };
            let names: Vec<&str> = b.units().map(|u| st.name(&u.id)).collect();
            let ans: Vec<&str> = tr.answer.iter().map(|a| st.name(a)).collect();
            println!("given {given} ({:?}) now {} {:?} -> +{:?}", t.elapsed(), smeech::active_count(&st, &b), names, ans);
            // 套上解答後要達成
            let mut b2 = b.clone();
            for a in &tr.answer {
                let i = b2.cells.iter().position(|c| c.is_none()).unwrap();
                b2.cells[i] = Some(BoardUnit { id: a.clone(), star: 1, items: vec![] });
            }
            assert!(smeech::active_count(&st, &b2) >= smeech::GOAL);
            assert!(b2.units().count() <= SLOTS);
        }
    }
}
