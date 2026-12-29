//! costCraft 桌面端（egui/eframe 原生 Rust 自绘，不依赖 WebView）。
//! 功能：订阅记录列表（到期日/剩余天数/状态徽章）+ 筛选 + 新增/编辑/续费/删除 + 本地 JSON 持久化。
//! 数据与命令行共用 `model`（%APPDATA%\costCraft\subscriptions.json，COSTCRAFT_DATA_DIR 可覆盖）。

use crate::date;
use crate::model::{self, Cycle, Db, RenewRecord, Subscription};
use eframe::egui;
use egui::{Color32, RichText, Stroke};

const WARN_DAYS: i64 = 7;
const CYCLE_OPTS: [(&str, &str); 5] = [
    ("", "未设置"),
    ("monthly", "月付"),
    ("quarterly", "季付"),
    ("yearly", "年付"),
    ("once", "一次性"),
];

#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    card: Color32,
    ink: Color32,
    sub: Color32,
    accent: Color32,
    amber: Color32,
    red: Color32,
    green: Color32,
    border: Color32,
}

fn palette() -> Palette {
    Palette {
        bg: Color32::from_rgb(246, 245, 241),
        card: Color32::from_rgb(255, 255, 255),
        ink: Color32::from_rgb(28, 33, 46),
        sub: Color32::from_rgb(112, 119, 134),
        accent: Color32::from_rgb(59, 99, 232),
        amber: Color32::from_rgb(217, 128, 12),
        red: Color32::from_rgb(214, 69, 69),
        green: Color32::from_rgb(38, 140, 92),
        border: Color32::from_rgb(230, 227, 219),
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for path in [
        r"C:/Windows/Fonts/msyh.ttc",
        r"C:/Windows/Fonts/simhei.ttf",
        r"C:/Windows/Fonts/Deng.ttf",
        r"C:/Windows/Fonts/simsun.ttc",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".to_owned(), egui::FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn apply_style(ctx: &egui::Context) {
    let p = palette();
    let mut v = egui::Visuals::light();
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.bg_fill = Color32::from_rgb(240, 241, 245);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(240, 241, 245);
    v.widgets.hovered.bg_fill = Color32::from_rgb(230, 234, 246);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(230, 234, 246);
    v.widgets.active.bg_fill = Color32::from_rgb(216, 223, 245);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(216, 223, 245);
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(59, 99, 232, 70);
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.window_corner_radius = egui::CornerRadius::same(12);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
    });
}

fn today() -> String {
    model::today()
}

fn days_left(today: &str, expire: &str) -> i64 {
    date::diff(today, expire).unwrap_or(0)
}

fn status_of(days: i64, p: Palette) -> (&'static str, Color32) {
    if days < 0 {
        ("已过期", p.red)
    } else if days == 0 {
        ("今天到期", p.accent)
    } else if days <= WARN_DAYS {
        ("临期", p.amber)
    } else {
        ("正常", p.green)
    }
}

fn days_text(days: i64) -> String {
    if days < 0 {
        format!("已过 {} 天", -days)
    } else if days == 0 {
        "今天到期".to_string()
    } else {
        format!("还有 {} 天", days)
    }
}

fn price_text(s: &Subscription) -> String {
    match (&s.price, s.currency.is_empty()) {
        (Some(pr), true) => pr.clone(),
        (Some(pr), false) => format!("{} {}", pr, s.currency),
        (None, false) => s.currency.clone(),
        (None, true) => String::new(),
    }
}

struct FormState {
    id: Option<String>,
    name: String,
    service: String,
    plan: String,
    price: String,
    currency: String,
    cycle_idx: usize,
    start: String,
    expire: String,
    auto_renew: bool,
    note: String,
    error: String,
}

impl FormState {
    fn new() -> Self {
        FormState {
            id: None,
            name: String::new(),
            service: String::new(),
            plan: String::new(),
            price: String::new(),
            currency: String::new(),
            cycle_idx: 1, // 默认月付
            start: String::new(),
            expire: String::new(),
            auto_renew: true,
            note: String::new(),
            error: String::new(),
        }
    }
    fn from_sub(s: &Subscription) -> Self {
        let cycle_idx = CYCLE_OPTS
            .iter()
            .position(|(id, _)| {
                !id.is_empty()
                    && s.cycle
                        .map(|c| match c {
                            Cycle::Monthly => "monthly",
                            Cycle::Quarterly => "quarterly",
                            Cycle::Yearly => "yearly",
                            Cycle::Once => "once",
                        } == *id)
                        .unwrap_or(false)
            })
            .unwrap_or(0);
        FormState {
            id: Some(s.id.clone()),
            name: s.name.clone(),
            service: s.service.clone(),
            plan: s.plan.clone(),
            price: s.price.clone().unwrap_or_default(),
            currency: s.currency.clone(),
            cycle_idx,
            start: s.start.clone(),
            expire: s.expire.clone(),
            auto_renew: s.auto_renew,
            note: s.note.clone(),
            error: String::new(),
        }
    }
}

pub struct GuiApp {
    db: Db,
    filter: usize, // 0 全部 1 已过期 2 临期(≤7天) 3 正常
    form: Option<FormState>,
    confirm_delete: Option<(String, String)>,
    toast: Option<(String, bool)>,
    last_focused: Option<bool>,
    /// 「同步账号」子进程（`costCraft sync`）结果接收端；Some 表示同步进行中
    sync_rx: Option<std::sync::mpsc::Receiver<(bool, String)>>,
}

impl GuiApp {
    fn new() -> Self {
        let mut app = GuiApp {
            db: Db::default(),
            filter: 0,
            form: None,
            confirm_delete: None,
            toast: None,
            last_focused: None,
            sync_rx: None,
        };
        match model::load_db() {
            Ok(db) => app.db = db,
            Err(e) => app.toast = Some((e, false)),
        }
        if let Ok(v) = std::env::var("COSTCRAFT_GUI_PREVIEW") {
            if v == "add" {
                app.form = Some(FormState::new());
            }
        }
        app
    }

    fn reload(&mut self) {
        match model::load_db() {
            Ok(db) => {
                self.db = db;
                self.toast = Some(("已刷新".into(), true));
            }
            Err(e) => self.toast = Some((e, false)),
        }
    }

    fn cycle_of(idx: usize) -> Option<Cycle> {
        match CYCLE_OPTS.get(idx)?.0 {
            "monthly" => Some(Cycle::Monthly),
            "quarterly" => Some(Cycle::Quarterly),
            "yearly" => Some(Cycle::Yearly),
            "once" => Some(Cycle::Once),
            _ => None,
        }
    }

    fn apply_form(&mut self, form: &mut FormState) -> Result<(), String> {
        let name = form.name.trim().to_string();
        if name.is_empty() {
            return Err("请填写订阅名称".into());
        }
        let expire = form.expire.trim().to_string();
        if !date::is_valid(&expire) {
            return Err("到期日格式无效：应为 YYYY-MM-DD 且是真实日期".into());
        }
        let start = form.start.trim().to_string();
        if !start.is_empty() && !date::is_valid(&start) {
            return Err("起始日格式无效：应为 YYYY-MM-DD".into());
        }
        let price = form.price.trim().to_string();
        let price_opt = if price.is_empty() {
            None
        } else {
            match price.parse::<f64>() {
                Ok(v) if v.is_finite() && v >= 0.0 => Some(price),
                _ => return Err("价格需为非负数字（只记录，不参与计算）".into()),
            }
        };
        let cycle = Self::cycle_of(form.cycle_idx);
        let anchor = date::parse(&expire).map(|(_, _, d)| d);
        let today = today();
        if let Some(id) = &form.id {
            let Some(sub) = self.db.subscriptions.iter_mut().find(|s| &s.id == id) else {
                return Err(format!("找不到订阅 #{}", id));
            };
            sub.name = name;
            sub.service = form.service.trim().to_string();
            sub.plan = form.plan.trim().to_string();
            sub.price = price_opt;
            sub.currency = form.currency.trim().to_uppercase();
            sub.cycle = cycle;
            sub.start = start;
            sub.expire = expire;
            sub.anchor_day = anchor;
            sub.auto_renew = form.auto_renew;
            sub.note = form.note.trim().to_string();
            sub.updated_at = today;
        } else {
            let next_id = self
                .db
                .subscriptions
                .iter()
                .filter_map(|s| s.id.parse::<u64>().ok())
                .max()
                .unwrap_or(0)
                + 1;
            self.db.subscriptions.push(Subscription {
                id: next_id.to_string(),
                name,
                service: form.service.trim().to_string(),
                source: String::new(),
                plan: form.plan.trim().to_string(),
                price: price_opt,
                currency: form.currency.trim().to_uppercase(),
                cycle,
                start,
                expire: expire.clone(),
                anchor_day: anchor,
                auto_renew: form.auto_renew,
                note: form.note.trim().to_string(),
                created_at: today.clone(),
                updated_at: today.clone(),
                history: vec![RenewRecord {
                    date: today,
                    action: "add".into(),
                    from: String::new(),
                    to: expire,
                    note: String::new(),
                }],
            });
        }
        model::save_db(&self.db)?;
        Ok(())
    }

    fn do_renew(&mut self, id: &str) {
        let today = today();
        let Some(sub) = self.db.subscriptions.iter_mut().find(|s| s.id == id) else {
            self.toast = Some((format!("找不到订阅 #{}", id), false));
            return;
        };
        let Some(cycle) = sub.cycle else {
            self.toast = Some(("该记录未设置周期，请点「编辑」直接改到期日".into(), false));
            return;
        };
        let Some(months) = cycle.months() else {
            self.toast = Some(("一次性订阅不能按周期续费，请点「编辑」改到期日".into(), false));
            return;
        };
        let old = sub.expire.clone();
        let anchor = sub.anchor_day.or_else(|| date::parse(&old).map(|(_, _, d)| d));
        let Some(new_expire) = date::add_months(&old, months, anchor) else {
            self.toast = Some(("到期日无法解析，请先编辑修正".into(), false));
            return;
        };
        let name = sub.name.clone();
        sub.expire = new_expire.clone();
        sub.updated_at = today.clone();
        sub.history.push(RenewRecord {
            date: today,
            action: "renew".into(),
            from: old.clone(),
            to: new_expire.clone(),
            note: String::new(),
        });
        match model::save_db(&self.db) {
            Ok(()) => {
                self.toast = Some((
                    format!("已记录续费：{}  {} → {}", name, old, new_expire),
                    true,
                ));
            }
            Err(e) => self.toast = Some((e, false)),
        }
    }

    /// 在后台线程以子进程方式运行 `costCraft sync`（WebView2 窗口由子进程自己开），
    /// 不阻塞桌面端事件循环；结果经 mpsc 回传，主线程刷新列表并 toast。
    fn start_sync(&mut self, ctx: &egui::Context) {
        if self.sync_rx.is_some() {
            return;
        }
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                self.toast = Some((format!("无法定位程序路径: {}", e), false));
                return;
            }
        };
        let (tx, rx) = std::sync::mpsc::channel::<(bool, String)>();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let mut cmd = std::process::Command::new(&exe);
            cmd.arg("sync");
            // release 为 GUI 子系统，子进程若不加 CREATE_NO_WINDOW 会再弹一个控制台黑框；
            // stdout/stderr 仍由 output() 管道捕获，不影响结果回传
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            // 透传当前数据目录/日期覆盖（子进程默认继承环境，这里显式带上以防被清空）
            for key in ["COSTCRAFT_DATA_DIR", "COSTCRAFT_TODAY"] {
                if let Ok(v) = std::env::var(key) {
                    if !v.trim().is_empty() {
                        cmd.env(key, v);
                    }
                }
            }
            let msg = match cmd.output() {
                Ok(out) => {
                    let stdout = String::from_utf8_lossy(&out.stdout).replace('\r', "");
                    let stderr = String::from_utf8_lossy(&out.stderr).replace('\r', "");
                    if out.status.success() {
                        let summary = stdout
                            .lines()
                            .rev()
                            .find(|l| l.starts_with("同步完成"))
                            .unwrap_or("同步完成");
                        (true, summary.trim().to_string())
                    } else {
                        let err = stderr
                            .lines()
                            .rev()
                            .find(|l| !l.trim().is_empty())
                            .map(|l| l.trim().trim_start_matches("[sync] ").to_string())
                            .unwrap_or_else(|| "同步失败".to_string());
                        (false, format!("同步失败：{}", err))
                    }
                }
                Err(e) => (false, format!("启动同步窗口失败: {}", e)),
            };
            let _ = tx.send(msg);
            ctx2.request_repaint();
        });
        self.sync_rx = Some(rx);
        self.toast = Some((
            "正在同步，请在窗口中完成登录（如已登录会自动读取并关闭）".into(),
            true,
        ));
    }

    /// 非阻塞收取同步子进程结果；结束后刷新列表并 toast。
    fn poll_sync(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.sync_rx else {
            return;
        };
        match rx.try_recv() {
            Ok((ok, msg)) => {
                self.sync_rx = None;
                if ok {
                    match model::load_db() {
                        Ok(db) => self.db = db,
                        Err(e) => {
                            self.toast = Some((e, false));
                            return;
                        }
                    }
                }
                self.toast = Some((msg, ok));
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                // 同步中：定时重绘，等待子进程结束
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.sync_rx = None;
                self.toast = Some(("同步进程异常结束".into(), false));
            }
        }
    }

    fn draw_summary_card(ui: &mut egui::Ui, p: Palette, label: &str, value: usize, color: Color32) {
        egui::Frame::new()
            .fill(p.card)
            .corner_radius(12)
            .stroke(Stroke::new(1.0, p.border))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_min_width(118.0);
                ui.label(RichText::new(label).size(12.0).color(p.sub));
                ui.label(RichText::new(value.to_string()).size(24.0).strong().color(color));
            });
    }
}

impl eframe::App for GuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        apply_style(&ctx);
        // 收取后台同步子进程的结果（不阻塞事件循环）
        self.poll_sync(&ctx);
        // 窗口重新获得焦点（从别的应用切回）→ 重新读取本地数据，兼容命令行同时改过
        let focused = ctx.input(|i| i.focused);
        if let Some(prev) = self.last_focused {
            if focused && !prev {
                if let Ok(db) = model::load_db() {
                    self.db = db;
                }
            }
        }
        self.last_focused = Some(focused);

        let p = palette();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin::same(20)))
            .show(ui, |ui| {
                // ---------- 顶栏 ----------
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("costCraft").size(26.0).strong().color(p.ink));
                        ui.label(
                            RichText::new("订阅到期监测 · 本地记录（数据不上传）")
                                .size(12.5)
                                .color(p.sub),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let add_btn = egui::Button::new(
                            RichText::new("＋ 新增订阅").size(14.0).color(Color32::WHITE),
                        )
                        .fill(p.accent)
                        .corner_radius(8);
                        if ui.add(add_btn).clicked() {
                            self.form = Some(FormState::new());
                        }
                        let syncing = self.sync_rx.is_some();
                        let sync_label = if syncing { "同步中…" } else { "同步账号" };
                        let sync_btn = egui::Button::new(
                            RichText::new(sync_label)
                                .size(13.5)
                                .color(if syncing { p.sub } else { p.ink }),
                        );
                        if ui.add_enabled(!syncing, sync_btn).clicked() {
                            self.start_sync(&ctx);
                        }
                        if ui.button("刷新").clicked() {
                            self.reload();
                        }
                    });
                });

                let today = today();
                let mut rows_all: Vec<(Subscription, i64)> = self
                    .db
                    .subscriptions
                    .iter()
                    .map(|s| {
                        let d = days_left(&today, &s.expire);
                        (s.clone(), d)
                    })
                    .collect();
                rows_all.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.id.cmp(&b.0.id)));

                let total = rows_all.len();
                let expired = rows_all.iter().filter(|(_, d)| *d < 0).count();
                let due_today = rows_all.iter().filter(|(_, d)| *d == 0).count();
                let soon = rows_all.iter().filter(|(_, d)| *d > 0 && *d <= WARN_DAYS).count();
                let normal = total - expired - due_today - soon;

                ui.add_space(12.0);
                // ---------- 汇总卡片 ----------
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    Self::draw_summary_card(ui, p, "全部记录", total, p.ink);
                    Self::draw_summary_card(ui, p, "已过期", expired, p.red);
                    Self::draw_summary_card(ui, p, "今天到期", due_today, p.accent);
                    Self::draw_summary_card(ui, p, "临期 ≤7 天", soon, p.amber);
                    Self::draw_summary_card(ui, p, "正常", normal, p.green);
                });

                ui.add_space(12.0);
                // ---------- 筛选行 ----------
                ui.horizontal(|ui| {
                    for (i, name) in ["全部", "已过期", "临期", "正常"].iter().enumerate() {
                        let selected = self.filter == i;
                        let btn = if selected {
                            egui::Button::new(RichText::new(*name).size(13.0).color(Color32::WHITE))
                                .fill(p.accent)
                                .corner_radius(14)
                        } else {
                            egui::Button::new(RichText::new(*name).size(13.0).color(p.sub))
                                .fill(Color32::TRANSPARENT)
                                .corner_radius(14)
                        };
                        if ui.add(btn).clicked() {
                            self.filter = i;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("今天 {}", today)).size(12.5).color(p.sub));
                    });
                });

                if let Some((msg, ok)) = &self.toast {
                    let color = if *ok { p.green } else { p.red };
                    ui.label(RichText::new(msg.as_str()).size(12.5).color(color));
                }

                ui.add_space(4.0);
                // ---------- 列表 ----------
                let rows: Vec<(Subscription, i64)> = rows_all
                    .into_iter()
                    .filter(|(_, d)| match self.filter {
                        1 => *d < 0,
                        2 => *d <= WARN_DAYS,
                        3 => *d > WARN_DAYS,
                        _ => true,
                    })
                    .collect();

                if rows.is_empty() {
                    ui.add_space(60.0);
                    ui.vertical_centered(|ui| {
                        let msg = if total == 0 {
                            "还没有订阅记录，点右上角「＋ 新增订阅」开始记录"
                        } else {
                            "当前筛选下没有记录"
                        };
                        ui.label(RichText::new(msg).size(14.0).color(p.sub));
                    });
                } else {
                    let mut renew_id: Option<String> = None;
                    let mut edit_sub: Option<Subscription> = None;
                    let mut del_req: Option<(String, String)> = None;
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            for (s, days) in &rows {
                                let (st, col) = status_of(*days, p);
                                let mut meta: Vec<String> = Vec::new();
                                if !s.service.is_empty() {
                                    meta.push(s.service.clone());
                                }
                                if !s.plan.is_empty() {
                                    meta.push(s.plan.clone());
                                }
                                if let Some(c) = s.cycle {
                                    meta.push(c.zh().to_string());
                                }
                                let pr = price_text(s);
                                if !pr.is_empty() {
                                    meta.push(pr);
                                }
                                meta.push(if s.auto_renew {
                                    "自动续费".into()
                                } else {
                                    "不自动续费".into()
                                });

                                egui::Frame::new()
                                    .fill(p.card)
                                    .corner_radius(12)
                                    .stroke(Stroke::new(1.0, p.border))
                                    .inner_margin(egui::Margin::symmetric(14, 10))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            egui::Frame::new()
                                                .fill(col.gamma_multiply(0.14))
                                                .corner_radius(6)
                                                .inner_margin(egui::Margin::symmetric(8, 3))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(st).size(12.0).strong().color(col),
                                                    );
                                                });
                                            ui.add_space(2.0);
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new(&s.name).size(16.0).strong().color(p.ink),
                                                );
                                                ui.label(
                                                    RichText::new(format!("#{} · {}", s.id, meta.join(" · ")))
                                                        .size(12.0)
                                                        .color(p.sub),
                                                );
                                                if !s.note.is_empty() {
                                                    ui.label(
                                                        RichText::new(format!("备注：{}", s.note))
                                                            .size(12.0)
                                                            .color(p.sub),
                                                    );
                                                }
                                            });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui.button("删除").clicked() {
                                                        del_req =
                                                            Some((s.id.clone(), s.name.clone()));
                                                    }
                                                    if ui.button("编辑").clicked() {
                                                        edit_sub = Some(s.clone());
                                                    }
                                                    if ui.button("续费").clicked() {
                                                        renew_id = Some(s.id.clone());
                                                    }
                                                    ui.add_space(8.0);
                                                    ui.allocate_ui_with_layout(
                                                        egui::vec2(122.0, 40.0),
                                                        egui::Layout::top_down(egui::Align::RIGHT),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(&s.expire)
                                                                    .size(15.0)
                                                                    .strong()
                                                                    .color(col),
                                                            );
                                                            ui.label(
                                                                RichText::new(days_text(*days))
                                                                    .size(12.5)
                                                                    .color(col),
                                                            );
                                                        },
                                                    );
                                                },
                                            );
                                        });
                                    });
                            }
                        });
                    if let Some(id) = renew_id {
                        self.do_renew(&id);
                    }
                    if let Some(sub) = edit_sub {
                        self.form = Some(FormState::from_sub(&sub));
                    }
                    if let Some(req) = del_req {
                        self.confirm_delete = Some(req);
                    }
                }

                // ---------- 新增 / 编辑 弹窗 ----------
                if let Some(mut form) = self.form.take() {
                    ui.painter().rect_filled(
                        ui.ctx().content_rect(),
                        0.0,
                        Color32::from_black_alpha(90),
                    );
                    let is_edit = form.id.is_some();
                    let mut save = false;
                    let mut cancel = false;
                    let mut cycle_idx = form.cycle_idx;
                    egui::Window::new(if is_edit { "编辑订阅" } else { "新增订阅" })
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                        .default_width(500.0)
                        .show(&ctx, |ui| {
                            egui::Grid::new("sub_form")
                                .num_columns(2)
                                .spacing([12.0, 10.0])
                                .show(ui, |ui| {
                                    ui.label(RichText::new("名称 *").color(p.ink));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.name)
                                            .hint_text("如 ChatGPT Plus")
                                            .desired_width(300.0),
                                    );
                                    ui.end_row();

                                    ui.label(RichText::new("服务商").color(p.ink));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.service)
                                            .hint_text("如 OpenAI / Google / Anthropic")
                                            .desired_width(300.0),
                                    );
                                    ui.end_row();

                                    ui.label(RichText::new("套餐").color(p.ink));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.plan)
                                            .hint_text("如 Plus / Advanced / Pro")
                                            .desired_width(300.0),
                                    );
                                    ui.end_row();

                                    ui.label(RichText::new("价格 / 币种").color(p.ink));
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut form.price)
                                                .hint_text("仅记录，不算花费")
                                                .desired_width(170.0),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut form.currency)
                                                .hint_text("USD / CNY")
                                                .desired_width(90.0),
                                        );
                                    });
                                    ui.end_row();

                                    ui.label(RichText::new("计费周期").color(p.ink));
                                    egui::ComboBox::from_id_salt("cycle_combo")
                                        .width(160.0)
                                        .selected_text(CYCLE_OPTS[form.cycle_idx].1)
                                        .show_ui(ui, |ui| {
                                            for (i, (_, name)) in CYCLE_OPTS.iter().enumerate() {
                                                if ui
                                                    .selectable_label(form.cycle_idx == i, *name)
                                                    .clicked()
                                                {
                                                    cycle_idx = i;
                                                }
                                            }
                                        });
                                    ui.end_row();

                                    ui.label(RichText::new("起始日").color(p.ink));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.start)
                                            .hint_text("YYYY-MM-DD（可选）")
                                            .desired_width(180.0),
                                    );
                                    ui.end_row();

                                    ui.label(RichText::new("到期日 *").color(p.ink));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.expire)
                                            .hint_text("YYYY-MM-DD（到期日或下次扣费日）")
                                            .desired_width(240.0),
                                    );
                                    ui.end_row();

                                    ui.label(RichText::new("自动续费").color(p.ink));
                                    ui.checkbox(&mut form.auto_renew, "到期自动扣费");
                                    ui.end_row();

                                    ui.label(RichText::new("备注").color(p.ink));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut form.note)
                                            .hint_text("可选")
                                            .desired_width(300.0),
                                    );
                                    ui.end_row();
                                });
                            form.cycle_idx = cycle_idx;
                            if !form.error.is_empty() {
                                ui.label(RichText::new(&form.error).size(12.5).color(p.red));
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.button("取消").clicked() {
                                    cancel = true;
                                }
                                let save_btn = egui::Button::new(
                                    RichText::new("保存").color(Color32::WHITE),
                                )
                                .fill(p.accent)
                                .corner_radius(6);
                                if ui.add(save_btn).clicked() {
                                    save = true;
                                }
                            });
                        });
                    if save {
                        match self.apply_form(&mut form) {
                            Ok(()) => {
                                self.toast = Some(("已保存".into(), true));
                                self.form = None;
                            }
                            Err(e) => {
                                form.error = e;
                                self.form = Some(form);
                            }
                        }
                    } else if cancel {
                        self.form = None;
                    } else {
                        self.form = Some(form);
                    }
                }

                // ---------- 删除确认 ----------
                if let Some((id, name)) = self.confirm_delete.clone() {
                    ui.painter().rect_filled(
                        ui.ctx().content_rect(),
                        0.0,
                        Color32::from_black_alpha(90),
                    );
                    let mut do_del = false;
                    let mut cancel = false;
                    egui::Window::new("确认删除")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                        .default_width(340.0)
                        .show(&ctx, |ui| {
                            ui.label(
                                RichText::new(format!("删除订阅 #{}「{}」？此操作不可恢复。", id, name))
                                    .color(p.ink),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button("取消").clicked() {
                                    cancel = true;
                                }
                                let del_btn = egui::Button::new(
                                    RichText::new("删除").color(Color32::WHITE),
                                )
                                .fill(p.red)
                                .corner_radius(6);
                                if ui.add(del_btn).clicked() {
                                    do_del = true;
                                }
                            });
                        });
                    if do_del {
                        if let Some(pos) = self.db.subscriptions.iter().position(|s| s.id == id) {
                            let removed = self.db.subscriptions.remove(pos);
                            match model::save_db(&self.db) {
                                Ok(()) => {
                                    self.toast =
                                        Some((format!("已删除 #{} {}", removed.id, removed.name), true));
                                }
                                Err(e) => self.toast = Some((e, false)),
                            }
                        }
                        self.confirm_delete = None;
                    } else if cancel {
                        self.confirm_delete = None;
                    }
                }
            });
    }
}

/// 启动桌面端。
pub fn run_gui() -> eframe::Result<()> {
    let icon = egui::IconData {
        rgba: include_bytes!("../assets/icon_64.rgba").to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([920.0, 660.0])
            .with_min_inner_size([780.0, 540.0])
            .with_title("costCraft · 订阅到期监测")
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "costCraft",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(GuiApp::new()))
        }),
    )
}
