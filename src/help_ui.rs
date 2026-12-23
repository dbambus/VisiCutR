//! Hilfefenster: die deutsche Anleitung aus `docs/`, eingebaut und damit
//! auch ohne Internet lesbar. Dargestellt wird der Teil von Markdown, den
//! diese Dateien nutzen: Überschriften, Absätze, Listen, Tabellen, Code,
//! Fettschrift und Verweise.

use crate::form;
use eframe::egui::{self, Color32, RichText, TextFormat, text::LayoutJob};
use visicut_core::i18n::{self, Language, tr};

struct Topic {
    title: &'static str,
    /// Dateiname in `docs/`, Ziel von Verweisen.
    file: &'static str,
    text: &'static str,
}

macro_rules! topic {
    ($title:literal, $file:literal) => {
        Topic {
            title: $title,
            file: $file,
            text: include_str!(concat!("../docs/", $file)),
        }
    };
}

/// Titel bewusst unübersetzt: Die Texte gibt es nur auf Deutsch.
const TOPICS: [Topic; 7] = [
    topic!("Erste Schritte", "Erste-Schritte.md"),
    topic!("Bedienung im Detail", "Bedienung.md"),
    topic!("Text, Formen, Schilder", "Text-Formen-Schilder.md"),
    topic!("Inkscape", "Inkscape-und-Befehlszeile.md"),
    topic!("Illustrator, CorelDRAW", "Illustrator-und-CorelDRAW.md"),
    topic!("Lasercutter und Kamera", "Lasercutter-Rotation-Kamera.md"),
    topic!("Installation", "Installation.md"),
];

#[derive(Debug, PartialEq)]
enum Block {
    Heading(usize, String),
    /// Einrückung (Ebenen), Aufzählungszeichen (leer für Absätze), Text.
    Text(usize, String, String),
    Code(String),
    Table(Vec<Vec<String>>),
    Rule,
}

/// Aufzählungszeichen am Zeilenanfang und der Rest der Zeile.
fn bullet(line: &str) -> Option<(String, &str)> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some(("•".into(), rest));
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = line[digits..].strip_prefix(". ")?;
    (digits > 0).then(|| (format!("{}.", &line[..digits]), rest))
}

fn parse(source: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut lines = source.lines().peekable();
    // Eine Leerzeile beendet den Absatz.
    let mut open = false;
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        let indent = line.len() - line.trim_start().len();
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if trimmed.is_empty() {
            open = false;
        } else if trimmed.starts_with("```") {
            let code: Vec<&str> = lines
                .by_ref()
                .take_while(|l| !l.trim().starts_with("```"))
                .collect();
            blocks.push(Block::Code(code.join("\n")));
            open = false;
        } else if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            blocks.push(Block::Heading(hashes, trimmed[hashes..].trim().into()));
            open = false;
        } else if trimmed == "---" {
            blocks.push(Block::Rule);
            open = false;
        } else if trimmed.starts_with('|') {
            let mut rows = Vec::new();
            let mut row = Some(trimmed);
            while let Some(line) = row {
                let cells: Vec<String> = line
                    .trim_matches('|')
                    .split('|')
                    .map(|c| c.trim().to_owned())
                    .collect();
                let rule = cells.iter().all(|c| c.chars().all(|c| "-: ".contains(c)));
                if !rule {
                    rows.push(cells);
                }
                row = lines.next_if(|l| l.trim().starts_with('|')).map(str::trim);
            }
            blocks.push(Block::Table(rows));
            open = false;
        } else if let Some((mark, rest)) = bullet(trimmed) {
            blocks.push(Block::Text(indent / 2, mark, rest.into()));
            open = true;
        } else if open && let Some(Block::Text(_, _, text)) = blocks.last_mut() {
            text.push(' ');
            text.push_str(trimmed);
        } else {
            blocks.push(Block::Text(indent / 2, String::new(), trimmed.into()));
            open = true;
        }
    }
    blocks
}

#[derive(Debug, PartialEq)]
enum Span<'a> {
    Plain(&'a str),
    Bold(&'a str),
    Code(&'a str),
    Link(&'a str, &'a str),
}

fn spans(mut text: &str) -> Vec<Span<'_>> {
    let mut result = Vec::new();
    while !text.is_empty() {
        let start = ["**", "`", "["].iter().filter_map(|m| text.find(m)).min();
        let Some(start) = start else {
            result.push(Span::Plain(text));
            break;
        };
        let rest = &text[start..];
        let found = if let Some(inner) = rest.strip_prefix("**") {
            inner
                .find("**")
                .map(|end| (Span::Bold(&inner[..end]), end + 4))
        } else if let Some(inner) = rest.strip_prefix('`') {
            inner
                .find('`')
                .map(|end| (Span::Code(&inner[..end]), end + 2))
        } else {
            rest.find("](").and_then(|middle| {
                let target = &rest[middle + 2..];
                target.find(')').map(|end| {
                    (
                        Span::Link(&rest[1..middle], &target[..end]),
                        middle + end + 3,
                    )
                })
            })
        };
        // Ohne Gegenstück ist das Zeichen gewöhnlicher Text.
        let (span, length) = found.unwrap_or((Span::Plain(&rest[..1]), 1));
        if start > 0 {
            result.push(Span::Plain(&text[..start]));
        }
        result.push(span);
        text = &rest[length..];
    }
    result
}

/// Text mit Fettschrift, Code und Verweisen; liefert das angeklickte Ziel.
fn rich_text(ui: &mut egui::Ui, text: &str) -> Option<String> {
    let mut clicked = None;
    let size = 14.5;
    let color = Color32::from_gray(35);
    let spans = spans(text);
    let has_links = spans.iter().any(|s| matches!(s, Span::Link(..)));
    let append = |job: &mut LayoutJob, span: &Span| match span {
        Span::Plain(t) => job.append(
            t,
            0.0,
            TextFormat::simple(egui::FontId::proportional(size), color),
        ),
        Span::Bold(t) => job.append(
            &t.replace('`', ""),
            0.0,
            TextFormat::simple(form::bold(size), color),
        ),
        Span::Code(t) => job.append(
            t,
            0.0,
            TextFormat {
                background: Color32::from_gray(238),
                ..TextFormat::simple(egui::FontId::monospace(size - 1.5), color)
            },
        ),
        Span::Link(..) => {}
    };
    if !has_links {
        let mut job = LayoutJob::default();
        spans.iter().for_each(|s| append(&mut job, s));
        ui.add(egui::Label::new(job).wrap());
        return None;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for span in &spans {
            if let Span::Link(title, target) = span {
                let title = title.replace(['`', '*'], "");
                let color = ui.visuals().hyperlink_color;
                let format = TextFormat {
                    underline: egui::Stroke::new(1.0, color),
                    ..TextFormat::simple(egui::FontId::proportional(size), color)
                };
                let job = LayoutJob::single_section(title, format);
                let link = ui
                    .add(egui::Label::new(job).sense(egui::Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(*target);
                if link.clicked() {
                    clicked = Some((*target).to_owned());
                }
            } else {
                let mut job = LayoutJob::default();
                append(&mut job, span);
                ui.label(job);
            }
        }
    });
    clicked
}

fn show_block(ui: &mut egui::Ui, index: usize, block: &Block) -> Option<String> {
    let mut clicked = None;
    match block {
        Block::Heading(level, text) => {
            ui.add_space(if index == 0 { 0.0 } else { 10.0 });
            let size = [22.0, 18.0, 16.0][(level - 1).min(2)];
            let text = text.replace(['`', '*'], "");
            ui.label(RichText::new(text).font(form::bold(size)));
            ui.add_space(2.0);
        }
        Block::Text(level, mark, text) => {
            ui.horizontal_top(|ui| {
                ui.add_space(*level as f32 * 12.0);
                if !mark.is_empty() {
                    ui.add_sized([20.0, 18.0], egui::Label::new(RichText::new(mark).strong()));
                }
                ui.vertical(|ui| clicked = rich_text(ui, text));
            });
            ui.add_space(4.0);
        }
        Block::Code(text) => {
            egui::Frame::new()
                .fill(Color32::from_gray(240))
                .corner_radius(4.0)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.monospace(text);
                });
            ui.add_space(4.0);
        }
        Block::Table(rows) => {
            let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let width = (ui.available_width() - 12.0 * columns as f32) / columns as f32;
            egui::Grid::new(("help_table", index))
                .striped(true)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for (row, cells) in rows.iter().enumerate() {
                        for cell in cells {
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                let target = if row == 0 {
                                    rich_text(ui, &format!("**{}**", cell.replace("**", "")))
                                } else {
                                    rich_text(ui, cell)
                                };
                                clicked = target.or(clicked.take());
                            });
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
        }
        Block::Rule => {
            ui.separator();
        }
    }
    clicked
}

/// Thema, zu dem ein Verweis führt (`Bedienung.md#…`).
fn topic_of(target: &str) -> Option<usize> {
    let file = target.split('#').next()?;
    TOPICS.iter().position(|t| t.file == file)
}

/// Verweis auf eine Datei, die nicht eingebaut ist: ihre Seite bei GitHub.
fn online(target: &str) -> String {
    if target.contains("://") {
        return target.to_owned();
    }
    let path = target
        .strip_prefix("../")
        .map_or(format!("docs/{target}"), str::to_owned);
    format!("{}/blob/master/{path}", visicut_core::update::REPOSITORY)
}

#[derive(Default)]
pub struct HelpUi {
    open: bool,
    topic: usize,
    /// Blöcke des gezeigten Themas.
    blocks: Option<(usize, Vec<Block>)>,
}

impl HelpUi {
    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = true;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("help"),
            egui::ViewportBuilder::default()
                .with_title(tr("Anleitung"))
                .with_inner_size([860.0, 680.0])
                .with_min_inner_size([520.0, 320.0]),
            |ctx, class| {
                if class == egui::ViewportClass::Embedded {
                    egui::Window::new(tr("Anleitung"))
                        .open(&mut open)
                        .default_size([860.0, 600.0])
                        .show(ctx, |ui| {
                            ui.set_min_size(ui.available_size());
                            self.content(ui)
                        });
                    return;
                }
                egui::CentralPanel::default().show(ctx, |ui| self.content(ui));
                if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape))
                {
                    open = false;
                }
            },
        );
        self.open = open;
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        if i18n::language() != Language::German {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Die eingebaute Anleitung gibt es nur auf Deutsch."));
                if ui.link(tr("Projektseite öffnen")).clicked() {
                    let url = format!("{}#readme", visicut_core::update::REPOSITORY);
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            });
            ui.separator();
        }
        let before = self.topic;
        egui::SidePanel::left("help_topics")
            .resizable(false)
            .exact_width(190.0)
            .show_inside(ui, |ui| {
                for (index, topic) in TOPICS.iter().enumerate() {
                    let button =
                        egui::Button::selectable(self.topic == index, RichText::new(topic.title));
                    if ui.add_sized([ui.available_width(), 28.0], button).clicked() {
                        self.topic = index;
                    }
                }
            });
        if self.blocks.as_ref().is_none_or(|(t, _)| *t != self.topic) {
            self.blocks = Some((self.topic, parse(TOPICS[self.topic].text)));
        }
        let mut clicked = None;
        egui::CentralPanel::default().show_inside(ui, |ui| {
            let mut area = egui::ScrollArea::vertical()
                .id_salt(("help", self.topic))
                .auto_shrink([false, false]);
            if before != self.topic {
                area = area.vertical_scroll_offset(0.0);
            }
            area.show(ui, |ui| {
                for (index, block) in self.blocks.iter().flat_map(|(_, b)| b).enumerate() {
                    clicked = show_block(ui, index, block).or(clicked.take());
                }
            });
        });
        if let Some(target) = clicked {
            match topic_of(&target) {
                Some(index) => self.topic = index,
                None => ui.ctx().open_url(egui::OpenUrl::new_tab(online(&target))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_join_wrapped_lines_and_keep_lists_and_tables() {
        let blocks = parse(
            "# Titel\n\nEin Absatz\nmit Umbruch.\n\n1. Eins\n   weiter\n- Punkt\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```sh\nx\n```\n",
        );
        assert_eq!(
            blocks,
            [
                Block::Heading(1, "Titel".into()),
                Block::Text(0, String::new(), "Ein Absatz mit Umbruch.".into()),
                Block::Text(0, "1.".into(), "Eins weiter".into()),
                Block::Text(0, "•".into(), "Punkt".into()),
                Block::Table(vec![
                    vec!["A".into(), "B".into()],
                    vec!["1".into(), "2".into()]
                ]),
                Block::Code("x".into()),
            ]
        );
    }

    #[test]
    fn spans_split_bold_code_and_links_and_survive_open_marks() {
        assert_eq!(
            spans("a **b** `c` [d](e.md) [f"),
            [
                Span::Plain("a "),
                Span::Bold("b"),
                Span::Plain(" "),
                Span::Code("c"),
                Span::Plain(" "),
                Span::Link("d", "e.md"),
                Span::Plain(" "),
                Span::Plain("["),
                Span::Plain("f"),
            ]
        );
    }

    #[test]
    fn every_topic_parses_and_its_links_have_a_target() {
        let docs = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/docs"));
        for topic in &TOPICS {
            assert!(parse(topic.text).len() > 3, "{}", topic.file);
            for block in parse(topic.text) {
                let Block::Text(_, _, text) = block else {
                    continue;
                };
                for span in spans(&text) {
                    if let Span::Link(_, target) = span
                        && !target.contains("://")
                    {
                        let file = target.split('#').next().unwrap();
                        assert!(
                            file.is_empty() || docs.join(file).exists(),
                            "{}: {target}",
                            topic.file
                        );
                    }
                }
            }
        }
        assert_eq!(topic_of("Bedienung.md#sprache"), Some(1));
        assert!(online("../CHANGELOG.md").ends_with("/blob/master/CHANGELOG.md"));
    }
}
