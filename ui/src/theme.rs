//! Palette sampled from the original screenshots and typography (Open Sans).
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

/// Orange used by active rail icons, selected list rows and sliders.
pub const ACCENT: Color32 = Color32::from_rgb(0xCA, 0x51, 0x00);
pub const TEXT_PRIMARY: Color32 = Color32::WHITE;
/// Footer text on the start screen.
pub const TEXT_FOOTER: Color32 = Color32::from_rgb(0xB4, 0xB4, 0xB4);
/// White overlay alpha of the grey left panel (0x34 over the near-black background).
pub const PANEL_ALPHA: u8 = 51;
/// White overlay alpha of list bodies inside the left panel (0x5C).
pub const LIST_ALPHA: u8 = 91;

pub const SEMIBOLD: &str = "semibold";
pub const EXTRABOLD: &str = "extrabold";

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}
pub fn extrabold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(EXTRABOLD.into()))
}
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let faces: [(&str, &'static [u8]); 3] = [
        ("opensans-regular", include_bytes!("../../E-Dra EK375Pro Driver/font/OpenSans-Regular.ttf")),
        ("opensans-semibold", include_bytes!("../../E-Dra EK375Pro Driver/font/OpenSans-Semibold.ttf")),
        ("opensans-extrabold", include_bytes!("../../E-Dra EK375Pro Driver/font/OpenSans-ExtraBold.ttf")),
    ];
    for (name, bytes) in faces {
        fonts.font_data.insert(name.into(), FontData::from_static(bytes));
    }
    // Optional CJK fallback for the Chinese languages, taken from the OS if present.
    let mut fallbacks = fonts.families[&FontFamily::Proportional].clone();
    for (i, path) in [r"C:\Windows\Fonts\msyh.ttc", r"C:\Windows\Fonts\msjh.ttc", r"C:\Windows\Fonts\simsun.ttc"].iter().enumerate() {
        if let Ok(bytes) = std::fs::read(path) {
            let name = format!("system-cjk-{i}");
            fonts.font_data.insert(name.clone(), FontData::from_owned(bytes));
            fallbacks.push(name);
        }
    }
    for (family, face) in [
        (FontFamily::Proportional, "opensans-regular"),
        (FontFamily::Name(SEMIBOLD.into()), "opensans-semibold"),
        (FontFamily::Name(EXTRABOLD.into()), "opensans-extrabold"),
    ] {
        let mut list = vec![face.to_owned()];
        list.extend(fallbacks.iter().filter(|f| f.as_str() != face).cloned());
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    let v = &mut style.visuals;
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = Color32::BLACK;
    v.override_text_color = Some(TEXT_PRIMARY);
    v.selection.bg_fill = ACCENT;
    v.hyperlink_color = ACCENT;
    style.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(14.0));
    ctx.set_style(style);
}
