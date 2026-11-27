//! 主界面

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Layout,
    Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};

use crate::convert::{self, ConvertOptions, ConvertReport};
use crate::theme;

const MAX_RECORDS: usize = 100;
const MAP_EXTENSIONS: &[&str] = &["map", "yrm", "mmx", "mpr", "yro"];

pub struct DecoderApp {
    options: ConvertOptions,
    records: Vec<Record>,
}

enum Record {
    Done(ConvertReport),
    Failed {
        name: String,
        path: PathBuf,
        error: String,
    },
}

impl Record {
    fn name(&self) -> String {
        match self {
            Self::Done(report) => file_name(&report.input),
            Self::Failed { name, .. } => name.clone(),
        }
    }

    fn path(&self) -> &Path {
        match self {
            Self::Done(report) => &report.input,
            Self::Failed { path, .. } => path,
        }
    }
}

impl DecoderApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);

        let mut app = Self {
            options: ConvertOptions::default(),
            records: Vec::new(),
        };

        // 支持把文件路径作为启动参数直接转换：ra2-map-decoder.exe a.map b.yrm
        for arg in std::env::args_os().skip(1) {
            let path = PathBuf::from(arg);
            if path.is_file() {
                app.process(path);
            }
        }

        app
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            let path = file.path().to_path_buf();
            self.process(path);
        }
    }

    fn process(&mut self, path: PathBuf) {
        let record = match convert::convert_file(&path, &self.options) {
            Ok(report) => Record::Done(report),
            Err(error) => Record::Failed {
                name: file_name(&path),
                path,
                error,
            },
        };

        self.records.insert(0, record);
        self.records.truncate(MAX_RECORDS);
    }

    fn pick_files(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("选择要转换为 GBK 的地图文件")
            .add_filter("红警2 地图", MAP_EXTENSIONS)
            .add_filter("所有文件", &["*"])
            .pick_files();

        if let Some(paths) = picked {
            for path in paths {
                self.process(path);
            }
        }
    }

    // ---------------- UI ----------------

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(logo_rect, CornerRadius::same(11), theme::ACCENT);
            painter.text(
                logo_rect.center(),
                Align2::CENTER_CENTER,
                "RA2",
                FontId::new(13.0, FontFamily::Monospace),
                theme::BG,
            );

            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    RichText::new("红警2 地图解码器")
                        .size(20.0)
                        .strong()
                        .color(theme::TEXT),
                );
                ui.label(
                    RichText::new("拖入地图文件，自动识别编码并转换为 GBK")
                        .size(11.5)
                        .color(theme::MUTED),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.records.is_empty() {
                    chip(ui, "就绪", theme::SUCCESS, theme::SUCCESS_SOFT);
                } else {
                    let done = self
                        .records
                        .iter()
                        .filter(|r| matches!(r, Record::Done(_)))
                        .count();
                    chip(
                        ui,
                        &format!("成功 {done} / {}", self.records.len()),
                        theme::MUTED,
                        theme::CARD,
                    );
                }
            });
        });
    }

    fn drop_zone(&mut self, ui: &mut egui::Ui) {
        let dragging = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let glow =
            ui.ctx()
                .animate_bool_with_time(ui.scope_id().with("drop_zone_glow"), dragging, 0.12);

        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 196.0), Sense::click());
        let hovered = response.hovered();

        let hot = if dragging { 1.0 } else { glow };
        let base_border = if hovered {
            theme::BORDER.gamma_multiply(1.7)
        } else {
            theme::BORDER
        };
        let border = theme::lerp(base_border, theme::ACCENT, hot);
        let base_fill = if hovered {
            theme::CARD_ACTIVE
        } else {
            theme::CARD
        };
        let fill = theme::lerp(base_fill, theme::ACCENT_SOFT, hot);

        let painter = ui.painter().clone();
        painter.rect_filled(rect, CornerRadius::same(16), fill);

        // 虚线边框
        let inner = rect.shrink(4.0);
        let stroke = Stroke::new(1.6, border);
        let mut shapes = Vec::with_capacity(32);
        for (a, b) in [
            (inner.left_top(), inner.right_top()),
            (inner.right_top(), inner.right_bottom()),
            (inner.right_bottom(), inner.left_bottom()),
            (inner.left_bottom(), inner.left_top()),
        ] {
            shapes.extend(egui::Shape::dashed_line(&[a, b], stroke, 10.0, 8.0));
        }
        painter.extend(shapes);

        draw_drop_icon(&painter, rect.center_top() + Vec2::new(0.0, 48.0), border);

        painter.text(
            rect.center_top() + Vec2::new(0.0, 102.0),
            Align2::CENTER_CENTER,
            if dragging {
                "松开鼠标即可开始转换"
            } else {
                "把地图文件拖到这里"
            },
            theme::semibold(16.5),
            if hot > 0.5 {
                theme::ACCENT
            } else {
                theme::TEXT
            },
        );

        painter.text(
            rect.center_top() + Vec2::new(0.0, 126.0),
            Align2::CENTER_CENTER,
            "支持 .map / .yrm / .mmx / .mpr 以及任意文本文件",
            theme::semibold(11.0),
            theme::MUTED,
        );

        // 「选择文件」按钮
        let button_rect = Rect::from_center_size(
            rect.center_top() + Vec2::new(0.0, 160.0),
            Vec2::new(146.0, 32.0),
        );
        let button = ui
            .interact(
                button_rect,
                ui.scope_id().with("pick_files"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let button_fill = if button.is_pointer_button_down_on() {
            theme::ACCENT.gamma_multiply(0.85)
        } else if button.hovered() {
            theme::lerp(theme::ACCENT, Color32::WHITE, 0.15)
        } else {
            theme::ACCENT
        };
        painter.rect_filled(button_rect, CornerRadius::same(9), button_fill);
        painter.text(
            button_rect.center(),
            Align2::CENTER_CENTER,
            "选择文件…",
            theme::semibold(13.0),
            theme::BG,
        );

        if response.clicked() || button.clicked() {
            self.pick_files();
        }
    }

    fn options_bar(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(theme::CARD)
            .stroke(Stroke::new(1.0, theme::BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(
                        &mut self.options.strip_brackets,
                        RichText::new("移除首尾多余的 [").size(13.0),
                    )
                    .on_hover_text("若第一个或最后一个非空白字符是 [，转换时将其删除");
                    ui.add_space(14.0);
                    ui.checkbox(
                        &mut self.options.overwrite,
                        RichText::new("覆盖原文件").size(13.0),
                    )
                    .on_hover_text("勾选后直接写回源文件，否则输出为 文件名_gbk.扩展名");

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let hint = if self.options.overwrite {
                            "输出：源文件"
                        } else {
                            "输出：同目录 *_gbk"
                        };
                        ui.label(RichText::new(hint).size(11.0).color(theme::MUTED));
                    });
                });
            });
    }

    fn records_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("处理记录").size(12.5).color(theme::MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.records.is_empty() {
                    let clear = ui
                        .add(
                            Button::new(RichText::new("清空").size(11.5).color(theme::MUTED))
                                .frame(false),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if clear.clicked() {
                        self.records.clear();
                    }
                }
            });
        });
        ui.add_space(2.0);

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.records.is_empty() {
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("还没有处理记录")
                                .size(12.5)
                                .color(theme::MUTED),
                        );
                        ui.label(
                            RichText::new("拖入文件后，这里会显示每个文件的转码结果")
                                .size(11.0)
                                .color(theme::MUTED.gamma_multiply(0.8)),
                        );
                    });
                    return;
                }

                for record in &self.records {
                    record_row(ui, record);
                    ui.add_space(7.0);
                }
            });
    }
}

impl eframe::App for DecoderApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BG.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_dropped_files(&ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(theme::BG)
                    .inner_margin(Margin::symmetric(20, 18)),
            )
            .show(ui, |ui| {
                self.header(ui);
                ui.add_space(16.0);
                self.drop_zone(ui);
                ui.add_space(14.0);
                self.options_bar(ui);
                ui.add_space(14.0);
                self.records_panel(ui);
            });
    }
}

// ---------------- 绘制辅助 ----------------

fn record_row(ui: &mut egui::Ui, record: &Record) {
    let (accent, soft) = match record {
        Record::Done(_) => (theme::SUCCESS, theme::SUCCESS_SOFT),
        Record::Failed { .. } => (theme::DANGER, theme::DANGER_SOFT),
    };

    egui::Frame::NONE
        .fill(theme::CARD)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 4.5, accent);
                ui.add_space(4.0);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.label(
                        RichText::new(record.name())
                            .size(13.0)
                            .strong()
                            .color(theme::TEXT),
                    );

                    let path_text = record.path().to_string_lossy().into_owned();
                    let path_label = ui.add(
                        egui::Label::new(
                            RichText::new(elide_path(&path_text))
                                .size(10.8)
                                .color(theme::MUTED),
                        )
                        .truncate(),
                    );
                    match record {
                        Record::Done(report) => {
                            path_label
                                .on_hover_text(format!("输出文件：{}", report.output.display()));
                        }
                        Record::Failed { error, .. } => {
                            path_label.on_hover_text(error.clone());
                        }
                    }

                    match record {
                        Record::Done(report) => {
                            let has_note = report.stripped_brackets.any()
                                || report.unmappable > 0
                                || report.encoding.is_lossy()
                                || report.ignored_prefix;
                            if has_note {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if report.stripped_brackets.any() {
                                        chip(
                                            ui,
                                            report.stripped_brackets.label(),
                                            theme::ACCENT,
                                            theme::ACCENT_SOFT,
                                        );
                                    }
                                    if report.ignored_prefix {
                                        chip(
                                            ui,
                                            "已丢弃开头的伪 BOM",
                                            theme::WARN,
                                            theme::WARN_SOFT,
                                        );
                                    }
                                    if report.unmappable > 0 {
                                        chip(
                                            ui,
                                            &format!("{} 个字符无法映射", report.unmappable),
                                            theme::WARN,
                                            theme::WARN_SOFT,
                                        );
                                    }
                                    if report.encoding.is_lossy() {
                                        chip(
                                            ui,
                                            "存在非法字节，请核对内容",
                                            theme::WARN,
                                            theme::WARN_SOFT,
                                        );
                                    }
                                });
                            }
                        }
                        Record::Failed { error, .. } => {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(error).size(11.0).color(theme::DANGER),
                                )
                                .truncate(),
                            );
                        }
                    }
                });

                ui.with_layout(Layout::right_to_left(Align::Min), |ui| match record {
                    Record::Done(report) => {
                        chip(
                            ui,
                            &format!(
                                "{} → {}",
                                convert::human_size(report.bytes_in),
                                convert::human_size(report.bytes_out)
                            ),
                            theme::MUTED,
                            theme::INPUT_BG,
                        );
                        if report.encoding.already_gbk() {
                            chip(ui, "已是 GBK", theme::MUTED, theme::INPUT_BG);
                        } else if report.encoding.is_lossy() {
                            chip(
                                ui,
                                &format!("{} → GBK", report.encoding.label()),
                                theme::WARN,
                                theme::WARN_SOFT,
                            );
                        } else {
                            chip(
                                ui,
                                &format!("{} → GBK", report.encoding.label()),
                                theme::SUCCESS,
                                soft,
                            );
                        }
                    }
                    Record::Failed { .. } => {
                        chip(ui, "失败", theme::DANGER, soft);
                    }
                });
            });
        });
}

fn chip(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::semibold(10.5), fg);
    let padding = Vec2::new(7.0, 3.0);
    let (rect, _) = ui.allocate_exact_size(galley.size() + padding * 2.0, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
    ui.painter().galley(rect.min + padding, galley, fg);
}

fn draw_drop_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let rect = Rect::from_center_size(center, Vec2::splat(46.0));
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.7, color),
        StrokeKind::Inside,
    );

    let c = rect.center();
    let stroke = Stroke::new(1.7, color);
    painter.line_segment([c + Vec2::new(0.0, -10.0), c + Vec2::new(0.0, 7.0)], stroke);
    painter.line_segment([c + Vec2::new(0.0, 7.0), c + Vec2::new(-6.0, 1.5)], stroke);
    painter.line_segment([c + Vec2::new(0.0, 7.0), c + Vec2::new(6.0, 1.5)], stroke);
    painter.line_segment(
        [c + Vec2::new(-8.0, 13.0), c + Vec2::new(8.0, 13.0)],
        stroke,
    );
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn elide_path(path: &str) -> String {
    const MAX_CHARS: usize = 64;
    let count = path.chars().count();
    if count <= MAX_CHARS {
        return path.to_owned();
    }

    let head: String = path.chars().take(24).collect();
    let tail: String = path
        .chars()
        .skip(count.saturating_sub(MAX_CHARS - 25))
        .collect();
    format!("{head}…{tail}")
}
