// Shared Material-style colors and dimensions.
pub const PRIMARY: u32 = 0x5fa3ff;
pub const OUTLINE: u32 = 0x536e91;
pub const SURFACE: u32 = 0x1f1f1f;
pub const NESTED: u32 = 0x3b3b3b;
pub const CHROME: u32 = 0x111111;
pub const DIVIDER: u32 = 0x292929;
pub const FOREGROUND: u32 = 0xffffff;
pub const BACKGROUND: u32 = 0x0c0c0c;
pub const BUTTON_BORDER: u32 = 0x545454;
pub const BUTTON_SELECTED: u32 = 0x3f4a5b;
pub const DELETE_HOVER: u32 = 0x603333;
pub const DESTRUCTIVE: u32 = 0xd32f2f;
pub const DIALOG: u32 = 0x383838;
pub const DIALOG_DETAIL: u32 = 0xc4c4c4;
pub const DIAGNOSTICS: u32 = 0xb3b3b3;
pub const DISABLED_BORDER: u32 = 0x606060;
pub const DISABLED_TEXT: u32 = 0x999999;
pub const ERROR: u32 = 0xf44336;
pub const ERROR_BACKGROUND: u32 = 0x160b0b;
pub const FIELD_BORDER: u32 = 0x757575;
pub const MENU: u32 = 0x2e2e2e;
pub const MENU_HOVER: u32 = 0x434343;
pub const MENU_SELECTED: u32 = 0x364150;
pub const NAV_SELECTED: u32 = 0x323254;
pub const NESTED_BORDER: u32 = 0x525252;
pub const PANEL_BORDER: u32 = 0x383838;
pub const PARAMETER: u32 = 0xd8dce3;
pub const PLACEHOLDER: u32 = 0xa5a5a5;
pub const ROW_HOVER: u32 = 0x202020;
pub const SECONDARY_TEXT: u32 = 0xababab;
pub const TABLE: u32 = 0x151515;
pub const TABLE_BORDER: u32 = 0x303030;
pub const THUMB: u32 = 0xe0e0e0;
pub const TRACK: u32 = 0x666666;
pub const TRACK_ON: u32 = 0x3f6191;
pub const VALUE: u32 = 0x8ac0ff;
pub const VALUE_FALSE: u32 = 0xff8c8c;
pub const VALUE_TRUE: u32 = 0x81d995;
pub const VERSION: u32 = 0xaaaaaa;
pub const WARNING_BACKGROUND: u32 = 0x191207;

pub const TITLE_BAR_HEIGHT: f32 = 46.;
pub const SIDEBAR_WIDTH: f32 = 220.;
pub const RADIUS: f32 = 4.;
pub const GUTTER: f32 = 16.;
pub const BUTTON_HEIGHT: f32 = 31.;
pub const BODY_SIZE: f32 = 14.;
pub const CAPTION_SIZE: f32 = 12.;
pub const TITLE_SIZE: f32 = 20.;

pub fn ui_font() -> gpui::Font {
    static FONT: std::sync::LazyLock<gpui::Font> = std::sync::LazyLock::new(|| {
        if !cfg!(windows) {
            return gpui::font("sans-serif");
        }
        let mut font = gpui::font("Arial");
        font.fallbacks = Some(gpui::FontFallbacks::from_fonts(vec!["Yu Gothic".into()]));
        font
    });
    FONT.clone()
}
