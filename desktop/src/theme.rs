// Visual language for Mem0 Monitor: runtime themes, calm instrument surfaces
// and procedurally drawn controls. Every colour flows through a global
// palette so themes switch live and animate smoothly.
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, RichText, Stroke,
    Ui, Vec2,
};
use std::sync::{OnceLock, RwLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeId {
    Graphite,
    Amoled,
    Acrylic,
    Sakura,
    Aurora,
    Ember,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AmbientKind {
    None,
    Petals,
    Embers,
    Stars,
}

impl ThemeId {
    pub const ALL: [ThemeId; 6] = [
        ThemeId::Graphite,
        ThemeId::Amoled,
        ThemeId::Acrylic,
        ThemeId::Sakura,
        ThemeId::Aurora,
        ThemeId::Ember,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ThemeId::Graphite => "graphite",
            ThemeId::Amoled => "amoled",
            ThemeId::Acrylic => "acrylic",
            ThemeId::Sakura => "sakura",
            ThemeId::Aurora => "aurora",
            ThemeId::Ember => "ember",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeId::Graphite => "Graphite Sage",
            ThemeId::Amoled => "AMOLED Noir",
            ThemeId::Acrylic => "Acrylic Glass",
            ThemeId::Sakura => "Sakura Blossom",
            ThemeId::Aurora => "Midnight Sapphire",
            ThemeId::Ember => "Cafe Ember",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            ThemeId::Graphite => "Calm carbon and sage",
            ThemeId::Amoled => "True black, electric ice",
            ThemeId::Acrylic => "Frosted glass, custom tint",
            ThemeId::Sakura => "Night plum, drifting petals",
            ThemeId::Aurora => "Deep navy, drifting stars",
            ThemeId::Ember => "Warm espresso and amber",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "amoled" | "noir" | "oled" => ThemeId::Amoled,
            "acrylic" | "glass" | "transparent" => ThemeId::Acrylic,
            "sakura" | "cherry" | "cherryblossom" | "blossom" => ThemeId::Sakura,
            "aurora" | "midnight" => ThemeId::Aurora,
            "ember" | "cafe" | "espresso" => ThemeId::Ember,
            _ => ThemeId::Graphite,
        }
    }

    pub fn is_light(self) -> bool {
        false
    }

    pub fn is_transparent(self) -> bool {
        matches!(self, ThemeId::Acrylic)
    }

    pub fn ambient(self) -> AmbientKind {
        match self {
            ThemeId::Sakura => AmbientKind::Petals,
            ThemeId::Ember => AmbientKind::Embers,
            ThemeId::Aurora => AmbientKind::Stars,
            _ => AmbientKind::None,
        }
    }

    pub fn palette(self, accent_hex: &str) -> Palette {
        let a = |r: u8, g: u8, b: u8, al: u8| Color32::from_rgba_unmultiplied(r, g, b, al);
        match self {
            ThemeId::Graphite => Palette {
                ink: a(10, 13, 12, 255),
                surface: a(17, 22, 20, 255),
                card: a(22, 29, 25, 255),
                card_hi: a(30, 40, 35, 255),
                popup: a(17, 22, 20, 255),
                rule: a(44, 58, 51, 255),
                rule_soft: a(31, 43, 37, 255),
                text: a(232, 234, 228, 255),
                dim: a(167, 178, 170, 255),
                faint: a(123, 138, 130, 255),
                lime: a(184, 217, 138, 255),
                lime_dim: a(127, 159, 94, 255),
                coral: a(230, 162, 122, 255),
                mint: a(143, 207, 174, 255),
                gold: a(217, 181, 108, 255),
                red: a(224, 122, 122, 255),
                cyan: a(127, 183, 196, 255),
                violet: a(179, 165, 236, 255),
                on_accent: a(10, 13, 12, 255),
                dark: true,
            },
            ThemeId::Amoled => Palette {
                ink: a(0, 0, 0, 255),
                surface: a(4, 5, 7, 255),
                card: a(10, 11, 15, 255),
                card_hi: a(20, 22, 29, 255),
                popup: a(8, 9, 12, 255),
                rule: a(48, 52, 66, 255),
                rule_soft: a(24, 26, 35, 255),
                text: a(246, 248, 252, 255),
                dim: a(178, 185, 200, 255),
                faint: a(128, 137, 156, 255),
                lime: a(112, 233, 250, 255),
                lime_dim: a(78, 164, 182, 255),
                coral: a(255, 152, 128, 255),
                mint: a(130, 238, 178, 255),
                gold: a(250, 212, 124, 255),
                red: a(255, 126, 138, 255),
                cyan: a(112, 233, 250, 255),
                violet: a(194, 168, 255, 255),
                on_accent: a(2, 6, 10, 255),
                dark: true,
            },
            ThemeId::Acrylic => {
                let (accent, accent_dim, on_accent) = acrylic_accent(accent_hex);
                Palette {
                    ink: a(10, 14, 24, 74),
                    surface: a(16, 22, 36, 100),
                    card: a(24, 33, 52, 122),
                    card_hi: a(44, 58, 86, 164),
                    popup: a(17, 24, 38, 216),
                    rule: a(210, 224, 255, 54),
                    rule_soft: a(210, 224, 255, 28),
                    text: a(244, 247, 255, 255),
                    dim: a(198, 210, 230, 255),
                    faint: a(150, 166, 192, 255),
                    lime: accent,
                    lime_dim: accent_dim,
                    coral: a(255, 158, 138, 255),
                    mint: a(142, 232, 192, 255),
                    gold: a(248, 214, 138, 255),
                    red: a(255, 132, 142, 255),
                    cyan: a(136, 214, 255, 255),
                    violet: a(196, 174, 255, 255),
                    on_accent,
                    dark: true,
                }
            }
            ThemeId::Sakura => Palette {
                ink: a(19, 10, 18, 255),
                surface: a(27, 14, 25, 255),
                card: a(36, 19, 33, 255),
                card_hi: a(54, 29, 47, 255),
                popup: a(28, 15, 26, 255),
                rule: a(92, 50, 78, 255),
                rule_soft: a(62, 33, 53, 255),
                text: a(255, 236, 245, 255),
                dim: a(224, 186, 209, 255),
                faint: a(164, 124, 148, 255),
                lime: a(255, 143, 185, 255),
                lime_dim: a(198, 102, 143, 255),
                coral: a(255, 154, 132, 255),
                mint: a(142, 224, 188, 255),
                gold: a(244, 204, 138, 255),
                red: a(255, 122, 138, 255),
                cyan: a(140, 212, 232, 255),
                violet: a(212, 170, 255, 255),
                on_accent: a(34, 12, 24, 255),
                dark: true,
            },
            ThemeId::Aurora => Palette {
                ink: a(8, 12, 25, 255),
                surface: a(12, 18, 38, 255),
                card: a(17, 25, 50, 255),
                card_hi: a(27, 40, 74, 255),
                popup: a(12, 18, 38, 255),
                rule: a(52, 70, 114, 255),
                rule_soft: a(30, 43, 76, 255),
                text: a(238, 244, 255, 255),
                dim: a(174, 190, 220, 255),
                faint: a(122, 140, 178, 255),
                lime: a(126, 166, 255, 255),
                lime_dim: a(86, 120, 196, 255),
                coral: a(255, 154, 162, 255),
                mint: a(134, 220, 194, 255),
                gold: a(244, 210, 138, 255),
                red: a(255, 126, 140, 255),
                cyan: a(126, 204, 244, 255),
                violet: a(190, 168, 255, 255),
                on_accent: a(6, 12, 28, 255),
                dark: true,
            },
            ThemeId::Ember => Palette {
                ink: a(15, 11, 9, 255),
                surface: a(24, 17, 14, 255),
                card: a(32, 23, 19, 255),
                card_hi: a(46, 34, 28, 255),
                popup: a(24, 17, 14, 255),
                rule: a(78, 57, 46, 255),
                rule_soft: a(49, 37, 31, 255),
                text: a(248, 240, 230, 255),
                dim: a(200, 180, 164, 255),
                faint: a(148, 127, 112, 255),
                lime: a(240, 174, 102, 255),
                lime_dim: a(180, 124, 72, 255),
                coral: a(242, 142, 106, 255),
                mint: a(150, 196, 160, 255),
                gold: a(244, 200, 112, 255),
                red: a(238, 114, 108, 255),
                cyan: a(130, 190, 202, 255),
                violet: a(200, 166, 228, 255),
                on_accent: a(28, 18, 12, 255),
                dark: true,
            },
        }
    }
}

pub const DEFAULT_ACCENT: &str = "#8AB4F8";
pub const ACCENT_PRESETS: [(&str, &str); 8] = [
    ("Sky", "#8AB4F8"),
    ("Mint", "#7FE3C4"),
    ("Rose", "#FF8FB8"),
    ("Amber", "#F5B86E"),
    ("Violet", "#B79CFF"),
    ("Sage", "#B8D98A"),
    ("Coral", "#FF9678"),
    ("Ice", "#9BD8FF"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    pub ink: Color32,
    pub surface: Color32,
    pub card: Color32,
    pub card_hi: Color32,
    pub popup: Color32,
    pub rule: Color32,
    pub rule_soft: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub lime: Color32,
    pub lime_dim: Color32,
    pub coral: Color32,
    pub mint: Color32,
    pub gold: Color32,
    pub red: Color32,
    pub cyan: Color32,
    pub violet: Color32,
    pub on_accent: Color32,
    pub dark: bool,
}

impl Palette {
    pub fn lerp(&self, other: &Palette, t: f32) -> Palette {
        let t = t.clamp(0.0, 1.0);
        Palette {
            ink: lerp_color(self.ink, other.ink, t),
            surface: lerp_color(self.surface, other.surface, t),
            card: lerp_color(self.card, other.card, t),
            card_hi: lerp_color(self.card_hi, other.card_hi, t),
            popup: lerp_color(self.popup, other.popup, t),
            rule: lerp_color(self.rule, other.rule, t),
            rule_soft: lerp_color(self.rule_soft, other.rule_soft, t),
            text: lerp_color(self.text, other.text, t),
            dim: lerp_color(self.dim, other.dim, t),
            faint: lerp_color(self.faint, other.faint, t),
            lime: lerp_color(self.lime, other.lime, t),
            lime_dim: lerp_color(self.lime_dim, other.lime_dim, t),
            coral: lerp_color(self.coral, other.coral, t),
            mint: lerp_color(self.mint, other.mint, t),
            gold: lerp_color(self.gold, other.gold, t),
            red: lerp_color(self.red, other.red, t),
            cyan: lerp_color(self.cyan, other.cyan, t),
            violet: lerp_color(self.violet, other.violet, t),
            on_accent: lerp_color(self.on_accent, other.on_accent, t),
            dark: if t < 0.5 { self.dark } else { other.dark },
        }
    }
}

static ACTIVE_PALETTE: OnceLock<RwLock<Palette>> = OnceLock::new();

fn active_cell() -> &'static RwLock<Palette> {
    ACTIVE_PALETTE.get_or_init(|| RwLock::new(ThemeId::Graphite.palette(DEFAULT_ACCENT)))
}

pub fn pal() -> Palette {
    *active_cell()
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn set_palette(p: Palette) {
    let mut guard = active_cell()
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = p;
}

macro_rules! color_accessor {
    ($name:ident, $field:ident) => {
        pub fn $name() -> Color32 {
            pal().$field
        }
    };
}
color_accessor!(col_ink, ink);
color_accessor!(col_surface, surface);
color_accessor!(col_card, card);
color_accessor!(col_card_hi, card_hi);
color_accessor!(col_popup, popup);
color_accessor!(col_rule, rule);
color_accessor!(col_rule_soft, rule_soft);
color_accessor!(col_text, text);
color_accessor!(col_dim, dim);
color_accessor!(col_faint, faint);
color_accessor!(col_accent, lime);
color_accessor!(col_accent_dim, lime_dim);
color_accessor!(col_coral, coral);
color_accessor!(col_mint, mint);
color_accessor!(col_gold, gold);
color_accessor!(col_red, red);
color_accessor!(col_cyan, cyan);
color_accessor!(col_violet, violet);
color_accessor!(col_on_accent, on_accent);

pub fn parse_hex(hex: &str) -> Option<Color32> {
    let raw = hex.trim().trim_start_matches('#');
    let expanded;
    let s = if raw.len() == 3 {
        let mut out = String::with_capacity(6);
        for c in raw.chars() {
            out.push(c);
            out.push(c);
        }
        expanded = out;
        expanded.as_str()
    } else {
        raw
    };
    if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

pub fn hex_of(color: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
}

pub fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// WCAG contrast ratio between two relative luminances.
pub fn contrast_ratio(a: f32, b: f32) -> f32 {
    let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
    (hi + 0.05) / (lo + 0.05)
}

fn acrylic_accent(accent_hex: &str) -> (Color32, Color32, Color32) {
    let mut accent = parse_hex(accent_hex).unwrap_or(Color32::from_rgb(138, 180, 248));
    // Keep accent text legible on dark frosted glass even if the user picks a
    // very deep tint.
    let mut lum = luminance(accent);
    let mut lift = 0.0f32;
    while lum < 0.34 && lift < 0.85 {
        lift += 0.1;
        accent = lerp_color(accent, Color32::WHITE, 0.12);
        lum = luminance(accent);
    }
    // Pick whichever text color actually has the higher contrast ratio instead
    // of guessing from a fixed luminance threshold.
    let dark = Color32::from_rgb(8, 12, 20);
    let light = Color32::from_rgb(250, 252, 255);
    let dark_ratio = contrast_ratio(lum, luminance(dark));
    let light_ratio = contrast_ratio(lum, luminance(light));
    let on_accent = if dark_ratio >= light_ratio { dark } else { light };
    let accent_dim = lerp_color(accent, Color32::from_rgb(10, 14, 24), 0.34);
    (accent, accent_dim, on_accent)
}

pub fn install(ctx: &egui::Context) {
    // Comfortable default scale for 1080p and high-DPI laptop panels.
    ctx.set_zoom_factor(1.10);
    let mut fonts = egui::FontDefinitions::default();
    load_font(
        &mut fonts,
        FontFamily::Proportional,
        "segoe",
        &[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\bahnschrift.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ],
    );
    load_font(
        &mut fonts,
        FontFamily::Monospace,
        "cascadia",
        &[
            r"C:\Windows\Fonts\CascadiaMono.ttf",
            r"C:\Windows\Fonts\consola.ttf",
        ],
    );
    ctx.set_fonts(fonts);
    apply_visuals(ctx);
}

pub fn apply_theme(ctx: &egui::Context, id: ThemeId, accent_hex: &str) {
    set_palette(id.palette(accent_hex));
    apply_visuals(ctx);
    sync_window_chrome(id, accent_hex);
}

/// Rebuilds egui's own widget visuals from the current palette.
pub fn apply_visuals(ctx: &egui::Context) {
    let p = pal();
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.dark_mode = p.dark;
    v.panel_fill = p.ink;
    v.window_fill = p.popup;
    v.window_stroke = Stroke::new(1.0, p.rule);
    v.extreme_bg_color = if p.ink.a() < 255 {
        Color32::from_rgba_unmultiplied(0, 0, 0, 80)
    } else if p.dark {
        lerp_color(p.ink, Color32::BLACK, 0.35)
    } else {
        lerp_color(p.ink, p.lime, 0.04)
    };
    v.faint_bg_color = p.card;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.lime;
    v.selection.bg_fill = tint(p.lime, 56);
    v.selection.stroke = Stroke::new(1.0, p.lime);
    v.widgets.noninteractive.bg_fill = p.surface;
    v.widgets.noninteractive.weak_bg_fill = p.surface;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.rule);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.dim);
    v.widgets.inactive.bg_fill = p.card;
    v.widgets.inactive.weak_bg_fill = p.card;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.rule);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.hovered.bg_fill = p.card_hi;
    v.widgets.hovered.weak_bg_fill = p.card_hi;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.lime_dim);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.active.bg_fill = lerp_color(p.card_hi, p.lime, 0.16);
    v.widgets.active.weak_bg_fill = lerp_color(p.card_hi, p.lime, 0.16);
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.lime);
    v.widgets.active.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.open.bg_fill = p.card_hi;
    v.widgets.open.weak_bg_fill = p.card_hi;
    let radius = CornerRadius::same(7);
    v.widgets.noninteractive.corner_radius = radius;
    v.widgets.inactive.corner_radius = radius;
    v.widgets.hovered.corner_radius = radius;
    v.widgets.active.corner_radius = radius;
    v.widgets.open.corner_radius = radius;
    ctx.set_theme(if p.dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.set_visuals(v);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(9.0, 7.0);
        style.spacing.button_padding = egui::vec2(11.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.window_margin = egui::Margin::same(12);
        style.text_styles.insert(
            egui::TextStyle::Body,
            FontId::new(13.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            FontId::new(12.0, FontFamily::Monospace),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            FontId::new(11.2, FontFamily::Monospace),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            FontId::new(21.0, FontFamily::Proportional),
        );
    });
}

fn load_font(fonts: &mut egui::FontDefinitions, family: FontFamily, name: &str, paths: &[&str]) {
    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                name.to_string(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(family.clone())
                .or_default()
                .insert(0, name.to_string());
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// Windows chrome integration (dark/light title bar, rounded corners and the
// native acrylic blur backdrop for the Acrylic Glass theme).
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::sync::Mutex;

    #[repr(C)]
    struct AccentPolicy {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }

    #[repr(C)]
    struct WindowCompositionAttributeData {
        attribute: u32,
        data: *mut c_void,
        size_of_data: usize,
    }

    type SetWindowCompositionAttributeFn =
        unsafe extern "system" fn(*mut c_void, *mut WindowCompositionAttributeData) -> i32;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> *mut c_void;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    static LAST: Mutex<Option<(ThemeId, String, bool)>> = Mutex::new(None);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn find_window() -> *mut c_void {
        let title = wide("Mem0 Monitor");
        unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) }
    }

    fn set_composition(hwnd: *mut c_void, state: u32, gradient: u32) {
        let name = b"SetWindowCompositionAttribute\0";
        let module = unsafe {
            let mut m = GetModuleHandleW(wide("user32.dll").as_ptr());
            if m.is_null() {
                m = LoadLibraryW(wide("user32.dll").as_ptr());
            }
            m
        };
        if module.is_null() {
            return;
        }
        let proc = unsafe { GetProcAddress(module, name.as_ptr()) };
        if proc.is_null() {
            return;
        }
        let func: SetWindowCompositionAttributeFn = unsafe { std::mem::transmute(proc) };
        let mut policy = AccentPolicy {
            accent_state: state,
            accent_flags: 2,
            gradient_color: gradient,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttributeData {
            attribute: 19, // WCA_ACCENT_POLICY
            data: &mut policy as *mut AccentPolicy as *mut c_void,
            size_of_data: std::mem::size_of::<AccentPolicy>(),
        };
        unsafe {
            func(hwnd, &mut data);
        }
    }

    fn set_dwm(hwnd: *mut c_void, attr: u32, value: u32) {
        let v = value;
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attr,
                &v as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    pub fn sync(theme: ThemeId, accent_hex: &str) {
        let mut guard = LAST.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((t, a, true)) = guard.as_ref() {
            if *t == theme && a == accent_hex {
                return;
            }
        }
        let hwnd = find_window();
        if hwnd.is_null() {
            // Window not created yet; App calls this again on the next frame.
            return;
        }
        let dark = if theme.is_light() { 0 } else { 1 };
        set_dwm(hwnd, 20, dark); // DWMWA_USE_IMMERSIVE_DARK_MODE
        set_dwm(hwnd, 19, dark); // pre-20H1 fallback
        set_dwm(hwnd, 33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = round
        if theme == ThemeId::Acrylic {
            let accent = parse_hex(accent_hex).unwrap_or(Color32::from_rgb(138, 180, 248));
            let tint = lerp_color(accent, Color32::from_rgb(9, 13, 22), 0.52);
            let gradient = (0x96u32 << 24)
                | ((tint.b() as u32) << 16)
                | ((tint.g() as u32) << 8)
                | (tint.r() as u32);
            set_composition(hwnd, 4, gradient); // ACCENT_ENABLE_ACRYLICBLURBEHIND
        } else {
            set_composition(hwnd, 0, 0); // ACCENT_DISABLED
            set_dwm(hwnd, 38, 1); // DWMWA_SYSTEMBACKDROP_TYPE = none
        }
        *guard = Some((theme, accent_hex.to_string(), true));
    }
}

pub fn sync_window_chrome(theme: ThemeId, accent_hex: &str) {
    #[cfg(target_os = "windows")]
    platform::sync(theme, accent_hex);
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (theme, accent_hex);
    }
}

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

const TEXT_SCALE: f32 = 1.06;

pub fn disp(size: f32, _color: Color32) -> FontId {
    FontId::new(size * TEXT_SCALE, FontFamily::Proportional)
}

pub fn mono_id(size: f32) -> FontId {
    FontId::new(size * TEXT_SCALE, FontFamily::Monospace)
}

pub fn mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .family(FontFamily::Monospace)
        .size(size * TEXT_SCALE)
        .color(color)
}

pub fn body(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .family(FontFamily::Proportional)
        .size(size * TEXT_SCALE)
        .color(color)
}

pub fn caps(text: &str) -> RichText {
    mono(text.to_uppercase(), 9.0, col_dim())
}

pub fn tint(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Linear interpolation between two colours (including alpha).
pub fn lerp_color(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 {
        (a as f32 + (b as f32 - a as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        mix(from.r(), to.r()),
        mix(from.g(), to.g()),
        mix(from.b(), to.b()),
        mix(from.a(), to.a()),
    )
}

/// Eased transition used for hover, selection and panel changes.
/// egui automatically requests repaints only while the value is animating.
pub fn anim_bool(ctx: &egui::Context, id: egui::Id, target: bool, secs: f32) -> f32 {
    ctx.animate_bool_with_time_and_easing(id, target, secs, egui::emath::easing::cubic_out)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn panel_frame(fill: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, col_rule()))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(egui::Margin::same(16))
}

/// Horizontal hairline spanning the current ui width.
pub fn rule(ui: &mut Ui, color: Color32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), egui::Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, color));
}

/// Rough character budget for a proportional label of `size`.
pub fn fit_chars(px: f32, size: f32) -> usize {
    // 0.62em is a safe average for the mono/display faces used here; the old
    // 0.55 estimate under-budgeted by ~13% and let labels bleed into the next
    // column (kind pills, latency values, and right-aligned metadata).
    ((px / (size * 0.62)).floor() as usize).max(4)
}

pub fn truncate(text: &str, max_chars: usize) -> String {
    let clean = text.replace(['\r', '\n', '\t'], " ");
    let trimmed = clean.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    // Reserve room for the ellipsis so the returned string never exceeds the
    // character budget it was given.
    let keep = max_chars.saturating_sub(3).max(1);
    let mut out: String = trimmed.chars().take(keep).collect();
    out.push_str("...");
    out
}

/// Draws a compact uppercase mono pill and returns its bounding rect.
pub fn paint_pill(p: &Painter, pos: Pos2, text: &str, color: Color32, filled: bool) -> Rect {
    let fg = if filled { col_on_accent() } else { color };
    let galley = p.layout_no_wrap(text.to_uppercase(), mono_id(8.8), fg);
    let size = galley.size() + Vec2::new(12.0, 5.0);
    let rect = Rect::from_min_size(pos, size);
    if filled {
        p.rect_filled(rect, CornerRadius::same(4), color);
    } else {
        p.rect_filled(rect, CornerRadius::same(4), tint(color, 18));
        p.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, tint(color, 95)),
            egui::StrokeKind::Inside,
        );
    }
    p.galley(rect.center() - galley.size() / 2.0, galley, fg);
    rect
}

pub fn pill_width(p: &Painter, text: &str) -> f32 {
    let galley = p.layout_no_wrap(text.to_uppercase(), mono_id(8.8), col_text());
    galley.size().x + 12.0
}

pub fn draw_arc(p: &Painter, center: Pos2, radius: f32, a0: f32, a1: f32, stroke: Stroke) {
    let sweep = (a1 - a0).abs();
    let n = ((sweep * radius / 2.5).ceil() as usize).clamp(3, 72);
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * (i as f32 / n as f32);
            center + Vec2::new(a.cos(), a.sin()) * radius
        })
        .collect();
    p.add(egui::Shape::line(pts, stroke));
}

pub fn pulse_dot(p: &Painter, center: Pos2, color: Color32, now: f32) {
    p.circle_filled(center, 3.6, color);
    let phase = (now * 0.9) % 1.0;
    let radius = 4.0 + phase * 8.0;
    let alpha = ((1.0 - phase) * 90.0) as u8;
    p.circle_stroke(center, radius, Stroke::new(1.2, tint(color, alpha)));
}

/// Brand glyph: three instrument "eyes".
pub fn brand_glyph(p: &Painter, center: Pos2, color: Color32) {
    p.circle_stroke(center, 11.5, Stroke::new(1.0, tint(color, 55)));
    p.circle_stroke(center, 8.5, Stroke::new(1.0, tint(color, 35)));
    let eyes = [(-5.2f32, 2.0f32), (0.0, 2.9), (5.2, 2.0)];
    for (dx, r) in eyes {
        p.circle_filled(center + Vec2::new(dx, 0.0), r, color);
    }
    p.circle_filled(center, 1.3, col_ink());
}

/// Procedural nav icons drawn in a 24x24 box around `center`.
pub fn nav_icon(p: &Painter, center: Pos2, kind: u8, color: Color32) {
    let s = Stroke::new(1.5, color);
    match kind {
        0 => {
            // Overview: 2x2 cells, one active
            let off = 4.2;
            let cell = 5.2;
            for (i, (dx, dy)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
                .iter()
                .enumerate()
            {
                let r = Rect::from_center_size(
                    center + Vec2::new(dx * off, dy * off),
                    Vec2::splat(cell),
                );
                if i == 0 {
                    p.rect_filled(r, CornerRadius::same(1), color);
                } else {
                    p.rect_stroke(r, CornerRadius::same(1), s, egui::StrokeKind::Inside);
                }
            }
        }
        1 => {
            // Memories: ledger lines with markers
            for (i, dy) in [-5.0f32, 0.0, 5.0].iter().enumerate() {
                p.circle_filled(center + Vec2::new(-6.5, *dy), 1.15, color);
                let end = match i {
                    0 => 6.5,
                    1 => 4.0,
                    _ => 5.5,
                };
                p.line_segment(
                    [center + Vec2::new(-3.0, *dy), center + Vec2::new(end, *dy)],
                    Stroke::new(1.4, color),
                );
            }
        }
        2 => {
            // Requests: pulse trace
            let pts = [
                (-7.0, 1.5),
                (-3.5, 1.5),
                (-1.5, -5.5),
                (1.5, 6.0),
                (3.8, 0.0),
                (7.0, 0.0),
            ]
            .iter()
            .map(|(x, y)| center + Vec2::new(*x, *y))
            .collect();
            p.add(egui::Shape::line(pts, s));
        }
        3 => {
            // Entities: nodes and links
            let a = center + Vec2::new(0.0, -6.0);
            let b = center + Vec2::new(-6.0, 4.5);
            let c = center + Vec2::new(6.0, 4.5);
            p.line_segment([a, b], Stroke::new(1.2, tint(color, 150)));
            p.line_segment([a, c], Stroke::new(1.2, tint(color, 150)));
            p.line_segment([b, c], Stroke::new(1.2, tint(color, 150)));
            p.circle_filled(a, 2.4, color);
            p.circle_filled(b, 2.1, color);
            p.circle_filled(c, 2.1, color);
        }
        4 => {
            // Intel: orbit + core (profile, relations, documents)
            p.circle_stroke(center, 6.4, Stroke::new(1.2, tint(color, 170)));
            p.circle_filled(center, 2.4, color);
            for angle in [0.0f32, 2.094, 4.188] {
                let pt = center + Vec2::angled(angle) * 6.4;
                p.circle_filled(pt, 1.6, color);
            }
        }
        5 => {
            // Settings: sliders
            for (y, knob) in [(-4.0f32, -2.5f32), (4.0, 3.0)] {
                p.line_segment(
                    [center + Vec2::new(-7.0, y), center + Vec2::new(7.0, y)],
                    Stroke::new(1.4, color),
                );
                p.circle_filled(center + Vec2::new(knob, y), 2.3, col_ink());
                p.circle_stroke(center + Vec2::new(knob, y), 2.3, Stroke::new(1.5, color));
            }
        }
        _ => {}
    }
}

/// Small painted button used across the app.
pub fn text_button(ui: &mut Ui, label: &str, color: Color32) -> egui::Response {
    let sizing = ui
        .painter()
        .layout_no_wrap(label.to_string(), mono_id(9.5), col_text());
    let size = Vec2::new(sizing.size().x + 18.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let t = anim_bool(ui.ctx(), resp.id.with("hover"), resp.hovered(), 0.12);
    let p = ui.painter_at(rect);
    let text_color = lerp_color(col_text(), color, t);
    let galley = p.layout_no_wrap(label.to_string(), mono_id(9.5), text_color);
    p.rect_filled(
        rect,
        CornerRadius::same(5),
        lerp_color(col_card(), col_card_hi(), t),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, lerp_color(col_rule(), color, t)),
        egui::StrokeKind::Inside,
    );
    p.galley(rect.center() - galley.size() / 2.0, galley, text_color);
    resp
}

pub fn primary_button(ui: &mut Ui, label: &str) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), mono_id(10.0), col_on_accent());
    let size = Vec2::new(galley.size().x + 28.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter_at(rect);
    let hover_t = anim_bool(ui.ctx(), resp.id.with("hover"), resp.hovered(), 0.14);
    let press_t = anim_bool(
        ui.ctx(),
        resp.id.with("press"),
        resp.is_pointer_button_down_on(),
        0.07,
    );
    let draw_rect = rect.translate(Vec2::new(0.0, -0.8 * hover_t + 1.0 * press_t));
    let mut fill = lerp_color(col_accent(), Color32::WHITE, hover_t * 0.16);
    fill = lerp_color(fill, Color32::BLACK, press_t * 0.12);
    p.rect_filled(draw_rect, CornerRadius::same(6), fill);
    p.galley(draw_rect.center() - galley.size() / 2.0, galley, col_on_accent());
    resp
}

pub fn switch(ui: &mut Ui, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(32.0, 18.0), egui::Sense::click());
    let t = anim_bool(ui.ctx(), resp.id.with("switch"), on, 0.18);
    let p = ui.painter_at(rect);
    let track = Rect::from_center_size(rect.center(), Vec2::new(30.0, 16.0));
    p.rect_filled(track, CornerRadius::same(8), col_card());
    if t > 0.01 {
        p.rect_filled(
            track,
            CornerRadius::same(8),
            tint(col_accent(), (62.0 * t) as u8),
        );
    }
    p.rect_stroke(
        track,
        CornerRadius::same(8),
        Stroke::new(1.0, lerp_color(col_rule(), col_accent_dim(), t)),
        egui::StrokeKind::Inside,
    );
    let knob_x = track.left() + 8.0 + (track.width() - 16.0) * t;
    p.circle_filled(
        Pos2::new(knob_x, track.center().y),
        4.6,
        lerp_color(col_dim(), col_accent(), t),
    );
    resp
}

pub fn paint_caps(p: &Painter, pos: Pos2, text: &str, color: Color32) {
    p.text(
        pos,
        Align2::LEFT_TOP,
        text.to_uppercase(),
        mono_id(8.8),
        color,
    );
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_respects_budget() {
        assert_eq!(truncate("short", 10), "short");
        for budget in [4usize, 8, 10, 16] {
            let out = truncate("abcdefghijklmnopqrstuvwxyz", budget);
            assert!(
                out.chars().count() <= budget,
                "budget {budget} produced {} chars: {out}",
                out.chars().count()
            );
            assert!(out.ends_with("..."));
        }
    }

    #[test]
    fn accent_text_keeps_contrast() {
        for hex in ["#FFD166", "#1B2A4A", "#8AB4F8", "#E63946", "#2A9D8F"] {
            let (accent, _, on) = acrylic_accent(hex);
            let ratio = contrast_ratio(luminance(accent), luminance(on));
            assert!(ratio >= 4.5, "{hex} has contrast {ratio:.2}");
        }
        assert!(contrast_ratio(0.8, 0.05) > 7.0);
    }
}
