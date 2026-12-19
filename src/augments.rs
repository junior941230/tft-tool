//! 海克斯強度表：MetaTFT 專家維護的 S~D 分級，加上 MetaTFT 的繁中名稱與說明。
//! tactics.tools 這個賽季沒有海克斯資料，所以另外從 MetaTFT 抓。

use crate::app::App;
use eframe::egui::{self, Color32, RichText, Ui};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const TIERS_URL: &str = "https://api-hc.metatft.com/tft-stat-api/augments_tiers";
/// MetaTFT 的名稱對照檔；{set} 是 tier list 裡的 "TFTSet19"
pub fn lookup_url(set: &str, lang: &str) -> String {
    format!("https://data.metatft.com/lookups/{set}_latest_{lang}.json")
}
/// 多久重抓一次（專家強度表大約一兩天更新一次）
pub const MAX_AGE: u64 = 6 * 3600;

pub const TIER_LABELS: [&str; 5] = ["S", "A", "B", "C", "D"];

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Augment {
    pub id: String,
    pub name: String,
    pub en: String,
    /// 已把數值代進去的說明
    pub desc: String,
    pub icon: String,
    /// 0=S … 4=D
    pub tier: u8,
    /// 1 銀、2 金、3 稜彩
    pub rarity: u8,
    /// 會出現的回合，例如 ["3-2", "4-2"]
    pub rounds: Vec<String>,
    /// 類型（英文代號：combat、econ…）
    pub tags: Vec<String>,
}

impl Augment {
    /// 圖示網址；後面的 "#r{稀有度}" 讓載入時依稀有度上色（見 `tint_icon`）
    pub fn icon_url(&self) -> Option<String> {
        (!self.icon.is_empty()).then(|| {
            format!("https://cdn.metatft.com/file/metatft/augments/{}.png#r{}", self.icon.to_lowercase(), self.rarity)
        })
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct AugmentData {
    pub set: String,
    pub author: String,
    /// 專家最後一次修改強度表的日期（YYYY-MM-DD）
    pub updated: String,
    pub fetched_at: u64,
    pub list: Vec<Augment>,
}

pub fn rarity_label(r: u8) -> &'static str {
    match r {
        1 => "銀",
        2 => "金",
        3 => "稜彩",
        _ => "?",
    }
}

pub fn rarity_color(r: u8) -> Color32 {
    match r {
        1 => Color32::from_rgb(190, 200, 210),
        2 => Color32::from_rgb(230, 190, 90),
        3 => Color32::from_rgb(200, 150, 255),
        _ => Color32::GRAY,
    }
}

pub fn tier_color(t: u8) -> Color32 {
    match t {
        0 => Color32::from_rgb(255, 110, 110),
        1 => Color32::from_rgb(255, 170, 90),
        2 => Color32::from_rgb(240, 215, 90),
        3 => Color32::from_rgb(140, 210, 120),
        _ => Color32::from_rgb(130, 170, 230),
    }
}

pub fn tag_label(t: &str) -> &str {
    match t {
        "combat" => "戰鬥",
        "econ" => "經濟",
        "items" => "裝備",
        "trait" | "traits" => "羈絆",
        "scaling" => "成長",
        "strategic" => "策略",
        "misc" => "其他",
        other => other,
    }
}

// ---------- 解析 ----------

/// tiers：augments_tiers 的 JSON；zh / en：名稱對照檔（en 抓不到可省略，只影響英文搜尋）
pub fn parse(tiers: &[u8], zh: &[u8], en: Option<&[u8]>) -> Result<AugmentData, String> {
    let t: Value = serde_json::from_slice(tiers).map_err(|e| format!("海克斯強度表：{e}"))?;
    let zh: Value = serde_json::from_slice(zh).map_err(|e| format!("海克斯名稱：{e}"))?;
    let en: Option<Value> = en.and_then(|b| serde_json::from_slice(b).ok());

    let by_id = |v: &Value| -> std::collections::HashMap<String, Value> {
        v["augments"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| Some((x["apiName"].as_str()?.to_string(), x.clone()))).collect())
            .unwrap_or_default()
    };
    let zh_map = by_id(&zh);
    let en_map = en.as_ref().map(by_id).unwrap_or_default();

    let content = &t["content"]["content"];
    let tags = &content["tags"];
    let mut list = Vec::new();
    for tier in content["tierList"].as_array().ok_or("海克斯強度表格式不對")? {
        let label = tier["label"].as_str().unwrap_or("");
        let Some(ti) = TIER_LABELS.iter().position(|l| *l == label) else { continue };
        for x in tier["content"].as_array().into_iter().flatten() {
            let Some(id) = x["id"].as_str() else { continue };
            let z = zh_map.get(id);
            let name = z.and_then(|z| z["name"].as_str()).unwrap_or(id).to_string();
            let desc = z
                .map(|z| render_desc(z["desc"].as_str().unwrap_or(""), &z["curveValues"]))
                .unwrap_or_default();
            let tag_list: Vec<String> = match tags[id].as_str() {
                Some(s) => s.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
                None => z
                    .and_then(|z| z["manual_tags"].as_array())
                    .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
                    .unwrap_or_default(),
            };
            list.push(Augment {
                id: id.to_string(),
                name,
                en: en_map.get(id).and_then(|e| e["name"].as_str()).unwrap_or("").to_string(),
                desc,
                icon: z.and_then(|z| z["icon"].as_str()).unwrap_or("").to_string(),
                tier: ti as u8,
                rarity: match z.and_then(|z| z["rarity"].as_str()) {
                    Some("Silver") => 1,
                    Some("Gold") => 2,
                    Some("Prismatic") => 3,
                    _ => 0,
                },
                rounds: z
                    .and_then(|z| z["rounds"].as_array())
                    .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
                    .unwrap_or_default(),
                tags: tag_list,
            });
        }
    }
    if list.is_empty() {
        return Err("海克斯強度表是空的".into());
    }
    let updated: String = t["content"]["updated_at"].as_str().unwrap_or("").chars().take(10).collect();
    let author = t["content"]["author"]["gameName"].as_str().unwrap_or("").to_string();
    Ok(AugmentData {
        set: t["tft_set"].as_str().unwrap_or("").to_string(),
        author,
        updated,
        fetched_at: crate::model::now_secs(),
        list,
    })
}

/// 把說明裡的 <TFTCurveTable row="X" format="percent"/> 換成數值，拿掉其他標籤。
pub fn render_desc(desc: &str, curves: &Value) -> String {
    let mut out = String::new();
    let mut rest = desc;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('>') else {
            rest = &rest[i..];
            break;
        };
        let tag = &rest[i + 1..i + j];
        rest = &rest[i + j + 1..];
        if tag.starts_with("TFTCurveTable") {
            out.push_str(&curve_value(tag, curves));
        } else if tag.starts_with("TFTAttribute") {
            out.push('?');
        } else if tag.starts_with("br") {
            out.push('\n');
        }
        // 其他（rules、Keyword、img、結尾標籤）只拿掉標籤、保留文字
    }
    out.push_str(rest);
    // 整理空行
    let lines: Vec<&str> = out.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines.join("\n")
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let s = tag.find(&key)? + key.len();
    let e = tag[s..].find('"')?;
    Some(&tag[s..s + e])
}

fn curve_value(tag: &str, curves: &Value) -> String {
    let Some(row) = attr(tag, "row") else { return "?".into() };
    let Some(arr) = curves[row].as_array() else { return "?".into() };
    let pts: Vec<(f64, f64)> = arr
        .iter()
        .filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?)))
        .collect();
    if pts.is_empty() {
        return "?".into();
    }
    let format = attr(tag, "format").unwrap_or("");
    let precision = attr(tag, "precision").and_then(|p| p.parse::<usize>().ok());
    let one = |v: f64| fmt_num(v, format, precision);
    if let Some(col) = attr(tag, "column").and_then(|c| c.parse::<f64>().ok()) {
        // 依階段的數值：取不超過該階段的最後一個點
        let v = pts.iter().filter(|p| p.0 <= col).last().unwrap_or(&pts[0]).1;
        return one(v);
    }
    let mut vals: Vec<String> = Vec::new();
    for (_, v) in &pts {
        let s = one(*v);
        if !vals.contains(&s) {
            vals.push(s);
        }
    }
    vals.join("/")
}

fn fmt_num(v: f64, format: &str, precision: Option<usize>) -> String {
    let (v, pct) = match format {
        "percent" => (v * 100.0, true),
        "percentMinusOne" => ((v - 1.0) * 100.0, true),
        _ => (v, false),
    };
    let s = match precision {
        Some(p) => format!("{v:.p$}"),
        None if (v - v.round()).abs() < 1e-6 => format!("{}", v.round() as i64),
        None => {
            let s = format!("{v:.2}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        }
    };
    if pct { format!("{s}%") } else { s }
}

// ---------- 圖示上色 ----------

/// 和 MetaTFT 網頁一樣的做法：圖示是黑底的單色圖，取紅色通道當亮度，
/// 乘上稀有度的底色（銀、金漸層，稜彩是柔和的彩虹），亮度越低越透明，最後加一圈同色系的光暈。
pub fn tint_icon(src: &image::RgbaImage, rarity: u8) -> image::RgbaImage {
    let (w, h) = src.dimensions();
    let (wf, hf) = (w as f32, h as f32);
    // 底色：縱向三段漸層（20%、50%、80%）
    let grad = |stops: [[f32; 3]; 3], y: f32| -> [f32; 3] {
        let t = y / hf;
        let (a, b, k) = if t <= 0.2 {
            (stops[0], stops[0], 0.0)
        } else if t <= 0.5 {
            (stops[0], stops[1], (t - 0.2) / 0.3)
        } else if t <= 0.8 {
            (stops[1], stops[2], (t - 0.5) / 0.3)
        } else {
            (stops[2], stops[2], 0.0)
        };
        [0, 1, 2].map(|i| (a[i] + (b[i] - a[i]) * k) / 255.0)
    };
    let silver = [[170.0, 186.0, 206.0], [159.0, 180.0, 206.0], [104.0, 134.0, 165.0]];
    let gold = [[222.0, 186.0, 49.0], [231.0, 186.0, 30.0], [214.0, 156.0, 49.0]];
    let base = |x: f32, y: f32| -> [f32; 3] {
        match rarity {
            1 => grad(silver, y),
            2 => grad(gold, y),
            3 => {
                // 斜向的柔和彩虹（全像片的感覺），整體壓暗一點
                let t = (x / wf * 0.8 + y / hf) * std::f32::consts::PI * 1.6;
                let r = 0.80 + 0.20 * t.sin();
                let g = 0.74 + 0.18 * (t + 2.1).sin();
                let b = 0.88 + 0.12 * (t + 4.2).sin();
                [r * 0.88, g * 0.88, b * 0.88]
            }
            _ => [0.8, 0.8, 0.8],
        }
    };
    let glow = match rarity {
        1 => [71.0, 125.0, 203.0],
        2 => [161.0, 142.0, 33.0],
        3 => [104.0, 56.0, 255.0],
        _ => [128.0, 128.0, 128.0],
    };

    // 上色＋用亮度當透明度
    let mut col = vec![[0f32; 4]; (w * h) as usize];
    for (x, y, p) in src.enumerate_pixels() {
        let lum = p[0] as f32 / 255.0 * (p[3] as f32 / 255.0);
        let c = base(x as f32, y as f32).map(|v| v * lum);
        let a = (0.75 * (c[0] + c[1] + c[2])).min(1.0);
        col[(y * w + x) as usize] = [c[0], c[1], c[2], a];
    }
    // 光暈：透明度做兩次方框模糊，墊在圖示下面
    let radius = ((w as f32) / 46.0 * 1.2).round().max(1.0) as i32;
    let alpha: Vec<f32> = col.iter().map(|c| c[3]).collect();
    let blur = box_blur(&box_blur(&alpha, w, h, radius), w, h, radius);
    let mut out = image::RgbaImage::new(w, h);
    for (i, p) in out.pixels_mut().enumerate() {
        let [r, g, b, a] = col[i];
        let ga = (blur[i] * 0.45).min(1.0) * (1.0 - a);
        let oa = a + ga;
        let mix = |c: f32, gl: f32| if oa > 0.0 { (c * a + gl / 255.0 * ga) / oa } else { 0.0 };
        // 上色後的顏色是「乘過亮度」的，和網頁一樣直接用；透明度另外給
        *p = image::Rgba([
            (mix(r, glow[0]) * 255.0).round() as u8,
            (mix(g, glow[1]) * 255.0).round() as u8,
            (mix(b, glow[2]) * 255.0).round() as u8,
            (oa * 255.0).round() as u8,
        ]);
    }
    out
}

fn box_blur(src: &[f32], w: u32, h: u32, r: i32) -> Vec<f32> {
    let (w, h) = (w as i32, h as i32);
    let at = |v: &[f32], x: i32, y: i32| v[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    let n = (2 * r + 1) as f32;
    let mut tmp = vec![0f32; src.len()];
    for y in 0..h {
        for x in 0..w {
            tmp[(y * w + x) as usize] = (-r..=r).map(|d| at(src, x + d, y)).sum::<f32>() / n;
        }
    }
    let mut out = vec![0f32; src.len()];
    for y in 0..h {
        for x in 0..w {
            out[(y * w + x) as usize] = (-r..=r).map(|d| at(&tmp, x, y + d)).sum::<f32>() / n;
        }
    }
    out
}

// ---------- 給問答的文字 ----------

/// 問答用：依等級列出全部海克斯
pub fn context_text(d: &AugmentData) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(
        s,
        "\n【海克斯強度】MetaTFT 專家（{}）在 {} 排的強度表，S 最強、D 最弱，同一級裡越前面越強；不是勝率統計。格式：名稱（稀有度｜出現回合｜類型）：效果",
        d.author, d.updated
    );
    for (ti, label) in TIER_LABELS.iter().enumerate() {
        let _ = writeln!(s, "{label} 級：");
        for a in d.list.iter().filter(|a| a.tier as usize == ti) {
            let tags: Vec<&str> = a.tags.iter().map(|t| tag_label(t)).collect();
            let _ = writeln!(
                s,
                "・{}（{}｜{}｜{}）：{}",
                a.name,
                rarity_label(a.rarity),
                a.rounds.join("/"),
                tags.join("、"),
                a.desc.replace('\n', " ")
            );
        }
    }
    s
}

// ---------- 分頁 ----------

#[derive(Default)]
pub struct AugUi {
    pub tier: Option<u8>,
    pub rarity: Option<u8>,
    pub round: Option<&'static str>,
}

const ROUNDS: [&str; 3] = ["2-1", "3-2", "4-2"];
/// 搜尋字串存在 app.ui.search 的這一格
pub const SEARCH_SLOT: usize = 6;

pub fn augments_tab(app: &mut App, ui: &mut Ui) {
    let Some(data) = app.augments.as_ref() else {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            if let Some(e) = &app.aug_error {
                ui.colored_label(Color32::from_rgb(255, 120, 120), format!("海克斯資料抓取失敗：{e}"));
            } else {
                ui.spinner();
                ui.label("正在從 MetaTFT 下載海克斯強度表…");
            }
        });
        return;
    };
    let f = &mut app.aug_ui;
    let search = &mut app.ui.search[SEARCH_SLOT];

    // 篩選列
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("等級").weak());
        if ui.selectable_label(f.tier.is_none(), "全部").clicked() {
            f.tier = None;
        }
        for (i, l) in TIER_LABELS.iter().enumerate() {
            let i = i as u8;
            if ui.selectable_label(f.tier == Some(i), RichText::new(*l).strong().color(tier_color(i))).clicked() {
                f.tier = Some(i);
            }
        }
        ui.add_space(12.0);
        ui.label(RichText::new("稀有度").weak());
        for r in [None, Some(1u8), Some(2), Some(3)] {
            let l = r.map(rarity_label).unwrap_or("全部");
            if ui.selectable_label(f.rarity == r, l).clicked() {
                f.rarity = r;
            }
        }
        ui.add_space(12.0);
        ui.label(RichText::new("回合").weak());
        if ui.selectable_label(f.round.is_none(), "全部").clicked() {
            f.round = None;
        }
        for r in ROUNDS {
            if ui.selectable_label(f.round == Some(r), r).clicked() {
                f.round = Some(r);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !search.is_empty() && ui.button("清除").clicked() {
                search.clear();
            }
            let r = ui.add(
                egui::TextEdit::singleline(search)
                    .id(egui::Id::new(("search", SEARCH_SLOT)))
                    .hint_text("🔍 搜尋名稱或效果")
                    .desired_width(240.0),
            );
            if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
                r.request_focus();
            }
            if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                search.clear();
            }
        });
    });
    ui.horizontal(|ui| {
        ui.weak(format!(
            "MetaTFT 專家強度表（{}）· 強度表修改於 {} · 同一級越前面越強 · 不是勝率統計，不受上方模式／牌位／版本篩選影響",
            data.author,
            data.updated
        ));
    });
    ui.separator();

    let q = search.trim().to_string();
    let keep = |a: &Augment| {
        f.tier.is_none_or(|t| a.tier == t)
            && f.rarity.is_none_or(|r| a.rarity == r)
            && f.round.is_none_or(|r| a.rounds.iter().any(|x| x == r))
            && (q.is_empty() || crate::search::matches(&q, &[&a.name, &a.en]) || a.desc.contains(q.as_str()))
    };
    let shown: Vec<&Augment> = data.list.iter().filter(|a| keep(a)).collect();
    let icons = &mut app.icons;

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if shown.is_empty() {
            ui.add_space(20.0);
            ui.weak("沒有符合條件的海克斯");
        }
        let mut last_tier = None;
        for a in shown {
            if last_tier != Some(a.tier) {
                last_tier = Some(a.tier);
                ui.add_space(8.0);
                ui.label(RichText::new(format!("{} 級", TIER_LABELS[a.tier as usize])).size(20.0).strong().color(tier_color(a.tier)));
                ui.add_space(2.0);
            }
            row(ui, icons, a);
        }
    });
}

fn row(ui: &mut Ui, icons: &mut crate::app::IconStore, a: &Augment) {
    egui::Frame::new().inner_margin(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            let url = a.icon_url();
            crate::ui::icon(ui, icons, url.as_deref(), 44.0, None);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&a.name).strong().size(16.0));
                    if !a.en.is_empty() {
                        ui.weak(&a.en);
                    }
                    ui.label(RichText::new(rarity_label(a.rarity)).small().color(rarity_color(a.rarity)));
                    if !a.rounds.is_empty() {
                        ui.label(RichText::new(a.rounds.join(" / ")).small().weak());
                    }
                    for t in &a.tags {
                        crate::ui::tag_chip(ui, tag_label(t));
                    }
                });
                ui.add(egui::Label::new(RichText::new(&a.desc).color(Color32::from_gray(200))).wrap());
            });
        });
    });
    ui.separator();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_curve_values() {
        let curves = serde_json::json!({
            "Delay": [[1, 12]], "HealPercent": [[1, 0.12]],
            "DamageI": [[1, 25], [2, 40], [4, 80]],
            "AS": [[0, 1.12], [12, 1.12]], "Crit": [[1, 0.004]]
        });
        let d = "戰鬥開始<TFTCurveTable row=\"Delay\"/>秒後回復<TFTCurveTable row=\"HealPercent\" format=\"percent\"/>生命。\n\n<rules>造成</><TFTCurveTable row=\"DamageI\" column=\"1\"/>-<TFTCurveTable row=\"DamageI\" column=\"4\"/>傷害<img id=\"Icon.X\"/>，<TFTCurveTable row=\"AS\" format=\"percentMinusOne\"/>攻速、<TFTCurveTable row=\"Crit\" format=\"percent\" precision=\"1\"/>";
        assert_eq!(render_desc(d, &curves), "戰鬥開始12秒後回復12%生命。\n造成25-80傷害，12%攻速、0.4%");
    }

    /// 實際抓一次 MetaTFT，印出前幾筆和問答文字的長度
    #[test]
    #[ignore]
    fn fetch_print() {
        let get = |u: &str| reqwest::blocking::get(u).unwrap().bytes().unwrap().to_vec();
        let t = get(TIERS_URL);
        let set = serde_json::from_slice::<Value>(&t).unwrap()["tft_set"].as_str().unwrap().to_string();
        let zh = get(&lookup_url(&set, "zh_tw"));
        let en = get(&lookup_url(&set, "en_us"));
        let d = parse(&t, &zh, Some(&en)).unwrap();
        for a in d.list.iter().take(5) {
            println!("{:?}", a);
        }
        let c = context_text(&d);
        println!("{} 個，問答文字 {} 字", d.list.len(), c.chars().count());
        println!("{}", &c.chars().take(800).collect::<String>());
    }
}
