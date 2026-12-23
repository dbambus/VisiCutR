//! Bausteine der Oberfläche im Stil von Bambu Studio: dunkle Reiterleiste,
//! orange Akzente, Abschnitte als Karten mit Überschrift, Zeilen mit
//! Bezeichnung links und Bedienelement rechts, segmentierte Auswahl.

use eframe::egui::{self, Color32, CornerRadius, RichText, Sense, Stroke, Vec2};

/// Akzentfarbe (gedecktes Orange, dunkel genug für weiße Schrift).
pub const ACCENT: Color32 = Color32::from_rgb(192, 98, 30);
/// Dunkle Reiterleiste oben.
pub const TOPBAR: Color32 = Color32::from_rgb(38, 46, 48);
/// Hintergrund der Seitenleiste (weiß wie in Bambu Studio).
pub const SIDEBAR: Color32 = Color32::WHITE;
/// Kopfleisten der Bereiche.
const HEADER: Color32 = Color32::from_gray(233);
/// Linien über und unter den Bereichsköpfen, dunkler als [`DIVIDER`].
const HEADER_LINE: Color32 = Color32::from_gray(178);
/// Hintergrund hinter dem Arbeitsbett.
pub const CANVAS: Color32 = Color32::from_gray(226);
const CARD_STROKE: Color32 = Color32::from_gray(218);
const DIVIDER: Color32 = Color32::from_gray(212);

/// Abstände, Rundungen und Rahmen etwas näher an macOS.
pub fn apply_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = Vec2::new(8.0, 4.0);
        style.spacing.button_padding = Vec2::new(8.0, 3.0);
        // Eine Höhe für alle Knöpfe, Felder und Auswahlen.
        style.spacing.interact_size.y = 24.0;
        let visuals = &mut style.visuals;
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.menu_corner_radius = CornerRadius::same(8);
        visuals.hyperlink_color = ACCENT;
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = CornerRadius::same(4);
        }
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(205));
        visuals.widgets.inactive.weak_bg_fill = Color32::WHITE;
        visuals.widgets.inactive.bg_fill = Color32::WHITE;
        visuals.widgets.hovered.weak_bg_fill = Color32::from_gray(244);
        visuals.widgets.hovered.bg_fill = Color32::from_gray(244);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_gray(185));
        visuals.widgets.active.weak_bg_fill = Color32::from_gray(228);
        visuals.widgets.active.bg_fill = Color32::from_gray(228);
        // Dunklere Schrift als egui (Grau 80/60): besser lesbar.
        visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(30);
        visuals.widgets.inactive.fg_stroke.color = Color32::from_gray(25);
        visuals.widgets.hovered.fg_stroke.color = Color32::from_gray(10);
        visuals.widgets.active.fg_stroke.color = Color32::BLACK;
        visuals.weak_text_color = Some(Color32::from_gray(95));
        visuals.disabled_alpha = 0.6;
    });
}

/// Systemschrift in normaler Stärke statt egui's dünner Ubuntu-Light;
/// Ubuntu-Light bleibt als Ersatz für fehlende Zeichen.
pub fn apply_fonts(ctx: &egui::Context) {
    const CANDIDATES: &[&str] = &[
        "/System/Library/Fonts/SFNS.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    // Fetter Schnitt für Überschriften: Datei und Index in einer Sammlung.
    const BOLD: &[(&str, u32)] = &[
        ("/System/Library/Fonts/HelveticaNeue.ttc", 1),
        ("/System/Library/Fonts/Helvetica.ttc", 1),
        ("C:\\Windows\\Fonts\\segoeuib.ttf", 0),
        ("/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf", 0),
        ("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 0),
    ];
    let mut fonts = egui::FontDefinitions::default();
    if let Some(data) = CANDIDATES.iter().find_map(|path| std::fs::read(path).ok()) {
        // Lebt ohnehin bis zum Programmende; so teilt die Schriftauswahl die
        // Daten als Ersatzschrift, ohne sie zu kopieren.
        let data: &'static [u8] = Box::leak(data.into_boxed_slice());
        let _ = crate::font_preview::FALLBACK.set(data);
        fonts.font_data.insert(
            "system".to_owned(),
            egui::FontData::from_static(data).into(),
        );
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "system".to_owned());
    }
    // Die Familie gibt es immer (sonst bricht egui ab); ohne Fettschnitt
    // fällt sie auf die normale Schrift zurück.
    let mut bold = fonts.families[&egui::FontFamily::Proportional].clone();
    if let Some((data, index)) = BOLD
        .iter()
        .find_map(|(path, index)| std::fs::read(path).ok().map(|d| (d, *index)))
    {
        let mut font = egui::FontData::from_owned(data);
        font.index = index;
        fonts.font_data.insert("bold".to_owned(), font.into());
        bold.insert(0, "bold".to_owned());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name(BOLD_FAMILY.into()), bold);
    ctx.set_fonts(fonts);
}

const BOLD_FAMILY: &str = "bold";

/// Fette Schrift in `size` Punkten (Überschriften).
pub fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(BOLD_FAMILY.into()))
}

/// Bereich wie „Process“ in Bambu Studio: graue Kopfleiste über die volle
/// Breite, darunter der Inhalt mit Rand.
pub fn section<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    section_with(ui, title, |_| {}, add)
}

/// [`section`] mit Elementen rechts in der Kopfleiste.
pub fn section_with<R>(
    ui: &mut egui::Ui,
    title: &str,
    header: impl FnOnce(&mut egui::Ui),
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    panel_header(ui, title, header);
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 6,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Zahlenfeld, das Dezimalpunkt und Dezimalkomma annimmt; für alle
/// Gleitkommawerte statt `egui::DragValue::new`.
pub fn number<N: egui::emath::Numeric>(value: &mut N) -> egui::DragValue<'_> {
    egui::DragValue::new(value).custom_parser(parse_number)
}

/// Wie der Parser von egui (ohne Leerzeichen, auch mit „−“), dazu „0,5“.
fn parse_number(text: &str) -> Option<f64> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '−' => '-',
            ',' => '.',
            c => c,
        })
        .collect();
    text.parse().ok()
}

/// Zahlenfeld wie in Bambu Studio: feste Breite, Einheit grau rechts im Feld.
pub fn unit_value<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    unit: &str,
    width: f32,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), egui::Sense::hover());
    // Weiß wie Auswahl- und Textfelder, auch auf grauem Fensterhintergrund.
    ui.painter().rect_filled(
        rect,
        3.0,
        if ui.is_enabled() {
            Color32::WHITE
        } else {
            Color32::from_gray(245)
        },
    );
    let unit_galley = ui.painter().layout_no_wrap(
        unit.to_owned(),
        egui::FontId::proportional(12.0),
        Color32::from_gray(95),
    );
    let field = egui::Rect::from_min_max(
        rect.min + Vec2::new(1.0, 1.0),
        egui::pos2(
            rect.right() - unit_galley.size().x - 10.0,
            rect.bottom() - 1.0,
        ),
    );
    let response = ui
        .scope_builder(egui::UiBuilder::new().max_rect(field), |ui| {
            // Den Rahmen zeichnet das Feld selbst.
            let visuals = &mut ui.visuals_mut().widgets;
            for widget in [
                &mut visuals.inactive,
                &mut visuals.hovered,
                &mut visuals.active,
            ] {
                widget.bg_stroke = Stroke::NONE;
                widget.weak_bg_fill = Color32::TRANSPARENT;
                widget.bg_fill = Color32::TRANSPARENT;
            }
            let drag = number(value).speed(0.1).range(range);
            // Ganzzahlen (etwa Durchgänge) ohne Nachkommastellen.
            let drag = if N::INTEGRAL {
                drag.fixed_decimals(0)
            } else {
                drag.max_decimals(2)
            };
            ui.add_sized(field.size(), drag)
        })
        .inner;
    let active = response.hovered() || response.has_focus() || response.dragged();
    ui.painter().rect_stroke(
        rect,
        3.0,
        Stroke::new(
            1.0,
            if active {
                ACCENT
            } else {
                Color32::from_gray(205)
            },
        ),
        egui::StrokeKind::Inside,
    );
    let unit_pos = egui::pos2(
        rect.right() - unit_galley.size().x - 7.0,
        rect.center().y - unit_galley.size().y / 2.0,
    );
    ui.painter()
        .galley(unit_pos, unit_galley, Color32::from_gray(95));
    response
}

/// Weiße, abgerundete Karte über die volle Breite.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let inner = egui::Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0, CARD_STROKE))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner;
    ui.add_space(4.0);
    inner
}

/// Schwarz oder Weiß, je nachdem, was auf `fill` besser lesbar ist.
fn text_on(fill: Color32) -> Color32 {
    let c = egui::Rgba::from(fill);
    let luminance = 0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b();
    if luminance > 0.25 {
        Color32::from_gray(20)
    } else {
        Color32::WHITE
    }
}

/// Karte mit farbigem Kopf: Symbol, fetter Titel, rechts `note` und ein
/// Winkel. Ein Klick auf den Kopf liefert `true`; ob die Karte offen ist
/// (`open`), entscheidet der Aufrufer in `add`. `idle`: hat nichts zu tun,
/// blass und zugeklappt nur der Kopf.
pub fn color_card(
    ui: &mut egui::Ui,
    color: Color32,
    icon: crate::object_bar::Icon,
    (title, note): (&str, &str),
    open: bool,
    idle: bool,
    add: impl FnOnce(&mut egui::Ui),
) -> bool {
    const HEADER_HEIGHT: f32 = 28.0;
    const RADIUS: u8 = 7;
    let color = if idle {
        color.lerp_to_gamma(Color32::WHITE, 0.85)
    } else {
        color
    };
    let body = open || !idle;
    let card = egui::Frame::new()
        .stroke(Stroke::new(1.0, color))
        .corner_radius(RADIUS)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), HEADER_HEIGHT),
                Sense::click(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::CollapsingHeader,
                    ui.is_enabled(),
                    open,
                    title,
                )
            });
            let fill = if response.hovered() || response.has_focus() {
                color.lerp_to_gamma(Color32::BLACK, 0.12)
            } else {
                color
            };
            let text = if idle {
                Color32::from_gray(75)
            } else {
                text_on(color)
            };
            let painter = ui.painter();
            painter.rect_filled(
                rect,
                CornerRadius {
                    nw: RADIUS,
                    ne: RADIUS,
                    sw: if body { 0 } else { RADIUS },
                    se: if body { 0 } else { RADIUS },
                },
                fill,
            );
            let center = rect.center().y;
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(rect.left() + 20.0, center),
                Vec2::splat(25.0),
            );
            crate::object_bar::paint(painter, icon, icon_rect, text);
            painter.text(
                egui::pos2(rect.left() + 38.0, center),
                egui::Align2::LEFT_CENTER,
                title,
                bold(16.0),
                text,
            );
            let x = rect.right() - 16.0;
            let dy = if open { -2.5 } else { 2.5 };
            painter.add(egui::Shape::line(
                vec![
                    egui::pos2(x - 5.0, center - dy),
                    egui::pos2(x, center + dy),
                    egui::pos2(x + 5.0, center - dy),
                ],
                Stroke::new(1.6, text),
            ));
            painter.text(
                egui::pos2(x - 13.0, center),
                egui::Align2::RIGHT_CENTER,
                note,
                egui::FontId::proportional(13.0),
                text,
            );
            if body {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 10,
                        right: 10,
                        top: 4,
                        bottom: 7,
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.set_width(ui.available_width());
                        add(ui);
                    });
            }
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        });
    card.inner
}

/// „?“ im Kreis; die Erklärung erscheint beim Überfahren.
pub fn help(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    let color = Color32::from_gray(75);
    ui.painter()
        .circle(rect.center(), 8.5, Color32::WHITE, Stroke::new(1.0, color));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "?",
        bold(12.0),
        color,
    );
    response
        .on_hover_cursor(egui::CursorIcon::Help)
        .on_hover_ui(|ui| {
            ui.set_max_width(320.0);
            add(ui);
        });
}

/// Zeile wie `LabeledContent`: Bezeichnung links, Bedienelement rechtsbündig.
/// Die Elemente in `add` stehen von rechts nach links.
pub fn row<R>(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add)
            .inner
    })
    .inner
}

/// Größe der Erläuterungstexte: etwa wie der Fließtext, nur grau.
pub const CAPTION_SIZE: f32 = 13.0;

/// Grauer Erläuterungstext, umbrechend.
pub fn caption(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.add(
        egui::Label::new(
            RichText::new(text.into())
                .size(CAPTION_SIZE)
                .color(Color32::from_gray(75)),
        )
        .wrap(),
    );
}

/// Dünne waagerechte Linie ohne Abstand (wie `Divider`).
pub fn divider(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, DIVIDER));
}

/// Umschalter wie „Global / Objects“ in Bambu Studio: graue Pille, die
/// gewählte Option orange; liefert die neu gewählte Option.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    current: T,
    options: &[(T, &str)],
) -> Option<T> {
    let options: Vec<(T, &str, Color32)> = options.iter().map(|&(v, t)| (v, t, ACCENT)).collect();
    segmented_colored(ui, current, &options)
}

/// [`segmented`] mit eigener Farbe je Wahl: der gewählte Teil nimmt seine
/// Farbe an (z. B. die Verfahrensfarbe).
pub fn segmented_colored<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    current: T,
    options: &[(T, &str, Color32)],
) -> Option<T> {
    let mut chosen = None;
    egui::Frame::new()
        .fill(Color32::from_gray(232))
        .corner_radius(13.0)
        .inner_margin(2.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let count = options.len().max(1) as f32;
            let width = ui.available_width() / count;
            ui.horizontal(|ui| {
                for &(value, title, color) in options {
                    let selected = value == current;
                    let text = RichText::new(title).color(if selected {
                        Color32::WHITE
                    } else {
                        Color32::from_gray(55)
                    });
                    let button = egui::Button::new(if selected { text.strong() } else { text })
                        .fill(if selected {
                            color
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(Stroke::NONE)
                        .corner_radius(11.0)
                        .truncate();
                    if ui.add_sized([width, 22.0], button).clicked() && !selected {
                        chosen = Some(value);
                    }
                }
            });
        });
    chosen
}

/// Hervorgehobene Schaltfläche (wie `.borderedProminent`).
pub fn prominent(ui: &mut egui::Ui, enabled: bool, title: &str) -> bool {
    ui.add_enabled(enabled, primary_button(title)).clicked()
}

/// Orange Hauptschaltfläche (Bambu Studio „Slice“ / „Print“).
pub fn primary_button(title: &str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(title.to_owned())
            .color(Color32::WHITE)
            .strong(),
    )
    .fill(ACCENT)
    .stroke(Stroke::NONE)
    .min_size(Vec2::new(0.0, 28.0))
}

/// Reiter der dunklen Leiste: gewählt orange hinterlegt, sonst hell auf dunkel.
pub fn top_tab(ui: &mut egui::Ui, selected: bool, title: &str) -> egui::Response {
    let text = RichText::new(title).size(15.0).color(if selected {
        Color32::WHITE
    } else {
        Color32::from_gray(232)
    });
    ui.add(
        egui::Button::new(text)
            .fill(if selected {
                ACCENT
            } else {
                Color32::TRANSPARENT
            })
            .stroke(Stroke::NONE)
            .corner_radius(0.0)
            .min_size(Vec2::new(150.0, 40.0)),
    )
}

/// Beschrifteter Schalter auf der dunklen Leiste.
pub fn top_switch(ui: &mut egui::Ui, on: bool, title: &str) -> egui::Response {
    let font = egui::FontId::proportional(14.0);
    let text = Color32::from_gray(232);
    let galley = ui.painter().layout_no_wrap(title.to_owned(), font, text);
    let size = Vec2::new(galley.size().x + 44.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), on, title)
    });
    let track = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 18.0, rect.center().y),
        Vec2::new(34.0, 18.0),
    );
    let position = ui.ctx().animate_bool_responsive(response.id, on);
    let fill = if on { ACCENT } else { Color32::from_gray(105) };
    ui.painter().rect_filled(track, 9.0, fill);
    let x = egui::lerp(track.left() + 9.0..=track.right() - 9.0, position);
    ui.painter()
        .circle_filled(egui::pos2(x, track.center().y), 7.0, Color32::WHITE);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, Color32::WHITE),
            egui::StrokeKind::Inside,
        );
    }
    let at = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, text);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Symbol auf der dunklen Leiste (Haus für das Datei-Menü).
pub fn top_icon(ui: &mut egui::Ui, icon: crate::object_bar::Icon) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(48.0, 40.0), egui::Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    if response.hovered() || open {
        ui.painter().rect_filled(rect, 0.0, Color32::from_gray(62));
    }
    let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(30.0));
    crate::object_bar::paint(ui.painter(), icon, icon_rect, Color32::from_gray(235));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Kopfzeile eines Seitenleisten-Bereichs wie „Printer“ / „Process“ in
/// Bambu Studio: graue Leiste über die volle Breite mit Titel.
pub fn panel_header(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let response = egui::Frame::new()
        .fill(HEADER)
        .inner_margin(egui::Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(14.5)
                        .color(Color32::from_gray(25)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
            });
        })
        .response;
    let rect = response.rect;
    let stroke = Stroke::new(1.0, HEADER_LINE);
    ui.painter().hline(rect.x_range(), rect.top(), stroke);
    ui.painter().hline(rect.x_range(), rect.bottom(), stroke);
}

/// Auswahlfeld wie in Bambu Studio: dünner heller Rahmen, Winkel links vor
/// dem Text, orangefarbener Rahmen beim Überfahren. Gleiche Bedienung wie
/// `egui::ComboBox` (`from_id_salt`, `selected_text`, `width`, `height`,
/// `show_ui`).
pub struct Dropdown {
    id: egui::Id,
    text: egui::WidgetText,
    width: Option<f32>,
    height: Option<f32>,
}

impl Dropdown {
    pub fn from_id_salt(salt: impl std::hash::Hash) -> Self {
        Self {
            id: egui::Id::new(salt),
            text: egui::WidgetText::default(),
            width: None,
            height: None,
        }
    }

    pub fn selected_text(mut self, text: impl Into<egui::WidgetText>) -> Self {
        self.text = text.into();
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    pub fn show_ui<R>(
        self,
        ui: &mut egui::Ui,
        add: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<Option<R>> {
        let id = ui.make_persistent_id(self.id);
        // Ohne feste Breite so breit wie der Text (mindestens `combo_width`).
        let natural = self
            .text
            .clone()
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Button,
            )
            .size()
            .x
            + 35.0;
        let width = self
            .width
            .unwrap_or_else(|| natural.max(ui.spacing().combo_width));
        let height = ui.spacing().interact_size.y.max(24.0);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let popup = id.with("popup");
        let open = egui::Popup::is_id_open(ui.ctx(), popup);
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let enabled = ui.is_enabled();
            let border = if enabled && (response.hovered() || open) {
                ACCENT
            } else {
                Color32::from_gray(205)
            };
            painter.rect(
                rect,
                3.0,
                if enabled {
                    Color32::WHITE
                } else {
                    Color32::from_gray(245)
                },
                Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            );
            // Winkel „﹀“ links, offen „︿“.
            let ink = if enabled {
                Color32::from_gray(90)
            } else {
                Color32::from_gray(170)
            };
            let c = egui::pos2(rect.left() + 13.0, rect.center().y);
            let (dy, w) = (if open { -2.0 } else { 2.0 }, 4.0);
            painter.line(
                vec![
                    egui::pos2(c.x - w, c.y - dy),
                    egui::pos2(c.x, c.y + dy),
                    egui::pos2(c.x + w, c.y - dy),
                ],
                Stroke::new(1.2, ink),
            );
            let left = rect.left() + 25.0;
            let galley = self.text.into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                (rect.right() - 8.0 - left).max(0.0),
                egui::TextStyle::Button,
            );
            let text_color = if enabled {
                Color32::from_gray(30)
            } else {
                Color32::from_gray(130)
            };
            painter.galley(
                egui::pos2(left, rect.center().y - galley.size().y / 2.0),
                galley,
                text_color,
            );
        }
        let max_height = self.height.unwrap_or(ui.spacing().combo_height);
        let inner = egui::Popup::menu(&response)
            .id(popup)
            .width(width)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                // Liste so breit wie das Feld (egui nimmt die Breite nur als
                // Vorschlag und schrumpft auf den Inhalt).
                let frame = ui.spacing().menu_margin.sum().x + 2.0;
                ui.set_min_width(width - frame);
                egui::ScrollArea::vertical()
                    .max_height(max_height)
                    .show(ui, add)
                    .inner
            })
            .map(|r| r.inner);
        egui::InnerResponse::new(inner, response)
    }
}

/// Überschrift einer Einstellungsseite, darunter eine doppelte Linie über
/// die ganze Breite.
pub fn page_heading(ui: &mut egui::Ui, title: &str) {
    let size = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Heading)
        .map_or(20.0, |font| font.size);
    ui.label(RichText::new(title).font(bold(size)));
    ui.add_space(4.0);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 5.0), egui::Sense::hover());
    let stroke = egui::Stroke::new(1.0, Color32::from_gray(150));
    ui.painter().hline(rect.x_range(), rect.top() + 0.5, stroke);
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, stroke);
    ui.add_space(8.0);
}

fn tool_windows_lock_id() -> egui::Id {
    egui::Id::new("tool_windows_locked")
}

/// Sperrt die Werkzeugfenster, solange im Hauptfenster ein Dialog offen ist.
/// Sie sind eigene Fenster des Betriebssystems; die Sperre eines Modals gilt
/// in egui nur je Fenster. Sonst änderte etwa „Einfügen“ im Textfenster das
/// Projekt, während die Sende-Bestätigung noch den alten Auftrag zeigt
/// (Audit 1.0.3, M3).
pub fn lock_tool_windows(ctx: &egui::Context, locked: bool) {
    ctx.data_mut(|d| d.insert_temp(tool_windows_lock_id(), locked));
}

fn tool_windows_locked(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(tool_windows_lock_id()))
        .unwrap_or(false)
}

/// Zusatzfenster als eigenes Fenster des Betriebssystems, unabhängig vom
/// Hauptfenster verschiebbar (auch auf einen anderen Bildschirm). Die Höhe
/// folgt dem Inhalt; ohne Unterstützung für eigene Fenster erscheint es
/// innerhalb des Hauptfensters. `open` wird beim Schließen falsch.
pub fn tool_window(
    ctx: &egui::Context,
    id: impl std::hash::Hash,
    title: &str,
    width: f32,
    open: &mut bool,
    add: impl FnOnce(&mut egui::Ui),
) {
    let viewport = egui::ViewportId::from_hash_of(("tool_window", &id));
    let locked = tool_windows_locked(ctx);
    let mut add = Some(add);
    let mut run = move |ui: &mut egui::Ui| {
        if let Some(add) = add.take() {
            if locked {
                ui.label(
                    RichText::new(visicut_core::i18n::tr(
                        "Gesperrt, solange im Hauptfenster eine Rückfrage offen ist",
                    ))
                    .color(Color32::from_rgb(180, 75, 40)),
                );
                ui.disable();
            }
            add(ui);
        }
    };
    ctx.show_viewport_immediate(
        viewport,
        egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([width, 200.0])
            .with_min_inner_size([width * 0.6, 120.0]),
        |ctx, class| {
            if class == egui::ViewportClass::Embedded {
                egui::Window::new(title)
                    .id(egui::Id::new(viewport))
                    .open(open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(width)
                    .pivot(egui::Align2::CENTER_CENTER)
                    .default_pos(ctx.content_rect().center())
                    .show(ctx, &mut run);
                return;
            }
            let panel = egui::CentralPanel::default().show(ctx, |ui| {
                // Nur den Inhalt messen: das Panel selbst reicht immer bis zum
                // Fensterrand, damit würde das Fenster nie kleiner.
                let content = ui.scope(&mut run).response.rect;
                (content.top(), content.bottom())
            });
            // Fensterhöhe an den Inhalt anpassen, unten so viel Rand wie oben.
            let (top, bottom) = panel.inner;
            let wanted = (bottom + top - panel.response.rect.top()).ceil();
            let current = ctx.input(|i| i.viewport().inner_rect.map(|r| r.height()));
            if current.is_some_and(|h| (h - wanted).abs() > 1.0) {
                let width = ctx.input(|i| i.viewport().inner_rect.map_or(width, |r| r.width()));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, wanted)));
            }
            if ctx.input(|i| i.viewport().close_requested()) {
                *open = false;
            }
        },
    );
}

// Dialoge nach docs/UI-Hinweise.md: zwei Rahmen, Titel und Text zentriert,
// Knöpfe mittig mit der Hauptaktion rechts.

/// Rahmen und Symbol von Hinweisen auf Fehler.
pub const ALERT_RED: Color32 = Color32::from_rgb(205, 40, 40);

/// Breite des Inhalts aller Dialoge.
pub const DIALOG_WIDTH: f32 = 460.0;

/// Modaler Dialog: außen der Popup-Rahmen, innen ein Rahmen in `color`
/// ([`ACCENT`] für Rückfragen, [`ALERT_RED`] für Hinweise auf Fehler).
pub fn dialog<R>(
    ctx: &egui::Context,
    id: egui::Id,
    color: Color32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::ModalResponse<R> {
    // Verschiebbar: Versatz zur Mitte und das Bild, in dem der Dialog
    // zuletzt zu sehen war. Ein neu geöffneter Dialog steht wieder mittig.
    let state_id = id.with("dialog_offset");
    let pass = ctx.cumulative_pass_nr();
    let (offset, last_rect) = ctx
        .data(|d| d.get_temp::<(Vec2, u64, egui::Rect)>(state_id))
        .filter(|(_, last, _)| *last + 1 >= pass)
        .map_or((Vec2::ZERO, None), |(offset, _, rect)| (offset, Some(rect)));
    let area = egui::Modal::default_area(id).anchor(egui::Align2::CENTER_CENTER, offset);
    let outer = egui::Frame::popup(&ctx.style()).inner_margin(5.0);
    let modal = egui::Modal::new(id)
        .area(area)
        .frame(outer)
        .show(ctx, |ui| {
            // Vor dem Inhalt angemeldet (Lage aus dem letzten Bild), damit Knöpfe
            // darüber liegen und ihre Klicks behalten; gezogen wird auf freier
            // Fläche und auf Text, der dafür nicht markierbar ist.
            let drag =
                last_rect.map(|rect| ui.interact(rect, id.with("dialog_drag"), Sense::drag()));
            ui.style_mut().interaction.selectable_labels = false;
            let shown = egui::Frame::new()
                .stroke(Stroke::new(2.0, color))
                .corner_radius(7.0)
                .inner_margin(egui::Margin::symmetric(18, 14))
                .show(ui, |ui| {
                    ui.set_width(DIALOG_WIDTH);
                    add(ui)
                });
            let delta = match drag {
                Some(drag) if drag.dragged() => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    drag.drag_delta()
                }
                _ => Vec2::ZERO,
            };
            (shown.inner, delta)
        });
    let (inner, delta) = modal.inner;
    // Ganz im Fenster halten.
    let screen = ctx.content_rect();
    let rect = modal.response.rect;
    let room = ((screen.size() - rect.size()) / 2.0).max(Vec2::ZERO);
    let moved = (offset + delta).clamp(-room, room);
    // Die Lage im nächsten Bild, für die Zieh-Fläche.
    let next = rect.translate(moved - offset);
    ctx.data_mut(|d| d.insert_temp(state_id, (moved, pass, next)));
    egui::ModalResponse {
        response: modal.response,
        backdrop_response: modal.backdrop_response,
        inner,
        is_top_modal: modal.is_top_modal,
        any_popup_open: modal.any_popup_open,
    }
}

/// Zentrierter Titel in Fettschrift; mit `warning` davor ein „⚠“ in
/// `color` (Rückfragen, bei denen etwas verloren gehen oder abgeschnitten
/// werden kann, und Hinweise).
pub fn dialog_title(ui: &mut egui::Ui, title: &str, warning: bool, color: Color32) {
    ui.vertical_centered(|ui| {
        let mut job = egui::text::LayoutJob::default();
        let size = 20.0;
        if warning {
            job.append(
                "⚠  ",
                0.0,
                egui::TextFormat::simple(egui::FontId::proportional(size), color),
            );
        }
        job.append(
            title,
            0.0,
            egui::TextFormat::simple(bold(size), ui.visuals().strong_text_color()),
        );
        ui.label(job);
    });
    ui.add_space(6.0);
}

/// Zentrierter Text unter dem Titel.
pub fn dialog_text(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) {
    ui.vertical_centered(|ui| ui.label(text));
}

/// Empfehlung im Dialog: „Empfohlen: …“ zentriert in Fettschrift, mit
/// etwas Abstand zum Text darüber. `text` ohne „Empfohlen:“.
pub fn dialog_recommendation(ui: &mut egui::Ui, text: &str) {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    ui.add_space(4.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(format!("{} {text}", visicut_core::i18n::tr("Empfohlen:")))
                .font(bold(size)),
        )
    });
}

/// Knopf neben dem Hauptknopf, gleich hoch wie [`primary_button`].
pub fn secondary_button(title: &str) -> egui::Button<'static> {
    egui::Button::new(title.to_owned()).min_size(Vec2::new(0.0, 28.0))
}

/// Knopfzeile mittig unter dem Text. Reihenfolge beim Hinzufügen: links
/// Abbrechen, rechts die Hauptaktion. Die Breite der Zeile steht erst nach
/// dem Zeichnen fest; sie wird für das nächste Bild gemerkt.
pub fn dialog_buttons<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(12.0);
    let id = ui.id().with("dialog_buttons");
    let known: Option<f32> = ui.data(|d| d.get_temp(id));
    ui.horizontal(|ui| {
        let indent = (ui.available_width() - known.unwrap_or(0.0)) / 2.0;
        ui.add_space(indent.max(0.0));
        let start = ui.cursor().min.x;
        let result = add(ui);
        let width = ui.min_rect().right() - start;
        if known.is_none_or(|w| (w - width).abs() > 0.5) {
            ui.data_mut(|d| d.insert_temp(id, width));
            ui.ctx().request_repaint();
        }
        result
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, Pos2, RawInput, Rect};

    /// One frame with `events`; returns the dialog rect and whether the
    /// button was clicked.
    fn frame(ctx: &egui::Context, events: Vec<Event>) -> (Rect, bool, Rect) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))),
            events,
            ..Default::default()
        };
        let mut result = (Rect::NOTHING, false, Rect::NOTHING);
        let _ = ctx.run(input, |ctx| {
            let modal = dialog(ctx, egui::Id::new("test"), ACCENT, |ui| {
                dialog_title(ui, "Titel", true, ACCENT);
                dialog_text(ui, "Ein Text, an dem man den Dialog greifen kann.");
                dialog_buttons(ui, |ui| ui.add(primary_button("OK")))
            });
            result = (modal.response.rect, modal.inner.clicked(), modal.inner.rect);
        });
        result
    }

    fn pointer(pos: Pos2, pressed: Option<bool>) -> Vec<Event> {
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
        events
    }

    #[test]
    fn numbers_accept_decimal_point_and_comma() {
        for (text, expected) in [
            ("0.5", Some(0.5)),
            ("0,5", Some(0.5)),
            (",5", Some(0.5)),
            ("−1 000,25", Some(-1000.25)),
            ("12", Some(12.0)),
            ("1,2,3", None),
            ("", None),
            ("abc", None),
        ] {
            assert_eq!(parse_number(text), expected, "{text:?}");
        }
    }

    #[test]
    fn typing_into_a_number_field_accepts_both_separators() {
        for text in ["0.5", "0,5"] {
            let ctx = egui::Context::default();
            let mut value = 3.0_f32;
            let mut run = |events: Vec<Event>, focus: bool| {
                let input = RawInput {
                    events,
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let response = ui.add(number(&mut value));
                        if focus {
                            response.request_focus();
                        }
                    });
                });
            };
            run(vec![], true);
            run(vec![], false);
            // Alten Wert markieren, dann Zeichen für Zeichen tippen.
            let select_all = Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            };
            run(vec![select_all], false);
            for c in text.chars() {
                run(vec![Event::Text(c.to_string())], false);
            }
            assert_eq!(value, 0.5, "{text}");
        }
    }

    #[test]
    fn color_cards_report_clicks_on_the_header_only() {
        let ctx = egui::Context::default();
        apply_fonts(&ctx);
        apply_style(&ctx);
        let run = |events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let mut clicked = false;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        clicked = color_card(
                            ui,
                            ACCENT,
                            crate::object_bar::Icon::Cut,
                            ("Schneiden", "2"),
                            false,
                            false,
                            |ui| {
                                ui.label("Inhalt");
                            },
                        );
                    });
            });
            clicked
        };
        let click = |pos: Pos2| {
            run(pointer(pos, None));
            run(pointer(pos, Some(true)));
            run(pointer(pos, Some(false)))
        };
        run(Vec::new());
        assert!(click(Pos2::new(100.0, 16.0)));
        assert!(!click(Pos2::new(100.0, 45.0)));
    }

    /// Wie das Größenschild am Teil: ein Klick öffnet das Aufklappfeld eines
    /// anderen Knopfs, und es bleibt offen, bis man daneben klickt.
    #[test]
    fn a_click_elsewhere_can_open_the_popup_of_a_button() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("popup");
        let label = Rect::from_min_size(Pos2::new(400.0, 300.0), Vec2::new(100.0, 26.0));
        let run = |events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let button = ui.button("Position");
                    egui::Popup::from_toggle_button_response(&button)
                        .id(id)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| ui.label("Inhalt"));
                    if ui
                        .interact(label, ui.id().with("label"), Sense::click())
                        .clicked()
                    {
                        egui::Popup::open_id(ui.ctx(), id);
                    }
                });
            });
        };
        let click = |pos: Pos2| {
            run(pointer(pos, None));
            run(pointer(pos, Some(true)));
            run(pointer(pos, Some(false)));
            for _ in 0..3 {
                run(Vec::new());
            }
        };
        run(Vec::new());
        click(label.center());
        assert!(egui::Popup::is_id_open(&ctx, id));
        click(Pos2::new(600.0, 500.0));
        assert!(!egui::Popup::is_id_open(&ctx, id));
    }

    #[test]
    fn dialogs_can_be_dragged_and_buttons_still_click() {
        let ctx = egui::Context::default();
        apply_fonts(&ctx);
        apply_style(&ctx);
        let mut rect = Rect::NOTHING;
        for _ in 0..3 {
            rect = frame(&ctx, Vec::new()).0;
        }
        assert!((rect.center().x - 600.0).abs() < 1.0, "{rect:?}");
        // Grab the text, drag 150 × 80 points.
        let start = Pos2::new(rect.center().x, rect.top() + 70.0);
        frame(&ctx, pointer(start, Some(true)));
        for step in 1..=10 {
            let pos = start + Vec2::new(15.0, 8.0) * step as f32;
            frame(&ctx, pointer(pos, None));
        }
        let end = start + Vec2::new(150.0, 80.0);
        frame(&ctx, pointer(end, Some(false)));
        let moved = frame(&ctx, Vec::new()).0;
        let shift = moved.center() - rect.center();
        assert!((shift - Vec2::new(150.0, 80.0)).length() < 2.0, "{shift:?}");
        // Dragged far beyond the window: stays inside.
        frame(&ctx, pointer(end, Some(true)));
        frame(&ctx, pointer(Pos2::new(5000.0, -5000.0), None));
        frame(&ctx, pointer(Pos2::new(5000.0, -5000.0), Some(false)));
        let clamped = frame(&ctx, Vec::new()).0;
        assert!(
            clamped.right() <= 1200.5 && clamped.top() >= -0.5,
            "{clamped:?}"
        );
        // The button below still takes a click.
        let button = frame(&ctx, Vec::new()).2.center();
        frame(&ctx, pointer(button, None));
        frame(&ctx, pointer(button, Some(true)));
        let (_, clicked, _) = frame(&ctx, pointer(button, Some(false)));
        assert!(clicked);
        // Closed for a frame, opened again: back in the middle.
        let _ = ctx.run(RawInput::default(), |_| {});
        let _ = ctx.run(RawInput::default(), |_| {});
        let reopened = frame(&ctx, Vec::new()).0;
        assert!((reopened.center().x - 600.0).abs() < 1.0, "{reopened:?}");
    }
}
