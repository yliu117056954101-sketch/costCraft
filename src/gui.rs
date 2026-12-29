//! costCraft 桌面端（egui/eframe 原生自绘，不依赖 WebView）—— M4 视觉改版（v0.4.0）+ M7 花费视图（v0.8.0）。
//! 设计语言：墨蓝 + 琥珀（与图标一致）；冷调浅灰蓝画布 + 纯白卡片 + 发丝边 + 轻阴影；
//! 微软雅黑「常规 / 粗体」双 Family 字体层级（粗体标题与数字 / 常规正文 / 弱化辅助）。
//! 功能：订阅列表（状态/到期/筛选/搜索）+ 新增/编辑/续费/删除 + 同步账号 + 本地 JSON 持久化
//! + 花费视图（M7：多币种统一折算人民币 CNY，手动汇率表）。
//! 数据与命令行共用 `model`（`COSTCRAFT_DATA_DIR` 覆盖；默认三级回退见 model.rs）。
//! 开发开关：`COSTCRAFT_GUI_PREVIEW=add|edit|confirm|toast|formerr|cost|cost_rate|apikey|price` 启动即打开对应弹窗/视图；
//! `COSTCRAFT_GUI_QUERY=<文本>` 预填搜索框。

use crate::cost;
use crate::date;
use crate::keys;
use crate::model::{self, Cycle, Db, RenewRecord, Subscription};
use crate::tray;
use eframe::egui;
use egui::epaint::Shadow;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2,
};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

const WARN_DAYS: i64 = 7;
/// 主窗口标题（`single_instance` 靠它精确匹配已有窗口，改这里即可同步）。
pub const WINDOW_TITLE: &str = "costCraft · 订阅到期监测";
const TOAST_DURATION: Duration = Duration::from_secs(4);
/// M6 自动同步：启动先查一次，之后约每 60 秒检查一次是否到期（`model::sync_due`）。
const AUTO_SYNC_CHECK_SECS: u64 = 60;
/// M6 自动同步失败冷却：本次运行内至少 30 分钟不再自动重试（手动「同步账号」不受限）。
const AUTO_SYNC_RETRY_COOLDOWN: Duration = Duration::from_secs(30 * 60);
const CYCLE_OPTS: [(&str, &str); 5] = [
    ("", "未设置"),
    ("monthly", "月付"),
    ("quarterly", "季付"),
    ("yearly", "年付"),
    ("once", "一次性"),
];

// ---------------------------------------------------------------------------
// 设计 token：配色 / 圆角 / 阴影
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Palette {
    /// 画布底 #F3F5F9（冷调浅灰蓝）
    bg: Color32,
    /// 卡片纯白
    card: Color32,
    /// 正文墨色 #141A2E
    ink: Color32,
    /// 次要文字 #6B7385
    sub: Color32,
    /// 占位/最弱文字 #9AA1B2
    muted: Color32,
    /// 发丝边 #E5E8F0
    border: Color32,
    /// hover 时的边框 #C9D2E6
    border_hover: Color32,
    /// 主色（与图标一致的靛蓝）#3B63E8
    accent: Color32,
    /// 主色 hover #2F4FC4
    accent_hover: Color32,
    /// 主色浅底（选中/软按钮）
    accent_soft: Color32,
    /// 主色浅底 hover
    accent_soft_hover: Color32,
    /// 正常绿
    green: Color32,
    /// 临期琥珀
    amber: Color32,
    /// 已过期红
    red: Color32,
    /// 余额型专属青绿（与订阅四态区分）
    teal: Color32,
    /// 分段控件轨道 / 深一点的灰底
    track: Color32,
    /// 小标签（chips）浅灰底
    chip_bg: Color32,
}

fn palette() -> Palette {
    Palette {
        bg: Color32::from_rgb(243, 245, 249),
        card: Color32::from_rgb(255, 255, 255),
        ink: Color32::from_rgb(20, 26, 46),
        sub: Color32::from_rgb(107, 115, 133),
        muted: Color32::from_rgb(154, 161, 178),
        border: Color32::from_rgb(229, 232, 240),
        border_hover: Color32::from_rgb(201, 210, 230),
        accent: Color32::from_rgb(59, 99, 232),
        accent_hover: Color32::from_rgb(47, 79, 196),
        accent_soft: Color32::from_rgb(231, 236, 252),
        accent_soft_hover: Color32::from_rgb(219, 227, 252),
        green: Color32::from_rgb(30, 158, 106),
        amber: Color32::from_rgb(217, 130, 12),
        red: Color32::from_rgb(220, 76, 76),
        teal: Color32::from_rgb(15, 157, 155),
        track: Color32::from_rgb(232, 235, 242),
        chip_bg: Color32::from_rgb(241, 243, 248),
    }
}

/// 状态色的 12% 浅底（与白底混合成不透明浅色，用于徽章/头像块底）。
fn soft_of(c: Color32) -> Color32 {
    let mix = |a: u8| -> u8 { (255.0 * 0.88 + a as f32 * 0.12).round() as u8 };
    Color32::from_rgb(mix(c.r()), mix(c.g()), mix(c.b()))
}

fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| -> u8 { egui::lerp((x as f32)..=(y as f32), t).round() as u8 };
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn card_shadow() -> Shadow {
    Shadow {
        offset: [0, 2],
        blur: 12,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(20, 26, 46, 16),
    }
}

fn modal_shadow() -> Shadow {
    Shadow {
        offset: [0, 14],
        blur: 48,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(15, 20, 38, 70),
    }
}

fn toast_shadow() -> Shadow {
    Shadow {
        offset: [0, 6],
        blur: 24,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(20, 26, 46, 40),
    }
}

// ---------------------------------------------------------------------------
// 字体层级：常规（Proportional 首位 cjk）+ 粗体（独立 Family "cjk_bold"）
// ---------------------------------------------------------------------------

fn bold_family() -> FontFamily {
    FontFamily::Name("cjk_bold".into())
}

fn f_bold(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

fn f_reg(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// 粗体文本（标题 / KPI 数字 / 卡片名称 / 按钮 / 弹窗标题）。
fn btxt(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text.into()).font(f_bold(size)).color(color)
}

/// 常规文本（正文 / 辅助说明）。
fn rtxt(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text.into()).font(f_reg(size)).color(color)
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // 常规：微软雅黑 → 黑体 → 等线 → 宋体
    let reg = [
        r"C:/Windows/Fonts/msyh.ttc",
        r"C:/Windows/Fonts/simhei.ttf",
        r"C:/Windows/Fonts/Deng.ttf",
        r"C:/Windows/Fonts/simsun.ttc",
    ]
    .iter()
    .find_map(|p| std::fs::read(p).ok());
    // 粗体：微软雅黑 Bold（缺失则回退常规字体，仍保证 "cjk_bold" Family 可解析）
    let bold = [
        r"C:/Windows/Fonts/msyhbd.ttc",
        r"C:/Windows/Fonts/msyhbd.ttf",
    ]
    .iter()
    .find_map(|p| std::fs::read(p).ok())
    .or_else(|| reg.clone());

    let mut bold_chain: Vec<String> = Vec::new();
    if let Some(bytes) = reg {
        fonts
            .font_data
            .insert("cjk".to_owned(), egui::FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "cjk".to_owned());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("cjk".to_owned());
        bold_chain.push("cjk".to_owned());
    }
    if let Some(bytes) = bold {
        fonts
            .font_data
            .insert("cjk_bold".to_owned(), egui::FontData::from_owned(bytes).into());
        bold_chain.insert(0, "cjk_bold".to_owned());
    }
    if bold_chain.is_empty() {
        // 连系统字体都读不到：粗体 Family 退回 egui 默认字体，避免未注册 Family 报错
        if let Some(first) = fonts.font_data.keys().next().cloned() {
            bold_chain.push(first);
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("cjk_bold".into()), bold_chain);
    ctx.set_fonts(fonts);
}

fn load_icon_texture(ctx: &egui::Context) -> TextureHandle {
    let rgba = include_bytes!("../assets/icon_64.rgba").to_vec();
    let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
    ctx.load_texture("costcraft_icon", image, egui::TextureOptions::LINEAR)
}

fn apply_style(ctx: &egui::Context) {
    let p = palette();
    let mut v = egui::Visuals::light();
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(14);
    v.window_shadow = modal_shadow();
    v.menu_corner_radius = CornerRadius::same(10);
    v.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 22,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(20, 26, 46, 36),
    };
    v.extreme_bg_color = Color32::WHITE;
    v.faint_bg_color = p.bg;
    v.selection.bg_fill = tint(p.accent, 60);
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;

    let r8 = CornerRadius::same(8);
    v.widgets.noninteractive.bg_fill = p.card;
    v.widgets.noninteractive.weak_bg_fill = p.card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.ink);
    v.widgets.noninteractive.corner_radius = r8;
    v.widgets.inactive.bg_fill = Color32::WHITE;
    v.widgets.inactive.weak_bg_fill = Color32::WHITE;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.ink);
    v.widgets.inactive.corner_radius = r8;
    v.widgets.hovered.bg_fill = Color32::from_rgb(247, 249, 253);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(247, 249, 253);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border_hover);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.ink);
    v.widgets.hovered.corner_radius = r8;
    v.widgets.active.bg_fill = p.accent_soft;
    v.widgets.active.weak_bg_fill = p.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.5, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0, p.ink);
    v.widgets.active.corner_radius = r8;
    v.widgets.open.bg_fill = Color32::WHITE;
    v.widgets.open.weak_bg_fill = Color32::WHITE;
    v.widgets.open.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.open.fg_stroke = Stroke::new(1.0, p.ink);
    v.widgets.open.corner_radius = r8;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
    });
}

// ---------------------------------------------------------------------------
// 小工具
// ---------------------------------------------------------------------------

fn today() -> String {
    model::today()
}

fn days_left(today: &str, expire: &str) -> i64 {
    date::diff(today, expire).unwrap_or(0)
}

/// 状态 → (文案, 主色, 12% 浅底)
fn status_of(days: i64, p: &Palette) -> (&'static str, Color32, Color32) {
    let (label, col) = if days < 0 {
        ("已过期", p.red)
    } else if days == 0 {
        ("今天到期", p.accent)
    } else if days <= WARN_DAYS {
        ("临期", p.amber)
    } else {
        ("正常", p.green)
    };
    (label, col, soft_of(col))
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

/// 余额型金额展示：`¥88.66 CNY`（无币种时仅 `¥88.66`）。
fn money_text(amount: &str, currency: &str) -> String {
    if currency.is_empty() {
        format!("¥{}", amount)
    } else {
        format!("¥{} {}", amount, currency)
    }
}

fn balance_text(s: &Subscription) -> String {
    match &s.balance {
        Some(b) => money_text(b, &s.currency),
        None => "—".to_string(),
    }
}

/// 头像块里的单字：服务商首字母（拉丁转大写）或名称首字。
fn avatar_letter(s: &Subscription) -> String {
    let src = if !s.service.trim().is_empty() {
        s.service.trim()
    } else {
        s.name.trim()
    };
    match src.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase().to_string(),
        Some(c) => c.to_string(),
        None => "订".to_string(),
    }
}

// ---------------------------------------------------------------------------
// 自绘控件：按钮 / 徽章 / 小标签 / 关闭按钮 / 开关 / 分段控件 / 搜索框
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum BtnKind {
    /// 主按钮：主色填充白字
    Primary,
    /// 次要按钮：白底发丝边
    Secondary,
    /// 幽灵按钮：无底无边，hover 浅灰底
    Ghost,
    /// 软按钮：浅主色底主色字（卡片「续费」）
    SoftAccent,
    /// 描边按钮（卡片「编辑」）
    Outline,
    /// 描边危险按钮（卡片「删除」，hover 变红底红字）
    OutlineDanger,
    /// 危险实底（删除确认「确认删除」）
    Danger,
}

fn button_sized(
    ui: &mut Ui,
    text: &str,
    kind: BtnKind,
    enabled: bool,
    h: f32,
    pad_x: f32,
    font_size: f32,
) -> bool {
    let p = palette();
    let font = f_bold(font_size);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    let w = (galley.size().x + pad_x * 2.0).ceil();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), sense);
    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let down = enabled && resp.is_pointer_button_down_on();
        let radius = CornerRadius::same(if h >= 34.0 { 10 } else { 8 });
        let (fill, stroke, text_col) = match kind {
            BtnKind::Primary => {
                if !enabled {
                    (Color32::from_rgb(197, 207, 240), Color32::TRANSPARENT, Color32::WHITE)
                } else if hovered || down {
                    (p.accent_hover, Color32::TRANSPARENT, Color32::WHITE)
                } else {
                    (p.accent, Color32::TRANSPARENT, Color32::WHITE)
                }
            }
            BtnKind::Secondary => {
                if !enabled {
                    (Color32::from_rgb(243, 245, 249), p.border, p.muted)
                } else if hovered {
                    (Color32::from_rgb(246, 248, 252), p.border_hover, p.ink)
                } else {
                    (p.card, p.border, p.ink)
                }
            }
            BtnKind::Ghost => {
                let fill = if hovered { Color32::from_rgba_unmultiplied(20, 26, 46, 12) } else { Color32::TRANSPARENT };
                (fill, Color32::TRANSPARENT, if hovered || down { p.ink } else { p.sub })
            }
            BtnKind::SoftAccent => {
                let fill = if hovered || down { p.accent_soft_hover } else { p.accent_soft };
                (fill, Color32::TRANSPARENT, if hovered { p.accent_hover } else { p.accent })
            }
            BtnKind::Outline => {
                if hovered {
                    (Color32::from_rgb(246, 248, 252), p.border_hover, p.ink)
                } else {
                    (p.card, p.border, p.ink)
                }
            }
            BtnKind::OutlineDanger => {
                if hovered {
                    (soft_of(p.red), tint(p.red, 110), p.red)
                } else {
                    (p.card, p.border, p.sub)
                }
            }
            BtnKind::Danger => {
                if hovered || down {
                    (Color32::from_rgb(196, 60, 60), Color32::TRANSPARENT, Color32::WHITE)
                } else {
                    (p.red, Color32::TRANSPARENT, Color32::WHITE)
                }
            }
        };
        let painter = ui.painter().clone();
        if fill != Color32::TRANSPARENT {
            painter.rect_filled(rect, radius, fill);
        }
        if stroke != Color32::TRANSPARENT {
            painter.rect_stroke(rect, radius, Stroke::new(1.0, stroke), StrokeKind::Inside);
        }
        painter.text(rect.center(), Align2::CENTER_CENTER, text, font, text_col);
    }
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    enabled && resp.clicked()
}

/// 顶栏/弹窗标准按钮（高 36）。
fn button(ui: &mut Ui, text: &str, kind: BtnKind, enabled: bool) -> bool {
    button_sized(ui, text, kind, enabled, 36.0, 14.0, 13.0)
}

/// 浅底彩字小胶囊（状态徽章 / 倒计时）。
fn pill(ui: &mut Ui, text: &str, color: Color32, bg: Color32, size: f32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(btxt(text, size, color));
        });
}

/// 记录卡片 meta 小标签（灰底圆角小片）。
fn chip(ui: &mut Ui, p: &Palette, text: &str) {
    egui::Frame::new()
        .fill(p.chip_bg)
        .corner_radius(6)
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(rtxt(text, 11.5, p.sub));
        });
}

/// 弹窗右上角 × 关闭按钮（自绘，避免依赖特殊字符）。
fn close_button(ui: &mut Ui, p: &Palette) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().circle_filled(r.center(), 15.0, Color32::from_rgba_unmultiplied(20, 26, 46, 16));
    }
    let c = r.center();
    let st = Stroke::new(1.6, if hovered { p.ink } else { p.sub });
    ui.painter()
        .line_segment([c + Vec2::new(-4.5, -4.5), c + Vec2::new(4.5, 4.5)], st);
    ui.painter()
        .line_segment([c + Vec2::new(-4.5, 4.5), c + Vec2::new(4.5, -4.5)], st);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 自绘开关（表单「自动续费」）。
fn toggle(ui: &mut Ui, on: &mut bool, p: &Palette) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0, 22.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let bg = lerp_color(Color32::from_rgb(212, 217, 229), p.accent, t);
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(11), bg);
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    painter.circle_filled(Pos2::new(x, rect.center().y), 8.0, Color32::WHITE);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *on = !*on;
    }
}

/// 分段控件 interact id（抽成纯函数便于单测）：scope_id + salt + 段序号。
fn segment_id(scope_id: egui::Id, salt: &str, i: usize) -> egui::Id {
    scope_id.with((salt, i))
}

/// 精致分段控件（选中态白底 + 轻阴影 + 主色粗体字；未选中灰字 hover 变深）。
/// `id_salt` 必须唯一：egui 匿名子 Ui 的 scope_id 全是父 scope_id + "child"，
/// 不同位置的 `segmented` 若共用相同 salt 会导致 interact id 撞车致点击失效（坑 23）。
fn segmented(ui: &mut Ui, p: &Palette, labels: &[&str], selected: &mut usize, id_salt: &str) {
    let font_sel = f_bold(12.5);
    let font_unsel = f_reg(12.5);
    let h = 34.0;
    let pad = 3.0;
    let painter = ui.painter().clone();
    let seg_w: Vec<f32> = labels
        .iter()
        .map(|t| (painter.layout_no_wrap((*t).to_owned(), font_unsel.clone(), Color32::WHITE).size().x + 20.0).max(44.0))
        .collect();
    let total_w: f32 = seg_w.iter().sum::<f32>() + pad * 2.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::hover());
    painter.rect_filled(rect, CornerRadius::same(11), p.track);
    let mut x = rect.left() + pad;
    for (i, t) in labels.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(x, rect.top() + pad),
            Vec2::new(seg_w[i], h - pad * 2.0),
        );
        let resp = ui.interact(r, segment_id(ui.scope_id(), id_salt, i), Sense::click());
        if *selected == i {
            painter.add(
                Shadow {
                    offset: [0, 1],
                    blur: 5,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(20, 26, 46, 26),
                }
                .as_shape(r, CornerRadius::same(8)),
            );
            painter.rect_filled(r, CornerRadius::same(8), p.card);
            painter.rect_stroke(
                r,
                CornerRadius::same(8),
                Stroke::new(1.0, tint(p.ink, 14)),
                StrokeKind::Inside,
            );
            painter.text(r.center(), Align2::CENTER_CENTER, *t, font_sel.clone(), p.accent);
        } else {
            let hovered = resp.hovered();
            if hovered {
                painter.rect_filled(r, CornerRadius::same(8), Color32::from_rgba_unmultiplied(255, 255, 255, 120));
            }
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                *t,
                font_unsel.clone(),
                if hovered { p.ink } else { p.sub },
            );
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            *selected = i;
        }
        x += seg_w[i];
    }
}

/// 搜索框：放大镜（自绘）+ 无框输入 + 清除 ×。
fn search_box(ui: &mut Ui, p: &Palette, query: &mut String) {
    egui::Frame::new()
        .fill(p.card)
        .corner_radius(10)
        .stroke(Stroke::new(1.0, p.border))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.set_width(196.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                // 放大镜图标
                let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 18.0), Sense::hover());
                let c = r.center() + Vec2::new(-0.5, -1.0);
                let st = Stroke::new(1.5, p.muted);
                ui.painter().circle_stroke(c, 4.2, st);
                ui.painter()
                    .line_segment([c + Vec2::new(2.8, 2.8), c + Vec2::new(5.2, 5.2)], st);
                let edit = egui::TextEdit::singleline(query)
                    .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(0, 2)))
                    .hint_text(rtxt("搜索名称 / 服务商 / 备注", 12.5, p.muted))
                    .font(f_reg(12.5))
                    .text_color(p.ink)
                    .desired_width(148.0)
                    .margin(Margin::symmetric(0, 2));
                let _ = ui.add(edit);
                if !query.is_empty() {
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::click());
                    let c = r.center();
                    if resp.hovered() {
                        ui.painter().circle_filled(
                            c,
                            8.5,
                            Color32::from_rgba_unmultiplied(20, 26, 46, 18),
                        );
                    }
                    let st = Stroke::new(1.4, if resp.hovered() { p.ink } else { p.sub });
                    ui.painter()
                        .line_segment([c + Vec2::new(-3.2, -3.2), c + Vec2::new(3.2, 3.2)], st);
                    ui.painter()
                        .line_segment([c + Vec2::new(-3.2, 3.2), c + Vec2::new(3.2, -3.2)], st);
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        query.clear();
                    }
                }
            });
        });
}

// ---------------------------------------------------------------------------
// 筛选 / 搜索模型
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Expired,
    DueToday,
    Soon,
    Normal,
    /// 只看余额型记录（DeepSeek 等）
    Balance,
}

impl Filter {
    fn index(self) -> usize {
        match self {
            Filter::All => 0,
            Filter::Expired => 1,
            Filter::DueToday => 2,
            Filter::Soon => 3,
            Filter::Normal => 4,
            Filter::Balance => 5,
        }
    }
    fn from_index(i: usize) -> Self {
        match i {
            1 => Filter::Expired,
            2 => Filter::DueToday,
            3 => Filter::Soon,
            4 => Filter::Normal,
            5 => Filter::Balance,
            _ => Filter::All,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Filter::All => "全部记录",
            Filter::Expired => "已过期",
            Filter::DueToday => "今天到期",
            Filter::Soon => "临期 ≤7 天",
            Filter::Normal => "正常",
            Filter::Balance => "余额",
        }
    }
    /// 余额型（kind=balance）只归 Balance / All 管；订阅四态只看订阅型记录（余额型 days 为哨兵最大值）。
    fn matches(self, s: &Subscription, days: i64) -> bool {
        match self {
            Filter::All => true,
            Filter::Balance => s.is_balance(),
            Filter::Expired => !s.is_balance() && days < 0,
            Filter::DueToday => !s.is_balance() && days == 0,
            Filter::Soon => !s.is_balance() && days > 0 && days <= WARN_DAYS,
            Filter::Normal => !s.is_balance() && days > WARN_DAYS,
        }
    }
}

fn matches_query(s: &Subscription, q: &str) -> bool {
    let q = q.trim();
    if q.is_empty() {
        return true;
    }
    let ql = q.to_lowercase();
    [&s.name, &s.service, &s.plan, &s.note]
        .iter()
        .any(|f| f.to_lowercase().contains(&ql))
}

// ---------------------------------------------------------------------------
// 表单状态 / Toast / 记录卡片动作
// ---------------------------------------------------------------------------

struct FormState {
    id: Option<String>,
    /// 是否余额型记录（编辑时只允许改名称/服务商/备注）
    balance: bool,
    name: String,
    service: String,
    plan: String,
    price: String,
    currency: String,
    /// 计价基准（M11）：0 = 按同步价格（pricing=""），1 = 官方美元标价（pricing="official_usd"）
    pricing_idx: usize,
    /// 官方美元标价输入（M11，USD 数字字符串）
    official_price: Option<String>,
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
            balance: false,
            name: String::new(),
            service: String::new(),
            plan: String::new(),
            price: String::new(),
            currency: String::new(),
            pricing_idx: 0,
            official_price: None,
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
            balance: s.is_balance(),
            name: s.name.clone(),
            service: s.service.clone(),
            plan: s.plan.clone(),
            price: s.price.clone().unwrap_or_default(),
            currency: s.currency.clone(),
            pricing_idx: if s.pricing == "official_usd" { 1 } else { 0 },
            official_price: s.official_price.clone(),
            cycle_idx,
            start: s.start.clone(),
            expire: s.expire.clone(),
            auto_renew: s.auto_renew,
            note: s.note.clone(),
            error: String::new(),
        }
    }
}

struct Toast {
    msg: String,
    ok: bool,
    until: Instant,
}

enum CardAction {
    Renew(String),
    Edit(Subscription),
    Delete(String, String),
    /// M10：打开 API Key 设置弹窗（参数为服务名，如 "deepseek"）
    ApiKey(String),
}

/// API Key 设置弹窗表单（M10）：密码框输入，明文不落日志。
struct ApiKeyForm {
    service: String,
    input: String,
    error: String,
}

impl ApiKeyForm {
    fn new(service: &str) -> Self {
        ApiKeyForm {
            service: service.to_string(),
            input: String::new(),
            error: String::new(),
        }
    }
}

/// 官方美元标价弹窗表单（M11）：设官方 USD 价（pricing = official_usd），预填内置建议值。
struct PriceForm {
    sub_id: String,
    name: String,
    input: String,
    error: String,
}

impl PriceForm {
    fn for_sub(s: &Subscription) -> Self {
        let suggest = cost::suggested_official_price(&s.service, &s.plan, &s.name);
        PriceForm {
            sub_id: s.id.clone(),
            name: s.name.clone(),
            input: s
                .official_price
                .clone()
                .or_else(|| suggest.map(|v| v.to_string()))
                .unwrap_or_default(),
            error: String::new(),
        }
    }
}

/// 顶部视图切换（M7）：订阅列表 / 花费报表。
#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Subs,
    Cost,
}

/// 汇率编辑弹窗表单（M7）。
struct RateForm {
    currency: String,
    rate: String,
    as_of: String,
    source: String,
    error: String,
}

impl RateForm {
    fn new(currency: &str, rate: &str, as_of: &str, source: &str) -> Self {
        RateForm {
            currency: currency.to_string(),
            rate: rate.to_string(),
            as_of: as_of.to_string(),
            source: source.to_string(),
            error: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// 应用状态
// ---------------------------------------------------------------------------

pub struct GuiApp {
    db: Db,
    filter: Filter,
    query: String,
    /// 当前视图（M7：订阅 / 花费）；切换不丢筛选与搜索状态。
    view: View,
    /// 手动维护的汇率表（M7）。
    rates: cost::RateTable,
    /// 汇率表是否已存在（不存在时提示去创建）。
    rates_exists: bool,
    /// 汇率编辑弹窗（M7）。
    rate_form: Option<RateForm>,
    form: Option<FormState>,
    /// API Key 设置弹窗（M10）。
    key_form: Option<ApiKeyForm>,
    /// 官方美元标价弹窗（M11）。
    price_form: Option<PriceForm>,
    confirm_delete: Option<(String, String)>,
    toast: Option<Toast>,
    last_focused: Option<bool>,
    /// 「同步账号」子进程（`costCraft sync`）结果接收端；Some 表示同步进行中
    sync_rx: Option<Receiver<(bool, String)>>,
    /// 本次在跑的同步是否由自动同步触发（决定 toast 文案「已自动同步：… / 自动同步失败：…」）
    sync_auto: bool,
    /// 上一次自动同步到期检查时间（`None` = 启动后尚未检查，立刻查一次）
    last_auto_check: Option<Instant>,
    /// 最近一次自动同步尝试 / 失败的时间（失败冷却 30 分钟用）
    last_auto_attempt: Option<Instant>,
    /// 最近一次同步是否失败（失败后进入冷却；成功或手动成功后清除）
    auto_failed: bool,
    /// M12 托盘：窗口状态（显示中 / 等图标确认 / 已隐藏到托盘 / 恢复中防抖，状态机见 `tray::tray_step`）
    tray_state: tray::TrayState,
    /// M12 托盘控制器（首次最小化时惰性启动；预览模式 / 非 Windows 恒为 None）
    tray: Option<tray::TrayController>,
    /// M12 托盘：最近一次隐藏请求失败/超时已回退普通最小化 → 等窗口恢复（视口不再报 `Some(true)`）才允许再次发起，
    /// 避免窗口停在最小化状态期间反复重试（刷日志 / 事后突然藏窗口）
    tray_fallback: bool,
    /// M14：× 触发的「收进托盘」请求待喂给状态机（一次性）。
    tray_close_pending: bool,
    /// M14：当前 Hiding 尝试由 × 触发（失败/超时应放行关闭，而不是回退最小化）。
    tray_from_close: bool,
    /// M14：我们主动发起的关闭（托盘「退出」或托盘不可用时的回退），此时不再拦截关闭请求。
    tray_closing: bool,
    /// M15：带 `--tray` 启动时待喂给状态机的一次性请求（窗口以不可见方式创建）。
    tray_start_hidden: bool,
    /// M15：当前 Hiding 尝试由 `--tray` 启动触发（失败/超时应改为显示窗口，而不是回退或退出）。
    tray_from_start: bool,
    icon_tex: TextureHandle,
}

impl GuiApp {
    fn new(icon_tex: TextureHandle, start_hidden: bool) -> Self {
        let mut app = GuiApp {
            db: Db::default(),
            filter: Filter::All,
            query: String::new(),
            view: View::Subs,
            rates: cost::RateTable::default(),
            rates_exists: false,
            rate_form: None,
            form: None,
            key_form: None,
            price_form: None,
            confirm_delete: None,
            toast: None,
            last_focused: None,
            sync_rx: None,
            sync_auto: false,
            last_auto_check: None,
            last_auto_attempt: None,
            auto_failed: false,
            tray_state: tray::TrayState::Visible,
            tray: None,
            tray_fallback: false,
            tray_close_pending: false,
            tray_from_close: false,
            tray_closing: false,
            tray_start_hidden: start_hidden,
            tray_from_start: false,
            icon_tex,
        };
        match model::load_db() {
            Ok(db) => app.db = db,
            Err(e) => app.set_toast(e, false),
        }
        match cost::load_rates() {
            Ok(Some(t)) => {
                app.rates = t;
                app.rates_exists = true;
            }
            Ok(None) => {}
            Err(e) => app.set_toast(e, false),
        }
        // 开发开关（截图核对用，不影响正常启动）
        if let Ok(v) = std::env::var("COSTCRAFT_GUI_PREVIEW") {
            match v.as_str() {
                "add" => app.form = Some(FormState::new()),
                "edit" => {
                    if let Some(s) = app.db.subscriptions.first() {
                        app.form = Some(FormState::from_sub(s));
                    }
                }
                "editbal" => {
                    // 截图核对用：打开第一条余额型记录的编辑弹窗
                    if let Some(s) = app.db.subscriptions.iter().find(|s| s.is_balance()) {
                        app.form = Some(FormState::from_sub(s));
                    }
                }
                "confirm" => {
                    if let Some(s) = app.db.subscriptions.first() {
                        app.confirm_delete = Some((s.id.clone(), s.name.clone()));
                    }
                }
                "apikey" => {
                    // 截图核对用：打开 DeepSeek API Key 设置弹窗（带已存 key 的脱敏提示）
                    app.key_form = Some(ApiKeyForm::new("deepseek"));
                }
                "price" => {
                    // 截图核对用：打开第一条订阅型记录的「官方美元标价」弹窗（预填建议值）
                    if let Some(s) = app.db.subscriptions.iter().find(|s| !s.is_balance()) {
                        app.price_form = Some(PriceForm::for_sub(s));
                    }
                }
                "cost" => {
                    // 截图核对用：直接进入花费视图
                    app.view = View::Cost;
                }
                "cost_rate" => {
                    // 截图核对用：花费视图 + 汇率编辑弹窗
                    app.view = View::Cost;
                    let (cur, r) = app
                        .rates
                        .rates
                        .iter()
                        .next()
                        .map(|(c, r)| (c.clone(), r.rate.clone()))
                        .unwrap_or_else(|| (String::new(), String::new()));
                    app.rate_form = Some(RateForm::new(&cur, &r, "2026-12-29", "manual"));
                }
                "toast" => app.set_toast("同步完成：共 5 条（新增 0，更新 0，未变 5）", true),
                "toast_err" => app.set_toast("同步失败：等待 ChatGPT 账单页超时（240 秒；请在窗口里完成登录后重试）（本地数据未改动）", false),
                "formerr" => {
                    let mut f = FormState::new();
                    f.name = "ChatGPT Plus".into();
                    f.expire = "2026-13-40".into();
                    f.error = "到期日格式无效：应为 YYYY-MM-DD 且是真实日期".into();
                    app.form = Some(f);
                }
                _ => {}
            }
        }
        if let Ok(q) = std::env::var("COSTCRAFT_GUI_QUERY") {
            app.query = q;
        }
        app
    }

    fn set_toast(&mut self, msg: impl Into<String>, ok: bool) {
        self.toast = Some(Toast {
            msg: msg.into(),
            ok,
            until: Instant::now() + TOAST_DURATION,
        });
    }

    fn reload(&mut self) {
        match model::load_db() {
            Ok(db) => {
                self.db = db;
                self.set_toast("已刷新", true);
            }
            Err(e) => self.set_toast(e, false),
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
        let today = today();
        if form.balance {
            // 余额型记录（DeepSeek 等）：余额/累计消费/币种由同步更新，这里只允许改名称、服务商、备注
            if let Some(id) = &form.id {
                let Some(sub) = self.db.subscriptions.iter_mut().find(|s| &s.id == id) else {
                    return Err(format!("找不到订阅 #{}", id));
                };
                sub.name = name;
                sub.service = form.service.trim().to_string();
                sub.note = form.note.trim().to_string();
                sub.updated_at = today;
                model::save_db(&self.db)?;
                return Ok(());
            }
            return Err("余额型记录由同步生成，不能手动新增".into());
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
        // M11：计价基准（订阅型才可设官方美元标价）
        let (pricing, official_price) = if form.pricing_idx == 1 {
            let op = form.official_price.clone().unwrap_or_default();
            let op = op.trim().to_string();
            if op.is_empty() {
                return Err("已选官方美元标价：请填写 USD 金额（如 20.00）".into());
            }
            match crate::cost::parse_price_cents(&op) {
                Some(_) => ("official_usd".to_string(), Some(op)),
                None => return Err("官方美元标价需为 USD 数字（如 20.00）".into()),
            }
        } else {
            (String::new(), None)
        };
        let anchor = date::parse(&expire).map(|(_, _, d)| d);
        if let Some(id) = &form.id {
            let Some(sub) = self.db.subscriptions.iter_mut().find(|s| &s.id == id) else {
                return Err(format!("找不到订阅 #{}", id));
            };
            sub.name = name;
            sub.service = form.service.trim().to_string();
            sub.plan = form.plan.trim().to_string();
            sub.price = price_opt;
            sub.currency = form.currency.trim().to_uppercase();
            sub.pricing = pricing;
            sub.official_price = official_price;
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
                kind: String::new(),
                balance: None,
                total_spent: None,
                balance_granted: None,
                balance_topup: None,
                plan: form.plan.trim().to_string(),
                price: price_opt,
                currency: form.currency.trim().to_uppercase(),
                pricing,
                official_price,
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
            self.set_toast(format!("找不到订阅 #{}", id), false);
            return;
        };
        if sub.is_balance() {
            self.set_toast("余额型记录无需续费，可重新同步或编辑", false);
            return;
        }
        let Some(cycle) = sub.cycle else {
            self.set_toast("该记录未设置周期，请点「编辑」直接改到期日", false);
            return;
        };
        let Some(months) = cycle.months() else {
            self.set_toast("一次性订阅不能按周期续费，请点「编辑」改到期日", false);
            return;
        };
        let old = sub.expire.clone();
        let anchor = sub.anchor_day.or_else(|| date::parse(&old).map(|(_, _, d)| d));
        let Some(new_expire) = date::add_months(&old, months, anchor) else {
            self.set_toast("到期日无法解析，请先编辑修正", false);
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
            Ok(_) => self.set_toast(format!("已记录续费：{}  {} → {}", name, old, new_expire), true),
            Err(e) => self.set_toast(e, false),
        }
    }

    /// 在后台线程以子进程方式运行 `costCraft sync`（WebView2 窗口由子进程自己开），
    /// 不阻塞桌面端事件循环；结果经 mpsc 回传，主线程刷新列表并 toast。
    /// `auto = true` 表示由自动同步（启动/每 24h 到期）触发：toast 用自动语义，失败后进入 30 分钟冷却。
    fn start_sync(&mut self, ctx: &egui::Context, auto: bool) {
        if self.sync_rx.is_some() {
            return;
        }
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                if auto {
                    self.auto_failed = true;
                    self.last_auto_attempt = Some(Instant::now());
                }
                self.set_toast(format!("无法定位程序路径: {}", e), false);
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
        self.sync_auto = auto;
        if auto {
            self.last_auto_attempt = Some(Instant::now());
            self.set_toast(
                "正在自动同步（上次同步已超 24 小时），请在窗口中完成登录（如已登录会自动读取并关闭）",
                true,
            );
        } else {
            self.set_toast("正在同步，请在窗口中完成登录（如已登录会自动读取并关闭）", true);
        }
    }

    /// M6 自动同步：启动后先检查一次（`last_auto_check == None`），之后约每 60 秒检查一次；
    /// 仅在 `sync_due(last_sync_ts, now)`、不在同步中、且不在失败冷却期时触发（走与手动相同的子进程 sync）。
    /// 预览模式（`COSTCRAFT_GUI_PREVIEW` 存在，截图/演示用）不自动触发；用 `request_repaint_after` 定时唤醒，不忙等。
    fn maybe_auto_sync(&mut self, ctx: &egui::Context) {
        if std::env::var_os("COSTCRAFT_GUI_PREVIEW").is_some() {
            return;
        }
        let interval = Duration::from_secs(AUTO_SYNC_CHECK_SECS);
        let elapsed = self.last_auto_check.map(|t| t.elapsed()).unwrap_or(interval);
        ctx.request_repaint_after(
            interval
                .saturating_sub(elapsed)
                .max(Duration::from_millis(200)),
        );
        if elapsed < interval {
            return;
        }
        self.last_auto_check = Some(Instant::now());
        if self.sync_rx.is_some() {
            return; // 已有同步在跑（手动或自动），跳过
        }
        if self.auto_failed {
            if let Some(t) = self.last_auto_attempt {
                if t.elapsed() < AUTO_SYNC_RETRY_COOLDOWN {
                    return; // 失败冷却中：本次运行内至少 30 分钟不再自动重试
                }
            }
        }
        // 以磁盘上的 last_sync_ts 为准（CLI / 子进程同步成功后磁盘会更新）
        let last_ts = match model::load_db() {
            Ok(db) => db.last_sync_ts,
            Err(_) => return,
        };
        if !model::sync_due(last_ts, model::now_unix()) {
            return;
        }
        self.start_sync(ctx, true);
    }

    /// M12 托盘：每帧处理（在 `App::logic` 里调用——窗口可见时先于 `ui`，隐藏到托盘期间 eframe 只跑 `logic`）。
    /// 1) 收取托盘线程事件（图标结果 `IconResult` / 恢复 `Show` / 退出 `Quit`，不阻塞）；
    /// 2) 状态机（纯函数 `tray::tray_step`，传入 `Instant::now()`）：
    ///    - `Visible` + 被最小化 → `Hiding`：**本帧绝不隐藏窗口**，只请求托盘线程添加图标（`show_icon`）；
    ///    - `Hiding` + `IconResult { ok: true }`（图标确认添加成功）→ `Hidden` + `Visible(false)` 隐藏窗口；
    ///    - `Hiding` + `IconResult { ok: false }` 或超过 `ICON_CONFIRM_TIMEOUT` 无结果 → 回 `Visible`、不隐藏
    ///      （回退普通最小化：窗口留在任务栏可点回，不弹任何 UI，只写诊断日志）；
    ///    - 失败回退后等窗口先被恢复（视口不再报 `Some(true)`）才允许再次发起（`tray_fallback`），避免停在
    ///      最小化期间反复重试；托盘线程 / 隐藏窗口已创建则复用；
    /// 3) `Show` → `Visible(true)` + `Minimized(false)` + `Focus` 恢复并聚焦，状态置 `Restoring { since }` 防抖
    ///    （等视口明确回报一次 `Some(false)` 或 `RESTORE_GRACE` 超时前忽略残留 `minimized == Some(true)`）；
    ///    `Quit` → 关掉托盘线程（NIM_DELETE）再发 `Close` 让 eframe 正常退出（不拦截关闭）。
    /// `COSTCRAFT_GUI_PREVIEW`（截图/演示模式）与非 Windows 整体禁用；诊断日志始终写 `<数据目录>/tray-debug.log`。
    fn tray_tick(&mut self, ctx: &egui::Context) {
        if std::env::var_os("COSTCRAFT_GUI_PREVIEW").is_some() || !tray::supported() {
            return;
        }
        // 0) 托盘线程 → GUI 线程事件（不阻塞）
        let mut icon_result: Option<bool> = None;
        let mut show = false;
        let mut quit = false;
        if let Some(tray) = &self.tray {
            while let Some(ev) = tray.poll() {
                match ev {
                    tray::TrayEvent::IconResult { ok } => icon_result = Some(ok),
                    tray::TrayEvent::Show => show = true,
                    tray::TrayEvent::Quit => quit = true,
                }
            }
        }
        if let Some(ok) = icon_result {
            tray::log_line(&format!(
                "GUI 收到 IconResult ok={} 当前状态={:?}",
                ok, self.tray_state
            ));
        }

        // 0.5) M14：拦截窗口关闭按钮（×）——× = 收进托盘；真正退出走托盘右键「退出」
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.tray_closing {
                tray::log_line("GUI 收到关闭请求（主动关闭中）：放行，不拦截");
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                tray::log_line("GUI 拦截关闭请求（×）：改为收进托盘（已发 CancelClose）");
                if matches!(self.tray_state, tray::TrayState::Visible) {
                    self.tray_close_pending = true;
                }
            }
        }

        // 1) 状态机（纯函数）
        let prev = self.tray_state;
        let minimized = ctx.input(|i| i.viewport().minimized);
        // 失败/超时回退普通最小化后：视口先不再报 Some(true)（窗口被用户恢复）才允许再次发起托盘隐藏请求
        if minimized != Some(true) {
            self.tray_fallback = false;
        }
        let effective = if self.tray_fallback { None } else { minimized };
        let close_trigger = self.tray_close_pending && matches!(prev, tray::TrayState::Visible);
        if close_trigger {
            self.tray_close_pending = false;
        }
        let start_trigger = self.tray_start_hidden && matches!(prev, tray::TrayState::Visible);
        if start_trigger {
            self.tray_start_hidden = false;
        }
        let input = match (prev, icon_result) {
            (tray::TrayState::Hiding { .. }, Some(ok)) => tray::TrayInput::IconResult { ok },
            _ if close_trigger => tray::TrayInput::CloseRequested,
            _ if start_trigger => tray::TrayInput::StartHidden,
            _ => tray::TrayInput::Minimized(effective),
        };
        let now = Instant::now();
        let step = tray::tray_step(prev, input, now);
        self.tray_state = step.next;
        match (prev, step.next, input) {
            // ① Visible + Some(true) → Hiding：本帧不隐藏窗口，只请求托盘线程添加图标（等 IconResult 确认）
            (tray::TrayState::Visible, tray::TrayState::Hiding { .. }, _) => {
                tray::log_line(&format!(
                    "GUI 状态机 Visible+minimized={:?} → Hiding：请求显示托盘图标（本帧不隐藏窗口，等 IconResult 确认）",
                    minimized
                ));
                self.tray_from_close = close_trigger;
                self.tray_from_start = start_trigger;
                let ready = {
                    let tray = self
                        .tray
                        .get_or_insert_with(|| tray::TrayController::start(ctx.clone()));
                    if tray.ready() {
                        tray.show_icon();
                        true
                    } else {
                        false
                    }
                };
                if !ready {
                    self.tray_state = tray::TrayState::Visible;
                    if self.tray_from_start {
                        // M15：`--tray` 启动但托盘线程起不来 → 必须把窗口显示出来，否则用户看不到也点不到
                        self.tray_from_start = false;
                        tray::log_line("托盘线程未就绪且本次为 --tray 启动：改为显示窗口");
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    } else if self.tray_from_close {
                        // M14：× 触发但托盘线程起不来 → 放行关闭，避免把用户困在窗口里
                        self.tray_from_close = false;
                        self.tray_closing = true;
                        tray::log_line("托盘线程未就绪且本次由 × 触发：放行关闭（正常退出）");
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        // 托盘线程 / 隐藏窗口没起来（极端情况）：不隐藏，回退系统默认最小化到任务栏
                        self.tray_fallback = true;
                        tray::log_line("托盘线程未就绪：放弃隐藏窗口，回退系统默认最小化到任务栏");
                    }
                }
            }
            // ② Hiding + IconResult{ok:true} → Hidden：图标确认添加成功，此刻才真正隐藏窗口
            (tray::TrayState::Hiding { .. }, tray::TrayState::Hidden, _) => {
                let from_close = self.tray_from_close;
                let from_start = self.tray_from_start;
                self.tray_from_close = false;
                self.tray_from_start = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                tray::log_line(&format!(
                    "GUI 状态机 Hiding+IconResult(ok=true) → Hidden：托盘图标已确认添加，执行隐藏窗口 Visible(false)（由{}触发）",
                    if from_close {
                        "× 关闭按钮"
                    } else if from_start {
                        "--tray 启动"
                    } else {
                        "最小化"
                    }
                ));
            }
            // ③ Hiding + IconResult{ok:false} → Visible：添加失败，回退普通最小化，不隐藏窗口
            (
                tray::TrayState::Hiding { .. },
                tray::TrayState::Visible,
                tray::TrayInput::IconResult { ok },
            ) => {
                if self.tray_from_start {
                    // M15：`--tray` 启动但图标加不上 → 必须显示窗口，否则用户既看不到也点不到
                    self.tray_from_start = false;
                    tray::log_line(&format!(
                        "GUI 状态机 --tray 启动的 Hiding+IconResult(ok={}) → 托盘不可用：改为显示窗口",
                        ok
                    ));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                } else if self.tray_from_close {
                    // M14：× 触发但图标加不上 → 放行关闭（否则窗口既关不掉也进不了托盘）
                    self.tray_from_close = false;
                    self.tray_closing = true;
                    tray::log_line(&format!(
                        "GUI 状态机 × 触发的 Hiding+IconResult(ok={}) → 托盘不可用：放行关闭（正常退出）",
                        ok
                    ));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    self.tray_fallback = true;
                    tray::log_line(&format!(
                        "GUI 状态机 Hiding+IconResult(ok={}) → Visible：托盘图标添加失败，不隐藏窗口（回退普通最小化到任务栏）",
                        ok
                    ));
                }
            }
            // ④ Hiding + 超过 ICON_CONFIRM_TIMEOUT 仍无结果 → Visible：超时兜底，不隐藏窗口
            (tray::TrayState::Hiding { .. }, tray::TrayState::Visible, _) => {
                if self.tray_from_start {
                    self.tray_from_start = false;
                    tray::log_line("GUI 状态机 --tray 启动的 Hiding 超时（ICON_CONFIRM_TIMEOUT）→ 托盘不可用：改为显示窗口");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                } else if self.tray_from_close {
                    self.tray_from_close = false;
                    self.tray_closing = true;
                    tray::log_line("GUI 状态机 × 触发的 Hiding 超时（ICON_CONFIRM_TIMEOUT）→ 托盘不可用：放行关闭（正常退出）");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    self.tray_fallback = true;
                    tray::log_line("GUI 状态机 Hiding 超时（ICON_CONFIRM_TIMEOUT）→ Visible：放弃隐藏窗口（回退普通最小化到任务栏）");
                }
            }
            _ => {}
        }
        // 非 Hiding 态收到 IconResult（晚到 / 重复）：不改状态机；若图标已加上但窗口不在托盘隐藏态，
        // 让托盘线程移除，避免孤儿图标（例如超时兜底之后才到达的 ok=true）
        if let Some(ok) = icon_result {
            if !matches!(prev, tray::TrayState::Hiding { .. }) {
                tray::log_line(&format!(
                    "GUI 忽略非 Hiding 态的 IconResult ok={}（prev={:?}）",
                    ok, prev
                ));
                if ok && !matches!(self.tray_state, tray::TrayState::Hidden) {
                    if let Some(tray) = &self.tray {
                        tray.hide_icon();
                    }
                }
            }
        }

        // 2) 恢复 / 退出
        if show {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            // 防抖：不直接回 Visible——等视口明确报一次 Some(false)（或 RESTORE_GRACE 超时）才离开恢复态
            self.tray_state = tray::TrayState::Restoring {
                since: Instant::now(),
            };
            tray::log_line(
                "GUI 收到 Show：恢复窗口并聚焦（Visible(true)+Minimized(false)+Focus），进入 Restoring 防抖",
            );
        }
        if quit {
            self.tray_closing = true; // 主动关闭：不再拦截随后的关闭请求
            tray::log_line("GUI 收到 Quit：关闭托盘线程（NIM_DELETE）并发 ViewportCommand::Close 正常退出");
            if let Some(tray) = self.tray.take() {
                tray.shutdown(); // 隐藏窗口 WM_CLOSE → WM_DESTROY：NIM_DELETE + PostQuitMessage，托盘线程退出
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close); // 正常关窗退出（不 CancelClose）
        }
    }

    /// 非阻塞收取同步子进程结果；结束后刷新列表并 toast。
    /// 成功 → 清除失败冷却；失败（手动或自动）→ 进入 30 分钟自动重试冷却。
    /// 自动触发时 toast 用自动语义：成功「已自动同步：共 N 条（…）」/ 失败「自动同步失败：…」。
    fn poll_sync(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.sync_rx else {
            return;
        };
        match rx.try_recv() {
            Ok((ok, msg)) => {
                self.sync_rx = None;
                let was_auto = self.sync_auto;
                self.sync_auto = false;
                let (mut ok, mut msg) = (ok, msg);
                if ok {
                    match model::load_db() {
                        Ok(db) => self.db = db,
                        Err(e) => {
                            ok = false;
                            msg = format!("同步失败：{}", e);
                        }
                    }
                }
                if ok {
                    self.auto_failed = false;
                    self.last_auto_attempt = None;
                } else {
                    self.auto_failed = true;
                    self.last_auto_attempt = Some(Instant::now());
                }
                if was_auto {
                    if ok {
                        let body = msg.strip_prefix("同步完成：").unwrap_or(msg.as_str()).to_string();
                        self.set_toast(format!("已自动同步：{}", body), true);
                    } else {
                        let body = msg.strip_prefix("同步失败：").unwrap_or(msg.as_str()).to_string();
                        self.set_toast(format!("自动同步失败：{}", body), false);
                    }
                } else {
                    self.set_toast(msg, ok);
                }
            }
            Err(TryRecvError::Empty) => {
                // 同步中：定时重绘，等待子进程结束
                ctx.request_repaint_after(Duration::from_millis(150));
            }
            Err(TryRecvError::Disconnected) => {
                self.sync_rx = None;
                self.auto_failed = true;
                self.last_auto_attempt = Some(Instant::now());
                if self.sync_auto {
                    self.sync_auto = false;
                    self.set_toast("自动同步失败：同步进程异常结束", false);
                } else {
                    self.set_toast("同步进程异常结束", false);
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // 界面区块
    // -----------------------------------------------------------------------

    /// 顶栏：应用图标 + 品牌名 + 小徽标；右侧 刷新（幽灵）/ 同步账号（次要）/ ＋ 新增订阅（主按钮）。
    fn top_bar(&mut self, ui: &mut Ui, p: &Palette, ctx: &egui::Context) {
        // 副标题行：本地存储小徽标 + 「上次同步 YYYY-MM-DD HH:MM」（空则 —，M6）
        let last_sync = if self.db.last_sync_at.trim().is_empty() {
            "—".to_string()
        } else {
            self.db.last_sync_at.trim().to_string()
        };
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 54.0),
            egui::Layout::left_to_right(Align::Center),
            |ui| {
                let icon = egui::load::SizedTexture::new(self.icon_tex.id(), Vec2::new(38.0, 38.0));
                let _ = ui.add(egui::Image::new(icon).corner_radius(10));
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.label(btxt("costCraft", 24.0, p.ink));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        egui::Frame::new()
                            .fill(p.chip_bg)
                            .corner_radius(6)
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 3.0, p.green);
                                    ui.label(rtxt("本地存储 · 数据不上传", 11.0, p.sub));
                                });
                            });
                        ui.label(rtxt(format!("上次同步 {}", last_sync), 11.0, p.muted));
                    });
                });
                ui.add_space(14.0);
                // M7 视图切换：订阅 / 花费（切视图不丢筛选与搜索状态）
                let mut view_idx = if self.view == View::Cost { 1 } else { 0 };
                segmented(ui, p, &["订阅", "花费"], &mut view_idx, "view_toggle");
                self.view = if view_idx == 1 { View::Cost } else { View::Subs };
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "＋ 新增订阅", BtnKind::Primary, true) {
                        self.form = Some(FormState::new());
                    }
                    ui.add_space(4.0);
                    let syncing = self.sync_rx.is_some();
                    let sync_label = if syncing { "同步中…" } else { "同步账号" };
                    if button(ui, sync_label, BtnKind::Secondary, !syncing) {
                        self.start_sync(ctx, false);
                    }
                    ui.add_space(4.0);
                    if button(ui, "刷新", BtnKind::Ghost, true) {
                        self.reload();
                    }
                });
            },
        );
    }

    /// 6 张可点 KPI 统计卡：色点 + 小标签 + 大号粗体数字；点击切换筛选，选中主色描边 + 浅底。
    /// 前 5 张为订阅四态（不含余额型），第 6 张「余额」= 余额型记录条数（DeepSeek 等）。
    #[allow(clippy::too_many_arguments)]
    fn kpi_row(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        total: usize,
        expired: usize,
        due_today: usize,
        soon: usize,
        normal: usize,
        balance_n: usize,
    ) {
        let items: [(Filter, usize, Color32); 6] = [
            (Filter::All, total, p.accent),
            (Filter::Expired, expired, p.red),
            (Filter::DueToday, due_today, p.accent),
            (Filter::Soon, soon, p.amber),
            (Filter::Normal, normal, p.green),
            (Filter::Balance, balance_n, p.teal),
        ];
        let gap = 10.0;
        let avail = ui.available_width();
        let w = ((avail - gap * 5.0) / 6.0).floor();
        let h = 82.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (f, value, color) in items {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
                let selected = self.filter == f;
                let hovered = resp.hovered();
                let painter = ui.painter().clone();
                let fill = if selected {
                    p.accent_soft
                } else if hovered {
                    Color32::from_rgb(248, 250, 254)
                } else {
                    p.card
                };
                let stroke = if selected {
                    Stroke::new(1.5, p.accent)
                } else if hovered {
                    Stroke::new(1.0, p.border_hover)
                } else {
                    Stroke::new(1.0, p.border)
                };
                painter.add(card_shadow().as_shape(rect, CornerRadius::same(14)));
                painter.rect_filled(rect, CornerRadius::same(14), fill);
                painter.rect_stroke(rect, CornerRadius::same(14), stroke, StrokeKind::Inside);
                let x = rect.left() + 14.0;
                painter.circle_filled(Pos2::new(x + 4.0, rect.top() + 23.0), 4.0, color);
                painter.text(
                    Pos2::new(x + 15.0, rect.top() + 23.0),
                    Align2::LEFT_CENTER,
                    f.label(),
                    f_reg(12.0),
                    if selected { p.ink } else { p.sub },
                );
                let num_col = if value == 0 && !selected { p.muted } else { p.ink };
                painter.text(
                    Pos2::new(x, rect.top() + 56.0),
                    Align2::LEFT_CENTER,
                    value.to_string(),
                    f_bold(28.0),
                    num_col,
                );
                if hovered {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    self.filter = f;
                }
            }
        });
    }

    /// 工具行：左＝分段筛选 + 搜索框；右＝「N 条」+ 今天日期。
    fn toolbar(&mut self, ui: &mut Ui, p: &Palette, today: &str, shown: usize) {
        ui.horizontal(|ui| {
            let mut idx = self.filter.index();
            segmented(ui, p, &["全部", "已过期", "今天到期", "临期", "正常", "余额"], &mut idx, "filter_seg");
            self.filter = Filter::from_index(idx);
            ui.add_space(6.0);
            search_box(ui, p, &mut self.query);
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.label(rtxt(format!("今天 {}", today), 12.0, p.sub));
                ui.add_space(6.0);
                ui.label(rtxt(format!("{} 条", shown), 12.0, p.sub));
            });
        });
    }

    fn list_area(&mut self, ui: &mut Ui, p: &Palette, rows: &[(Subscription, i64)], total: usize) {
        if total == 0 {
            self.empty_state(ui, p);
            return;
        }
        if rows.is_empty() {
            self.no_match_state(ui, p);
            return;
        }
        let mut renew_id: Option<String> = None;
        let mut edit_sub: Option<Subscription> = None;
        let mut del_req: Option<(String, String)> = None;
        let mut api_key_req: Option<String> = None;
        egui::ScrollArea::vertical()
            .id_salt("subs_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                for (s, days) in rows {
                    match record_card(ui, p, s, *days) {
                        Some(CardAction::Renew(id)) => renew_id = Some(id),
                        Some(CardAction::Edit(sub)) => edit_sub = Some(sub),
                        Some(CardAction::Delete(id, name)) => del_req = Some((id, name)),
                        Some(CardAction::ApiKey(svc)) => api_key_req = Some(svc),
                        None => {}
                    }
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
        if let Some(svc) = api_key_req {
            self.key_form = Some(ApiKeyForm::new(&svc));
        }
    }

    /// 空状态：插画感圆形「＋」+ 引导 + 主按钮。
    fn empty_state(&mut self, ui: &mut Ui, p: &Palette) {
        let h = ui.available_height().max(240.0);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), h),
            egui::Layout::top_down(Align::Center),
            |ui| {
                ui.add_space(64.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(88.0, 88.0), Sense::hover());
                let painter = ui.painter().clone();
                painter.add(
                    Shadow {
                        offset: [0, 6],
                        blur: 20,
                        spread: 0,
                        color: tint(p.accent, 34),
                    }
                    .as_shape(r, CornerRadius::same(26)),
                );
                painter.rect_filled(r, CornerRadius::same(26), p.accent_soft);
                let c = r.center();
                let st = Stroke::new(3.5, p.accent);
                painter.line_segment([c + Vec2::new(-14.0, 0.0), c + Vec2::new(14.0, 0.0)], st);
                painter.line_segment([c + Vec2::new(0.0, -14.0), c + Vec2::new(0.0, 14.0)], st);
                ui.add_space(20.0);
                ui.label(btxt("还没有订阅记录", 18.0, p.ink));
                ui.add_space(6.0);
                ui.label(rtxt("添加第一条订阅，开始跟踪到期日、续费状态与花费记录", 13.0, p.sub));
                ui.add_space(20.0);
                if button(ui, "＋ 新增第一条订阅", BtnKind::Primary, true) {
                    self.form = Some(FormState::new());
                }
            },
        );
    }

    /// 筛选/搜索无结果。
    fn no_match_state(&mut self, ui: &mut Ui, p: &Palette) {        let h = ui.available_height().max(220.0);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), h),
            egui::Layout::top_down(Align::Center),
            |ui| {
                ui.add_space(58.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(64.0, 64.0), Sense::hover());
                let painter = ui.painter().clone();
                painter.circle_filled(r.center(), 32.0, p.track);
                let c = r.center() + Vec2::new(-2.0, -2.0);
                let st = Stroke::new(2.4, p.muted);
                painter.circle_stroke(c, 9.5, st);
                painter.line_segment([c + Vec2::new(7.0, 7.0), c + Vec2::new(13.0, 13.0)], st);
                ui.add_space(16.0);
                ui.label(btxt("没有匹配的记录", 16.0, p.ink));
                ui.add_space(5.0);
                ui.label(rtxt("试试调整筛选条件，或清空搜索关键词", 12.5, p.sub));
                ui.add_space(16.0);
                if button(ui, "清除筛选", BtnKind::Secondary, true) {
                    self.filter = Filter::All;
                    self.query.clear();
                }
            },
        );
    }

    // -----------------------------------------------------------------------
    // M7 花费视图（多币种统一折算人民币 CNY）
    // -----------------------------------------------------------------------

    /// 花费视图整体：4 张 KPI 卡 + 按服务占比 + 逐条明细 + 余额型单列 + 汇率表。
    fn cost_view(&mut self, ui: &mut Ui, p: &Palette, today: &str) {
        let totals = cost::totals(&self.db.subscriptions, &self.rates, today);
        egui::ScrollArea::vertical()
            .id_salt("cost_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 14.0;
                self.cost_kpi_row(ui, p, &totals);
                self.cost_service_share(ui, p, &totals);
                self.cost_trend_chart(ui, p, today);
                self.cost_detail_table(ui, p, &totals);
                self.cost_balance_section(ui, p, &totals);
                self.cost_rates_section(ui, p);
            });
    }

    /// 4 张 KPI 卡：总月均 / 总年化 / 累计已花费 / 缺失汇率提示条数。
    fn cost_kpi_row(&mut self, ui: &mut Ui, p: &Palette, t: &cost::Totals) {
        let missing_label = if t.missing_currencies.is_empty() {
            "无".to_string()
        } else {
            format!("{} 条", t.missing_records)
        };
        let items: [(&str, String, Color32); 4] = [
            ("总月均（CNY）", cost::fmt_cny(t.total_monthly_cny), p.accent),
            ("总年化（CNY）", cost::fmt_cny(t.total_annual_cny), p.green),
            ("累计已花费（CNY）", cost::fmt_cny(t.total_spent_cny), p.amber),
            ("缺汇率记录", missing_label, if t.missing_currencies.is_empty() { p.teal } else { p.red }),
        ];
        let gap = 10.0;
        let avail = ui.available_width();
        let w = ((avail - gap * 3.0) / 4.0).floor();
        let h = 84.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (label, value, color) in items {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                let painter = ui.painter().clone();
                painter.add(card_shadow().as_shape(rect, CornerRadius::same(14)));
                painter.rect_filled(rect, CornerRadius::same(14), p.card);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(14),
                    Stroke::new(1.0, p.border),
                    StrokeKind::Inside,
                );
                let x = rect.left() + 14.0;
                painter.circle_filled(Pos2::new(x + 4.0, rect.top() + 23.0), 4.0, color);
                painter.text(
                    Pos2::new(x + 15.0, rect.top() + 23.0),
                    Align2::LEFT_CENTER,
                    label,
                    f_reg(12.0),
                    p.sub,
                );
                let val_col = if label == "缺汇率记录" && !t.missing_currencies.is_empty() {
                    p.red
                } else {
                    p.ink
                };
                painter.text(
                    Pos2::new(x, rect.top() + 55.0),
                    Align2::LEFT_CENTER,
                    value,
                    f_bold(26.0),
                    val_col,
                );
            }
        });
        if !t.missing_currencies.is_empty() {
            ui.add_space(8.0);
            egui::Frame::new()
                .fill(soft_of(p.red))
                .corner_radius(8)
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(rtxt(
                            format!(
                                "缺汇率 {}：相关记录已排除出汇总（不按 1:1 蒙混），请在下方汇率表补齐",
                                t.missing_currencies.join("、")
                            ),
                            12.0,
                            p.red,
                        ));
                    });
                });
        }
    }

    /// 「按服务占比」条形列表（纯色块 + 百分比）。
    fn cost_service_share(&mut self, ui: &mut Ui, p: &Palette, t: &cost::Totals) {
        section_title(ui, p, "按服务占比（按折合月均）");
        if t.per_service.is_empty() {
            ui.label(rtxt("暂无可折算的订阅型记录（缺价格 / 缺汇率的记录不计入）", 12.0, p.muted));
            return;
        }
        let name_w = 132.0f32;
        let amount_w = 110.0f32;
        let pct_w = 58.0f32;
        let bar_max = 300.0f32;
        let painter = ui.painter().clone();
        for s in &t.per_service {
            let bp = cost::share_basis_points(s.monthly_cny, t.total_monthly_cny);
            let ratio = bp as f32 / 10_000.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (nr, _) = ui.allocate_exact_size(Vec2::new(name_w, 24.0), Sense::hover());
                painter.text(
                    nr.left_center(),
                    Align2::LEFT_CENTER,
                    clip_text(&s.service, name_w, 12.5),
                    f_bold(12.5),
                    p.ink,
                );
                let bar_w = (ui.available_width() - amount_w - pct_w - 24.0).clamp(60.0, bar_max);
                let (br, _) = ui.allocate_exact_size(Vec2::new(bar_w, 10.0), Sense::hover());
                let br = Rect::from_min_size(
                    Pos2::new(br.left(), nr.center().y - 5.0),
                    Vec2::new(br.width(), 10.0),
                );
                painter.rect_filled(br, CornerRadius::same(5), p.track);
                if ratio > 0.0 {
                    let fw = (br.width() * ratio).max(3.0);
                    painter.rect_filled(
                        Rect::from_min_size(br.min, Vec2::new(fw, br.height())),
                        CornerRadius::same(5),
                        p.accent,
                    );
                }
                let (ar, _) = ui.allocate_exact_size(Vec2::new(amount_w, 24.0), Sense::hover());
                painter.text(
                    ar.right_center(),
                    Align2::RIGHT_CENTER,
                    cost::fmt_cny(s.monthly_cny),
                    f_bold(12.5),
                    p.ink,
                );
                let (pr, _) = ui.allocate_exact_size(Vec2::new(pct_w, 24.0), Sense::hover());
                painter.text(
                    pr.right_center(),
                    Align2::RIGHT_CENTER,
                    format!("{:.1}%", ratio * 100.0),
                    f_reg(12.0),
                    p.sub,
                );
            });
        }
    }

    /// 「支出趋势」区块（M8）：近 6 个月实际（主色实心条）+ 未来 6 个月预计（浅色描边条）月度柱状图。
    /// 金额（分）→ 展示层 `fmt_cny` 千分位；hover 显示精确值；余额型 / 一次性 / 缺汇率记录不计入。
    fn cost_trend_chart(&mut self, ui: &mut Ui, p: &Palette, today: &str) {
        section_title(ui, p, "支出趋势");
        let series = cost::monthly_series(&self.db.subscriptions, &self.rates, today, 6, 6);
        if !series.missing_currencies.is_empty() {
            ui.label(rtxt(
                format!(
                    "缺汇率 {}：相关记录未计入趋势（不按 1:1 蒙混），可在下方汇率表补齐",
                    series.missing_currencies.join("、")
                ),
                11.5,
                p.red,
            ));
        }
        let bars: Vec<(String, cost::Cents, bool)> = series
            .actual
            .iter()
            .map(|(k, v)| (k.clone(), *v, true))
            .chain(series.forecast.iter().map(|(k, v)| (k.clone(), *v, false)))
            .collect();
        if bars.is_empty() {
            ui.label(rtxt("暂无数据", 12.0, p.muted));
            return;
        }
        // 图例
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let painter = ui.painter().clone();
            let (r1, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
            painter.rect_filled(r1, CornerRadius::same(3), p.accent);
            ui.label(rtxt("实际（已扣费）", 11.0, p.sub));
            let (r2, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
            painter.rect_filled(r2, CornerRadius::same(3), tint(p.accent, 60));
            ui.label(rtxt("预计（按当前周期与汇率推算，自动续费假设）", 11.0, p.sub));
        });
        let n = bars.len() as f32;
        let gap = 6.0;
        let avail = ui.available_width();
        let bw = ((avail - gap * (n - 1.0)) / n).floor().max(10.0);
        let chart_w = bw * n + gap * (n - 1.0);
        let label_h = 16.0;
        let chart_h = 110.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(chart_w, chart_h + label_h), Sense::hover());
        let painter = ui.painter().clone();
        let base_y = rect.top() + chart_h;
        painter.line_segment(
            [Pos2::new(rect.left(), base_y), Pos2::new(rect.left() + chart_w, base_y)],
            Stroke::new(1.0, p.border),
        );
        let max_v = bars.iter().map(|b| b.1).max().unwrap_or(0);
        let pointer = ui.ctx().input(|i| i.pointer.latest_pos());
        for (i, (ym, v, is_actual)) in bars.iter().enumerate() {
            let x = rect.left() + i as f32 * (bw + gap);
            let short = format!("{}-{}", &ym[2..4], &ym[5..7]);
            let label_col = if *is_actual { p.sub } else { p.accent_hover };
            if *v <= 0 {
                // 零值月份：只画 x 轴标签
                painter.text(
                    Pos2::new(x + bw / 2.0, rect.top() + chart_h + label_h / 2.0),
                    Align2::CENTER_CENTER,
                    short,
                    f_reg(9.5),
                    p.muted,
                );
                continue;
            }
            let h = if max_v > 0 {
                ((*v as f32) / (max_v as f32)) * (chart_h - 26.0)
            } else {
                0.0
            }
            .max(3.0);
            let bar = Rect::from_min_size(Pos2::new(x, base_y - h), Vec2::new(bw, h));
            if *is_actual {
                painter.rect_filled(bar, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, p.accent);
            } else {
                painter.rect_filled(bar, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, tint(p.accent, 60));
                painter.rect_stroke(
                    bar,
                    CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 },
                    Stroke::new(1.0, p.accent),
                    StrokeKind::Inside,
                );
            }
            // 柱顶金额（千分位）
            painter.text(
                Pos2::new(x + bw / 2.0, bar.min.y - 3.0),
                Align2::CENTER_BOTTOM,
                cost::fmt_cny(*v),
                f_reg(9.5),
                if *is_actual { p.ink } else { p.accent_hover },
            );
            // hover 显示精确值（月 + 金额）
            if let Some(pos) = pointer {
                if bar.contains(pos) {
                    let tip = format!("{} {}", ym, cost::fmt_cny(*v));
                    let tsz = painter.layout_no_wrap(tip.clone(), f_reg(11.0), p.ink).size();
                    let tx = (pos.x - tsz.x / 2.0).max(rect.left());
                    let ty = (bar.min.y - tsz.y - 14.0).max(rect.top());
                    let tr = Rect::from_min_size(Pos2::new(tx, ty), tsz + Vec2::new(12.0, 8.0));
                    painter.rect_filled(
                        tr,
                        CornerRadius::same(6),
                        Color32::from_rgba_unmultiplied(20, 26, 46, 235),
                    );
                    painter.text(tr.center(), Align2::CENTER_CENTER, tip, f_reg(11.0), Color32::WHITE);
                }
            }
            painter.text(
                Pos2::new(x + bw / 2.0, rect.top() + chart_h + label_h / 2.0),
                Align2::CENTER_CENTER,
                short,
                f_reg(9.5),
                label_col,
            );
        }
        ui.add_space(6.0);
        ui.label(rtxt(
            "口径：实际 = 已扣费月份（含起始当月与今天已扣费）；预计 = 按当前周期与汇率推算（自动续费假设）；余额型与一次性不计入；缺汇率记录排除",
            11.0,
            p.muted,
        ));
    }

    /// 「逐条明细」表：名称 / 原价 / 币种 / 汇率 / 折合月均 / 折合年化 / 累计已花费。
    fn cost_detail_table(&mut self, ui: &mut Ui, p: &Palette, t: &cost::Totals) {
        section_title(ui, p, "逐条明细");
        if t.items.is_empty() {
            ui.label(rtxt("暂无订阅型记录", 12.0, p.muted));
            return;
        }
        let avail = ui.available_width();
        let gap = 12.0f32;
        let w_basis = 84.0f32; // 计价基准（官方 $20.00 / 实际）
        let w_actual = 110.0f32; // 实际扣款（同步价 + 币种）
        let w_rate = 68.0f32;
        let w_month = 96.0f32;
        let w_annual = 104.0f32;
        let w_spent = 104.0f32;
        let w_btn = 72.0f32; // 官方价按钮
        let fixed =
            w_basis + w_actual + w_rate + w_month + w_annual + w_spent + w_btn + gap * 7.0;
        let w_name = (avail - fixed).max(110.0);
        let header = [
            "名称",
            "计价",
            "实际扣款",
            "汇率",
            "折合月均",
            "折合年化",
            "累计已花费",
            "基准",
        ];
        let ws = [
            w_name, w_basis, w_actual, w_rate, w_month, w_annual, w_spent, w_btn,
        ];
        let aligns = [false, false, true, false, true, true, true, true];
        // 表头（painter 版，与原 table_row 视觉一致）
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (i, h) in header.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ws[i], 18.0), Sense::hover());
                ui.painter().text(
                    if aligns[i] {
                        r.right_center()
                    } else {
                        r.left_center()
                    },
                    if aligns[i] {
                        Align2::RIGHT_CENTER
                    } else {
                        Align2::LEFT_CENTER
                    },
                    *h,
                    f_reg(11.5),
                    p.muted,
                );
            }
        });
        let line_rect = Rect::from_min_size(
            Pos2::new(ui.min_rect().left(), ui.min_rect().bottom() + 2.0),
            Vec2::new(avail, 1.0),
        );
        ui.painter().rect_filled(line_rect, 0.0, p.border);
        ui.add_space(6.0);
        for it in &t.items {
            // M11：计价基准列——官方 $20.00（主色）/ 官方价未设置（琥珀）/ 实际
            let (basis, basis_col, basis_bold) = if it.official_priced {
                (
                    format!("官方 ${}", it.official_price_raw.clone().unwrap_or_default()),
                    p.accent,
                    true,
                )
            } else if it.note.contains("官方价未设置") {
                ("官方价未设置".to_string(), p.amber, false)
            } else {
                ("实际".to_string(), p.sub, false)
            };
            // 实际扣款列 = 记录自身价格 + 币种（官方计价时为同步价，仅参考）
            let actual = if it.price_raw.trim().is_empty() {
                "-".to_string()
            } else if it.currency.is_empty() {
                it.price_raw.trim().to_string()
            } else {
                format!("{} {}", it.price_raw.trim(), it.currency)
            };
            let actual_col = if it.official_priced { p.muted } else { p.ink };
            let rate = match it.rate_fixed {
                Some(f) => cost::format_rate_fixed(f),
                None => {
                    if it.note.starts_with("缺汇率") || it.note.starts_with("缺币种") {
                        "缺汇率".to_string()
                    } else {
                        "—".to_string()
                    }
                }
            };
            let m = it
                .monthly_cny
                .map(cost::fmt_cny)
                .unwrap_or_else(|| "—".to_string());
            let a = it
                .annual_cny
                .map(cost::fmt_cny)
                .unwrap_or_else(|| "—".to_string());
            let sp = it
                .spent_cny
                .map(cost::fmt_cny)
                .unwrap_or_else(|| "—".to_string());
            let name = format!("#{} {}", it.id, it.name);
            let row_h = 30.0f32;
            let mut basis_clicked = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let texts: [(String, f32, Color32, bool, bool); 7] = [
                    (clip_text(&name, w_name, 12.5), w_name, p.ink, true, false),
                    (clip_text(&basis, w_basis, 12.0), w_basis, basis_col, basis_bold, false),
                    (clip_text(&actual, w_actual, 12.0), w_actual, actual_col, false, true),
                    (rate, w_rate, p.sub, false, false),
                    (m, w_month, p.ink, true, true),
                    (a, w_annual, p.sub, false, true),
                    (sp, w_spent, p.sub, false, true),
                ];
                for (txt, w, col, bold, right) in texts {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::hover());
                    let font = if bold { f_bold(12.0) } else { f_reg(12.0) };
                    ui.painter().text(
                        if right { r.right_center() } else { r.left_center() },
                        if right {
                            Align2::RIGHT_CENTER
                        } else {
                            Align2::LEFT_CENTER
                        },
                        txt,
                        font,
                        col,
                    );
                }
                // 官方价按钮（订阅型行才有；已设置显示对勾）
                let had = it.official_priced;
                let label = if had { "官方价 ✓" } else { "官方价" };
                let kind = if had { BtnKind::SoftAccent } else { BtnKind::Outline };
                if button_sized(ui, label, kind, true, 24.0, 8.0, 11.0) {
                    basis_clicked = true;
                }
            });
            if basis_clicked {
                if let Some(sub) = self.db.subscriptions.iter().find(|s| s.id == it.id) {
                    self.price_form = Some(PriceForm::for_sub(sub));
                }
            }
        }
    }

    /// 余额型单列区块：「按需充值 · 不计入月均」。
    fn cost_balance_section(&mut self, ui: &mut Ui, p: &Palette, t: &cost::Totals) {
        if t.balance_items.is_empty() {
            return;
        }
        section_title(ui, p, "按需充值 · 不计入月均");
        let painter = ui.painter().clone();
        for b in &t.balance_items {
            let bal = b
                .balance
                .as_deref()
                .map(|v| format!("余额 ¥{}", v))
                .unwrap_or_else(|| "余额 —".to_string());
            let spent = b
                .total_spent
                .as_deref()
                .map(|v| format!("累计消费 ¥{}", v))
                .unwrap_or_else(|| "累计消费 —".to_string());
            egui::Frame::new()
                .fill(p.card)
                .corner_radius(12)
                .stroke(Stroke::new(1.0, p.border))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (nr, _) = ui.allocate_exact_size(Vec2::new(190.0, 22.0), Sense::hover());
                        painter.text(
                            nr.left_center(),
                            Align2::LEFT_CENTER,
                            clip_text(&b.name, 190.0, 13.0),
                            f_bold(13.0),
                            p.ink,
                        );
                        let (br, _) = ui.allocate_exact_size(Vec2::new(140.0, 22.0), Sense::hover());
                        painter.text(
                            br.left_center(),
                            Align2::LEFT_CENTER,
                            bal,
                            f_bold(13.0),
                            p.teal,
                        );
                        let (sr, _) = ui.allocate_exact_size(Vec2::new(160.0, 22.0), Sense::hover());
                        painter.text(
                            sr.left_center(),
                            Align2::LEFT_CENTER,
                            spent,
                            f_reg(12.0),
                            p.sub,
                        );
                        ui.label(rtxt("按需充值，不计入月均/年化", 11.5, p.muted));
                    });
                });
            ui.add_space(6.0);
        }
    }

    /// 底部「汇率表」小节：列出各币种汇率 + 「编辑汇率」按钮（写 `rates.json`）。
    fn cost_rates_section(&mut self, ui: &mut Ui, p: &Palette) {
        ui.horizontal(|ui| {
            ui.label(btxt("汇率表", 15.0, p.ink));
            ui.add_space(8.0);
            ui.label(rtxt(
                if self.rates_exists {
                    format!("手动维护 · {}", cost::rates_path().display())
                } else {
                    format!("尚未创建 · 将写入 {}", cost::rates_path().display())
                },
                11.5,
                p.muted,
            ));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let first = self.rates.rates.keys().next().cloned();
                let (c, r) = match &first {
                    Some(c) => {
                        let e = &self.rates.rates[c];
                        (c.clone(), e.rate.clone())
                    }
                    None => (String::new(), String::new()),
                };
                if button(ui, "编辑汇率", BtnKind::Secondary, true) {
                    self.rate_form = Some(RateForm::new(&c, &r, "2026-12-29", "manual"));
                }
            });
        });
        ui.add_space(8.0);
        if self.rates.rates.is_empty() {
            egui::Frame::new()
                .fill(p.chip_bg)
                .corner_radius(8)
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.label(rtxt(
                        "还没有维护汇率：CNY 为基准币种（汇率恒为 1:1），其它币种请点「编辑汇率」添加",
                        12.0,
                        p.sub,
                    ));
                });
            return;
        }
        let painter = ui.painter().clone();
        let w_code = 72.0f32;
        let w_rate = 104.0f32;
        let w_asof = 132.0f32;
        let w_src = 110.0f32;
        egui::Frame::new()
            .fill(p.card)
            .corner_radius(12)
            .stroke(Stroke::new(1.0, p.border))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                for (i, (cur, r)) in self.rates.rates.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(6.0);
                    }
                    ui.horizontal(|ui| {
                        let (cr, _) = ui.allocate_exact_size(Vec2::new(w_code, 22.0), Sense::hover());
                        painter.text(
                            cr.left_center(),
                            Align2::LEFT_CENTER,
                            cur.clone(),
                            f_bold(12.5),
                            p.ink,
                        );
                        let (rr, _) = ui.allocate_exact_size(Vec2::new(w_rate, 22.0), Sense::hover());
                        painter.text(
                            rr.left_center(),
                            Align2::LEFT_CENTER,
                            r.rate.clone(),
                            f_reg(12.5),
                            p.ink,
                        );
                        let (ar, _) = ui.allocate_exact_size(Vec2::new(w_asof, 22.0), Sense::hover());
                        painter.text(
                            ar.left_center(),
                            Align2::LEFT_CENTER,
                            if r.as_of.is_empty() { "—".to_string() } else { r.as_of.clone() },
                            f_reg(12.5),
                            p.sub,
                        );
                        let (sr, _) = ui.allocate_exact_size(Vec2::new(w_src, 22.0), Sense::hover());
                        painter.text(
                            sr.left_center(),
                            Align2::LEFT_CENTER,
                            if r.source.is_empty() { "—".to_string() } else { r.source.clone() },
                            f_reg(12.5),
                            p.sub,
                        );
                    });
                }
                ui.add_space(4.0);
                ui.label(rtxt(
                    "1 USD = 7.1000 CNY 表示 1 美元折合 7.1 元人民币；CNY 为基准币种，汇率恒为 1:1",
                    11.5,
                    p.muted,
                ));
            });
    }

    /// 汇率编辑弹窗（保存写 `<数据目录>\rates.json`）。
    fn rate_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(mut form) = self.rate_form.take() else {
            return;
        };
        let mut save = false;
        let mut cancel = false;
        let mut closed = false;
        let modal = egui::Modal::new(egui::Id::unique("costcraft_rate_modal"))
            .backdrop_color(Color32::from_rgba_unmultiplied(15, 20, 38, 150))
            .frame(
                egui::Frame::new()
                    .fill(p.card)
                    .corner_radius(16)
                    .inner_margin(Margin::symmetric(26, 22))
                    .shadow(modal_shadow()),
            )
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.horizontal(|ui| {
                    ui.label(btxt("编辑汇率", 19.0, p.ink));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if close_button(ui, p) {
                            closed = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(rtxt(
                    "汇率手动维护（不联网取汇率）；CNY 为基准币种，汇率恒为 1:1，无需维护",
                    12.0,
                    p.sub,
                ));
                ui.add_space(16.0);
                // 两列直接横排（不用 Grid，避免首帧列宽把输入框压窄）
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
                    field(ui, p, "币种 *", |ui| {
                        text_input(ui, &mut form.currency, "如 USD", 168.0);
                    });
                    field(ui, p, "汇率 *", |ui| {
                        text_input(ui, &mut form.rate, "如 7.1000", 168.0);
                    });
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
                    field(ui, p, "生效日期", |ui| {
                        text_input(ui, &mut form.as_of, "YYYY-MM-DD", 168.0);
                    });
                    field(ui, p, "来源", |ui| {
                        text_input(ui, &mut form.source, "manual", 168.0);
                    });
                });
                if !form.error.is_empty() {
                    ui.add_space(14.0);
                    egui::Frame::new()
                        .fill(soft_of(p.red))
                        .corner_radius(8)
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                                let painter = ui.painter().clone();
                                painter.circle_filled(r.center(), 7.0, p.red);
                                painter.text(r.center(), Align2::CENTER_CENTER, "!", f_bold(10.0), Color32::WHITE);
                                ui.add_space(2.0);
                                ui.label(rtxt(form.error.clone(), 12.5, p.red));
                            });
                        });
                }
                ui.add_space(18.0);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "保存", BtnKind::Primary, true) {
                        save = true;
                    }
                    ui.add_space(4.0);
                    if button(ui, "取消", BtnKind::Secondary, true) {
                        cancel = true;
                    }
                });
            });
        if modal.should_close() {
            closed = true;
        }
        if save {
            match self.apply_rate_form(&mut form) {
                Ok(msg) => {
                    self.set_toast(msg, true);
                    self.rate_form = None;
                }
                Err(e) => {
                    form.error = e;
                    self.rate_form = Some(form);
                }
            }
        } else if cancel || closed {
            self.rate_form = None;
        } else {
            self.rate_form = Some(form);
        }
    }

    /// 校验并保存汇率（写 `rates.json`），成功后刷新内存中的汇率表。
    fn apply_rate_form(&mut self, form: &mut RateForm) -> Result<String, String> {
        let cur = form.currency.trim().to_uppercase();
        if !cost::is_currency_code(&cur) {
            return Err("币种代码无效：应为 3 位大写字母（如 USD）".into());
        }
        if cur == cost::BASE_CURRENCY {
            return Err("CNY 是基准币种，汇率恒为 1:1，无需维护".into());
        }
        let fixed = cost::parse_rate_fixed(&form.rate)?;
        let as_of = form.as_of.trim().to_string();
        if !as_of.is_empty() && !date::is_valid(&as_of) {
            return Err("生效日期无效：应为 YYYY-MM-DD 且是真实日期".into());
        }
        let source = if form.source.trim().is_empty() {
            "manual".to_string()
        } else {
            form.source.trim().to_string()
        };
        let mut t = self.rates.clone();
        t.version = 1;
        t.rates.insert(
            cur.clone(),
            cost::Rate {
                rate: cost::format_rate_fixed(fixed),
                as_of: if as_of.is_empty() {
                    today()
                } else {
                    as_of
                },
                source: source.clone(),
            },
        );
        let path = cost::save_rates(&t)?;
        self.rates = t;
        self.rates_exists = true;
        Ok(format!(
            "已保存 {} 汇率 = {}（→ {}）",
            cur,
            cost::format_rate_fixed(fixed),
            path.display()
        ))
    }

    /// 新增 / 编辑弹窗（Modal：遮罩 + 圆角 16 白卡 + 阴影，标签在上输入在下两列网格）。
    fn form_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(mut form) = self.form.take() else {
            return;
        };
        let is_edit = form.id.is_some();
        let is_balance = form.balance;
        let mut save = false;
        let mut cancel = false;
        let mut closed = false;
        let mut cycle_idx = form.cycle_idx;
        // M11：计价基准局部变量（Grid 闭包内可变，结束后写回 form）
        let mut pricing_idx = form.pricing_idx;
        let mut official_price_str = form.official_price.clone().unwrap_or_default();
        let modal = egui::Modal::new(egui::Id::unique("costcraft_form_modal"))
            .backdrop_color(Color32::from_rgba_unmultiplied(15, 20, 38, 150))
            .frame(
                egui::Frame::new()
                    .fill(p.card)
                    .corner_radius(16)
                    .inner_margin(Margin::symmetric(26, 22))
                    .shadow(modal_shadow()),
            )
            .show(ctx, |ui| {
                ui.set_width(560.0);
                let title = if is_balance {
                    "编辑余额记录"
                } else if is_edit {
                    "编辑订阅"
                } else {
                    "新增订阅"
                };
                ui.horizontal(|ui| {
                    ui.label(btxt(title, 19.0, p.ink));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if close_button(ui, p) {
                            closed = true;
                        }
                    });
                });
                ui.add_space(4.0);
                if is_balance {
                    ui.label(rtxt(
                        "余额型记录：余额与累计消费由「同步账号」更新，这里可改名称、服务商与备注",
                        12.0,
                        p.sub,
                    ));
                } else {
                    ui.label(rtxt("带 * 为必填项；价格仅本地记录，不参与花费计算", 12.0, p.sub));
                }
                ui.add_space(16.0);

                if is_balance {
                    // 不用 Grid：两列直接横排，避免 Grid 首帧列宽测量把 271 宽的输入框压窄
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 18.0;
                        field(ui, p, "名称 *", |ui| {
                            text_input(ui, &mut form.name, "如 DeepSeek 余额", 271.0);
                        });
                        field(ui, p, "服务商", |ui| {
                            text_input(ui, &mut form.service, "如 DeepSeek", 271.0);
                        });
                    });
                    ui.add_space(14.0);
                    field(ui, p, "备注", |ui| {
                        text_input(ui, &mut form.note, "可选，如充值记录说明", 560.0);
                    });
                } else {
                egui::Grid::new("sub_form_grid")
                    .num_columns(2)
                    .spacing([18.0, 14.0])
                    .show(ui, |ui| {
                        field(ui, p, "名称 *", |ui| {
                            text_input(ui, &mut form.name, "如 ChatGPT Plus", 271.0);
                        });
                        field(ui, p, "服务商", |ui| {
                            text_input(ui, &mut form.service, "如 OpenAI / Google / Anthropic", 271.0);
                        });
                        ui.end_row();

                        field(ui, p, "套餐", |ui| {
                            text_input(ui, &mut form.plan, "如 Plus / Advanced / Pro", 271.0);
                        });
                        field(ui, p, "价格 / 币种", |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                text_input(ui, &mut form.price, "仅记录", 158.0);
                                text_input(ui, &mut form.currency, "USD / CNY", 105.0);
                            });
                        });
                        ui.end_row();

                        field(ui, p, "计费周期", |ui| {
                            egui::ComboBox::from_id_salt("cycle_combo")
                                .width(271.0)
                                .selected_text(rtxt(CYCLE_OPTS[form.cycle_idx].1, 13.0, p.ink))
                                .show_ui(ui, |ui| {
                                    for (i, (_, name)) in CYCLE_OPTS.iter().enumerate() {
                                        if ui
                                            .selectable_label(
                                                form.cycle_idx == i,
                                                rtxt(*name, 13.0, p.ink),
                                            )
                                            .clicked()
                                        {
                                            cycle_idx = i;
                                        }
                                    }
                                });
                        });
                        field(ui, p, "起始日", |ui| {
                            text_input(ui, &mut form.start, "YYYY-MM-DD（可选）", 271.0);
                        });
                        ui.end_row();

                        field(ui, p, "到期日 *", |ui| {
                            text_input(ui, &mut form.expire, "YYYY-MM-DD（到期日或下次扣费日）", 271.0);
                        });
                        field(ui, p, "自动续费", |ui| {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                toggle(ui, &mut form.auto_renew, p);
                                ui.add_space(2.0);
                                ui.label(rtxt(
                                    if form.auto_renew { "到期自动扣费" } else { "到期不自动扣费" },
                                    12.5,
                                    p.sub,
                                ));
                            });
                        });
                        ui.end_row();

                        // M11：计价基准（订阅型）——按同步价格 / 官方美元标价（+ USD 金额）
                        field(ui, p, "计价基准", |ui| {
                            ui.horizontal(|ui| {
                                segmented(ui, p, &["按同步价格", "官方美元标价"], &mut pricing_idx, "pricing_seg");
                                if pricing_idx == 1 {
                                    ui.add_space(8.0);
                                    text_input(ui, &mut official_price_str, "USD，如 20.00", 104.0);
                                }
                            });
                            if pricing_idx == 1 {
                                ui.add_space(4.0);
                                let sug = cost::suggested_official_price(
                                    &form.service,
                                    &form.plan,
                                    &form.name,
                                );
                                ui.label(rtxt(
                                    match sug {
                                        Some(v) => format!("内置建议 ${}/月；官方价 = 标准成本，同步价格仅作实际扣款参考", v),
                                        None => "官方价 = 标准成本，同步价格仅作实际扣款参考".to_string(),
                                    },
                                    11.0,
                                    p.muted,
                                ));
                            }
                        });
                        ui.end_row();
                    });
                form.cycle_idx = cycle_idx;
                form.pricing_idx = pricing_idx;
                form.official_price = if pricing_idx == 1 {
                    Some(official_price_str.clone())
                } else {
                    None
                };
                ui.add_space(14.0);
                field(ui, p, "备注", |ui| {
                    text_input(ui, &mut form.note, "可选，如优惠信息 / 取消原因", 560.0);
                });
                }

                if !form.error.is_empty() {
                    ui.add_space(14.0);
                    egui::Frame::new()
                        .fill(soft_of(p.red))
                        .corner_radius(8)
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                                let painter = ui.painter().clone();
                                painter.circle_filled(r.center(), 7.0, p.red);
                                painter.text(
                                    r.center(),
                                    Align2::CENTER_CENTER,
                                    "!",
                                    f_bold(10.0),
                                    Color32::WHITE,
                                );
                                ui.add_space(2.0);
                                ui.label(rtxt(form.error.clone(), 12.5, p.red));
                            });
                        });
                }

                ui.add_space(18.0);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "保存", BtnKind::Primary, true) {
                        save = true;
                    }
                    ui.add_space(4.0);
                    if button(ui, "取消", BtnKind::Secondary, true) {
                        cancel = true;
                    }
                });
            });
        if modal.should_close() {
            closed = true;
        }
        if save {
            match self.apply_form(&mut form) {
                Ok(()) => {
                    self.set_toast("已保存", true);
                    self.form = None;
                }
                Err(e) => {
                    form.error = e;
                    self.form = Some(form);
                }
            }
        } else if cancel || closed {
            self.form = None;
        } else {
            self.form = Some(form);
        }
    }

    /// 删除确认弹窗（同风格：圆角 16 + 图标 + 危险红色实底按钮）。
    fn confirm_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some((id, name)) = self.confirm_delete.clone() else {
            return;
        };
        let mut do_del = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("costcraft_confirm_modal"))
            .backdrop_color(Color32::from_rgba_unmultiplied(15, 20, 38, 150))
            .frame(
                egui::Frame::new()
                    .fill(p.card)
                    .corner_radius(16)
                    .inner_margin(Margin::same(24))
                    .shadow(modal_shadow()),
            )
            .show(ctx, |ui| {
                ui.set_width(360.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(44.0, 44.0), Sense::hover());
                let painter = ui.painter().clone();
                painter.circle_filled(r.center(), 22.0, soft_of(p.red));
                painter.text(r.center(), Align2::CENTER_CENTER, "!", f_bold(20.0), p.red);
                ui.add_space(14.0);
                ui.label(btxt("删除这条订阅？", 17.0, p.ink));
                ui.add_space(6.0);
                ui.label(rtxt(
                    format!("即将删除 #{}「{}」，删除后不可恢复。", id, name),
                    13.0,
                    p.sub,
                ));
                ui.add_space(18.0);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "确认删除", BtnKind::Danger, true) {
                        do_del = true;
                    }
                    ui.add_space(4.0);
                    if button(ui, "取消", BtnKind::Secondary, true) {
                        cancel = true;
                    }
                });
            });
        if modal.should_close() {
            cancel = true;
        }
        if do_del {
            if let Some(pos) = self.db.subscriptions.iter().position(|s| s.id == id) {
                let removed = self.db.subscriptions.remove(pos);
                match model::save_db(&self.db) {
                    Ok(_) => {
                        self.set_toast(format!("已删除 #{} {}", removed.id, removed.name), true);
                    }
                    Err(e) => self.set_toast(e, false),
                }
            }
            self.confirm_delete = None;
        } else if cancel {
            self.confirm_delete = None;
        }
    }

    /// API Key 设置弹窗（M10）：密码框输入，保存到本机 keys.json（脱敏展示）。
    /// 同步时 DeepSeek 余额优先走官方 API 直连（不再开网页）；无效时自动回退网页流程。
    fn apikey_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(mut form) = self.key_form.take() else {
            return;
        };
        let svc_zh = if form.service == "deepseek" { "DeepSeek" } else { &form.service };
        let existing = keys::get_api_key(&form.service);
        let mut save = false;
        let mut clear = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("costcraft_apikey_modal"))
            .backdrop_color(Color32::from_rgba_unmultiplied(15, 20, 38, 150))
            .frame(
                egui::Frame::new()
                    .fill(p.card)
                    .corner_radius(16)
                    .inner_margin(Margin::same(24))
                    .shadow(modal_shadow()),
            )
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(btxt(format!("设置 {} API Key", svc_zh), 17.0, p.ink));
                ui.add_space(6.0);
                ui.label(rtxt(
                    "配置后余额走官方 API 直连：同步更快，且不再打开 DeepSeek 网页。Key 只保存在本机数据目录（keys.json），界面与日志仅显示脱敏片段。",
                    12.5,
                    p.sub,
                ));
                ui.add_space(14.0);
                // 已保存的 key：脱敏提示
                if let Some(k) = &existing {
                    ui.horizontal(|ui| {
                        ui.label(rtxt("已保存：", 12.0, p.sub));
                        ui.label(btxt(keys::mask_key(k), 12.0, p.ink));
                    });
                    ui.add_space(8.0);
                }
                // 密码框（Grid 首帧会压缩定宽输入，改用 horizontal 精确布局）
                ui.horizontal(|ui| {
                    ui.label(rtxt("Key", 13.0, p.sub));
                    ui.add_space(6.0);
                    let width = ui.available_width() - 34.0;
                    let resp = egui::TextEdit::singleline(&mut form.input)
                        .password(true)
                        .hint_text("sk-…")
                        .desired_width(width)
                        .font(FontId::new(13.5, FontFamily::Proportional))
                        .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(8, 6)))
                        .show(ui);
                    if !form.error.is_empty() {
                        ui.painter().rect_stroke(
                            resp.response.rect,
                            CornerRadius::same(8),
                            Stroke::new(1.2, p.red),
                            StrokeKind::Inside,
                        );
                    }
                });
                ui.add_space(8.0);
                if !form.error.is_empty() {
                    ui.label(rtxt(&form.error, 12.0, p.red));
                }
                ui.add_space(16.0);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "保存", BtnKind::Primary, true) {
                        save = true;
                    }
                    if existing.is_some() {
                        ui.add_space(4.0);
                        if button(ui, "清除已存", BtnKind::OutlineDanger, true) {
                            clear = true;
                        }
                    }
                    ui.add_space(4.0);
                    if button(ui, "取消", BtnKind::Secondary, true) {
                        cancel = true;
                    }
                });
            });
        if modal.should_close() {
            cancel = true;
        }
        if save {
            let key = form.input.trim().to_string();
            if key.is_empty() {
                form.error = "API Key 不能为空".to_string();
                self.key_form = Some(form);
            } else if key.len() < 8 {
                form.error = "API Key 长度异常（DeepSeek 的 Key 以 sk- 开头，请检查是否复制完整）".to_string();
                self.key_form = Some(form);
            } else {
                match keys::set_api_key(&form.service, &key) {
                    Ok(_) => {
                        self.set_toast(
                            format!("已保存 {} API Key（{}）", svc_zh, keys::mask_key(&key)),
                            true,
                        );
                    }
                    Err(e) => {
                        form.error = e;
                        self.key_form = Some(form);
                    }
                }
            }
        } else if clear {
            match keys::clear_api_key(&form.service) {
                Ok(_) => self.set_toast(format!("已清除 {} API Key（同步时余额将改走网页流程）", svc_zh), true),
                Err(e) => self.set_toast(e, false),
            }
        } else if cancel {
            // 直接丢弃
        } else {
            // 弹窗仍开着：放回状态
            self.key_form = Some(form);
        }
    }

    /// 官方美元标价弹窗（M11）：设 pricing = official_usd（标准成本）；同步价格继续作实际扣款参考。
    fn price_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let Some(mut form) = self.price_form.take() else {
            return;
        };
        let had = self
            .db
            .subscriptions
            .iter()
            .find(|s| s.id == form.sub_id)
            .map(|s| s.pricing == "official_usd")
            .unwrap_or(false);
        let mut save = false;
        let mut clear = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("costcraft_price_modal"))
            .backdrop_color(Color32::from_rgba_unmultiplied(15, 20, 38, 150))
            .frame(
                egui::Frame::new()
                    .fill(p.card)
                    .corner_radius(16)
                    .inner_margin(Margin::same(24))
                    .shadow(modal_shadow()),
            )
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(btxt("设置官方美元标价", 17.0, p.ink));
                ui.add_space(6.0);
                ui.label(rtxt(
                    format!("#{} 「{}」：花费按官方美元标价 × USD 汇率折算为标准成本；同步拉到的价格继续显示为「实际扣款」（仅供参考，略有误差属渠道/地区差价）", form.sub_id, form.name),
                    12.5,
                    p.sub,
                ));
                ui.add_space(14.0);
                if had {
                    ui.horizontal(|ui| {
                        ui.label(rtxt("当前：", 12.0, p.sub));
                        let cur = self
                            .db_ref_official(&form.sub_id)
                            .unwrap_or_default();
                        ui.label(btxt(format!("官方 ${}", cur), 12.0, p.accent));
                    });
                    ui.add_space(8.0);
                }
                ui.horizontal(|ui| {
                    ui.label(rtxt("USD", 13.0, p.sub));
                    ui.add_space(6.0);
                    let width = ui.available_width() - 42.0;
                    let resp = egui::TextEdit::singleline(&mut form.input)
                        .hint_text("如 20.00")
                        .desired_width(width)
                        .font(FontId::new(13.5, FontFamily::Proportional))
                        .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(8, 6)))
                        .show(ui);
                    if !form.error.is_empty() {
                        ui.painter().rect_stroke(
                            resp.response.rect,
                            CornerRadius::same(8),
                            Stroke::new(1.2, p.red),
                            StrokeKind::Inside,
                        );
                    }
                });
                // 内置建议值提示（不自动写入）
                if let Some(s) = self.db.subscriptions.iter().find(|s| s.id == form.sub_id) {
                    if let Some(sug) =
                        cost::suggested_official_price(&s.service, &s.plan, &s.name)
                    {
                        ui.add_space(6.0);
                        ui.label(rtxt(
                            format!("内置建议：${}/月（可在下方输入框修改）", sug),
                            11.5,
                            p.muted,
                        ));
                    }
                }
                ui.add_space(8.0);
                if !form.error.is_empty() {
                    ui.label(rtxt(&form.error, 12.0, p.red));
                }
                ui.add_space(16.0);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "保存", BtnKind::Primary, true) {
                        save = true;
                    }
                    if had {
                        ui.add_space(4.0);
                        if button(ui, "清除（回退实际价）", BtnKind::OutlineDanger, true) {
                            clear = true;
                        }
                    }
                    ui.add_space(4.0);
                    if button(ui, "取消", BtnKind::Secondary, true) {
                        cancel = true;
                    }
                });
            });
        if modal.should_close() {
            cancel = true;
        }
        if save {
            let mut done = false;
            let result = if let Some(sub) = self
                .db
                .subscriptions
                .iter_mut()
                .find(|s| s.id == form.sub_id)
            {
                cost::set_official_price(sub, &form.input).map(|()| {
                    (
                        sub.name.clone(),
                        sub.official_price.clone().unwrap_or_default(),
                    )
                })
            } else {
                Err(format!("找不到订阅 #{}", form.sub_id))
            };
            match result {
                Ok((name, price)) => match model::save_db(&self.db) {
                    Ok(_) => {
                        self.set_toast(
                            format!("已设 「{}」 计价基准 = 官方美元标价 ${}", name, price),
                            true,
                        );
                        done = true;
                    }
                    Err(e) => {
                        form.error = e;
                    }
                },
                Err(e) => form.error = e,
            }
            if !done {
                self.price_form = Some(form);
            }
        } else if clear {
            if let Some(sub) = self
                .db
                .subscriptions
                .iter_mut()
                .find(|s| s.id == form.sub_id)
            {
                cost::clear_pricing_basis(sub);
                let name = sub.name.clone();
                match model::save_db(&self.db) {
                    Ok(_) => self.set_toast(format!("已清 「{}」官方价（回退按同步价格计价）", name), true),
                    Err(e) => self.set_toast(e, false),
                }
            }
        } else if cancel {
            // 直接丢弃
        } else {
            // 弹窗仍开着：放回状态
            self.price_form = Some(form);
        }
    }

    /// 官方美元标价只读辅助（弹窗内展示用）。
    fn db_ref_official(&self, sub_id: &str) -> Option<String> {
        self.db
            .subscriptions
            .iter()
            .find(|s| s.id == sub_id)
            .and_then(|s| s.official_price.clone())
    }

    /// 右下角浮动胶囊 Toast（不占布局），约 4 秒自动消失。
    fn toast_overlay(&self, ctx: &egui::Context, p: &Palette) {
        let Some(t) = &self.toast else {
            return;
        };
        egui::Area::new(egui::Id::unique("costcraft_toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-24.0, -22.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 248))
                    .corner_radius(22)
                    .stroke(Stroke::new(1.0, p.border))
                    .shadow(toast_shadow())
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (r, _) =
                                ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                            ui.painter()
                                .circle_filled(r.center(), 4.0, if t.ok { p.green } else { p.red });
                            ui.label(btxt(&t.msg, 12.5, p.ink));
                        });
                    });
            });
    }
}

// ---------------------------------------------------------------------------
// 记录卡片（自由函数：不依赖 self）
// ---------------------------------------------------------------------------

fn record_card(ui: &mut Ui, p: &Palette, s: &Subscription, days: i64) -> Option<CardAction> {
    let is_balance = s.is_balance();
    let (st, col, soft) = if is_balance {
        ("余额", p.teal, soft_of(p.teal))
    } else {
        status_of(days, p)
    };
    let mut action: Option<CardAction> = None;
    let resp = egui::Frame::new()
        .fill(p.card)
        .corner_radius(14)
        .stroke(Stroke::new(1.0, p.border))
        .shadow(card_shadow())
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // 左侧状态色头像块（服务商首字母 / 名称首字）
                let (r, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
                let painter = ui.painter().clone();
                painter.rect_filled(r, CornerRadius::same(12), soft);
                let tile_text = if is_balance {
                    "¥".to_string()
                } else {
                    avatar_letter(s)
                };
                painter.text(r.center(), Align2::CENTER_CENTER, tile_text, f_bold(16.0), col);
                ui.add_space(12.0);

                // 中部：名称 + 状态徽章 / meta chips / 备注
                let right_w = 200.0;
                let avail = ui.available_width();
                let mid_w = (avail - right_w - 4.0).max(160.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(mid_w, 76.0),
                    egui::Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(btxt(&s.name, 16.0, p.ink));
                            pill(ui, st, col, soft, 11.5);
                        });
                        ui.add_space(7.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            if is_balance {
                                // 余额型（DeepSeek 等）：服务商 + 充值余额 + 最后同步
                                if !s.service.is_empty() {
                                    chip(ui, p, &s.service);
                                }
                                chip(ui, p, "充值余额");
                                if !s.updated_at.is_empty() {
                                    chip(ui, p, &format!("最后同步 {}", s.updated_at));
                                }
                            } else {
                                if !s.service.is_empty() {
                                    chip(ui, p, &s.service);
                                }
                                if !s.plan.is_empty() {
                                    chip(ui, p, &format!("套餐 {}", s.plan));
                                }
                                if let Some(c) = s.cycle {
                                    chip(ui, p, c.zh());
                                }
                                let pr = price_text(s);
                                if !pr.is_empty() {
                                    chip(ui, p, &pr);
                                }
                                chip(ui, p, if s.auto_renew { "自动续费" } else { "不自动续费" });
                            }
                        });
                        if !s.note.is_empty() {
                            ui.add_space(5.0);
                            ui.label(RichText::new(format!("备注：{}", s.note)).font(f_reg(12.0)).color(p.sub));
                        }
                    },
                );

                // 右侧：订阅型＝到期日块 + 倒计时胶囊 + 续费/编辑/删除；余额型＝大号余额 + 累计消费 + 编辑/删除（无到期日/无续费）
                ui.with_layout(egui::Layout::top_down(Align::RIGHT), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if is_balance {
                        ui.label(rtxt("充值余额", 11.0, p.muted));
                        ui.label(btxt(&balance_text(s), 20.0, col));
                        if let Some(ts) = &s.total_spent {
                            ui.label(rtxt(
                                format!("累计消费 {}", money_text(ts, &s.currency)),
                                11.5,
                                p.sub,
                            ));
                        }
                        if let Some(g) = &s.balance_granted {
                            ui.label(rtxt(
                                format!("赠送 {}", money_text(g, &s.currency)),
                                11.0,
                                p.muted,
                            ));
                        }
                        if let Some(t) = &s.balance_topup {
                            ui.label(rtxt(
                                format!("充值 {}", money_text(t, &s.currency)),
                                11.0,
                                p.muted,
                            ));
                        }
                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if button_sized(ui, "删除", BtnKind::OutlineDanger, true, 28.0, 9.0, 12.0) {
                                action = Some(CardAction::Delete(s.id.clone(), s.name.clone()));
                            }
                            ui.add_space(2.0);
                            if button_sized(ui, "编辑", BtnKind::Outline, true, 28.0, 9.0, 12.0) {
                                action = Some(CardAction::Edit(s.clone()));
                            }
                            // M10：DeepSeek 余额卡提供「Key」入口（API 直连，免开网页）
                            if s.source == "deepseek" {
                                ui.add_space(2.0);
                                let key_label = if keys::get_api_key("deepseek").is_some() {
                                    "Key ✓"
                                } else {
                                    "Key"
                                };
                                if button_sized(ui, key_label, BtnKind::SoftAccent, true, 28.0, 9.0, 12.0) {
                                    action = Some(CardAction::ApiKey("deepseek".to_string()));
                                }
                            }
                        });
                    } else {
                        ui.label(rtxt("到期日", 11.0, p.muted));
                        ui.label(btxt(&s.expire, 16.0, col));
                        ui.add_space(1.0);
                        pill(ui, &days_text(days), col, soft, 11.5);
                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if button_sized(ui, "删除", BtnKind::OutlineDanger, true, 28.0, 9.0, 12.0) {
                                action = Some(CardAction::Delete(s.id.clone(), s.name.clone()));
                            }
                            ui.add_space(2.0);
                            if button_sized(ui, "编辑", BtnKind::Outline, true, 28.0, 9.0, 12.0) {
                                action = Some(CardAction::Edit(s.clone()));
                            }
                            ui.add_space(2.0);
                            if button_sized(ui, "续费", BtnKind::SoftAccent, true, 28.0, 9.0, 12.0) {
                                action = Some(CardAction::Renew(s.id.clone()));
                            }
                        });
                    }
                });
            });
        });
    let rect = resp.response.rect;
    if ui.rect_contains_pointer(rect) {
        ui.painter()
            .rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, tint(p.accent, 80)), StrokeKind::Inside);
    }
    action
}

// ---------------------------------------------------------------------------
// 弹窗表单辅助
// ---------------------------------------------------------------------------

/// 标签在上、输入在下的表单字段。
fn field(ui: &mut Ui, p: &Palette, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.label(rtxt(label, 12.0, p.sub));
        add(ui);
    });
}

/// 统一样式的单行输入框（圆角 8、内边距 10×7、聚焦主色边来自全局 TextEdit 样式）。
fn text_input(ui: &mut Ui, value: &mut String, hint: &str, width: f32) {
    let p = palette();
    let _ = ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(rtxt(hint, 12.5, p.muted))
            .font(f_reg(13.0))
            .text_color(p.ink)
            .desired_width(width)
            .margin(Margin::symmetric(10, 7)),
    );
}

/// 区块小标题（花费视图用）。
fn section_title(ui: &mut Ui, p: &Palette, title: &str) {
    ui.label(btxt(title, 15.0, p.ink));
}

/// 按像素宽度粗略截断文本（超出加 `…`），用于表格列。
fn clip_text(s: &str, max_w: f32, font_size: f32) -> String {
    let mut out = String::new();
    let mut w = 0.0f32;
    for ch in s.chars() {
        let cw = if ch.is_ascii() {
            font_size * 0.56
        } else {
            font_size * 1.0
        };
        if w + cw > max_w - font_size * 0.7 {
            out.push('…');
            break;
        }
        out.push(ch);
        w += cw;
    }
    out
}

// ---------------------------------------------------------------------------
// eframe::App
// ---------------------------------------------------------------------------

impl eframe::App for GuiApp {
    /// 每帧先跑（可见时在 `ui` 之前；窗口最小化/隐藏时 eframe 只调用本函数、不跑 egui pass，见 eframe 0.38
    /// `App::logic` 文档）——所以托盘状态机、托盘事件、同步结果收取与 M6 自动同步都放这里：
    /// 隐藏到托盘期间自动同步照常工作，托盘点击经 `ctx.request_repaint()` 唤醒后在这里被处理。
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // M12 托盘最小化（状态机 + 托盘事件；预览模式/非 Windows 禁用）
        self.tray_tick(ctx);
        // 收取后台同步子进程的结果（不阻塞事件循环）
        self.poll_sync(ctx);
        // M6 自动同步：启动后先查一次、之后约每 60 秒查一次是否到期（失败冷却 30 分钟；预览模式禁用）
        self.maybe_auto_sync(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        apply_style(&ctx);
        // Toast 约 4 秒自动消失（定时重绘，不阻塞）
        if let Some(t) = &self.toast {
            let now = Instant::now();
            if now >= t.until {
                self.toast = None;
            } else {
                ctx.request_repaint_after((t.until - now).min(Duration::from_millis(250)));
            }
        }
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
        let today_s = today();
        let mut rows_all: Vec<(Subscription, i64)> = self
            .db
            .subscriptions
            .iter()
            .map(|s| {
                // 余额型无到期日：days 用哨兵最大值，排序时稳定落在订阅型之后（列表底部）
                let d = if s.is_balance() {
                    i64::MAX
                } else {
                    days_left(&today_s, &s.expire)
                };
                (s.clone(), d)
            })
            .collect();
        rows_all.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.id.cmp(&b.0.id)));

        let total = rows_all.len();
        let subs: Vec<&(Subscription, i64)> = rows_all.iter().filter(|(s, _)| !s.is_balance()).collect();
        let expired = subs.iter().filter(|(_, d)| *d < 0).count();
        let due_today = subs.iter().filter(|(_, d)| *d == 0).count();
        let soon = subs.iter().filter(|(_, d)| *d > 0 && *d <= WARN_DAYS).count();
        let normal = subs.len() - expired - due_today - soon;
        let balance_n = total - subs.len();

        // 先按当前筛选/关键词算一遍（工具栏点击后下一帧立即反映；egui 交互后会自动重绘）
        let filtered: Vec<(Subscription, i64)> = rows_all
            .iter()
            .filter(|(s, d)| self.filter.matches(s, *d) && matches_query(s, &self.query))
            .cloned()
            .collect();

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin {
                left: 24,
                right: 24,
                top: 18,
                bottom: 16,
            }))
            .show(ui, |ui| {
                self.top_bar(ui, &p, &ctx);
                ui.add_space(12.0);
                if self.view == View::Cost {
                    // M7 花费视图（订阅视图行为不变；切视图不丢筛选状态）
                    self.cost_view(ui, &p, &today_s);
                } else {
                    self.kpi_row(ui, &p, total, expired, due_today, soon, normal, balance_n);
                    ui.add_space(12.0);
                    self.toolbar(ui, &p, &today_s, filtered.len());
                    ui.add_space(12.0);
                    self.list_area(ui, &p, &filtered, total);
                }
            });

        // 浮层：右下角 Toast + 弹窗（Modal 自带遮罩并拦截背景点击）
        self.toast_overlay(&ctx, &p);
        self.form_modal(&ctx, &p);
        self.confirm_modal(&ctx, &p);
        self.rate_modal(&ctx, &p);
        self.apikey_modal(&ctx, &p);
        self.price_modal(&ctx, &p);
    }
}

/// 启动桌面端。
pub fn run_gui(start_hidden: bool) -> eframe::Result<()> {
    let icon = egui::IconData {
        rgba: include_bytes!("../assets/icon_64.rgba").to_vec(),
        width: 64,
        height: 64,
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([960.0, 688.0])
        .with_min_inner_size([820.0, 560.0])
        .with_title(WINDOW_TITLE)
        .with_icon(icon);
    if start_hidden {
        // M15：窗口创建时即不可见，避免开机自启时闪一下窗口；托盘图标由 tray_tick 首帧请求
        viewport = viewport.with_visible(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "costCraft",
        options,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            let icon_tex = load_icon_texture(&cc.egui_ctx);
            Ok(Box::new(GuiApp::new(icon_tex, start_hidden)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 坑 23：egui 匿名子 Ui 的 scope_id 全是父 scope_id + "child"，不同位置的
    /// `segmented` 若共用相同 salt 会导致 interact id 撞车致点击失效。
    /// 修复：interact id 必须带显式唯一 `id_salt`。
    #[test]
    fn segment_id_uniqueness_across_salts() {
        let scope = egui::Id::unique("test_scope");
        // 同一 scope、不同 salt、同一段序号 → id 必须不同
        assert_ne!(
            segment_id(scope, "view_toggle", 0),
            segment_id(scope, "filter_seg", 0),
            "不同 id_salt 的 interact id 相同 = id 撞车"
        );
        // 同一 salt、不同段序号 → 不同 id
        assert_ne!(
            segment_id(scope, "view_toggle", 0),
            segment_id(scope, "view_toggle", 1),
        );
        assert_ne!(
            segment_id(scope, "filter_seg", 0),
            segment_id(scope, "filter_seg", 1),
        );
        // 同一 salt、同一段序号 → id 相同（预期行为）
        assert_eq!(
            segment_id(scope, "view_toggle", 0),
            segment_id(scope, "view_toggle", 0),
        );
    }

    #[test]
    fn segmented_two_calls_different_salts_no_panic() {
        // 两次调用 segmented（不同 salt）在同一 Ui 里不 panic、不撞车
        egui::__run_test_ui(|ui| {
            let p = palette();
            let mut sel_a = 0usize;
            let mut sel_b = 0usize;
            segmented(ui, &p, &["X", "Y"], &mut sel_a, "salt_alpha");
            segmented(ui, &p, &["X", "Y"], &mut sel_b, "salt_beta");
            assert_eq!(sel_a, 0);
            assert_eq!(sel_b, 0);
        });
    }

    #[test]
    fn segmented_ids_differ_in_same_ui() {
        // 同一 Ui 里两个 segment_id（不同 salt）互不相同
        egui::__run_test_ui(|ui| {
            let p = palette();
            let mut sel_a = 0usize;
            let mut sel_b = 0usize;
            let id_a = segment_id(ui.scope_id(), "salt_alpha", 0);
            let id_b = segment_id(ui.scope_id(), "salt_beta", 0);
            assert_ne!(id_a, id_b, "同 scope 不同 salt 的 interact id 相同 = 撞车");
            segmented(ui, &p, &["X", "Y"], &mut sel_a, "salt_alpha");
            segmented(ui, &p, &["X", "Y"], &mut sel_b, "salt_beta");
            assert_eq!(sel_a, 0);
            assert_eq!(sel_b, 0);
        });
    }
}
