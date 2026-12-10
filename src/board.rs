//! 棋盤：擺放英雄、配裝備（含徽章／轉職），左邊即時統計羈絆。

use crate::app::{App, IconStore};
use crate::model::*;
use crate::smeech::{Params, Solution};
use crate::trainer::{Trainer, SLOTS};
use crate::ui::{cost_color, paint_icon, tier_color};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, RichText, Sense, Shape, Stroke, Ui};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const ROWS: usize = 4;
pub const COLS: usize = 7;
pub const MAX_ITEMS: usize = 3;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct BoardUnit {
    pub id: String,
    pub star: u8,
    pub items: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Board {
    /// ROWS × COLS 格，由上到下、由左到右
    pub cells: Vec<Option<BoardUnit>>,
}

impl Default for Board {
    fn default() -> Self {
        Board { cells: vec![None; ROWS * COLS] }
    }
}

impl Board {
    pub fn units(&self) -> impl Iterator<Item = &BoardUnit> {
        self.cells.iter().flatten()
    }
    fn place(&mut self, i: usize, id: &str) {
        self.cells[i] = Some(BoardUnit { id: id.to_string(), star: 1, items: Vec::new() });
    }
    fn first_empty(&self) -> Option<usize> {
        self.cells.iter().position(|c| c.is_none())
    }
    /// 加一件裝備；已滿 3 件、或徽章給的羈絆英雄本來就有時不加
    fn add_item(&mut self, st: &Statics, i: usize, item: &str) {
        let Some(u) = self.cells.get_mut(i).and_then(|c| c.as_mut()) else { return };
        if u.items.len() >= MAX_ITEMS {
            return;
        }
        if let Some(t) = st.emblem_trait(item) {
            if st.unit_traits(&u.id).contains(&t) {
                return;
            }
        }
        u.items.push(item.to_string());
    }
}

/// 存起來的隊伍（teams.bin）
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SavedTeam {
    pub name: String,
    pub board: Board,
}

/// 棋盤分頁自己的介面狀態
#[derive(Default)]
pub struct BoardUi {
    pub teams: Vec<SavedTeam>,
    team_name: String,
    /// 按過一次刪除、等待確認的隊伍
    team_del: Option<usize>,
    pub sel: Option<usize>,
    pub item_cat: Option<ItemCat>,
    pub item_search: String,
    pub smeech: Params,
    /// 背景計算中：(計算時的棋盤, 執行緒)
    smeech_job: Option<(Board, std::thread::JoinHandle<Vec<Solution>>)>,
    /// 計算結果：(計算時的棋盤, 解法)
    smeech_result: Option<(Board, Vec<Solution>)>,
    /// 斯米奇訓練中：進入訓練前的棋盤（結束時還原）
    saved_board: Option<Board>,
    trainer: Option<Trainer>,
    trainer_job: Option<std::thread::JoinHandle<Option<(Board, Trainer)>>>,
    /// 困難：只給 5 隻（簡單給 6 隻）
    trainer_hard: bool,
    trainer_cleared: u32,
    trainer_failed: bool,
}

impl BoardUi {
    pub fn new() -> Self {
        BoardUi { teams: crate::cache::load("teams.bin").unwrap_or_default(), ..Default::default() }
    }
    fn training(&self) -> bool {
        self.saved_board.is_some()
    }
    /// 訓練題目給的牌不能動
    fn locked(&self, i: usize) -> bool {
        self.trainer.as_ref().is_some_and(|t| t.locked.contains(&i))
    }
    fn start_puzzle(&mut self, ctx: &egui::Context, st: &Statics, pool: &[String]) {
        let (st, pool, ctx) = (st.clone(), pool.to_vec(), ctx.clone());
        let given = if self.trainer_hard { 5 } else { 6 };
        self.trainer_failed = false;
        self.trainer_job = Some(std::thread::spawn(move || {
            let r = crate::trainer::new_puzzle(&st, &pool, given);
            ctx.request_repaint();
            r
        }));
    }
}

/// 拖曳中的東西
#[derive(Clone)]
enum Drag {
    Pool(String),
    Cell(usize),
    Item(String),
}

// ---------- 羈絆統計 ----------

pub struct TraitCount {
    pub id: String,
    pub count: u8,
    pub tiers: Vec<u8>,
    /// 已達到幾個階段
    pub active: usize,
}

impl TraitCount {
    /// 顏色等級：0 未啟動、1 銅、2 銀、3 金、4 彩
    pub fn style(&self) -> u8 {
        let n = self.tiers.len();
        if self.active == 0 {
            0
        } else if n == 1 {
            3
        } else if self.active == n && n >= 4 {
            4
        } else {
            ((self.active as f32 / n as f32 * 3.0).ceil() as u8).clamp(1, 3)
        }
    }
}

/// 英雄身上所有羈絆：本身的 + 徽章給的（徽章給的羈絆另外回傳）
fn traits_of(st: &Statics, u: &BoardUnit) -> (Vec<String>, Vec<String>) {
    let own = st.unit_traits(&u.id);
    let mut given: Vec<String> = Vec::new();
    for it in &u.items {
        if let Some(t) = st.emblem_trait(it) {
            if !own.contains(&t) && !given.contains(&t) {
                given.push(t);
            }
        }
    }
    (own, given)
}

/// 同一隻英雄放兩隻只算一次（和遊戲相同）；徽章給的羈絆每隻都算。
pub fn count_traits(st: &Statics, b: &Board) -> Vec<TraitCount> {
    let mut innate: HashMap<String, HashSet<&str>> = HashMap::new();
    let mut extra: HashMap<String, u8> = HashMap::new();
    for u in b.units() {
        let (own, given) = traits_of(st, u);
        for t in own {
            innate.entry(t).or_default().insert(&u.id);
        }
        for t in given {
            *extra.entry(t).or_default() += 1;
        }
    }
    let mut ids: HashSet<String> = innate.keys().cloned().collect();
    ids.extend(extra.keys().cloned());
    let mut out: Vec<TraitCount> = ids
        .into_iter()
        .map(|id| {
            let count = innate.get(&id).map_or(0, |s| s.len() as u8) + extra.get(&id).copied().unwrap_or(0);
            let mut tiers = st.entry(&id).map(|e| e.tiers.clone()).unwrap_or_default();
            if tiers.is_empty() {
                tiers = vec![1]; // 獨特羈絆
            }
            let active = tiers.iter().filter(|&&n| count >= n).count();
            TraitCount { id, count, tiers, active }
        })
        .collect();
    out.sort_by(|a, b| {
        b.style()
            .cmp(&a.style())
            .then(b.count.cmp(&a.count))
            .then_with(|| st.name(&a.id).cmp(st.name(&b.id)))
    });
    out
}

// ---------- 畫面 ----------

pub fn board_tab(app: &mut App, ui: &mut Ui) {
    let before = app.board.clone();
    let ctx = ui.ctx().clone();
    let st = &app.statics;
    let icons = &mut app.icons;
    let board = &mut app.board;
    let bs = &mut app.board_ui;

    // 英雄池：這個版本的統計資料裡有的英雄
    let tab = app.tab as usize;
    let mut all: Vec<String> = match app.stats.get(&app.filter) {
        Some(d) => d.units.iter().map(|u| u.id.clone()).collect(),
        None => {
            let set = crate::data::latest_set(st);
            st.map.iter().filter(|(k, e)| e.cost > 0 && crate::data::set_of(k) == set).map(|(k, _)| k.clone()).collect()
        }
    };
    all.retain(|id| st.cost(id) > 0);
    all.sort_by(|a, b| st.cost(a).cmp(&st.cost(b)).then_with(|| st.name(a).cmp(st.name(b))));
    let mut costs: Vec<u8> = all.iter().map(|id| st.cost(id)).collect();
    costs.dedup();

    // 裝備：依使用次數排序，去掉散件
    let mut items: Vec<(String, u32)> = app
        .stats
        .get(&app.filter)
        .map(|d| d.items.iter().filter(|i| !i.id.contains("Component")).map(|i| (i.id.clone(), i.count)).collect())
        .unwrap_or_default();
    items.retain(|(id, _)| bs.item_cat.is_none_or(|c| item_cat(id) == c) && crate::search::matches_id(bs.item_search.trim(), st, id));
    items.sort_by(|a, b| b.1.cmp(&a.1));
    let items: Vec<String> = items.into_iter().map(|(id, _)| id).collect();

    // 訓練中：英雄池只放商店會出現的英雄，而且不重複放場上已經有的
    let training = bs.training();
    let on_board: HashSet<String> = board.units().map(|u| u.id.clone()).collect();
    let eligible: Vec<String> = if training { crate::trainer::puzzle_pool(st, &all) } else { all.clone() };
    let view: Vec<String> = if training { eligible.iter().filter(|u| !on_board.contains(*u)).cloned().collect() } else { all.clone() };
    let emblems: Vec<String> = if training {
        Vec::new()
    } else {
        app.stats.get(&app.filter).map(|d| d.items.iter().filter(|i| item_cat(&i.id) == ItemCat::Emblem).map(|i| i.id.clone()).collect()).unwrap_or_default()
    };
    let tip = TipCtx { pool: eligible, on_board, emblems };

    let traits = count_traits(st, board);
    let mut hovered_trait: Option<String> = None;
    let mut board_rect = egui::Rect::NOTHING;
    let uis = &mut app.ui;

    ui.horizontal_top(|ui| {
        // 左：羈絆
        ui.allocate_ui_with_layout(vec2(230.0, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(230.0);
            ui.label(RichText::new("羈絆").strong().size(16.0));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("board_traits").show(ui, |ui| {
                if traits.is_empty() {
                    ui.weak("放上英雄後會在這裡統計羈絆");
                }
                for t in &traits {
                    if trait_row(ui, icons, st, t, &tip) {
                        hovered_trait = Some(t.id.clone());
                    }
                }
            });
        });
        ui.separator();

        // 中：棋盤、按鈕、選取英雄的編輯（含裝備）。六角格大小依剩下的寬度調整
        let avail = ui.available_width();
        let right_w = (avail * 0.24).clamp(300.0, 420.0);
        let r = ((avail - right_w - 30.0 - 8.0) / ((COLS as f32 + 0.5) * 3f32.sqrt())).clamp(26.0, 64.0);
        let board_w = 3f32.sqrt() * r * (COLS as f32 + 0.5) + 8.0;
        ui.allocate_ui_with_layout(vec2(board_w, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(board_w);
            board_rect = board_canvas(ui, &ctx, icons, st, board, bs, hovered_trait.as_deref(), r);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let n = board.units().count();
                let gold: u32 = board.units().map(|u| st.cost(&u.id) as u32).sum();
                ui.label(format!("棋子 {n} 隻 · 費用合計 {gold}"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if bs.training() { "重來" } else { "清空棋盤" };
                    if ui.add_enabled(n > 0, egui::Button::new(label)).clicked() {
                        for i in 0..board.cells.len() {
                            if !bs.locked(i) {
                                board.cells[i] = None;
                            }
                        }
                        bs.sel = None;
                    }
                    let ids: Vec<&str> = board.units().map(|u| u.id.as_str()).collect();
                    let code = st.team_code(&ids);
                    let r = ui
                        .add_enabled(code.is_some(), egui::Button::new("複製陣容代碼"))
                        .on_hover_text("貼到遊戲內的陣容規劃器（最多 10 隻）");
                    if r.clicked() {
                        if let Some(c) = code {
                            ui.ctx().copy_text(c);
                        }
                    }
                });
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt("board_editor").show(ui, |ui| {
                if bs.training() {
                    trainer_panel(ui, icons, st, board, bs, &all);
                } else {
                    teams_panel(ui, icons, st, board, bs, &traits);
                    ui.separator();
                    smeech_panel(ui, icons, st, board, bs, &all);
                    ui.separator();
                    editor(ui, icons, st, board, bs, &items);
                }
            });
        });
        ui.separator();

        // 右：搜尋、費用、英雄池
        ui.vertical(|ui| {
            let search = &mut uis.search[tab];
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(search)
                        .id(egui::Id::new("board_unit_search"))
                        .hint_text("🔍 搜尋英雄（中文／英文）")
                        .desired_width(ui.available_width() - 50.0),
                );
                if !search.is_empty() && ui.button("清除").clicked() {
                    search.clear();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut uis.cost, None, "全部");
                for &c in &costs {
                    let t = RichText::new(format!("{c} 費")).color(cost_color(c)).strong();
                    ui.selectable_value(&mut uis.cost, Some(c), t);
                }
            });
            ui.add_space(4.0);
            let q = uis.search[tab].trim().to_string();
            let cost = uis.cost;
            egui::ScrollArea::vertical().id_salt("board_pool").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for id in view.iter().filter(|id| cost.is_none_or(|c| st.cost(id) == c) && crate::search::matches_id(&q, st, id)) {
                        let r = drag_icon(ui, icons, st.icon(id), 50.0, Some(cost_color(st.cost(id))));
                        r.dnd_set_drag_payload(Drag::Pool(id.clone()));
                        let r = r.on_hover_text(format!("{}\n點一下放到棋盤，或拖曳到指定格子", unit_tip(st, id)));
                        let full = bs.training() && board.units().count() >= SLOTS;
                        if r.clicked() && !full {
                            let target = bs.sel.filter(|&i| board.cells[i].is_none()).or_else(|| board.first_empty());
                            if let Some(i) = target {
                                board.place(i, id);
                                bs.sel = Some(i);
                            }
                        }
                    }
                });
            });
        });
    });

    // 棋子拖到棋盤外 → 移除
    if ui.input(|i| i.pointer.any_released()) {
        let outside = ui.input(|i| i.pointer.hover_pos()).is_none_or(|p| !board_rect.contains(p));
        if outside {
            if let Some(p) = egui::DragAndDrop::payload::<Drag>(&ctx) {
                if let Drag::Cell(j) = &*p {
                    board.cells[*j] = None;
                    if bs.sel == Some(*j) {
                        bs.sel = None;
                    }
                }
            }
        }
    }

    // 拖曳中的圖示跟著滑鼠
    if let (Some(p), Some(pos)) = (egui::DragAndDrop::payload::<Drag>(&ctx), ctx.pointer_interact_pos()) {
        let url = match &*p {
            Drag::Pool(id) | Drag::Item(id) => st.icon(id),
            Drag::Cell(j) => board.cells[*j].as_ref().and_then(|u| st.icon(&u.id)),
        };
        if let Some(tex) = url.and_then(|u| icons.get(u)) {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("board_drag")));
            let rect = egui::Rect::from_center_size(pos, vec2(44.0, 44.0));
            painter.image(tex.id(), rect, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(220));
        }
    }

    if app.board != before && !app.board_ui.training() {
        crate::cache::save("board.bin", &app.board);
    }
}

/// 沒取名時的預設名稱：人數最多的兩個已啟動非獨特羈絆，例如「6 星守 4 決鬥家」；撞名就加編號
fn auto_team_name(st: &Statics, traits: &[TraitCount], teams: &[SavedTeam]) -> String {
    let mut top: Vec<&TraitCount> = traits.iter().filter(|t| t.active > 0 && t.tiers.len() > 1).collect();
    top.sort_by(|a, b| b.count.cmp(&a.count).then(b.style().cmp(&a.style())));
    let base = match top.len() {
        0 => "隊伍".to_string(),
        _ => top.iter().take(2).map(|t| format!("{} {}", t.count, st.name(&t.id))).collect::<Vec<_>>().join(" "),
    };
    let taken = |n: &str| teams.iter().any(|t| t.name == n);
    if !top.is_empty() && !taken(&base) {
        return base;
    }
    (2..).map(|k| format!("{base} {k}")).find(|n| !taken(n)).unwrap_or(base)
}

/// 已存隊伍：把目前棋盤存起來，之後點一下叫出
fn teams_panel(ui: &mut Ui, icons: &mut IconStore, st: &Statics, board: &mut Board, bs: &mut BoardUi, traits: &[TraitCount]) {
    let title = RichText::new(format!("已存隊伍（{}）", bs.teams.len())).strong().size(15.0);
    let mut changed = false;
    egui::CollapsingHeader::new(title).id_salt("board_teams").default_open(true).show(ui, |ui| {
        let n = board.units().count();
        let auto = auto_team_name(st, traits, &bs.teams);
        let saved = bs.teams.iter().any(|t| t.board == *board);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut bs.team_name)
                    .id(egui::Id::new("board_team_name"))
                    .hint_text(auto.as_str())
                    .desired_width((ui.available_width() - 90.0).clamp(120.0, 260.0)),
            );
            let name = match bs.team_name.trim() {
                "" => auto.clone(),
                s => s.to_string(),
            };
            let exists = bs.teams.iter().position(|t| t.name == name);
            let (label, hint) = match exists {
                _ if saved => ("已儲存", "目前的棋盤已經存過了"),
                Some(_) => ("覆蓋隊伍", "已經有同名的隊伍，會用目前的棋盤取代"),
                None => ("儲存隊伍", "把目前棋盤（英雄、星級、裝備）存起來；沒填名稱會用羈絆當名稱"),
            };
            let btn = ui.add_enabled(n > 0 && !saved, egui::Button::new(label)).on_hover_text(hint).on_disabled_hover_text(hint);
            if btn.clicked() {
                let t = SavedTeam { name, board: board.clone() };
                match exists {
                    Some(i) => bs.teams[i] = t,
                    None => bs.teams.insert(0, t),
                }
                bs.team_name.clear();
                bs.team_del = None;
                changed = true;
            }
        });
        if bs.teams.is_empty() {
            ui.weak("擺好棋盤後按「儲存隊伍」，之後點一下就能叫出來");
            return;
        }
        ui.add_space(2.0);
        let mut load = None;
        let mut del = None;
        for (i, t) in bs.teams.iter().enumerate() {
            ui.horizontal(|ui| {
                let row_w = (ui.available_width() - 70.0).max(160.0);
                let (rect, r) = ui.allocate_exact_size(vec2(row_w, 30.0), Sense::click());
                let current = t.board == *board;
                let visuals = ui.visuals();
                let bg = if r.hovered() {
                    visuals.widgets.hovered.weak_bg_fill
                } else if current {
                    visuals.selection.bg_fill.gamma_multiply(0.35)
                } else {
                    visuals.faint_bg_color
                };
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 4.0, bg);
                // 名稱（太長就截掉）
                let name_w = (row_w * 0.32).clamp(80.0, 150.0);
                let mut job = egui::text::LayoutJob::simple_singleline(t.name.clone(), egui::FontId::proportional(14.0), visuals.strong_text_color());
                job.wrap = egui::text::TextWrapping::truncate_at_width(name_w - 10.0);
                let galley = ui.fonts(|f| f.layout_job(job));
                painter.galley(pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
                // 英雄小圖示，依費用排序，放不下就不畫
                let mut units: Vec<&BoardUnit> = t.board.units().collect();
                units.sort_by_key(|u| std::cmp::Reverse(st.cost(&u.id)));
                let mut x = rect.left() + name_w;
                for u in units {
                    if x + 24.0 > rect.right() - 4.0 {
                        break;
                    }
                    let ir = egui::Rect::from_min_size(pos2(x, rect.center().y - 12.0), vec2(24.0, 24.0));
                    paint_icon(ui, icons, ir, st.icon(&u.id), Some(cost_color(st.cost(&u.id))));
                    x += 26.0;
                }
                let names: Vec<&str> = t.board.units().map(|u| st.name(&u.id)).collect();
                if r.on_hover_text(format!("{}\n{}\n點一下叫出到棋盤", t.name, names.join("、"))).clicked() {
                    load = Some(i);
                }
                if bs.team_del == Some(i) {
                    let sure = egui::Button::new(RichText::new("確定？").color(Color32::from_rgb(230, 90, 90)));
                    if ui.add(sure).on_hover_text("再按一次刪除這個隊伍").clicked() {
                        del = Some(i);
                    }
                } else if ui.button("刪除").clicked() {
                    bs.team_del = Some(i);
                }
            });
        }
        if let Some(i) = load {
            *board = bs.teams[i].board.clone();
            bs.sel = None;
            bs.team_del = None;
        }
        if let Some(i) = del {
            bs.teams.remove(i);
            bs.team_del = None;
            changed = true;
        }
    });
    if changed {
        crate::cache::save("teams.bin", &bs.teams);
    }
}

/// 斯米奇解鎖：目前進度、計算解法、套用
fn smeech_panel(ui: &mut Ui, icons: &mut IconStore, st: &Statics, board: &mut Board, bs: &mut BoardUi, pool: &[String]) {
    use crate::smeech::GOAL;
    // 背景計算完成就收結果；棋盤已經改過的話丟掉
    if bs.smeech_job.as_ref().is_some_and(|(_, h)| h.is_finished()) {
        if let Some((snap, h)) = bs.smeech_job.take() {
            if let Ok(sols) = h.join() {
                bs.smeech_result = Some((snap, sols));
            }
        }
    }
    if bs.smeech_result.as_ref().is_some_and(|(snap, _)| snap != board) {
        bs.smeech_result = None;
    }

    let now = crate::smeech::active_count(st, board);
    let header = RichText::new(format!("斯米奇解鎖：非獨特羈絆 {now} / {GOAL}")).strong();
    let header = if now >= GOAL { header.color(Color32::from_rgb(90, 200, 120)) } else { header };
    egui::CollapsingHeader::new(header).id_salt("smeech").default_open(true).show(ui, |ui| {
        ui.weak("等級 9 時同時啟動 9 個以上非獨特羈絆（只有一隻英雄的獨特羈絆不算）就會解鎖斯米奇。");
        let p = &mut bs.smeech;
        ui.horizontal_wrapped(|ui| {
            ui.label("人口");
            ui.add(egui::DragValue::new(&mut p.slots).range(1..=10));
            ui.add_space(8.0);
            ui.label("可以下掉");
            let label = |c: u8| if c == 0 { "不下掉".to_string() } else { format!("{c} 費以下") };
            egui::ComboBox::from_id_salt("smeech_rm").selected_text(label(p.max_remove_cost)).show_ui(ui, |ui| {
                for c in 0..=5u8 {
                    ui.selectable_value(&mut p.max_remove_cost, c, label(c));
                }
            });
            ui.checkbox(&mut p.allow_unlockable, "包含要解鎖的英雄");
            let busy = bs.smeech_job.is_some();
            if ui.add_enabled(!busy, egui::Button::new("計算解法")).clicked() {
                let (st, snap, pool, params) = (st.clone(), board.clone(), pool.to_vec(), *p);
                let b = snap.clone();
                let ctx = ui.ctx().clone();
                let h = std::thread::spawn(move || {
                    let r = crate::smeech::solve(&st, &b, &pool, &params);
                    ctx.request_repaint();
                    r
                });
                bs.smeech_job = Some((snap, h));
                bs.smeech_result = None;
            }
            if busy {
                ui.spinner();
            }
        });
        ui.horizontal(|ui| {
            ui.weak("想練習湊羈絆？");
            if ui.button("斯米奇訓練").on_hover_text("隨機給 5～6 隻牌，補到 9 隻以內湊出 9 個非獨特羈絆就過關").clicked() {
                bs.saved_board = Some(board.clone());
                *board = Board::default();
                bs.sel = None;
                bs.trainer = None;
                bs.start_puzzle(ui.ctx(), st, pool);
            }
        });

        let Some((_, sols)) = &bs.smeech_result else { return };
        if sols.is_empty() {
            ui.colored_label(Color32::from_rgb(230, 160, 60), "找不到解法：試著提高可以下掉的費用、增加人口，或勾選包含要解鎖的英雄。");
            return;
        }
        let mut apply: Option<Solution> = None;
        for s in sols {
            ui.horizontal(|ui| {
                if s.remove.is_empty() {
                    ui.weak("不用下掉");
                } else {
                    ui.label("下掉");
                    for &c in &s.remove {
                        if let Some(u) = &board.cells[c] {
                            crate::ui::icon(ui, icons, st.icon(&u.id), 30.0, Some(cost_color(st.cost(&u.id)))).on_hover_text(unit_tip(st, &u.id));
                        }
                    }
                }
                ui.add_space(8.0);
                if s.add.is_empty() {
                    ui.weak("不用補");
                } else {
                    ui.label("補上");
                    for id in &s.add {
                        crate::ui::icon(ui, icons, st.icon(id), 30.0, Some(cost_color(st.cost(id)))).on_hover_text(unit_tip(st, id));
                    }
                }
                ui.label(format!("→ {} 個", s.active));
                if ui.button("套用").clicked() {
                    apply = Some(s.clone());
                }
            });
        }
        if let Some(s) = apply {
            for &c in &s.remove {
                board.cells[c] = None;
            }
            for id in &s.add {
                if let Some(i) = board.first_empty() {
                    board.place(i, id);
                }
            }
            bs.sel = None;
        }
    });
}

/// 斯米奇訓練：題目、計時、提示、解答
fn trainer_panel(ui: &mut Ui, icons: &mut IconStore, st: &Statics, board: &mut Board, bs: &mut BoardUi, pool: &[String]) {
    use crate::smeech::GOAL;
    // 出題完成
    if bs.trainer_job.as_ref().is_some_and(|h| h.is_finished()) {
        if let Some(h) = bs.trainer_job.take() {
            match h.join().ok().flatten() {
                Some((b, t)) => {
                    *board = b;
                    bs.trainer = Some(t);
                    bs.sel = None;
                }
                None => bs.trainer_failed = true,
            }
        }
    }

    let now = crate::smeech::active_count(st, board);
    let n = board.units().count();
    ui.horizontal(|ui| {
        ui.label(RichText::new("斯米奇訓練").strong().size(16.0));
        let txt = RichText::new(format!("非獨特羈絆 {now} / {GOAL} · 棋子 {n} / {SLOTS}")).strong();
        ui.label(if now >= GOAL { txt.color(Color32::from_rgb(90, 200, 120)) } else { txt });
    });
    ui.weak("題目給的牌（🔒）不能移除。從右邊補英雄，場上最多 9 隻，湊到 9 個非獨特羈絆就過關。");
    ui.add_space(4.0);

    let mut next = false;
    let mut quit = false;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut bs.trainer_hard, false, "簡單（給 6 隻）");
        ui.selectable_value(&mut bs.trainer_hard, true, "困難（給 5 隻）");
        ui.add_space(8.0);
        let busy = bs.trainer_job.is_some();
        let solved = bs.trainer.as_ref().is_some_and(|t| t.finished.is_some());
        if ui.add_enabled(!busy, egui::Button::new(if solved { "下一題" } else { "換一題" })).clicked() {
            next = true;
        }
        if ui.button("結束訓練").on_hover_text("回到原本的棋盤").clicked() {
            quit = true;
        }
        if bs.trainer_cleared > 0 {
            ui.label(format!("已過關 {} 題", bs.trainer_cleared));
        }
    });

    if bs.trainer_job.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("出題中…");
        });
    } else if bs.trainer_failed {
        ui.colored_label(Color32::from_rgb(230, 160, 60), "出題失敗：英雄資料還沒載入完成，稍等一下再按「換一題」。");
    }

    if let Some(t) = &mut bs.trainer {
        ui.add_space(6.0);
        if t.finished.is_none() && now >= GOAL && n <= SLOTS {
            t.finished = Some(t.started.elapsed());
            bs.trainer_cleared += 1;
        }
        match t.finished {
            Some(d) => {
                ui.label(
                    RichText::new(format!("過關！用時 {} 秒", d.as_secs()))
                        .size(22.0)
                        .strong()
                        .color(Color32::from_rgb(90, 200, 120)),
                );
            }
            None => {
                ui.label(format!("用時 {} 秒", t.started.elapsed().as_secs()));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let more = t.hints < t.answer.len() && !t.show_answer;
            if ui.add_enabled(more, egui::Button::new("提示")).on_hover_text("顯示解答中的一隻英雄").clicked() {
                t.hints += 1;
            }
            let label = if t.show_answer { "隱藏解答" } else { "看解答" };
            if ui.button(label).clicked() {
                t.show_answer = !t.show_answer;
            }
        });
        let shown = if t.show_answer { t.answer.len() } else { t.hints };
        if shown > 0 {
            ui.horizontal(|ui| {
                ui.label(if t.show_answer { "其中一種解法：補上" } else { "試試看：" });
                for id in t.answer.iter().take(shown) {
                    crate::ui::icon(ui, icons, st.icon(id), 34.0, Some(cost_color(st.cost(id)))).on_hover_text(unit_tip(st, id));
                }
            });
        }
    }

    if next {
        for i in 0..board.cells.len() {
            board.cells[i] = None;
        }
        bs.trainer = None;
        bs.start_puzzle(ui.ctx(), st, pool);
    }
    if quit {
        if let Some(b) = bs.saved_board.take() {
            *board = b;
        }
        bs.trainer = None;
        bs.trainer_job = None;
        bs.trainer_failed = false;
        bs.sel = None;
    }
}

/// 羈絆列；回傳滑鼠是否在這一列上。滑鼠移上去會列出有這個羈絆的所有英雄
fn trait_row(ui: &mut Ui, icons: &mut IconStore, st: &Statics, t: &TraitCount, tip: &TipCtx) -> bool {
    let style = t.style();
    let r = ui.horizontal(|ui| {
        let border = if style == 0 { Color32::from_gray(70) } else { tier_color(style) };
        crate::ui::icon(ui, icons, st.icon(&t.id), 30.0, Some(border));
        let count = RichText::new(t.count.to_string()).size(18.0).strong();
        ui.label(if style == 0 { count.weak() } else { count });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let name = RichText::new(st.name(&t.id));
            ui.label(if style == 0 { name.weak() } else { name.strong() });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (k, n) in t.tiers.iter().enumerate() {
                    if k > 0 {
                        ui.weak(RichText::new("›").small());
                    }
                    let txt = RichText::new(n.to_string()).small();
                    if k + 1 == t.active {
                        ui.label(txt.strong().color(Color32::WHITE));
                    } else {
                        ui.weak(txt);
                    }
                }
            });
        });
    });
    ui.add_space(2.0);
    let rect = r.response.rect;
    let inside = ui.rect_contains_pointer(rect);
    // 在子元件之後登記，才會在最上層接到滑鼠
    let hover = ui.interact(rect, ui.id().with(("trait_tip", &t.id)), Sense::hover());
    hover.on_hover_ui(|ui| trait_tip(ui, icons, st, &t.id, tip));
    inside
}

/// 羈絆提示需要的資料
struct TipCtx {
    /// 可以選的英雄（訓練中只有商店會出現的）
    pool: Vec<String>,
    on_board: HashSet<String>,
    /// 徽章（訓練中不顯示）
    emblems: Vec<String>,
}

fn trait_tip(ui: &mut Ui, icons: &mut IconStore, st: &Statics, trait_id: &str, tip: &TipCtx) {
    ui.label(RichText::new(st.name(trait_id)).strong().size(15.0));
    let mut units: Vec<&String> = tip.pool.iter().chain(tip.on_board.iter()).filter(|u| st.unit_traits(u).iter().any(|t| t == trait_id)).collect();
    units.sort_by(|a, b| st.cost(a).cmp(&st.cost(b)).then_with(|| st.name(a).cmp(st.name(b))));
    units.dedup();
    let green = Color32::from_rgb(90, 200, 120);
    for u in units {
        ui.horizontal(|ui| {
            crate::ui::icon(ui, icons, st.icon(u), 26.0, Some(cost_color(st.cost(u))));
            let name = RichText::new(format!("{}　{} 費", st.name(u), st.cost(u)));
            if tip.on_board.contains(u) {
                ui.label(name.strong().color(green));
                ui.label(RichText::new("場上").small().color(green));
            } else {
                ui.label(name);
            }
        });
    }
    for it in tip.emblems.iter().filter(|it| st.emblem_trait(it).as_deref() == Some(trait_id)) {
        ui.horizontal(|ui| {
            crate::ui::icon(ui, icons, st.icon(it), 26.0, None);
            ui.label(st.name(it));
        });
    }
}

fn hex_points(c: Pos2, rad: f32) -> Vec<Pos2> {
    (0..6)
        .map(|k| {
            let a = (60.0 * k as f32 + 30.0).to_radians();
            c + vec2(a.cos(), a.sin()) * rad
        })
        .collect()
}

/// 把方形圖示貼成六角形
fn hex_image(painter: &egui::Painter, tex: egui::TextureId, c: Pos2, rad: f32, tint: Color32) {
    let mut m = egui::Mesh::with_texture(tex);
    let uv = |p: Pos2| pos2((p.x - (c.x - rad)) / (2.0 * rad), (p.y - (c.y - rad)) / (2.0 * rad));
    m.vertices.push(egui::epaint::Vertex { pos: c, uv: uv(c), color: tint });
    for p in hex_points(c, rad) {
        m.vertices.push(egui::epaint::Vertex { pos: p, uv: uv(p), color: tint });
    }
    for k in 0..6u32 {
        m.add_triangle(0, 1 + k, 1 + (k + 1) % 6);
    }
    painter.add(Shape::mesh(m));
}

fn board_canvas(
    ui: &mut Ui,
    ctx: &egui::Context,
    icons: &mut IconStore,
    st: &Statics,
    board: &mut Board,
    bs: &mut BoardUi,
    hovered_trait: Option<&str>,
    r: f32,
) -> egui::Rect {
    let w = 3f32.sqrt() * r;
    let top = 14.0; // 星星的空間
    let size = vec2(w * (COLS as f32 + 0.5) + 8.0, top + r * (1.5 * ROWS as f32 + 0.5) + 8.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let center = |i: usize| {
        let (row, col) = (i / COLS, i % COLS);
        let shift = if row % 2 == 1 { w / 2.0 } else { 0.0 };
        pos2(rect.left() + 4.0 + w / 2.0 + shift + col as f32 * w, rect.top() + top + 4.0 + r + row as f32 * 1.5 * r)
    };
    let cell_at = |p: Pos2| -> Option<usize> {
        (0..ROWS * COLS)
            .map(|i| (i, center(i).distance(p)))
            .filter(|&(_, d)| d < r * 0.95)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    let ptr = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p));
    let hover = ptr.and_then(cell_at);
    let dragging = egui::DragAndDrop::has_any_payload(ctx);

    // 互動
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin()).and_then(cell_at);
        if let Some(i) = origin.filter(|&i| board.cells[i].is_some() && !bs.locked(i)) {
            egui::DragAndDrop::set_payload(ctx, Drag::Cell(i));
        }
    }
    if resp.clicked() {
        bs.sel = hover.filter(|&i| board.cells[i].is_some());
    }
    if resp.secondary_clicked() {
        if let Some(i) = hover.filter(|&i| !bs.locked(i)) {
            board.cells[i] = None;
            if bs.sel == Some(i) {
                bs.sel = None;
            }
        }
    }
    if let Some(p) = resp.dnd_release_payload::<Drag>() {
        // 訓練中：題目的牌不能被蓋掉，場上最多 9 隻，不能裝備
        let full = bs.training() && board.units().count() >= SLOTS && hover.is_some_and(|i| board.cells[i].is_none());
        if let Some(i) = hover.filter(|&i| !bs.locked(i)) {
            match &*p {
                Drag::Pool(_) if full => {}
                Drag::Item(_) if bs.training() => {}
                Drag::Pool(id) => {
                    board.place(i, id);
                    bs.sel = Some(i);
                }
                Drag::Cell(j) => {
                    board.cells.swap(i, *j);
                    if bs.sel == Some(*j) {
                        bs.sel = Some(i);
                    } else if bs.sel == Some(i) {
                        bs.sel = Some(*j);
                    }
                }
                Drag::Item(it) => board.add_item(st, i, it),
            }
        }
    }

    // 繪製
    let painter = ui.painter_at(rect.expand(2.0));
    let faint = ui.visuals().faint_bg_color;
    let dragged_cell = egui::DragAndDrop::payload::<Drag>(ctx).and_then(|p| if let Drag::Cell(j) = &*p { Some(*j) } else { None });
    for i in 0..ROWS * COLS {
        let c = center(i);
        let target = dragging && hover == Some(i);
        match &board.cells[i] {
            None => {
                let stroke = if target { Stroke::new(2.0_f32, Color32::WHITE) } else { Stroke::new(1.0_f32, Color32::from_gray(60)) };
                painter.add(Shape::convex_polygon(hex_points(c, r - 2.0), faint, stroke));
            }
            Some(u) => {
                let (own, given) = traits_of(st, u);
                let lit = hovered_trait.is_some_and(|t| own.iter().chain(&given).any(|x| x == t));
                let dim = hovered_trait.is_some() && !lit;
                let selected = bs.sel == Some(i);
                let border = cost_color(st.cost(&u.id));
                painter.add(Shape::convex_polygon(hex_points(c, r - 2.0), border, Stroke::NONE));
                let tint = if dim || dragged_cell == Some(i) { Color32::from_gray(90) } else { Color32::WHITE };
                match st.icon(&u.id).and_then(|url| icons.get(url)) {
                    Some(tex) => hex_image(&painter, tex.id(), c, r - 6.0, tint),
                    None => {
                        painter.add(Shape::convex_polygon(hex_points(c, r - 6.0), faint, Stroke::NONE));
                    }
                }
                if selected || target || lit {
                    let col = if lit { tier_color(3) } else { Color32::WHITE };
                    let mut pts = hex_points(c, r - 1.0);
                    pts.push(pts[0]);
                    painter.add(Shape::line(pts, Stroke::new(3.0_f32, col)));
                }
                if bs.locked(i) {
                    let p = c + vec2(r * 0.55, -r * 0.55);
                    painter.circle_filled(p, r * 0.2, Color32::from_black_alpha(210));
                    painter.text(p, egui::Align2::CENTER_CENTER, "🔒", egui::FontId::proportional(r * 0.24), Color32::WHITE);
                }
                if u.star >= 2 {
                    let stars = "★".repeat(u.star as usize);
                    let col = if u.star == 3 { Color32::from_rgb(240, 200, 60) } else { Color32::from_rgb(200, 210, 220) };
                    painter.text(c - vec2(0.0, r + 2.0), egui::Align2::CENTER_CENTER, stars, egui::FontId::proportional(14.0), col);
                }
                // 裝備：底部一排
                let s = (r * 0.44).round();
                let n = u.items.len() as f32;
                for (k, it) in u.items.iter().enumerate() {
                    let x = c.x - (n * s + (n - 1.0) * 1.0) / 2.0 + k as f32 * (s + 1.0);
                    let r = egui::Rect::from_min_size(pos2(x, c.y + r * 0.42), vec2(s, s));
                    painter.rect_filled(r.expand(1.0), 3.0, Color32::from_black_alpha(200));
                    if let Some(tex) = st.icon(it).and_then(|url| icons.get(url)) {
                        painter.image(tex.id(), r, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                }
            }
        }
    }

    // 滑鼠提示
    if !dragging {
        if let Some((i, u)) = hover.and_then(|i| board.cells[i].as_ref().map(|u| (i, u))) {
            let how = if bs.locked(i) {
                "題目給的牌（不能移除）"
            } else if bs.training() {
                "拖曳：移動　右鍵：移除"
            } else {
                "左鍵：選取並編輯裝備　拖曳：移動　右鍵：移除"
            };
            let tip = format!("{}\n{how}", unit_tip(st, &u.id));
            resp.on_hover_text_at_pointer(tip);
        }
    }
    rect
}

/// 選取英雄的編輯區：星級、3 格裝備
fn editor(ui: &mut Ui, icons: &mut IconStore, st: &Statics, board: &mut Board, bs: &mut BoardUi, items: &[String]) {
    let Some(i) = bs.sel.filter(|&i| board.cells[i].is_some()) else {
        ui.weak("點棋盤上的英雄來設定星級和裝備（含徽章／轉職）。");
        ui.weak("英雄：從右邊點一下或拖曳到棋盤；棋盤上拖曳可換位置，右鍵或拖出棋盤可移除。");
        return;
    };
    let mut remove = false;
    let Some(u) = board.cells[i].as_mut() else { return };
    let (own, given) = traits_of(st, u);
    ui.horizontal(|ui| {
        crate::ui::icon(ui, icons, st.icon(&u.id), 56.0, Some(cost_color(st.cost(&u.id))));
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(st.name(&u.id)).strong().size(16.0));
                ui.label(RichText::new(format!("{} 費", st.cost(&u.id))).color(cost_color(st.cost(&u.id))));
                for s in 1..=3u8 {
                    ui.selectable_value(&mut u.star, s, "★".repeat(s as usize));
                }
            });
            ui.horizontal_wrapped(|ui| {
                for t in &own {
                    ui.label(st.name(t));
                }
                for t in &given {
                    ui.label(RichText::new(format!("＋{}", st.name(t))).color(tier_color(3)))
                        .on_hover_text("徽章給的羈絆");
                }
            });
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("裝備");
        let mut drop: Option<usize> = None;
        for k in 0..MAX_ITEMS {
            match u.items.get(k) {
                Some(it) => {
                    let r = crate::ui::icon(ui, icons, st.icon(it), 40.0, Some(Color32::from_gray(80)))
                        .on_hover_text(format!("{}\n點一下移除", item_tip(st, it)))
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked() {
                        drop = Some(k);
                    }
                }
                None => {
                    let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                    ui.painter().rect_stroke(r.shrink(1.0), 4.0, Stroke::new(1.0_f32, Color32::from_gray(80)), egui::StrokeKind::Inside);
                }
            }
        }
        if let Some(k) = drop {
            u.items.remove(k);
        }
        ui.add_space(12.0);
        if ui.button("移除英雄").clicked() {
            remove = true;
        }
    });
    if remove {
        board.cells[i] = None;
        bs.sel = None;
        return;
    }

    // 裝備選單：點一下裝上（最多 3 件），也可以拖到棋盤上其他英雄
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut bs.item_cat, None, "全部");
        for (c, label) in ITEM_CATS {
            let label = if c == ItemCat::Emblem { "徽章（轉職）" } else { label };
            ui.selectable_value(&mut bs.item_cat, Some(c), label);
        }
        ui.add(
            egui::TextEdit::singleline(&mut bs.item_search)
                .id(egui::Id::new("board_item_search"))
                .hint_text("🔍 搜尋裝備")
                .desired_width(160.0),
        );
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for id in items {
            let r = drag_icon(ui, icons, st.icon(id), 38.0, None);
            r.dnd_set_drag_payload(Drag::Item(id.clone()));
            if r.on_hover_text(item_tip(st, id)).clicked() {
                board.add_item(st, i, id);
            }
        }
    });
}

/// 可拖曳的圖示
fn drag_icon(ui: &mut Ui, icons: &mut IconStore, url: Option<&str>, size: f32, border: Option<Color32>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    paint_icon(ui, icons, rect, url, border);
    resp
}

fn unit_tip(st: &Statics, id: &str) -> String {
    let traits: Vec<String> = st.unit_traits(id).iter().map(|t| st.name(t).to_string()).collect();
    format!("{}（{} 費）\n{}", st.name(id), st.cost(id), traits.join(" · "))
}

fn item_tip(st: &Statics, id: &str) -> String {
    match st.emblem_trait(id) {
        Some(t) => format!("{}\n給予羈絆：{}", st.name(id), st.name(&t)),
        None => st.name(id).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st() -> Statics {
        let mut s = Statics::default();
        let mut add = |id: &str, e: StaticEntry| {
            s.map.insert(id.to_string(), e);
        };
        add("DA_Rock19", StaticEntry { name: "搖滾".into(), en: "Rock".into(), tiers: vec![2, 4], ..Default::default() });
        add("DA_Jazz19", StaticEntry { name: "爵士".into(), en: "Jazz".into(), tiers: vec![3, 5], ..Default::default() });
        add("DA_A19", StaticEntry { cost: 1, traits: vec!["DA_Rock19".into()], ..Default::default() });
        // Community Dragon 格式：羈絆存中文名稱
        add("DA_B19", StaticEntry { cost: 2, traits: vec!["爵士".into()], ..Default::default() });
        add("DA_Rock19_Emblem", StaticEntry { en: "Rock Emblem".into(), ..Default::default() });
        s
    }

    fn unit(id: &str, items: &[&str]) -> Option<BoardUnit> {
        Some(BoardUnit { id: id.into(), star: 1, items: items.iter().map(|s| s.to_string()).collect() })
    }

    #[test]
    fn counts_unique_units_and_emblems() {
        let s = st();
        let mut b = Board::default();
        b.cells[0] = unit("DA_A19", &[]);
        b.cells[1] = unit("DA_A19", &[]); // 同一隻英雄只算一次
        b.cells[2] = unit("DA_B19", &["DA_Rock19_Emblem"]);
        let t = count_traits(&s, &b);
        let rock = t.iter().find(|t| t.id == "DA_Rock19").unwrap();
        assert_eq!((rock.count, rock.active), (2, 1));
        let jazz = t.iter().find(|t| t.id == "DA_Jazz19").unwrap();
        assert_eq!((jazz.count, jazz.active), (1, 0));
        assert_eq!(t[0].id, "DA_Rock19"); // 有啟動的排前面
    }

    #[test]
    fn emblem_not_added_when_unit_has_trait() {
        let s = st();
        let mut b = Board::default();
        b.cells[0] = unit("DA_A19", &[]);
        b.add_item(&s, 0, "DA_Rock19_Emblem");
        assert!(b.cells[0].as_ref().unwrap().items.is_empty());
        for _ in 0..4 {
            b.add_item(&s, 0, "DA_X");
        }
        assert_eq!(b.cells[0].as_ref().unwrap().items.len(), MAX_ITEMS);
    }
}
