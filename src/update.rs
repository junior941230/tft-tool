//! 自動更新：啟動時查 GitHub 最新 release，有新版就在上方顯示橫幅，
//! 按「更新並重開」才下載新的 exe、用 SHA-256 檢查、替換自己後重新開啟。
//!
//! Windows 不能覆蓋執行中的 exe，但可以改名：舊檔改成 tft-tool.old.exe，新檔放回原位，
//! 下次啟動時再刪掉舊檔。

use eframe::egui::{self, Color32, RichText};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LATEST_URL: &str = "https://api.github.com/repos/junior941230/tft-tool/releases/latest";
const ASSET_NAME: &str = "tft-tool.exe";

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    url: String,
    size: u64,
    /// "sha256:..."
    digest: Option<String>,
}

#[derive(Default, Clone)]
enum Phase {
    #[default]
    Idle,
    Downloading { done: u64, total: u64 },
    /// 已換成新檔，等畫面執行緒重新開啟
    Replaced(PathBuf),
    /// 已開出新程式、等這個視窗關掉
    Restarting,
    Failed(String),
}

#[derive(Default)]
struct Shared {
    latest: Option<Release>,
    phase: Phase,
}

pub struct Updater {
    shared: Arc<Mutex<Shared>>,
    current: String,
    skipped: String,
    dismissed: bool,
    show_notes: bool,
}

/// 目前版本；測試時可用環境變數 TFT_FAKE_VERSION 假裝是舊版
fn current_version() -> String {
    std::env::var("TFT_FAKE_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string())
}

fn parse_version(v: &str) -> Vec<u32> {
    v.trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn newer(a: &str, b: &str) -> bool {
    parse_version(a) > parse_version(b)
}

fn client(timeout: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("tft-tool/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout))
        .build()
        .map_err(|e| e.to_string())
}

impl Updater {
    pub fn new(ctx: &egui::Context) -> Self {
        let shared: Arc<Mutex<Shared>> = Default::default();
        let current = current_version();
        cleanup_old_files();
        if std::env::var_os("TFT_NO_UPDATE").is_none() {
            let (s, ctx, cur) = (shared.clone(), ctx.clone(), current.clone());
            std::thread::spawn(move || {
                if let Ok(r) = fetch_latest() {
                    if newer(&r.version, &cur) {
                        if let Ok(mut g) = s.lock() {
                            g.latest = Some(r);
                        }
                        ctx.request_repaint();
                    }
                }
            });
        }
        Updater {
            shared,
            current,
            skipped: crate::cache::load("update_skip.bin").unwrap_or_default(),
            dismissed: false,
            show_notes: false,
        }
    }
}

fn fetch_latest() -> Result<Release, String> {
    let bytes = client(15)?
        .get(LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.bytes())
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let asset = v["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["name"] == ASSET_NAME))
        .ok_or("release 裡沒有 exe")?;
    Ok(Release {
        version: v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string(),
        notes: v["body"].as_str().unwrap_or("").replace("\r\n", "\n"),
        page: v["html_url"].as_str().unwrap_or("").to_string(),
        url: asset["browser_download_url"].as_str().ok_or("沒有下載網址")?.to_string(),
        size: asset["size"].as_u64().unwrap_or(0),
        digest: asset["digest"].as_str().map(String::from),
    })
}

fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let stem = exe.file_stem().and_then(|s| s.to_str()).unwrap_or("tft-tool");
    exe.with_file_name(format!("{stem}.{suffix}.exe"))
}

/// 刪掉上次更新留下的舊檔（舊程式可能還沒完全結束，多試幾次）
fn cleanup_old_files() {
    let Ok(exe) = std::env::current_exe() else { return };
    std::thread::spawn(move || {
        for f in [sibling(&exe, "old"), sibling(&exe, "new")] {
            for _ in 0..20 {
                if !f.exists() || std::fs::remove_file(&f).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    });
}

/// 下載 → 檢查大小與 SHA-256 → 舊檔改名、新檔放回原位
fn download_and_replace(r: &Release, shared: &Arc<Mutex<Shared>>, ctx: &egui::Context) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut resp = client(600)?
        .get(&r.url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("下載失敗：{e}"))?;
    let total = resp.content_length().unwrap_or(r.size);
    let mut buf = Vec::with_capacity(total as usize);
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = resp.read(&mut chunk).map_err(|e| format!("下載中斷：{e}"))?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Ok(mut g) = shared.lock() {
            g.phase = Phase::Downloading { done: buf.len() as u64, total };
        }
        ctx.request_repaint();
    }
    if r.size > 0 && buf.len() as u64 != r.size {
        return Err(format!("檔案大小不對（{} / {} bytes）", buf.len(), r.size));
    }
    if let Some(d) = r.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
        let got: String = Sha256::digest(&buf).iter().map(|b| format!("{b:02x}")).collect();
        if !got.eq_ignore_ascii_case(d) {
            return Err("檔案校驗碼不符，已取消更新".into());
        }
    }

    let new = sibling(&exe, "new");
    let old = sibling(&exe, "old");
    std::fs::write(&new, &buf).map_err(|e| format!("無法寫入 {}：{e}", new.display()))?;
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("無法替換執行檔：{e}"))?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        // 換不過去就把舊檔改回來
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("無法替換執行檔：{e}"));
    }
    Ok(exe)
}

/// 上方的更新橫幅；要在其他面板之前呼叫，才會在最上面
pub fn banner(u: &mut Updater, ctx: &egui::Context) {
    let (latest, phase) = {
        let Ok(g) = u.shared.lock() else { return };
        (g.latest.clone(), g.phase.clone())
    };
    let Some(r) = latest else { return };

    // 已換好新檔 → 重新開啟（帶上原本的命令列參數）並關掉自己
    // 只做一次：關視窗要到下一個畫面才生效，不先改狀態會開出兩個新程式
    if let Phase::Replaced(exe) = &phase {
        let next = match std::process::Command::new(exe).args(std::env::args().skip(1)).spawn() {
            Ok(_) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                Phase::Restarting
            }
            Err(e) => Phase::Failed(format!("已更新完成，但無法自動重開（{e}），請手動重新開啟程式")),
        };
        if let Ok(mut g) = u.shared.lock() {
            g.phase = next;
        }
        return;
    }
    if matches!(phase, Phase::Restarting) {
        return;
    }
    let busy = matches!(phase, Phase::Downloading { .. });
    if !busy && (u.dismissed || u.skipped == r.version) {
        return;
    }

    egui::TopBottomPanel::top("update_banner")
        .frame(egui::Frame::new().fill(Color32::from_rgb(28, 52, 86)).inner_margin(egui::Margin::symmetric(12, 8)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("有新版本 v{}", r.version)).strong().color(Color32::WHITE));
                ui.label(RichText::new(format!("（目前 v{}）", u.current)).color(Color32::from_gray(180)));
                match &phase {
                    Phase::Downloading { done, total } => {
                        let p = if *total > 0 { *done as f32 / *total as f32 } else { 0.0 };
                        ui.add(
                            egui::ProgressBar::new(p)
                                .desired_width(220.0)
                                .text(format!("下載中 {:.1} / {:.1} MB", *done as f32 / 1e6, *total as f32 / 1e6)),
                        );
                    }
                    _ => {
                        if ui.button(RichText::new("更新並重開").strong()).clicked() {
                            if let Ok(mut g) = u.shared.lock() {
                                g.phase = Phase::Downloading { done: 0, total: r.size };
                            }
                            let (s, c, rel) = (u.shared.clone(), ctx.clone(), r.clone());
                            std::thread::spawn(move || {
                                let res = download_and_replace(&rel, &s, &c);
                                if let Ok(mut g) = s.lock() {
                                    g.phase = match res {
                                        Ok(p) => Phase::Replaced(p),
                                        Err(e) => Phase::Failed(e),
                                    };
                                }
                                c.request_repaint();
                            });
                        }
                        let label = if u.show_notes { "收起更新內容" } else { "看更新內容" };
                        if ui.button(label).clicked() {
                            u.show_notes = !u.show_notes;
                            // 面板高度下一個畫面才會跟著內容變
                            ctx.request_repaint();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("之後再說").on_hover_text("這次先不更新，下次開啟會再提醒").clicked() {
                                u.dismissed = true;
                            }
                            if ui.button("略過這個版本").on_hover_text("這個版本不再提醒，有更新的版本時才會再出現").clicked() {
                                u.skipped = r.version.clone();
                                crate::cache::save("update_skip.bin", &u.skipped);
                            }
                        });
                    }
                }
            });
            if let Phase::Failed(e) = &phase {
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::from_rgb(255, 140, 140), format!("更新失敗：{e}"));
                    ui.hyperlink_to("到 GitHub 手動下載", &r.page);
                });
            }
            if u.show_notes && !busy {
                ui.add_space(4.0);
                // 面板只會依上一個畫面的高度給空間，要明確要求最小高度才長得出來
                egui::ScrollArea::vertical()
                    .min_scrolled_height(240.0)
                    .max_height(240.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                    ui.label(RichText::new(notes_text(&r.notes)).color(Color32::from_gray(220)));
                });
            }
        });
}

/// 把 release 說明的 Markdown 標記拿掉，方便直接顯示
fn notes_text(md: &str) -> String {
    md.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let t = l.trim_start_matches('#').trim();
            match t.strip_prefix("- ") {
                Some(rest) => format!("・{rest}"),
                None if l.starts_with('#') => format!("\n【{t}】"),
                None => t.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(newer("0.10.0", "0.9.3"));
        assert!(newer("v0.5.1", "0.5.0"));
        assert!(!newer("0.5.0", "0.5.0"));
        assert!(!newer("0.4.9", "0.5.0"));
    }

    #[test]
    fn strips_markdown_notes() {
        assert_eq!(notes_text("## 新功能\n- 甲\n- 乙"), "【新功能】\n・甲\n・乙");
    }
}
