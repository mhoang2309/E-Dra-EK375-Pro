//! Layout check: every label that sits in a fixed-width box must fit it, in Vietnamese and in
//! English, without being cut by `gditext::text_fit` (a slightly smaller font is allowed).
use crate::gditext;
use crate::strings::{kb_in, ENGLISH, VIETNAMESE};
use crate::theme;
use eframe::egui;

/// (string id, semibold size, room in px, where).
const BOXES: &[(u32, f32, f32, &str)] = &[
    // Window titles (chrome, up to the drag area).
    (20, 16.0, 600.0, "title"),
    (21, 16.0, 600.0, "title"),
    (22, 16.0, 600.0, "title"),
    (25, 16.0, 600.0, "title"),
    (26, 16.0, 600.0, "title"),
    (665, 16.0, 600.0, "title"),
    // 02 custom keys: layer buttons 96 px, Reset / Apply 98 px.
    (95, 16.0, 88.0, "02 layer"),
    (96, 16.0, 88.0, "02 layer"),
    (360, 16.0, 90.0, "02/06 reset"),
    (60, 16.0, 90.0, "02/06 apply"),
    // 03 macros: buttons 86 / 96 / 156 px, event radios, delay rows.
    (511, 16.0, 78.0, "03 new"),
    (512, 16.0, 78.0, "03 delete"),
    (54, 16.0, 78.0, "03 copy"),
    (50, 16.0, 78.0, "03 import"),
    (53, 16.0, 78.0, "03 export"),
    (510, 16.0, 88.0, "03 insert"),
    (521, 16.0, 148.0, "03 record"),
    (522, 16.0, 148.0, "03 stop"),
    (504, 13.0, 92.0, "03 radio"),
    (505, 13.0, 92.0, "03 radio"),
    (506, 13.0, 92.0, "03 radio"),
    (519, 16.0, 93.0, "03 fixed delay"),
    // 04 light: slider titles.
    (262, 16.0, 280.0, "04 brightness"),
    (263, 16.0, 280.0, "04 speed"),
    // 05 TFT: right-hand buttons 213 px.
    (827, 16.0, 205.0, "05 time sync"),
    (819, 16.0, 205.0, "05 save"),
    (820, 16.0, 205.0, "05 export"),
    (821, 16.0, 205.0, "05 upload"),
    // 09 settings: left panel, reset buttons 196 px, toggle rows.
    (401, 16.0, 175.0, "09 autostart"),
    (402, 16.0, 205.0, "09 response"),
    (410, 16.0, 188.0, "09 reset"),
    (411, 16.0, 188.0, "09 factory"),
    (420, 16.0, 139.0, "09 game mode"),
];

#[test]
fn labels_fit_their_boxes_in_both_languages() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut bad = Vec::new();
    let _ = ctx.run(Default::default(), |ctx| {
        let p = ctx.layer_painter(egui::LayerId::background());
        for &(id, size, room, at) in BOXES {
            for lang in [VIETNAMESE, ENGLISH] {
                let s = kb_in(lang, id);
                let (_, cut) = gditext::fit(&p, &s, theme::semibold(size), room);
                if cut.is_some() {
                    let w = gditext::measure(&p, &s, &theme::semibold(size)).x;
                    bad.push(format!("{at} #{id} [{lang}] \"{s}\" {w:.0}px > {room}px"));
                }
            }
        }
    });
    assert!(bad.is_empty(), "labels cut:\n{}", bad.join("\n"));
}
