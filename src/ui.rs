//! Native settings window for ProxySwitch.
//!
//! The page is custom-painted with GDI for a compact, modern look. The five
//! editable text fields are native EDIT controls so IME input, selection,
//! clipboard shortcuts and accessibility keep working as expected.

use crate::app::App;
use crate::config::{
    AppConfig, DEFAULT_BYPASS, ProxyProfile, ProxyProtocol, WifiRule, normalize_host,
    validate_config, validate_rule_ssid,
};
use crate::i18n::{
    Language, fill, profile_option, protocol_description, protocol_label, protocol_short,
};
use std::ffi::c_void;
use std::ptr;

use windows_sys::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH,
    DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect, GetStockObject, HBRUSH, HDC,
    HFONT, IntersectClipRect, InvalidateRect, LineTo, MoveToEx, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    PS_SOLID, RestoreDC, RoundRect, SRCCOPY, SaveDC, ScreenToClient, SelectObject, SetBkColor,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TRACKMOUSEEVENT, TrackMouseEvent,
    VK_CONTROL, VK_ESCAPE, VK_S,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    GetCursorPos, GetWindowTextLengthW, GetWindowTextW, HCURSOR, HICON, LoadCursorW, MessageBoxW,
    PostMessageW, SendMessageW, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TrackPopupMenuEx,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, LoadImageW};

const BASE_W: f32 = 980.0;
const BASE_H: f32 = 680.0;
pub const SETTINGS_CLASS: &str = "ProxySwitch.SettingsWindow";

// Stable Win32 message and style values. Kept local so the numeric types used
// by the raw windows-sys bindings stay explicit.
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_KEYDOWN: u32 = 0x0100;
const WM_COMMAND: u32 = 0x0111;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_SETFONT: u32 = 0x0030;
const WM_SETTEXT: u32 = 0x000C;
const WM_SETICON: u32 = 0x0080;
const WM_NULL: u32 = 0x0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_OVERLAPPED: u32 = 0;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_NUMBER: u32 = 0x2000;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const HTCLIENT: u32 = 1;
const TME_LEAVE: u32 = 0x0002;
const TPM_LEFTALIGN: u32 = 0;
const TPM_TOPALIGN: u32 = 0;
const TPM_RETURNCMD: u32 = 0x0100;
const MF_STRING: u32 = 0;
const MF_CHECKED: u32 = 0x0008;
const MB_YESNO: u32 = 0x0004;
const MB_ICONQUESTION: u32 = 0x0020;
const MB_DEFBUTTON2: u32 = 0x0100;
const IDYES: i32 = 6;
const IDC_HAND: usize = 32649;
const EM_SETSEL: u32 = 0x00B1;
const EM_SETCUEBANNER: u32 = 0x1501;
const EC_LEFTMARGIN: usize = 1;
const EC_RIGHTMARGIN: usize = 2;
const EM_SETMARGINS: u32 = 0x00D3;
const EM_SETLIMITTEXT: u32 = 0x00C5;

// DrawText flags (stable Win32 values).
const DT_LEFT: u32 = 0x0000;
const DT_CENTER: u32 = 0x0001;
const DT_RIGHT: u32 = 0x0002;
const DT_VCENTER: u32 = 0x0004;
const DT_WORDBREAK: u32 = 0x0010;
const DT_SINGLELINE: u32 = 0x0020;
const DT_CALCRECT: u32 = 0x0400;
const DT_NOPREFIX: u32 = 0x0800;
const DT_END_ELLIPSIS: u32 = 0x8000;

const ES_LEFT: u32 = 0;
const IMAGE_ICON: u32 = 1;
const LR_DEFAULTCOLOR: u32 = 0;
const SM_CXICON: i32 = 11;
const SM_CYICON: i32 = 12;
const SM_CXSMICON: i32 = 49;
const SM_CYSMICON: i32 = 50;
const ICON_SMALL: usize = 0;
const ICON_BIG: usize = 1;
const SPI_GETWORKAREA: u32 = 0x0030;

// Field control ids.
const ID_NAME: usize = 101;
const ID_HOST: usize = 102;
const ID_PORT: usize = 103;
const ID_BYPASS: usize = 104;
const ID_SSID: usize = 105;

// Edit notification codes.
const EN_CHANGE: u32 = 0x0300;
const EN_SETFOCUS: u32 = 0x0100;
const EN_KILLFOCUS: u32 = 0x0200;

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    r | (g << 8) | (b << 16)
}

// Theme. Slightly warm paper-white surfaces over a cool lavender-grey canvas.
const C_BG: COLORREF = rgb(244, 246, 251);
const C_SURFACE: COLORREF = rgb(255, 255, 255);
const C_SURFACE_ALT: COLORREF = rgb(248, 250, 252);
const C_FIELD: COLORREF = rgb(249, 250, 252);
const C_BORDER: COLORREF = rgb(226, 231, 240);
const C_BORDER_STRONG: COLORREF = rgb(205, 214, 229);
const C_TEXT: COLORREF = rgb(23, 32, 51);
const C_TEXT_SOFT: COLORREF = rgb(60, 72, 94);
const C_MUTED: COLORREF = rgb(105, 115, 135);
const C_FAINT: COLORREF = rgb(148, 158, 176);
const C_ACCENT: COLORREF = rgb(79, 70, 229);
const C_ACCENT_HOVER: COLORREF = rgb(67, 56, 202);
const C_ACCENT_PRESSED: COLORREF = rgb(55, 48, 163);
const C_ACCENT_SOFT: COLORREF = rgb(238, 242, 255);
const C_ACCENT_SOFT_HOVER: COLORREF = rgb(224, 231, 255);
const C_ACCENT_BORDER: COLORREF = rgb(199, 210, 254);
const C_SUCCESS: COLORREF = rgb(5, 150, 105);
const C_SUCCESS_SOFT: COLORREF = rgb(232, 247, 239);
const C_SUCCESS_BORDER: COLORREF = rgb(187, 234, 213);
const C_DANGER: COLORREF = rgb(220, 38, 38);
const C_DANGER_SOFT: COLORREF = rgb(254, 242, 242);
const C_WARN: COLORREF = rgb(180, 83, 9);
const C_WARN_SOFT: COLORREF = rgb(255, 247, 237);
const C_TRACK: COLORREF = rgb(203, 213, 225);
const C_HOVER: COLORREF = rgb(236, 240, 248);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    PowerToggle,
    TabProfiles,
    TabWifi,
    SetLanguage(Language),
    NewProfile,
    SelectProfile(usize),
    SetDefault,
    DuplicateProfile,
    DeleteProfile,
    ProtocolDropdown,
    ToggleAutoSwitch,
    DefaultDropdown,
    UseCurrentWifi,
    RuleProfileDropdown,
    AddRule,
    RemoveRule(usize),
    Cancel,
    Save,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Profiles,
    Wifi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Name,
    Host,
    Port,
    Bypass,
    Ssid,
}

impl Field {
    fn id(self) -> usize {
        match self {
            Self::Name => ID_NAME,
            Self::Host => ID_HOST,
            Self::Port => ID_PORT,
            Self::Bypass => ID_BYPASS,
            Self::Ssid => ID_SSID,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoticeKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
struct Notice {
    kind: NoticeKind,
    text: String,
}

impl Notice {
    fn info(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Info,
            text: text.into(),
        }
    }
    fn success(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Success,
            text: text.into(),
        }
    }
    fn warning(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Warning,
            text: text.into(),
        }
    }
    fn error(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Error,
            text: text.into(),
        }
    }
}

#[derive(Clone)]
struct Layout {
    s: f32,
    client_w: i32,
    client_h: i32,
    power_pill: RECT,
    language_switch: RECT,
    lang_zh: RECT,
    lang_en: RECT,
    tab_profiles: RECT,
    tab_wifi: RECT,
    left_card: RECT,
    right_card: RECT,
    wifi_top_card: RECT,
    wifi_rules_card: RECT,
    profile_list: RECT,
    new_profile: RECT,
    empty_new_profile: RECT,
    set_default: RECT,
    duplicate: RECT,
    delete: RECT,
    protocol_dropdown: RECT,
    field_name: RECT,
    field_host: RECT,
    field_port: RECT,
    field_bypass: RECT,
    field_ssid: RECT,
    edit_name: RECT,
    edit_host: RECT,
    edit_port: RECT,
    edit_bypass: RECT,
    edit_ssid: RECT,
    auto_toggle: RECT,
    default_dropdown: RECT,
    wifi_now: RECT,
    rule_profile_dropdown: RECT,
    add_rule: RECT,
    rule_list: RECT,
    cancel: RECT,
    save: RECT,
    notice_rect: RECT,
    preview_rect: RECT,
    desc_rect: RECT,
    bottom_note_rect: RECT,
    profile_item_w: i32,
    profile_item_h: i32,
    profile_item_gap: i32,
    rule_item_w: i32,
    rule_item_h: i32,
    rule_item_gap: i32,
}

impl Layout {
    fn new(dpi: u32) -> Self {
        let s = dpi.max(72) as f32 / 96.0;
        let sc = |v: f32| -> i32 { (v * s).round() as i32 };
        let r = |x: f32, y: f32, w: f32, h: f32| -> RECT {
            RECT {
                left: sc(x),
                top: sc(y),
                right: sc(x + w),
                bottom: sc(y + h),
            }
        };
        let field_name = r(348.0, 197.0, 322.0, 40.0);
        let field_host = r(348.0, 271.0, 404.0, 40.0);
        let field_port = r(764.0, 271.0, 168.0, 40.0);
        let field_bypass = r(348.0, 345.0, 584.0, 40.0);
        let field_ssid = r(48.0, 344.0, 312.0, 38.0);
        let edit_rect = |field: RECT| -> RECT {
            RECT {
                left: field.left + sc(10.0),
                top: field.top + sc(6.0),
                right: field.right - sc(10.0),
                bottom: field.bottom - sc(6.0),
            }
        };
        Self {
            s,
            client_w: sc(BASE_W),
            client_h: sc(BASE_H),
            power_pill: r(794.0, 15.0, 162.0, 34.0),
            language_switch: r(640.0, 15.0, 140.0, 34.0),
            lang_zh: r(644.0, 19.0, 64.0, 26.0),
            lang_en: r(710.0, 19.0, 66.0, 26.0),
            tab_profiles: r(24.0, 73.0, 136.0, 34.0),
            tab_wifi: r(168.0, 73.0, 180.0, 34.0),
            left_card: r(24.0, 120.0, 288.0, 482.0),
            right_card: r(324.0, 120.0, 632.0, 482.0),
            wifi_top_card: r(24.0, 120.0, 932.0, 134.0),
            wifi_rules_card: r(24.0, 264.0, 932.0, 338.0),
            profile_list: r(36.0, 174.0, 264.0, 374.0),
            new_profile: r(36.0, 558.0, 252.0, 36.0),
            empty_new_profile: r(412.0, 392.0, 160.0, 40.0),
            set_default: r(708.0, 131.0, 98.0, 30.0),
            duplicate: r(812.0, 131.0, 58.0, 30.0),
            delete: r(876.0, 131.0, 56.0, 30.0),
            protocol_dropdown: r(682.0, 197.0, 250.0, 40.0),
            edit_name: edit_rect(field_name),
            edit_host: edit_rect(field_host),
            edit_port: edit_rect(field_port),
            edit_bypass: edit_rect(field_bypass),
            edit_ssid: edit_rect(field_ssid),
            field_name,
            field_host,
            field_port,
            field_bypass,
            field_ssid,
            auto_toggle: r(884.0, 140.0, 48.0, 26.0),
            default_dropdown: r(208.0, 194.0, 352.0, 38.0),
            wifi_now: r(368.0, 344.0, 148.0, 38.0),
            rule_profile_dropdown: r(528.0, 344.0, 244.0, 38.0),
            add_rule: r(784.0, 344.0, 148.0, 38.0),
            rule_list: r(48.0, 424.0, 884.0, 166.0),
            cancel: r(736.0, 626.0, 84.0, 38.0),
            save: r(832.0, 626.0, 124.0, 38.0),
            notice_rect: r(28.0, 615.0, 692.0, 59.0),
            preview_rect: r(348.0, 453.0, 584.0, 62.0),
            desc_rect: r(348.0, 411.0, 584.0, 34.0),
            bottom_note_rect: r(348.0, 526.0, 584.0, 48.0),
            profile_item_w: sc(252.0),
            profile_item_h: sc(64.0),
            profile_item_gap: sc(8.0),
            rule_item_w: sc(872.0),
            rule_item_h: sc(38.0),
            rule_item_gap: sc(4.0),
        }
    }

    fn sc(&self, value: f32) -> i32 {
        (value * self.s).round() as i32
    }

    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> RECT {
        RECT {
            left: self.sc(x),
            top: self.sc(y),
            right: self.sc(x + w),
            bottom: self.sc(y + h),
        }
    }
}

fn rect_contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn rect_w(r: &RECT) -> i32 {
    r.right - r.left
}

fn rect_h(r: &RECT) -> i32 {
    r.bottom - r.top
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Fonts {
    brand: HFONT,
    caption: HFONT,
    heading: HFONT,
    body: HFONT,
    body_semibold: HFONT,
    small: HFONT,
    small_semibold: HFONT,
    tiny: HFONT,
    tiny_semibold: HFONT,
    button: HFONT,
    button_small: HFONT,
    mono: HFONT,
    scaled: bool,
}

impl Fonts {
    fn new(s: f32, lang: Language) -> Result<Self, String> {
        let mut fonts = Self {
            brand: ptr::null_mut(),
            caption: ptr::null_mut(),
            heading: ptr::null_mut(),
            body: ptr::null_mut(),
            body_semibold: ptr::null_mut(),
            small: ptr::null_mut(),
            small_semibold: ptr::null_mut(),
            tiny: ptr::null_mut(),
            tiny_semibold: ptr::null_mut(),
            button: ptr::null_mut(),
            button_small: ptr::null_mut(),
            mono: ptr::null_mut(),
            scaled: false,
        };
        fonts.rebuild(s, lang)?;
        Ok(fonts)
    }

    fn rebuild(&mut self, s: f32, lang: Language) -> Result<(), String> {
        self.drop_fonts();
        // A Latin-first face looks crisper in English; Chinese needs YaHei's
        // full CJK coverage. The UI is re-laid out with the same metrics.
        let face_name = if lang == Language::En {
            "Segoe UI"
        } else {
            "Microsoft YaHei UI"
        };
        let face = to_wide(face_name);
        let mono_face = to_wide("Cascadia Mono");
        let make = |px: f32, weight: i32, wide_face: &[u16]| -> Result<HFONT, String> {
            let height = -((px * s).round() as i32).max(8);
            let font = unsafe {
                CreateFontW(
                    height,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_DEFAULT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    CLEARTYPE_QUALITY as u32,
                    DEFAULT_PITCH as u32,
                    wide_face.as_ptr(),
                )
            };
            if font.is_null() {
                Err(lang.strings().error_font_create.to_string())
            } else {
                Ok(font)
            }
        };
        let result = (|| -> Result<(), String> {
            self.brand = make(21.0, 700, &face)?;
            self.caption = make(12.0, 400, &face)?;
            self.heading = make(16.0, 700, &face)?;
            self.body = make(13.0, 400, &face)?;
            self.body_semibold = make(13.0, 600, &face)?;
            self.small = make(12.0, 400, &face)?;
            self.small_semibold = make(12.0, 600, &face)?;
            self.tiny = make(11.0, 400, &face)?;
            self.tiny_semibold = make(11.0, 600, &face)?;
            self.button = make(12.5, 600, &face)?;
            self.button_small = make(11.5, 600, &face)?;
            self.mono = make(11.5, 400, &mono_face)?;
            Ok(())
        })();
        if result.is_err() {
            self.drop_fonts();
        } else {
            self.scaled = true;
        }
        result
    }

    fn drop_fonts(&mut self) {
        for font in [
            self.brand,
            self.caption,
            self.heading,
            self.body,
            self.body_semibold,
            self.small,
            self.small_semibold,
            self.tiny,
            self.tiny_semibold,
            self.button,
            self.button_small,
            self.mono,
        ] {
            if !font.is_null() {
                unsafe {
                    DeleteObject(font);
                }
            }
        }
        self.brand = ptr::null_mut();
        self.caption = ptr::null_mut();
        self.heading = ptr::null_mut();
        self.body = ptr::null_mut();
        self.body_semibold = ptr::null_mut();
        self.small = ptr::null_mut();
        self.small_semibold = ptr::null_mut();
        self.tiny = ptr::null_mut();
        self.tiny_semibold = ptr::null_mut();
        self.button = ptr::null_mut();
        self.button_small = ptr::null_mut();
        self.mono = ptr::null_mut();
        self.scaled = false;
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        self.drop_fonts();
    }
}

struct Painter {
    hdc: HDC,
    s: f32,
}

impl Painter {
    fn fill_rect(&self, r: RECT, color: COLORREF) {
        let brush = unsafe { CreateSolidBrush(color) };
        unsafe {
            FillRect(self.hdc, &r, brush);
            DeleteObject(brush);
        }
    }

    fn round_rect(&self, r: RECT, radius: i32, fill: COLORREF, border: Option<(COLORREF, i32)>) {
        let old_pen = unsafe { SelectObject(self.hdc, GetStockObject(8)) }; // NULL_PEN
        let old_brush = unsafe { SelectObject(self.hdc, GetStockObject(5)) }; // NULL_BRUSH
        let brush = unsafe { CreateSolidBrush(fill) };
        unsafe {
            SelectObject(self.hdc, brush);
            RoundRect(
                self.hdc,
                r.left,
                r.top,
                r.right,
                r.bottom,
                radius * 2,
                radius * 2,
            );
            // Keep a NULL_BRUSH selected for the outline pass; otherwise the
            // brush that happened to be active before this call would fill the
            // rectangle a second time and paint over the requested fill colour.
            SelectObject(self.hdc, GetStockObject(5));
            DeleteObject(brush);
        }
        if let Some((color, width)) = border {
            let pen = unsafe { CreatePen(PS_SOLID, width.max(1), color) };
            let old_pen = unsafe { SelectObject(self.hdc, pen) };
            unsafe {
                RoundRect(
                    self.hdc,
                    r.left,
                    r.top,
                    r.right,
                    r.bottom,
                    radius * 2,
                    radius * 2,
                );
                SelectObject(self.hdc, old_pen);
                DeleteObject(pen);
            }
        }
        unsafe {
            SelectObject(self.hdc, old_pen);
            SelectObject(self.hdc, old_brush);
        }
    }

    fn circle(
        &self,
        cx: i32,
        cy: i32,
        radius: i32,
        fill: COLORREF,
        border: Option<(COLORREF, i32)>,
    ) {
        let brush = unsafe { CreateSolidBrush(fill) };
        let pen = match border {
            Some((color, width)) => unsafe { CreatePen(PS_SOLID, width.max(1), color) },
            None => unsafe { CreatePen(PS_SOLID, 1, fill) },
        };
        let old_brush = unsafe { SelectObject(self.hdc, brush) };
        let old_pen = unsafe { SelectObject(self.hdc, pen) };
        unsafe {
            Ellipse(self.hdc, cx - radius, cy - radius, cx + radius, cy + radius);
            SelectObject(self.hdc, old_brush);
            SelectObject(self.hdc, old_pen);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }

    fn line(&self, x1: i32, y1: i32, x2: i32, y2: i32, color: COLORREF, width: i32) {
        let pen = unsafe { CreatePen(PS_SOLID, width.max(1), color) };
        let old_pen = unsafe { SelectObject(self.hdc, pen) };
        unsafe {
            MoveToEx(self.hdc, x1, y1, ptr::null_mut());
            LineTo(self.hdc, x2, y2);
            SelectObject(self.hdc, old_pen);
            DeleteObject(pen);
        }
    }

    /// Draw text in `rect`, returning the rectangle that DrawText actually used.
    fn text(&self, text: &str, mut rect: RECT, font: HFONT, color: COLORREF, format: u32) -> RECT {
        let wide = to_wide(text);
        let old_font = unsafe { SelectObject(self.hdc, font) };
        unsafe {
            SetBkMode(self.hdc, TRANSPARENT as i32);
            SetTextColor(self.hdc, color);
            DrawTextW(self.hdc, wide.as_ptr(), -1, &mut rect, format);
            SelectObject(self.hdc, old_font);
        }
        rect
    }

    fn text_width(&self, text: &str, font: HFONT) -> i32 {
        let wide = to_wide(text);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let old_font = unsafe { SelectObject(self.hdc, font) };
        unsafe {
            DrawTextW(
                self.hdc,
                wide.as_ptr(),
                -1,
                &mut rect,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(self.hdc, old_font);
        }
        rect.right - rect.left
    }

    fn clipped<F: FnOnce()>(&self, clip: RECT, body: F) {
        let saved = unsafe { SaveDC(self.hdc) };
        unsafe {
            IntersectClipRect(self.hdc, clip.left, clip.top, clip.right, clip.bottom);
        }
        body();
        if saved != 0 {
            unsafe {
                RestoreDC(self.hdc, saved);
            }
        }
    }

    fn chevron_down(&self, cx: i32, cy: i32, color: COLORREF) {
        let w = self.s;
        let half = (4.0 * w).round() as i32;
        let drop = (2.0 * w).round() as i32;
        let pen_w = (1.6 * w).round().max(1.0) as i32;
        self.line(cx - half, cy - drop / 2, cx, cy + drop, color, pen_w);
        self.line(cx, cy + drop, cx + half, cy - drop / 2, color, pen_w);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ButtonStyle {
    Primary,
    Secondary,
    Soft,
    Ghost,
    DangerGhost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ButtonState {
    Normal,
    Hover,
    Pressed,
    Disabled,
}

#[derive(Clone, Copy)]
struct EditHandles {
    name: HWND,
    host: HWND,
    port: HWND,
    bypass: HWND,
    ssid: HWND,
}

pub struct SettingsUi {
    pub hwnd: HWND,
    layout: Layout,
    fonts: Fonts,
    edits: EditHandles,
    brush_edit: HBRUSH,
    brush_bg: HBRUSH,
    hand_cursor: HCURSOR,
    icon_big: HICON,
    icon_small: HICON,
    draft: AppConfig,
    baseline: AppConfig,
    selected_profile: Option<String>,
    active_tab: Tab,
    profile_scroll: i32,
    rule_scroll: i32,
    rule_profile_selection: Option<String>,
    current_wifi: Option<String>,
    loading: bool,
    ui_dirty: bool,
    focus_field: Option<Field>,
    hover: Option<Action>,
    pressed: Option<Action>,
    mouse_tracking: bool,
    notice: Option<Notice>,
}

fn initial_selected(config: &AppConfig) -> Option<String> {
    if config.proxy_enabled {
        if let Some(active) = &config.active_profile_id {
            if config.profile_by_id(active).is_some() {
                return Some(active.clone());
            }
        }
    }
    if let Some(fallback) = &config.fallback_profile_id {
        if config.profile_by_id(fallback).is_some() {
            return Some(fallback.clone());
        }
    }
    config.profiles.first().map(|profile| profile.id.clone())
}

impl SettingsUi {
    pub fn new(hinstance: HINSTANCE, app: &App) -> Result<Self, String> {
        let lang = app.config.language;
        let s = lang.strings();
        let initial_dpi = unsafe {
            let dpi = GetDpiForSystem();
            if dpi == 0 { 96 } else { dpi }
        };
        let mut layout = Layout::new(initial_dpi);
        let mut fonts = Fonts::new(layout.s, lang)?;

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut window_rect = RECT {
            left: 0,
            top: 0,
            right: layout.client_w,
            bottom: layout.client_h,
        };
        unsafe {
            AdjustWindowRectExForDpi(&mut window_rect, style, 0, 0, initial_dpi);
        }
        let outer_w = window_rect.right - window_rect.left;
        let outer_h = window_rect.bottom - window_rect.top;
        let mut work = RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 800,
        };
        unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0);
        }
        let work_w = (work.right - work.left).max(1);
        let work_h = (work.bottom - work.top).max(1);
        let x = work.left + ((work_w - outer_w) / 2).max(0);
        let y = work.top + ((work_h - outer_h) / 2).max(0);

        let class_w = to_wide(SETTINGS_CLASS);
        let title_w = to_wide(s.window_title);
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_w.as_ptr(),
                title_w.as_ptr(),
                style,
                x,
                y,
                outer_w,
                outer_h,
                ptr::null_mut(),
                ptr::null_mut(),
                hinstance,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err(s.error_window_create.to_string());
        }

        let actual_dpi = unsafe {
            let dpi = GetDpiForWindow(hwnd);
            if dpi == 0 { initial_dpi } else { dpi }
        };
        if actual_dpi != initial_dpi {
            layout = Layout::new(actual_dpi);
            fonts.rebuild(layout.s, lang)?;
            let mut wr = RECT {
                left: 0,
                top: 0,
                right: layout.client_w,
                bottom: layout.client_h,
            };
            unsafe {
                AdjustWindowRectExForDpi(&mut wr, style, 0, 0, actual_dpi);
                SetWindowPos(
                    hwnd,
                    ptr::null_mut(),
                    0,
                    0,
                    wr.right - wr.left,
                    wr.bottom - wr.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }

        let (icon_big, icon_small) = unsafe { load_window_icons(hinstance) };
        if !icon_big.is_null() {
            unsafe {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG, icon_big as LPARAM);
            }
        }
        if !icon_small.is_null() {
            unsafe {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL, icon_small as LPARAM);
            }
        }

        let create_edit =
            |field: Field, cue: &str, limit: usize, number_only: bool| -> Result<HWND, String> {
                let mut style = WS_CHILD | WS_VISIBLE | ES_LEFT | ES_AUTOHSCROLL;
                if number_only {
                    style |= ES_NUMBER;
                }
                let edit_class = to_wide("EDIT");
                let edit = unsafe {
                    CreateWindowExW(
                        0,
                        edit_class.as_ptr(),
                        ptr::null(),
                        style,
                        0,
                        0,
                        20,
                        20,
                        hwnd,
                        field.id() as *mut c_void,
                        hinstance,
                        ptr::null(),
                    )
                };
                if edit.is_null() {
                    return Err(s.error_edit_create.to_string());
                }
                unsafe {
                    SendMessageW(edit, WM_SETFONT, fonts.body as WPARAM, 1);
                    SendMessageW(edit, EM_SETLIMITTEXT, limit, 0);
                    SendMessageW(edit, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, 0);
                    let cue_w = to_wide(cue);
                    SendMessageW(edit, EM_SETCUEBANNER, 1, cue_w.as_ptr() as LPARAM);
                    ShowWindow(edit, SW_HIDE);
                }
                Ok(edit)
            };

        let edits = EditHandles {
            name: create_edit(Field::Name, s.cue_name, 80, false)?,
            host: create_edit(Field::Host, s.cue_host, 260, false)?,
            port: create_edit(Field::Port, s.cue_port, 5, true)?,
            bypass: create_edit(Field::Bypass, s.cue_bypass, 1200, false)?,
            ssid: create_edit(Field::Ssid, s.cue_ssid, 100, false)?,
        };

        let brush_edit = unsafe { CreateSolidBrush(C_FIELD) };
        let brush_bg = unsafe { CreateSolidBrush(C_BG) };
        if brush_edit.is_null() || brush_bg.is_null() {
            unsafe {
                if !brush_edit.is_null() {
                    DeleteObject(brush_edit);
                }
                if !brush_bg.is_null() {
                    DeleteObject(brush_bg);
                }
            }
            return Err(s.error_gdi_resources.to_string());
        }
        let hand_cursor = unsafe { LoadCursorW(ptr::null_mut(), IDC_HAND as *const u16) };

        let draft = app.config.clone();
        let selected_profile = initial_selected(&draft);
        let rule_profile_selection = selected_profile
            .clone()
            .or_else(|| draft.profiles.first().map(|p| p.id.clone()));
        let mut ui = Self {
            hwnd,
            layout,
            fonts,
            edits,
            brush_edit,
            brush_bg,
            hand_cursor,
            icon_big,
            icon_small,
            baseline: app.config.clone(),
            draft,
            selected_profile,
            active_tab: Tab::Profiles,
            profile_scroll: 0,
            rule_scroll: 0,
            rule_profile_selection,
            current_wifi: app.current_ssid().map(str::to_string),
            loading: false,
            ui_dirty: false,
            focus_field: None,
            hover: None,
            pressed: None,
            mouse_tracking: false,
            notice: None,
        };
        ui.position_edit_controls();
        ui.load_editor_controls();
        ui.update_edit_visibility();
        Ok(ui)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    fn apply_fonts_to_edits(&self) {
        for edit in [
            self.edits.name,
            self.edits.host,
            self.edits.port,
            self.edits.bypass,
            self.edits.ssid,
        ] {
            unsafe {
                SendMessageW(edit, WM_SETFONT, self.fonts.body as WPARAM, 1);
            }
        }
    }

    fn update_cue_banners(&self, lang: Language) {
        let s = lang.strings();
        for (field, cue) in [
            (Field::Name, s.cue_name),
            (Field::Host, s.cue_host),
            (Field::Port, s.cue_port),
            (Field::Bypass, s.cue_bypass),
            (Field::Ssid, s.cue_ssid),
        ] {
            let cue_w = to_wide(cue);
            unsafe {
                SendMessageW(
                    self.edit_for(field),
                    EM_SETCUEBANNER,
                    1,
                    cue_w.as_ptr() as LPARAM,
                );
            }
        }
    }

    /// Rebuild fonts and native-control texts after the interface language
    /// changes. Called for an immediate in-place switch; the settings content
    /// and any unsaved edits stay exactly as they are.
    fn on_language_changed(&mut self) {
        let lang = self.draft.language;
        if self.fonts.rebuild(self.layout.s, lang).is_ok() {
            self.apply_fonts_to_edits();
            self.update_cue_banners(lang);
            self.position_edit_controls();
        }
        let title_w = to_wide(lang.strings().window_title);
        unsafe {
            SendMessageW(self.hwnd, WM_SETTEXT, 0, title_w.as_ptr() as LPARAM);
        }
        self.update_edit_visibility();
        self.invalidate();
    }

    fn position_edit_controls(&self) {
        let l = &self.layout;
        for (edit, rect) in [
            (self.edits.name, l.edit_name),
            (self.edits.host, l.edit_host),
            (self.edits.port, l.edit_port),
            (self.edits.bypass, l.edit_bypass),
            (self.edits.ssid, l.edit_ssid),
        ] {
            unsafe {
                SetWindowPos(
                    edit,
                    ptr::null_mut(),
                    rect.left,
                    rect.top,
                    rect_w(&rect),
                    rect_h(&rect),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    fn edit_for(&self, field: Field) -> HWND {
        match field {
            Field::Name => self.edits.name,
            Field::Host => self.edits.host,
            Field::Port => self.edits.port,
            Field::Bypass => self.edits.bypass,
            Field::Ssid => self.edits.ssid,
        }
    }

    fn set_edit_text(&self, field: Field, text: &str) {
        let wide = to_wide(text);
        unsafe {
            SendMessageW(self.edit_for(field), WM_SETTEXT, 0, wide.as_ptr() as LPARAM);
        }
    }

    fn edit_text(&self, field: Field) -> String {
        unsafe {
            let len = GetWindowTextLengthW(self.edit_for(field)).max(0) as usize;
            let mut buffer = vec![0u16; len + 1];
            let copied = GetWindowTextW(
                self.edit_for(field),
                buffer.as_mut_ptr(),
                buffer.len() as i32,
            );
            String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
        }
    }

    fn load_editor_controls(&mut self) {
        self.loading = true;
        let profile = self
            .selected_profile
            .as_deref()
            .and_then(|id| self.draft.profile_by_id(id))
            .cloned();
        if let Some(profile) = profile {
            self.set_edit_text(Field::Name, &profile.name);
            self.set_edit_text(Field::Host, &profile.host);
            self.set_edit_text(Field::Port, &profile.port.to_string());
            self.set_edit_text(Field::Bypass, &profile.bypass);
        } else {
            self.set_edit_text(Field::Name, "");
            self.set_edit_text(Field::Host, "");
            self.set_edit_text(Field::Port, "");
            self.set_edit_text(Field::Bypass, "");
        }
        if self
            .rule_profile_selection
            .as_deref()
            .is_none_or(|id| self.draft.profile_by_id(id).is_none())
        {
            self.rule_profile_selection = self
                .draft
                .fallback_profile_id
                .clone()
                .or_else(|| self.draft.profiles.first().map(|p| p.id.clone()));
        }
        self.loading = false;
    }

    fn update_edit_visibility(&mut self) {
        let show_profile = self.active_tab == Tab::Profiles && self.selected_profile.is_some();
        for field in [Field::Name, Field::Host, Field::Port, Field::Bypass] {
            let edit = self.edit_for(field);
            unsafe {
                ShowWindow(edit, if show_profile { SW_SHOW } else { SW_HIDE });
            }
            if !show_profile && self.focus_field == Some(field) {
                self.focus_field = None;
            }
        }
        let show_ssid = self.active_tab == Tab::Wifi;
        unsafe {
            ShowWindow(self.edits.ssid, if show_ssid { SW_SHOW } else { SW_HIDE });
        }
        if !show_ssid && self.focus_field == Some(Field::Ssid) {
            self.focus_field = None;
        }
        if self.active_tab == Tab::Profiles && self.selected_profile.is_some() {
            unsafe {
                InvalidateRect(self.edits.name, ptr::null(), 1);
                InvalidateRect(self.edits.host, ptr::null(), 1);
                InvalidateRect(self.edits.port, ptr::null(), 1);
                InvalidateRect(self.edits.bypass, ptr::null(), 1);
            }
        } else if self.active_tab == Tab::Wifi {
            unsafe {
                InvalidateRect(self.edits.ssid, ptr::null(), 1);
            }
        }
    }

    fn invalidate(&self) {
        unsafe {
            InvalidateRect(self.hwnd, ptr::null(), 0);
        }
    }

    fn selected_index(&self) -> Option<usize> {
        self.selected_profile
            .as_deref()
            .and_then(|id| self.draft.profile_index(id))
    }

    fn is_dirty(&self) -> bool {
        if self.ui_dirty {
            return true;
        }
        let mut draft = self.draft.clone();
        let mut baseline = self.baseline.clone();
        draft.proxy_enabled = false;
        draft.active_profile_id = None;
        baseline.proxy_enabled = false;
        baseline.active_profile_id = None;
        draft != baseline
    }

    fn commit_editor_lenient(&mut self) {
        let Some(index) = self.selected_index() else {
            return;
        };
        let name = self.edit_text(Field::Name);
        let host = self.edit_text(Field::Host);
        let port_text = self.edit_text(Field::Port);
        let bypass = self.edit_text(Field::Bypass);
        if let Some(profile) = self.draft.profiles.get_mut(index) {
            profile.name = name;
            profile.host = host;
            profile.bypass = bypass;
            if let Ok(port) = port_text.trim().parse::<u16>() {
                if port > 0 {
                    profile.port = port;
                }
            }
        }
    }
}

impl Drop for SettingsUi {
    fn drop(&mut self) {
        unsafe {
            if !self.brush_edit.is_null() {
                DeleteObject(self.brush_edit);
            }
            if !self.brush_bg.is_null() {
                DeleteObject(self.brush_bg);
            }
            if !self.icon_big.is_null() {
                DestroyIcon(self.icon_big);
            }
            if !self.icon_small.is_null() {
                DestroyIcon(self.icon_small);
            }
        }
    }
}

unsafe fn load_window_icons(hinstance: HINSTANCE) -> (HICON, HICON) {
    unsafe {
        let cx_big = GetSystemMetrics(SM_CXICON).max(32);
        let cy_big = GetSystemMetrics(SM_CYICON).max(32);
        let cx_small = GetSystemMetrics(SM_CXSMICON).max(16);
        let cy_small = GetSystemMetrics(SM_CYSMICON).max(16);
        let big = LoadImageW(
            hinstance,
            1 as *const u16,
            IMAGE_ICON,
            cx_big,
            cy_big,
            LR_DEFAULTCOLOR,
        ) as HICON;
        let small = LoadImageW(
            hinstance,
            1 as *const u16,
            IMAGE_ICON,
            cx_small,
            cy_small,
            LR_DEFAULTCOLOR,
        ) as HICON;
        (big, small)
    }
}

impl SettingsUi {
    fn button_state(&self, action: Action, enabled: bool) -> ButtonState {
        if !enabled {
            ButtonState::Disabled
        } else if self.pressed == Some(action) && self.hover == Some(action) {
            ButtonState::Pressed
        } else if self.hover == Some(action) {
            ButtonState::Hover
        } else {
            ButtonState::Normal
        }
    }

    fn paint_button(
        &self,
        p: &Painter,
        rect: RECT,
        label: &str,
        style: ButtonStyle,
        action: Action,
        enabled: bool,
        font: HFONT,
        radius: i32,
    ) {
        let state = self.button_state(action, enabled);
        let (fill, border, text) = match (style, state) {
            (ButtonStyle::Primary, ButtonState::Normal) => (C_ACCENT, C_ACCENT, C_SURFACE),
            (ButtonStyle::Primary, ButtonState::Hover) => {
                (C_ACCENT_HOVER, C_ACCENT_HOVER, C_SURFACE)
            }
            (ButtonStyle::Primary, ButtonState::Pressed) => {
                (C_ACCENT_PRESSED, C_ACCENT_PRESSED, C_SURFACE)
            }
            (ButtonStyle::Primary, ButtonState::Disabled) => {
                (rgb(222, 225, 247), rgb(222, 225, 247), rgb(151, 157, 199))
            }
            (ButtonStyle::Secondary, ButtonState::Normal) => {
                (C_SURFACE, C_BORDER_STRONG, C_TEXT_SOFT)
            }
            (ButtonStyle::Secondary, ButtonState::Hover) => (C_HOVER, C_BORDER_STRONG, C_TEXT),
            (ButtonStyle::Secondary, ButtonState::Pressed) => {
                (C_ACCENT_SOFT, C_ACCENT_BORDER, C_TEXT)
            }
            (ButtonStyle::Secondary, ButtonState::Disabled) => (C_SURFACE_ALT, C_BORDER, C_FAINT),
            (ButtonStyle::Soft, ButtonState::Normal) => (C_ACCENT_SOFT, C_ACCENT_BORDER, C_ACCENT),
            (ButtonStyle::Soft, ButtonState::Hover) => {
                (C_ACCENT_SOFT_HOVER, C_ACCENT_BORDER, C_ACCENT_HOVER)
            }
            (ButtonStyle::Soft, ButtonState::Pressed) => {
                (rgb(214, 222, 255), C_ACCENT_BORDER, C_ACCENT_PRESSED)
            }
            (ButtonStyle::Soft, ButtonState::Disabled) => (C_SURFACE_ALT, C_BORDER, C_FAINT),
            (ButtonStyle::Ghost, ButtonState::Normal) => (C_SURFACE, C_SURFACE, C_ACCENT),
            (ButtonStyle::Ghost, ButtonState::Hover) => (C_HOVER, C_HOVER, C_ACCENT_HOVER),
            (ButtonStyle::Ghost, ButtonState::Pressed) => {
                (C_ACCENT_SOFT, C_ACCENT_SOFT, C_ACCENT_HOVER)
            }
            (ButtonStyle::Ghost, ButtonState::Disabled) => (C_SURFACE, C_SURFACE, C_FAINT),
            (ButtonStyle::DangerGhost, ButtonState::Normal) => (C_SURFACE, C_SURFACE, C_DANGER),
            (ButtonStyle::DangerGhost, ButtonState::Hover) => {
                (C_DANGER_SOFT, C_DANGER_SOFT, C_DANGER)
            }
            (ButtonStyle::DangerGhost, ButtonState::Pressed) => {
                (rgb(254, 226, 226), rgb(254, 226, 226), rgb(185, 28, 28))
            }
            (ButtonStyle::DangerGhost, ButtonState::Disabled) => (C_SURFACE, C_SURFACE, C_FAINT),
        };
        let border_opt = if style == ButtonStyle::Ghost || style == ButtonStyle::DangerGhost {
            None
        } else {
            Some((border, 1))
        };
        p.round_rect(rect, radius, fill, border_opt);
        p.text(
            label,
            rect,
            font,
            text,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
    }

    fn paint_text_action(
        &self,
        p: &Painter,
        rect: RECT,
        label: &str,
        action: Action,
        enabled: bool,
        normal_color: COLORREF,
    ) {
        let hovered = enabled && self.hover == Some(action);
        let pressed = hovered && self.pressed == Some(action);
        if hovered {
            let fill = if normal_color == C_DANGER {
                C_DANGER_SOFT
            } else {
                C_HOVER
            };
            p.round_rect(rect, self.layout.sc(7.0), fill, None);
        }
        let color = if !enabled {
            C_FAINT
        } else if pressed {
            C_ACCENT_PRESSED
        } else if hovered {
            if normal_color == C_DANGER {
                rgb(185, 28, 28)
            } else {
                C_ACCENT_HOVER
            }
        } else {
            normal_color
        };
        p.text(
            label,
            rect,
            self.fonts.button_small,
            color,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
    }

    fn paint_dropdown(&self, p: &Painter, rect: RECT, text: &str, action: Action, enabled: bool) {
        let hovered = enabled && self.hover == Some(action);
        let fill = if !enabled {
            C_SURFACE_ALT
        } else if hovered {
            C_SURFACE
        } else {
            C_FIELD
        };
        let border = if hovered {
            C_ACCENT
        } else if enabled {
            C_BORDER_STRONG
        } else {
            C_BORDER
        };
        p.round_rect(rect, self.layout.sc(8.0), fill, Some((border, 1)));
        let pad = self.layout.sc(12.0);
        let text_color = if enabled { C_TEXT } else { C_FAINT };
        let text_rect = RECT {
            left: rect.left + pad,
            top: rect.top,
            right: rect.right - self.layout.sc(34.0),
            bottom: rect.bottom,
        };
        p.text(
            text,
            text_rect,
            self.fonts.body,
            text_color,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        let cx = rect.right - self.layout.sc(18.0);
        let cy = (rect.top + rect.bottom) / 2;
        p.chevron_down(
            cx,
            cy,
            if hovered {
                C_ACCENT
            } else if enabled {
                C_MUTED
            } else {
                C_FAINT
            },
        );
    }

    fn paint_field_box(&self, p: &Painter, rect: RECT, focused: bool) {
        let border = if focused { C_ACCENT } else { C_BORDER_STRONG };
        p.round_rect(
            rect,
            self.layout.sc(8.0),
            C_FIELD,
            Some((border, if focused { 2 } else { 1 })),
        );
    }

    fn paint_toggle(&self, p: &Painter, rect: RECT, on: bool, hovered: bool) {
        let radius = rect_h(&rect) / 2;
        let track = if on {
            if hovered { C_ACCENT_HOVER } else { C_ACCENT }
        } else if hovered {
            rgb(180, 193, 211)
        } else {
            C_TRACK
        };
        p.round_rect(rect, radius, track, None);
        let margin = self.layout.sc(3.0);
        let knob_r = radius - margin;
        let cx = if on {
            rect.right - radius
        } else {
            rect.left + radius
        };
        let cy = (rect.top + rect.bottom) / 2;
        p.circle(cx, cy, knob_r, C_SURFACE, Some((rgb(226, 232, 240), 1)));
    }

    fn paint_scrollbar(&self, p: &Painter, list: RECT, scroll: i32, total_h: i32) {
        let list_h = rect_h(&list);
        if total_h <= list_h {
            return;
        }
        let track = RECT {
            left: list.right + self.layout.sc(2.0),
            top: list.top + self.layout.sc(2.0),
            right: list.right + self.layout.sc(6.0),
            bottom: list.bottom - self.layout.sc(2.0),
        };
        let max_scroll = (total_h - list_h) as f32;
        let track_h = rect_h(&track).max(1) as f32;
        let thumb_h = ((list_h as f32 / total_h as f32) * track_h)
            .max(self.layout.sc(26.0) as f32)
            .min(track_h);
        let t = if max_scroll > 0.0 {
            (scroll as f32 / max_scroll).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let thumb_top = track.top as f32 + t * (track_h - thumb_h);
        let thumb = RECT {
            left: track.left,
            top: thumb_top.round() as i32,
            right: track.right,
            bottom: (thumb_top + thumb_h).round() as i32,
        };
        p.round_rect(track, self.layout.sc(2.0), rgb(234, 238, 246), None);
        p.round_rect(thumb, self.layout.sc(2.0), rgb(178, 187, 205), None);
    }

    fn profile_preview_value(&self) -> Option<String> {
        let Some(protocol) = self
            .selected_profile
            .as_deref()
            .and_then(|id| self.draft.profile_by_id(id))
            .map(|profile| profile.protocol)
        else {
            return None;
        };
        let host = self.edit_text(Field::Host);
        let port = self.edit_text(Field::Port);
        match (
            normalize_host(&host, self.draft.language),
            port.trim().parse::<u16>(),
        ) {
            (Ok(host), Ok(port)) if port > 0 => Some(protocol.registry_value(&host, port)),
            _ => None,
        }
    }

    fn paint(&self) {
        let l = &self.layout;
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        let hdc = unsafe { BeginPaint(self.hwnd, &mut ps) };
        if hdc.is_null() {
            return;
        }
        let mem = unsafe { CreateCompatibleDC(hdc) };
        let bitmap = unsafe { CreateCompatibleBitmap(hdc, l.client_w, l.client_h) };
        let old_bitmap = unsafe { SelectObject(mem, bitmap) };
        let p = Painter { hdc: mem, s: l.s };
        let full = RECT {
            left: 0,
            top: 0,
            right: l.client_w,
            bottom: l.client_h,
        };
        p.fill_rect(full, C_BG);

        self.paint_header(&p, l);
        self.paint_tabs(&p, l);
        match self.active_tab {
            Tab::Profiles => self.paint_profiles_page(&p, l),
            Tab::Wifi => self.paint_wifi_page(&p, l),
        }
        self.paint_footer(&p, l);

        unsafe {
            BitBlt(hdc, 0, 0, l.client_w, l.client_h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bitmap);
            DeleteObject(bitmap);
            DeleteDC(mem);
            EndPaint(self.hwnd, &ps);
        }
    }

    fn paint_brand_mark(&self, p: &Painter, r: RECT) {
        let l = &self.layout;
        p.round_rect(r, l.sc(9.0), C_ACCENT, None);
        let top_y = r.top + l.sc(13.0);
        let bottom_y = r.top + l.sc(23.0);
        let left = r.left + l.sc(8.0);
        let right = r.right - l.sc(8.0);
        let w = l.sc(2.2).max(2);
        let head = l.sc(4.5).max(3);
        p.line(left, top_y, right - 1, top_y, C_SURFACE, w);
        p.line(right - head, top_y - head, right - 1, top_y, C_SURFACE, w);
        p.line(right - head, top_y + head, right - 1, top_y, C_SURFACE, w);
        p.line(right, bottom_y, left + 1, bottom_y, C_SURFACE, w);
        p.line(
            left + head,
            bottom_y - head,
            left + 1,
            bottom_y,
            C_SURFACE,
            w,
        );
        p.line(
            left + head,
            bottom_y + head,
            left + 1,
            bottom_y,
            C_SURFACE,
            w,
        );
    }

    fn paint_header(&self, p: &Painter, l: &Layout) {
        let lang = self.draft.language;
        let s = lang.strings();
        let sc = |v: f32| l.sc(v);
        let white = RECT {
            left: 0,
            top: 0,
            right: l.client_w,
            bottom: sc(64.0),
        };
        p.fill_rect(white, C_SURFACE);
        p.fill_rect(
            RECT {
                left: 0,
                top: sc(63.0),
                right: l.client_w,
                bottom: sc(64.0),
            },
            C_BORDER,
        );
        let mark = l.r(24.0, 14.0, 36.0, 36.0);
        self.paint_brand_mark(p, mark);
        p.text(
            "ProxySwitch",
            l.r(72.0, 10.0, 360.0, 28.0),
            self.fonts.brand,
            C_TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        p.text(
            s.header_tagline,
            l.r(73.0, 36.0, 460.0, 18.0),
            self.fonts.caption,
            C_MUTED,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        // Language switch: both names are always shown in their own language.
        p.round_rect(
            l.language_switch,
            sc(17.0),
            C_SURFACE_ALT,
            Some((C_BORDER, 1)),
        );
        for (option, rect, label) in [
            (Language::ZhCn, l.lang_zh, s.lang_zh_label),
            (Language::En, l.lang_en, s.lang_en_label),
        ] {
            let active = lang == option;
            let hovered = !active && self.hover == Some(Action::SetLanguage(option));
            if active {
                p.round_rect(rect, sc(13.0), C_SURFACE, Some((C_BORDER_STRONG, 1)));
            } else if hovered {
                p.round_rect(rect, sc(13.0), C_HOVER, None);
            }
            p.text(
                label,
                rect,
                self.fonts.button_small,
                if active {
                    C_ACCENT
                } else if hovered {
                    C_TEXT_SOFT
                } else {
                    C_MUTED
                },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        // Power pill: reflects and toggles the live runtime state.
        let enabled = self.baseline.proxy_enabled;
        let pill = l.power_pill;
        let hovered = self.hover == Some(Action::PowerToggle);
        let pressed = hovered && self.pressed == Some(Action::PowerToggle);
        let fill = if enabled {
            if pressed {
                rgb(209, 242, 225)
            } else if hovered {
                rgb(218, 247, 233)
            } else {
                C_SUCCESS_SOFT
            }
        } else if pressed {
            C_ACCENT_SOFT_HOVER
        } else if hovered {
            C_HOVER
        } else {
            C_SURFACE
        };
        let border = if enabled {
            if hovered {
                rgb(134, 210, 174)
            } else {
                C_SUCCESS_BORDER
            }
        } else if hovered {
            C_ACCENT_BORDER
        } else {
            C_BORDER_STRONG
        };
        p.round_rect(pill, sc(17.0), fill, Some((border, 1)));
        let cy = (pill.top + pill.bottom) / 2;
        let dot_cx = pill.left + sc(18.0);
        p.circle(
            dot_cx,
            cy,
            sc(4.0).max(3),
            if enabled { C_SUCCESS } else { C_FAINT },
            None,
        );
        let text_left = pill.left + sc(30.0);
        let label_w = p.text_width(s.header_system_proxy, self.fonts.small_semibold);
        p.text(
            s.header_system_proxy,
            RECT {
                left: text_left,
                top: pill.top,
                right: text_left + label_w + sc(4.0),
                bottom: pill.bottom,
            },
            self.fonts.small_semibold,
            C_TEXT_SOFT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        p.text(
            if enabled { s.state_on } else { s.state_off },
            RECT {
                left: text_left + label_w + sc(9.0),
                top: pill.top,
                right: pill.right - sc(10.0),
                bottom: pill.bottom,
            },
            self.fonts.small_semibold,
            if enabled { C_SUCCESS } else { C_MUTED },
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    fn paint_tabs(&self, p: &Painter, l: &Layout) {
        let s = self.draft.language.strings();
        let tabs = [
            (
                Action::TabProfiles,
                l.tab_profiles,
                s.tab_profiles,
                Tab::Profiles,
            ),
            (Action::TabWifi, l.tab_wifi, s.tab_wifi, Tab::Wifi),
        ];
        for (action, rect, label, tab) in tabs {
            let active = self.active_tab == tab;
            let hovered = !active && self.hover == Some(action);
            let fill = if active {
                C_SURFACE
            } else if hovered {
                C_HOVER
            } else {
                C_BG
            };
            let border = if active {
                Some((C_BORDER_STRONG, 1))
            } else {
                None
            };
            p.round_rect(rect, l.sc(17.0), fill, border);
            let text_rect = RECT {
                top: rect.top,
                bottom: rect.bottom - if active { l.sc(2.0) } else { 0 },
                ..rect
            };
            p.text(
                label,
                text_rect,
                self.fonts.button,
                if active { C_TEXT } else { C_MUTED },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            if active {
                let bar_w = l.sc(22.0);
                let cx = (rect.left + rect.right) / 2;
                let bar = RECT {
                    left: cx - bar_w / 2,
                    top: rect.bottom - l.sc(5.0),
                    right: cx + bar_w / 2,
                    bottom: rect.bottom - l.sc(2.0),
                };
                p.round_rect(bar, l.sc(2.0), C_ACCENT, None);
            }
        }
    }

    fn paint_footer(&self, p: &Painter, l: &Layout) {
        let s = self.draft.language.strings();
        let top = l.sc(606.0);
        p.fill_rect(
            RECT {
                left: 0,
                top,
                right: l.client_w,
                bottom: l.client_h,
            },
            C_SURFACE,
        );
        p.fill_rect(
            RECT {
                left: 0,
                top,
                right: l.client_w,
                bottom: top + l.sc(1.0).max(1),
            },
            C_BORDER,
        );

        match &self.notice {
            Some(notice) => self.paint_notice(p, l, notice),
            None => {
                let wifi = self.current_wifi.as_deref();
                let wifi_text = wifi.unwrap_or(s.wifi_none);
                let summary = match self.baseline.resolve(wifi) {
                    Some(resolved) => fill(
                        s.footer_summary,
                        &[
                            ("wifi", wifi_text),
                            ("profile", &resolved.profile.name),
                            (
                                "source",
                                if resolved.is_wifi_rule() {
                                    s.source_wifi_rule
                                } else {
                                    s.source_default
                                },
                            ),
                        ],
                    ),
                    None => s.footer_summary_no_profiles.to_string(),
                };
                self.paint_notice(p, l, &Notice::info(summary));
            }
        }

        let dirty = self.is_dirty();
        self.paint_button(
            p,
            l.cancel,
            s.button_cancel,
            ButtonStyle::Secondary,
            Action::Cancel,
            true,
            self.fonts.button,
            l.sc(8.0),
        );
        self.paint_button(
            p,
            l.save,
            s.button_save_apply,
            ButtonStyle::Primary,
            Action::Save,
            dirty,
            self.fonts.button,
            l.sc(8.0),
        );
    }

    fn paint_notice(&self, p: &Painter, l: &Layout, notice: &Notice) {
        let r = l.notice_rect;
        let (icon_bg, icon_fg, text_color) = match notice.kind {
            NoticeKind::Info => (C_ACCENT_SOFT, C_ACCENT, C_MUTED),
            NoticeKind::Success => (C_SUCCESS_SOFT, C_SUCCESS, rgb(6, 116, 81)),
            NoticeKind::Warning => (C_WARN_SOFT, C_WARN, C_WARN),
            NoticeKind::Error => (C_DANGER_SOFT, C_DANGER, C_DANGER),
        };
        let icon_r = l.sc(9.0).max(7);
        let cx = r.left + icon_r;
        let cy = r.top + l.sc(12.0);
        p.circle(cx, cy, icon_r, icon_bg, None);
        match notice.kind {
            NoticeKind::Success => {
                let w = l.sc(1.6).max(1);
                p.line(
                    cx - l.sc(4.0),
                    cy,
                    cx - l.sc(1.0),
                    cy + l.sc(3.0),
                    icon_fg,
                    w,
                );
                p.line(
                    cx - l.sc(1.0),
                    cy + l.sc(3.0),
                    cx + l.sc(4.5),
                    cy - l.sc(3.0),
                    icon_fg,
                    w,
                );
            }
            NoticeKind::Info => {
                p.circle(cx, cy - l.sc(3.0), l.sc(1.0).max(1), icon_fg, None);
                p.line(
                    cx,
                    cy - l.sc(0.5),
                    cx,
                    cy + l.sc(4.0),
                    icon_fg,
                    l.sc(1.7).max(1),
                );
            }
            NoticeKind::Warning | NoticeKind::Error => {
                p.line(
                    cx,
                    cy - l.sc(4.0),
                    cx,
                    cy + l.sc(1.0),
                    icon_fg,
                    l.sc(1.7).max(1),
                );
                p.circle(cx, cy + l.sc(4.0), l.sc(1.0).max(1), icon_fg, None);
            }
        }
        let text_rect = RECT {
            left: r.left + l.sc(28.0),
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        };
        p.text(
            &notice.text,
            text_rect,
            self.fonts.small,
            text_color,
            DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
        );
    }

    fn paint_profiles_page(&self, p: &Painter, l: &Layout) {
        self.paint_profile_list_card(p, l);
        self.paint_profile_editor_card(p, l);
    }

    fn paint_profile_list_card(&self, p: &Painter, l: &Layout) {
        let lang = self.draft.language;
        let s = lang.strings();
        let card = l.left_card;
        p.round_rect(card, l.sc(12.0), C_SURFACE, Some((C_BORDER, 1)));
        p.text(
            s.profiles_heading,
            l.r(44.0, 134.0, 160.0, 24.0),
            self.fonts.heading,
            C_TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let count = fill(
            s.count_profiles,
            &[("count", &self.draft.profiles.len().to_string())],
        );
        p.text(
            &count,
            l.r(220.0, 136.0, 80.0, 22.0),
            self.fonts.small,
            C_MUTED,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        let list = l.profile_list;
        let step = l.profile_item_h + l.profile_item_gap;
        let total_h = if self.draft.profiles.is_empty() {
            0
        } else {
            self.draft.profiles.len() as i32 * step - l.profile_item_gap
        };
        let max_scroll = (total_h - rect_h(&list)).max(0);
        let scroll = self.profile_scroll.clamp(0, max_scroll);
        if self.draft.profiles.is_empty() {
            let cx = (list.left + list.right) / 2;
            p.circle(cx, list.top + l.sc(112.0), l.sc(25.0), C_ACCENT_SOFT, None);
            p.line(
                cx - l.sc(8.0),
                list.top + l.sc(112.0),
                cx + l.sc(8.0),
                list.top + l.sc(112.0),
                C_ACCENT,
                l.sc(2.0).max(2),
            );
            p.line(
                cx,
                list.top + l.sc(112.0) - l.sc(8.0),
                cx,
                list.top + l.sc(112.0) + l.sc(8.0),
                C_ACCENT,
                l.sc(2.0).max(2),
            );
            p.text(
                s.empty_profiles_title,
                l.r(44.0, 296.0, 248.0, 24.0),
                self.fonts.body_semibold,
                C_TEXT_SOFT,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            p.text(
                s.empty_profiles_desc,
                l.r(44.0, 322.0, 248.0, 20.0),
                self.fonts.small,
                C_MUTED,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        } else {
            p.clipped(list, || {
                for (index, profile) in self.draft.profiles.iter().enumerate() {
                    let top = list.top - scroll + index as i32 * step;
                    let item = RECT {
                        left: list.left,
                        top,
                        right: list.left + l.profile_item_w,
                        bottom: top + l.profile_item_h,
                    };
                    if item.bottom <= list.top || item.top >= list.bottom {
                        continue;
                    }
                    let selected = self.selected_profile.as_deref() == Some(profile.id.as_str());
                    let hovered = self.hover == Some(Action::SelectProfile(index));
                    let (fill, border) = if selected {
                        (C_ACCENT_SOFT, Some((C_ACCENT_BORDER, 1)))
                    } else if hovered {
                        (C_SURFACE, Some((C_BORDER_STRONG, 1)))
                    } else {
                        (C_SURFACE_ALT, Some((C_BORDER, 1)))
                    };
                    p.round_rect(item, l.sc(9.0), fill, border);
                    if selected {
                        p.round_rect(
                            RECT {
                                left: item.left + l.sc(7.0),
                                top: item.top + l.sc(15.0),
                                right: item.left + l.sc(10.0),
                                bottom: item.bottom - l.sc(15.0),
                            },
                            l.sc(2.0),
                            C_ACCENT,
                            None,
                        );
                    }
                    let text_left = item.left + l.sc(18.0);
                    let badge = protocol_short(profile.protocol, lang);
                    let badge_w = p.text_width(badge, self.fonts.tiny_semibold) + l.sc(14.0);
                    let badge_h = l.sc(18.0);
                    let badge_r = RECT {
                        left: item.right - l.sc(9.0) - badge_w,
                        top: item.top + l.sc(9.0),
                        right: item.right - l.sc(9.0),
                        bottom: item.top + l.sc(9.0) + badge_h,
                    };
                    p.round_rect(
                        badge_r,
                        l.sc(6.0),
                        if selected { C_SURFACE } else { C_ACCENT_SOFT },
                        None,
                    );
                    p.text(
                        badge,
                        badge_r,
                        self.fonts.tiny_semibold,
                        C_ACCENT,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    p.text(
                        &profile.name,
                        RECT {
                            left: text_left,
                            top: item.top + l.sc(8.0),
                            right: badge_r.left - l.sc(5.0),
                            bottom: item.top + l.sc(29.0),
                        },
                        self.fonts.body_semibold,
                        C_TEXT,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                    );
                    let is_default =
                        self.draft.fallback_profile_id.as_deref() == Some(profile.id.as_str());
                    let address = profile.endpoint();
                    let default_w =
                        p.text_width(s.default_badge, self.fonts.tiny_semibold) + l.sc(12.0);
                    let default_r = RECT {
                        left: item.right - l.sc(9.0) - default_w,
                        top: item.top + l.sc(35.0),
                        right: item.right - l.sc(9.0),
                        bottom: item.top + l.sc(53.0),
                    };
                    let address_right = if is_default {
                        default_r.left - l.sc(4.0)
                    } else {
                        item.right - l.sc(9.0)
                    };
                    p.text(
                        &address,
                        RECT {
                            left: text_left,
                            top: item.top + l.sc(34.0),
                            right: address_right,
                            bottom: item.bottom - l.sc(8.0),
                        },
                        self.fonts.small,
                        C_MUTED,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                    );
                    if is_default {
                        p.round_rect(
                            RECT {
                                top: item.top + l.sc(36.0),
                                bottom: item.top + l.sc(52.0),
                                ..default_r
                            },
                            l.sc(5.0),
                            if selected { C_SURFACE } else { C_ACCENT_SOFT },
                            None,
                        );
                        p.text(
                            s.default_badge,
                            default_r,
                            self.fonts.tiny_semibold,
                            C_ACCENT,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                }
            });
            self.paint_scrollbar(p, list, scroll, total_h);
        }

        self.paint_button(
            p,
            l.new_profile,
            s.button_new_profile,
            ButtonStyle::Soft,
            Action::NewProfile,
            true,
            self.fonts.button,
            l.sc(8.0),
        );
    }

    fn paint_profile_editor_card(&self, p: &Painter, l: &Layout) {
        let lang = self.draft.language;
        let s = lang.strings();
        let card = l.right_card;
        p.round_rect(card, l.sc(12.0), C_SURFACE, Some((C_BORDER, 1)));
        let Some(index) = self.selected_index() else {
            // Empty state: no profile selected/created yet.
            let cx = (card.left + card.right) / 2;
            let cy = card.top + l.sc(146.0);
            p.circle(cx, cy, l.sc(32.0), C_ACCENT_SOFT, None);
            p.line(
                cx - l.sc(11.0),
                cy,
                cx + l.sc(11.0),
                cy,
                C_ACCENT,
                l.sc(2.2).max(2),
            );
            p.line(
                cx,
                cy - l.sc(11.0),
                cx,
                cy + l.sc(11.0),
                C_ACCENT,
                l.sc(2.2).max(2),
            );
            p.text(
                s.empty_editor_title,
                l.r(340.0, 278.0, 600.0, 28.0),
                self.fonts.heading,
                C_TEXT,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            p.text(
                s.empty_editor_desc,
                l.r(340.0, 308.0, 600.0, 22.0),
                self.fonts.small,
                C_MUTED,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            self.paint_button(
                p,
                l.empty_new_profile,
                s.button_new_profile,
                ButtonStyle::Primary,
                Action::NewProfile,
                true,
                self.fonts.button,
                l.sc(8.0),
            );
            return;
        };
        let profile = self.draft.profiles[index].clone();
        let is_default = self.draft.fallback_profile_id.as_deref() == Some(profile.id.as_str());
        p.text(
            s.editor_heading,
            l.r(348.0, 132.0, 200.0, 24.0),
            self.fonts.heading,
            C_TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        if is_default {
            p.round_rect(
                l.set_default,
                l.sc(7.0),
                C_ACCENT_SOFT,
                Some((C_ACCENT_BORDER, 1)),
            );
            p.text(
                s.button_is_default,
                l.set_default,
                self.fonts.button_small,
                C_ACCENT,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        } else {
            self.paint_text_action(
                p,
                l.set_default,
                s.button_set_default,
                Action::SetDefault,
                true,
                C_ACCENT,
            );
        }
        self.paint_text_action(
            p,
            l.duplicate,
            s.button_duplicate,
            Action::DuplicateProfile,
            true,
            C_TEXT_SOFT,
        );
        self.paint_text_action(
            p,
            l.delete,
            s.button_delete,
            Action::DeleteProfile,
            true,
            C_DANGER,
        );
        p.fill_rect(
            RECT {
                left: l.sc(348.0),
                top: l.sc(166.0),
                right: l.sc(932.0),
                bottom: l.sc(166.0) + 1,
            },
            C_BORDER,
        );

        let label_color = C_TEXT_SOFT;
        for (text, x, y, w) in [
            (s.field_name, 348.0, 176.0, 250.0),
            (s.field_protocol, 682.0, 176.0, 250.0),
            (s.field_host, 348.0, 250.0, 300.0),
            (s.field_port, 764.0, 250.0, 168.0),
            (s.field_bypass, 348.0, 324.0, 584.0),
        ] {
            p.text(
                text,
                l.r(x, y, w, 18.0),
                self.fonts.small_semibold,
                label_color,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        for (rect, field) in [
            (l.field_name, Field::Name),
            (l.field_host, Field::Host),
            (l.field_port, Field::Port),
            (l.field_bypass, Field::Bypass),
        ] {
            self.paint_field_box(p, rect, self.focus_field == Some(field));
        }
        self.paint_dropdown(
            p,
            l.protocol_dropdown,
            protocol_label(profile.protocol, lang),
            Action::ProtocolDropdown,
            true,
        );
        p.text(
            s.field_bypass_hint,
            l.r(348.0, 389.0, 584.0, 18.0),
            self.fonts.tiny,
            C_MUTED,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        p.text(
            protocol_description(profile.protocol, lang),
            l.desc_rect,
            self.fonts.small,
            C_MUTED,
            DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
        );
        p.round_rect(
            l.preview_rect,
            l.sc(8.0),
            C_SURFACE_ALT,
            Some((C_BORDER, 1)),
        );
        let preview_value = self.profile_preview_value();
        p.text(
            s.preview_label,
            RECT {
                left: l.preview_rect.left + l.sc(14.0),
                top: l.preview_rect.top + l.sc(8.0),
                right: l.preview_rect.right - l.sc(14.0),
                bottom: l.preview_rect.top + l.sc(25.0),
            },
            self.fonts.tiny,
            C_MUTED,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let (preview_text, preview_color) = match &preview_value {
            Some(value) => (value.as_str(), C_TEXT_SOFT),
            None => (s.preview_placeholder, C_FAINT),
        };
        p.text(
            preview_text,
            RECT {
                left: l.preview_rect.left + l.sc(14.0),
                top: l.preview_rect.top + l.sc(27.0),
                right: l.preview_rect.right - l.sc(14.0),
                bottom: l.preview_rect.bottom - l.sc(7.0),
            },
            self.fonts.mono,
            preview_color,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        p.text(
            s.editor_note,
            l.bottom_note_rect,
            self.fonts.small,
            C_MUTED,
            DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
        );
    }

    fn paint_wifi_page(&self, p: &Painter, l: &Layout) {
        let lang = self.draft.language;
        let s = lang.strings();
        // ---- Auto switch + fallback card ----
        p.round_rect(l.wifi_top_card, l.sc(12.0), C_SURFACE, Some((C_BORDER, 1)));
        p.text(
            s.auto_switch_title,
            l.r(48.0, 135.0, 500.0, 26.0),
            self.fonts.heading,
            C_TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        p.text(
            s.auto_switch_desc,
            l.r(48.0, 162.0, 760.0, 20.0),
            self.fonts.small,
            C_MUTED,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        let auto_hover =
            !self.draft.profiles.is_empty() && self.hover == Some(Action::ToggleAutoSwitch);
        p.text(
            if self.draft.auto_switch {
                s.state_on
            } else {
                s.state_off
            },
            RECT {
                left: l.auto_toggle.left - l.sc(72.0),
                top: l.auto_toggle.top,
                right: l.auto_toggle.left - l.sc(10.0),
                bottom: l.auto_toggle.bottom,
            },
            self.fonts.small_semibold,
            if self.draft.auto_switch {
                C_ACCENT
            } else {
                C_MUTED
            },
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        self.paint_toggle(p, l.auto_toggle, self.draft.auto_switch, auto_hover);
        p.text(
            s.fallback_label,
            l.r(48.0, 201.0, 152.0, 24.0),
            self.fonts.small_semibold,
            C_TEXT_SOFT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let fallback_label = self
            .draft
            .fallback_profile()
            .map(|profile| profile_option(profile, lang))
            .unwrap_or_else(|| s.option_no_profiles.to_string());
        self.paint_dropdown(
            p,
            l.default_dropdown,
            &fallback_label,
            Action::DefaultDropdown,
            !self.draft.profiles.is_empty(),
        );
        let wifi_text = match &self.current_wifi {
            Some(ssid) => fill(s.current_wifi_label, &[("ssid", ssid)]),
            None => s.no_wifi_short.to_string(),
        };
        p.text(
            &wifi_text,
            l.r(580.0, 200.0, 352.0, 26.0),
            self.fonts.small_semibold,
            if self.current_wifi.is_some() {
                C_TEXT_SOFT
            } else {
                C_MUTED
            },
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );

        // ---- Wi-Fi rules card ----
        p.round_rect(
            l.wifi_rules_card,
            l.sc(12.0),
            C_SURFACE,
            Some((C_BORDER, 1)),
        );
        p.text(
            s.rules_title,
            l.r(48.0, 278.0, 260.0, 25.0),
            self.fonts.heading,
            C_TEXT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let title_w = p.text_width(s.rules_title, self.fonts.heading);
        let count_text = fill(
            s.count_rules,
            &[("count", &self.draft.wifi_rules.len().to_string())],
        );
        let count_w = p.text_width(&count_text, self.fonts.tiny_semibold) + l.sc(14.0);
        let count_rect = RECT {
            left: l.sc(48.0) + title_w + l.sc(10.0),
            top: l.sc(282.0),
            right: l.sc(48.0) + title_w + l.sc(10.0) + count_w,
            bottom: l.sc(299.0),
        };
        p.round_rect(count_rect, l.sc(8.0), C_ACCENT_SOFT, None);
        p.text(
            &count_text,
            count_rect,
            self.fonts.tiny_semibold,
            C_ACCENT,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        p.text(
            s.rules_desc,
            l.r(48.0, 304.0, 820.0, 18.0),
            self.fonts.tiny,
            C_MUTED,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        p.text(
            s.ssid_label,
            l.r(48.0, 326.0, 300.0, 16.0),
            self.fonts.tiny_semibold,
            C_TEXT_SOFT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        self.paint_field_box(p, l.field_ssid, self.focus_field == Some(Field::Ssid));
        self.paint_button(
            p,
            l.wifi_now,
            s.button_use_current_wifi,
            ButtonStyle::Secondary,
            Action::UseCurrentWifi,
            true,
            self.fonts.button_small,
            l.sc(8.0),
        );
        p.text(
            s.rules_profile_column,
            l.r(528.0, 326.0, 220.0, 16.0),
            self.fonts.tiny_semibold,
            C_TEXT_SOFT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let rule_profile_label = self
            .rule_profile_selection
            .as_deref()
            .and_then(|id| self.draft.profile_by_id(id))
            .map(|profile| profile_option(profile, lang))
            .unwrap_or_else(|| s.option_no_profiles.to_string());
        self.paint_dropdown(
            p,
            l.rule_profile_dropdown,
            &rule_profile_label,
            Action::RuleProfileDropdown,
            !self.draft.profiles.is_empty(),
        );
        self.paint_button(
            p,
            l.add_rule,
            s.button_add_rule,
            ButtonStyle::Primary,
            Action::AddRule,
            !self.draft.profiles.is_empty(),
            self.fonts.button_small,
            l.sc(8.0),
        );

        // Rules header.
        p.text(
            s.ssid_label,
            l.r(62.0, 393.0, 320.0, 22.0),
            self.fonts.tiny_semibold,
            C_MUTED,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        p.text(
            s.rules_profile_column,
            l.r(452.0, 393.0, 260.0, 22.0),
            self.fonts.tiny_semibold,
            C_MUTED,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        p.text(
            s.rules_actions_column,
            l.r(832.0, 393.0, 68.0, 22.0),
            self.fonts.tiny_semibold,
            C_MUTED,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        p.fill_rect(
            RECT {
                left: l.rule_list.left,
                top: l.sc(417.0),
                right: l.rule_list.right,
                bottom: l.sc(417.0) + 1,
            },
            C_BORDER,
        );
        let list = l.rule_list;
        let step = l.rule_item_h + l.rule_item_gap;
        let total_h = if self.draft.wifi_rules.is_empty() {
            0
        } else {
            self.draft.wifi_rules.len() as i32 * step - l.rule_item_gap
        };
        let max_scroll = (total_h - rect_h(&list)).max(0);
        let scroll = self.rule_scroll.clamp(0, max_scroll);
        if self.draft.wifi_rules.is_empty() {
            let cx = (list.left + list.right) / 2;
            let cy = list.top + l.sc(54.0);
            p.circle(cx, cy, l.sc(24.0), C_ACCENT_SOFT, None);
            p.line(
                cx - l.sc(8.0),
                cy,
                cx + l.sc(8.0),
                cy,
                C_ACCENT,
                l.sc(2.0).max(2),
            );
            p.line(
                cx,
                cy - l.sc(8.0),
                cx,
                cy + l.sc(8.0),
                C_ACCENT,
                l.sc(2.0).max(2),
            );
            p.text(
                s.empty_rules_title,
                l.r(48.0, 490.0, 884.0, 24.0),
                self.fonts.body_semibold,
                C_TEXT_SOFT,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            p.text(
                s.empty_rules_desc,
                l.r(48.0, 516.0, 884.0, 22.0),
                self.fonts.small,
                C_MUTED,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        } else {
            p.clipped(list, || {
                for (index, rule) in self.draft.wifi_rules.iter().enumerate() {
                    let top = list.top - scroll + index as i32 * step;
                    let row = RECT {
                        left: list.left,
                        top,
                        right: list.left + l.rule_item_w,
                        bottom: top + l.rule_item_h,
                    };
                    if row.bottom <= list.top || row.top >= list.bottom {
                        continue;
                    }
                    p.round_rect(row, l.sc(8.0), C_SURFACE_ALT, Some((C_BORDER, 1)));
                    p.text(
                        &rule.ssid,
                        RECT {
                            left: row.left + l.sc(14.0),
                            top: row.top,
                            right: row.left + l.sc(398.0),
                            bottom: row.bottom,
                        },
                        self.fonts.body,
                        C_TEXT,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                    );
                    let profile_label = match self.draft.profile_by_id(&rule.profile_id) {
                        Some(profile) => profile_option(profile, lang),
                        None => s.rule_missing_profile.to_string(),
                    };
                    p.text(
                        &profile_label,
                        RECT {
                            left: row.left + l.sc(404.0),
                            top: row.top,
                            right: row.left + l.sc(718.0),
                            bottom: row.bottom,
                        },
                        self.fonts.small_semibold,
                        C_ACCENT_HOVER,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                    );
                    let remove = RECT {
                        left: row.left + l.sc(784.0),
                        top: row.top + l.sc(5.0),
                        right: row.left + l.sc(852.0),
                        bottom: row.bottom - l.sc(5.0),
                    };
                    let hovered = self.hover == Some(Action::RemoveRule(index));
                    if hovered {
                        let fill = if self.pressed == Some(Action::RemoveRule(index)) {
                            rgb(254, 226, 226)
                        } else {
                            C_DANGER_SOFT
                        };
                        p.round_rect(remove, l.sc(6.0), fill, None);
                    }
                    p.text(
                        s.button_remove_rule,
                        remove,
                        self.fonts.button_small,
                        if hovered { C_DANGER } else { C_MUTED },
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                }
            });
            self.paint_scrollbar(p, list, scroll, total_h);
        }
    }
}

impl SettingsUi {
    pub(crate) fn reset_from_config(
        &mut self,
        config: &AppConfig,
        wifi: Option<String>,
        warning: Option<String>,
    ) {
        let language_changed = self.draft.language != config.language;
        self.draft = config.clone();
        self.baseline = config.clone();
        self.selected_profile = initial_selected(config);
        self.active_tab = Tab::Profiles;
        self.profile_scroll = 0;
        self.rule_scroll = 0;
        self.rule_profile_selection = config
            .fallback_profile_id
            .clone()
            .or_else(|| config.profiles.first().map(|p| p.id.clone()));
        self.current_wifi = wifi;
        self.ui_dirty = false;
        self.loading = true;
        self.notice = warning.map(Notice::warning);
        self.focus_field = None;
        self.hover = None;
        self.pressed = None;
        if language_changed {
            self.on_language_changed();
        }
        self.load_editor_controls();
        self.update_edit_visibility();
        self.invalidate();
    }

    /// Sync fields that can change from the tray (master power state) without
    /// disturbing unsaved edits in the page.
    pub(crate) fn sync_runtime_fields(&mut self, config: &AppConfig) {
        self.baseline.proxy_enabled = config.proxy_enabled;
        self.baseline.active_profile_id = config.active_profile_id.clone();
        self.draft.proxy_enabled = config.proxy_enabled;
        self.draft.active_profile_id = config.active_profile_id.clone();
        self.invalidate();
    }

    pub(crate) fn set_current_wifi_from_app(&mut self, wifi: Option<String>) {
        if self.current_wifi != wifi {
            self.current_wifi = wifi;
            self.invalidate();
        }
    }

    pub(crate) fn is_dirty_public(&self) -> bool {
        self.is_dirty()
    }

    fn hit_test(&self, x: i32, y: i32) -> Option<Action> {
        let l = &self.layout;
        if rect_contains(&l.power_pill, x, y) {
            return Some(Action::PowerToggle);
        }
        if rect_contains(&l.lang_zh, x, y) && self.draft.language != Language::ZhCn {
            return Some(Action::SetLanguage(Language::ZhCn));
        }
        if rect_contains(&l.lang_en, x, y) && self.draft.language != Language::En {
            return Some(Action::SetLanguage(Language::En));
        }
        if rect_contains(&l.tab_profiles, x, y) {
            return Some(Action::TabProfiles);
        }
        if rect_contains(&l.tab_wifi, x, y) {
            return Some(Action::TabWifi);
        }
        if rect_contains(&l.cancel, x, y) {
            return Some(Action::Cancel);
        }
        if rect_contains(&l.save, x, y) {
            return if self.is_dirty() {
                Some(Action::Save)
            } else {
                None
            };
        }

        match self.active_tab {
            Tab::Profiles => {
                if rect_contains(&l.new_profile, x, y) {
                    return Some(Action::NewProfile);
                }
                if self.draft.profiles.is_empty() && rect_contains(&l.empty_new_profile, x, y) {
                    return Some(Action::NewProfile);
                }
                if self.selected_index().is_some() {
                    let is_default = self
                        .selected_profile
                        .as_deref()
                        .is_some_and(|id| self.draft.fallback_profile_id.as_deref() == Some(id));
                    if !is_default && rect_contains(&l.set_default, x, y) {
                        return Some(Action::SetDefault);
                    }
                    if rect_contains(&l.duplicate, x, y) {
                        return Some(Action::DuplicateProfile);
                    }
                    if rect_contains(&l.delete, x, y) {
                        return Some(Action::DeleteProfile);
                    }
                    if rect_contains(&l.protocol_dropdown, x, y) {
                        return Some(Action::ProtocolDropdown);
                    }
                }
                let list = l.profile_list;
                let in_list_x = x >= list.left && x < list.left + l.profile_item_w;
                if in_list_x && y >= list.top && y < list.bottom && !self.draft.profiles.is_empty()
                {
                    let step = l.profile_item_h + l.profile_item_gap;
                    let total_h = self.draft.profiles.len() as i32 * step - l.profile_item_gap;
                    let max_scroll = (total_h - rect_h(&list)).max(0);
                    let scroll = self.profile_scroll.clamp(0, max_scroll);
                    let rel = y - list.top + scroll;
                    if rel >= 0 {
                        let index = (rel / step) as usize;
                        let within = rel % step < l.profile_item_h;
                        if within && index < self.draft.profiles.len() {
                            return Some(Action::SelectProfile(index));
                        }
                    }
                }
            }
            Tab::Wifi => {
                let toggle_hit = RECT {
                    left: l.auto_toggle.left - l.sc(72.0),
                    top: l.auto_toggle.top - l.sc(4.0),
                    right: l.auto_toggle.right + l.sc(4.0),
                    bottom: l.auto_toggle.bottom + l.sc(4.0),
                };
                if !self.draft.profiles.is_empty() && rect_contains(&toggle_hit, x, y) {
                    return Some(Action::ToggleAutoSwitch);
                }
                if !self.draft.profiles.is_empty() && rect_contains(&l.default_dropdown, x, y) {
                    return Some(Action::DefaultDropdown);
                }
                if rect_contains(&l.wifi_now, x, y) {
                    return Some(Action::UseCurrentWifi);
                }
                if !self.draft.profiles.is_empty() && rect_contains(&l.rule_profile_dropdown, x, y)
                {
                    return Some(Action::RuleProfileDropdown);
                }
                if !self.draft.profiles.is_empty() && rect_contains(&l.add_rule, x, y) {
                    return Some(Action::AddRule);
                }
                let list = l.rule_list;
                if x >= list.left
                    && x < list.left + l.rule_item_w
                    && y >= list.top
                    && y < list.bottom
                {
                    let step = l.rule_item_h + l.rule_item_gap;
                    let total_h = if self.draft.wifi_rules.is_empty() {
                        0
                    } else {
                        self.draft.wifi_rules.len() as i32 * step - l.rule_item_gap
                    };
                    let max_scroll = (total_h - rect_h(&list)).max(0);
                    let scroll = self.rule_scroll.clamp(0, max_scroll);
                    let rel = y - list.top + scroll;
                    if rel >= 0 {
                        let index = (rel / step) as usize;
                        let within_row = rel % step < l.rule_item_h;
                        if within_row && index < self.draft.wifi_rules.len() {
                            let row_top = list.top - scroll + index as i32 * step;
                            let remove = RECT {
                                left: list.left + l.sc(784.0),
                                top: row_top + l.sc(5.0),
                                right: list.left + l.sc(852.0),
                                bottom: row_top + l.rule_item_h - l.sc(5.0),
                            };
                            if rect_contains(&remove, x, y) {
                                return Some(Action::RemoveRule(index));
                            }
                        }
                    }
                }
            }
        }
        None
    }

    fn mouse_xy(lparam: LPARAM) -> (i32, i32) {
        let x = (lparam & 0xFFFF) as u16 as i16 as i32;
        let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
        (x, y)
    }

    fn ensure_mouse_tracking(&mut self) {
        if self.mouse_tracking {
            return;
        }
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        let ok = unsafe { TrackMouseEvent(&mut track) };
        if ok != 0 {
            self.mouse_tracking = true;
        }
    }

    fn on_mouse_move(&mut self, lparam: LPARAM) {
        let (x, y) = Self::mouse_xy(lparam);
        self.ensure_mouse_tracking();
        let hover = self.hit_test(x, y);
        if hover != self.hover {
            self.hover = hover;
            self.invalidate();
        }
    }

    fn on_lbutton_down(&mut self, lparam: LPARAM) {
        let (x, y) = Self::mouse_xy(lparam);
        let hit = self.hit_test(x, y);
        // Clicking custom-painted UI moves keyboard focus to the page itself.
        // Update the visual focus state explicitly because the resulting
        // EN_KILLFOCUS notification cannot re-enter our RefCell during this call.
        self.focus_field = None;
        unsafe {
            SetFocus(self.hwnd);
        }
        self.pressed = hit;
        self.hover = hit;
        if hit.is_some() {
            unsafe {
                SetCapture(self.hwnd);
            }
        }
        self.invalidate();
    }

    fn on_lbutton_up(&mut self, app: &mut App, lparam: LPARAM) {
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        unsafe {
            ReleaseCapture();
        }
        let (x, y) = Self::mouse_xy(lparam);
        let hit = self.hit_test(x, y);
        self.hover = hit;
        if hit == Some(pressed) {
            self.perform_action(app, pressed);
        }
        self.invalidate();
    }

    fn scroll_list(&mut self, notches: i32, x: i32, y: i32) {
        let l = &self.layout;
        let step = l.rule_item_h + l.rule_item_gap;
        match self.active_tab {
            Tab::Profiles => {
                let list = l.profile_list;
                if x >= list.left && x < list.right && y >= list.top && y < list.bottom {
                    let total_h = if self.draft.profiles.is_empty() {
                        0
                    } else {
                        self.draft.profiles.len() as i32 * (l.profile_item_h + l.profile_item_gap)
                            - l.profile_item_gap
                    };
                    let max_scroll = (total_h - rect_h(&list)).max(0);
                    self.profile_scroll =
                        (self.profile_scroll - notches * step).clamp(0, max_scroll);
                    self.invalidate();
                }
            }
            Tab::Wifi => {
                let list = l.rule_list;
                if x >= list.left && x < list.right && y >= list.top && y < list.bottom {
                    let total_h = if self.draft.wifi_rules.is_empty() {
                        0
                    } else {
                        self.draft.wifi_rules.len() as i32 * step - l.rule_item_gap
                    };
                    let max_scroll = (total_h - rect_h(&list)).max(0);
                    self.rule_scroll = (self.rule_scroll - notches * step).clamp(0, max_scroll);
                    self.invalidate();
                }
            }
        }
    }

    fn on_command(&mut self, wparam: WPARAM, lparam: LPARAM) {
        let id = (wparam & 0xFFFF) as usize;
        let code = ((wparam >> 16) & 0xFFFF) as u32;
        if lparam == 0 {
            return;
        }
        let field = match id {
            ID_NAME => Field::Name,
            ID_HOST => Field::Host,
            ID_PORT => Field::Port,
            ID_BYPASS => Field::Bypass,
            ID_SSID => Field::Ssid,
            _ => return,
        };
        match code {
            EN_SETFOCUS => {
                if self.focus_field != Some(field) {
                    self.focus_field = Some(field);
                    self.invalidate();
                }
            }
            EN_KILLFOCUS => {
                if self.focus_field == Some(field) {
                    self.focus_field = None;
                    self.invalidate();
                }
            }
            EN_CHANGE => {
                if self.loading {
                    return;
                }
                if self.active_tab == Tab::Profiles
                    && matches!(
                        field,
                        Field::Name | Field::Host | Field::Port | Field::Bypass
                    )
                    && self.selected_index().is_some()
                {
                    self.commit_editor_lenient();
                    self.ui_dirty = true;
                    self.notice = None;
                    self.invalidate();
                } else if field == Field::Ssid
                    && self
                        .notice
                        .as_ref()
                        .is_some_and(|n| matches!(n.kind, NoticeKind::Error | NoticeKind::Warning))
                {
                    // An input-related warning is no longer relevant once the
                    // user starts correcting the SSID.
                    self.notice = None;
                    self.invalidate();
                }
            }
            _ => {}
        }
    }

    fn choose_from_menu(
        &self,
        anchor: RECT,
        labels: &[String],
        selected: Option<usize>,
    ) -> Option<usize> {
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return None;
        }
        for (index, label) in labels.iter().enumerate() {
            let wide = to_wide(label);
            let flags = MF_STRING
                | if selected == Some(index) {
                    MF_CHECKED
                } else {
                    0
                };
            unsafe {
                AppendMenuW(menu, flags, index + 1, wide.as_ptr());
            }
        }
        unsafe {
            SetForegroundWindow(self.hwnd);
        }
        let point = POINT {
            x: anchor.left,
            y: anchor.bottom + self.layout.sc(3.0),
        };
        let command = unsafe {
            TrackPopupMenuEx(
                menu,
                TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
                point.x,
                point.y,
                self.hwnd,
                ptr::null(),
            )
        };
        unsafe {
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }
        if command > 0 {
            let index = (command as usize).checked_sub(1)?;
            if index < labels.len() {
                Some(index)
            } else {
                None
            }
        } else {
            None
        }
    }

    fn perform_action(&mut self, app: &mut App, action: Action) {
        self.hover = None;
        self.pressed = None;
        let lang = self.draft.language;
        let s = lang.strings();
        match action {
            Action::PowerToggle => self.action_power_toggle(app),
            Action::SetLanguage(language) => self.action_set_language(app, language),
            Action::TabProfiles => {
                if self.active_tab != Tab::Profiles {
                    self.commit_editor_lenient();
                    self.active_tab = Tab::Profiles;
                    self.update_edit_visibility();
                    self.focus_field = None;
                    if self.selected_index().is_some() {
                        self.focus_field = Some(Field::Name);
                        unsafe {
                            SetFocus(self.edits.name);
                        }
                    }
                }
            }
            Action::TabWifi => {
                if self.active_tab != Tab::Wifi {
                    self.commit_editor_lenient();
                    self.active_tab = Tab::Wifi;
                    self.update_edit_visibility();
                    self.focus_field = Some(Field::Ssid);
                    unsafe {
                        SetFocus(self.edits.ssid);
                    }
                }
            }
            Action::NewProfile => self.action_new_profile(),
            Action::SelectProfile(index) => {
                if index < self.draft.profiles.len()
                    && self.selected_profile.as_deref()
                        != Some(self.draft.profiles[index].id.as_str())
                {
                    self.commit_editor_lenient();
                    self.selected_profile = Some(self.draft.profiles[index].id.clone());
                    self.notice = None;
                    self.load_editor_controls();
                    self.update_edit_visibility();
                    self.invalidate();
                }
            }
            Action::SetDefault => {
                if let Some(id) = self.selected_profile.clone() {
                    if self.draft.fallback_profile_id.as_deref() != Some(id.as_str()) {
                        self.draft.fallback_profile_id = Some(id);
                        self.ui_dirty = true;
                        self.notice = Some(Notice::info(s.notice_default_set));
                    }
                }
            }
            Action::DuplicateProfile => self.action_duplicate_profile(),
            Action::DeleteProfile => self.action_delete_profile(),
            Action::ProtocolDropdown => {
                let Some(index) = self.selected_index() else {
                    return;
                };
                let labels: Vec<String> = ProxyProtocol::ALL
                    .iter()
                    .map(|protocol| protocol_label(*protocol, lang).to_string())
                    .collect();
                let current = self.draft.profiles[index].protocol;
                let selected = ProxyProtocol::ALL.iter().position(|p| *p == current);
                if let Some(choice) =
                    self.choose_from_menu(self.layout.protocol_dropdown, &labels, selected)
                {
                    let protocol = ProxyProtocol::ALL[choice];
                    if self.draft.profiles[index].protocol != protocol {
                        self.draft.profiles[index].protocol = protocol;
                        self.ui_dirty = true;
                        self.notice = None;
                    }
                }
            }
            Action::ToggleAutoSwitch => {
                self.draft.auto_switch = !self.draft.auto_switch;
                self.ui_dirty = true;
                self.notice = None;
            }
            Action::DefaultDropdown => {
                let labels: Vec<String> = self
                    .draft
                    .profiles
                    .iter()
                    .map(|profile| profile_option(profile, lang))
                    .collect();
                if labels.is_empty() {
                    return;
                }
                let selected = self
                    .draft
                    .fallback_profile_id
                    .as_deref()
                    .and_then(|id| self.draft.profile_index(id));
                if let Some(choice) =
                    self.choose_from_menu(self.layout.default_dropdown, &labels, selected)
                {
                    let id = self.draft.profiles[choice].id.clone();
                    if self.draft.fallback_profile_id.as_deref() != Some(id.as_str()) {
                        self.draft.fallback_profile_id = Some(id);
                        self.ui_dirty = true;
                        self.notice = None;
                    }
                }
            }
            Action::UseCurrentWifi => self.action_use_current_wifi(app),
            Action::RuleProfileDropdown => {
                let labels: Vec<String> = self
                    .draft
                    .profiles
                    .iter()
                    .map(|profile| profile_option(profile, lang))
                    .collect();
                if labels.is_empty() {
                    return;
                }
                let selected = self
                    .rule_profile_selection
                    .as_deref()
                    .and_then(|id| self.draft.profile_index(id));
                if let Some(choice) =
                    self.choose_from_menu(self.layout.rule_profile_dropdown, &labels, selected)
                {
                    self.rule_profile_selection = Some(self.draft.profiles[choice].id.clone());
                }
            }
            Action::AddRule => self.action_add_rule(),
            Action::RemoveRule(index) => {
                if index < self.draft.wifi_rules.len() {
                    let removed = self.draft.wifi_rules.remove(index);
                    self.ui_dirty = true;
                    self.notice = Some(Notice::success(fill(
                        s.notice_rule_removed,
                        &[("ssid", &removed.ssid)],
                    )));
                }
            }
            Action::Cancel => self.try_close(app),
            Action::Save => self.save(app),
        }
        self.invalidate();
    }

    fn action_set_language(&mut self, app: &mut App, language: Language) {
        if self.draft.language == language {
            return;
        }
        // The language switch is an immediate preference change. It is saved
        // right away, but never commits (or discards) unrelated unsaved edits.
        self.draft.language = language;
        self.baseline.language = language;
        let result = app.set_language(language);
        self.on_language_changed();
        let s = language.strings();
        self.notice = Some(match result {
            Ok(()) => Notice::success(s.notice_language_changed),
            Err(err) => Notice::error(fill(s.error_language_save_failed, &[("error", &err)])),
        });
    }

    fn action_power_toggle(&mut self, app: &mut App) {
        let s = self.draft.language.strings();
        let desired = !app.config.proxy_enabled;
        match app.set_proxy_enabled(desired) {
            Ok(()) => {
                self.baseline.proxy_enabled = app.config.proxy_enabled;
                self.draft.proxy_enabled = app.config.proxy_enabled;
                self.baseline.active_profile_id = app.config.active_profile_id.clone();
                self.draft.active_profile_id = app.config.active_profile_id.clone();
                if app.config.proxy_enabled {
                    let name = app
                        .config
                        .active_profile_id
                        .as_deref()
                        .and_then(|id| app.config.profile_by_id(id))
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| s.current_profile_fallback.to_string());
                    self.notice = Some(Notice::success(fill(
                        s.notice_proxy_enabled,
                        &[("name", &name)],
                    )));
                } else {
                    self.notice = Some(Notice::success(s.notice_proxy_disabled));
                }
            }
            Err(err) => {
                self.notice = Some(Notice::error(fill(
                    s.notice_toggle_failed,
                    &[("error", &err)],
                )));
            }
        }
    }

    fn action_new_profile(&mut self) {
        let s = self.draft.language.strings();
        self.commit_editor_lenient();
        let was_empty = self.draft.profiles.is_empty();
        let id = self.draft.next_profile_id();
        let name = self.draft.unique_profile_name(s.new_profile_base);
        self.draft.profiles.push(ProxyProfile {
            id: id.clone(),
            name,
            protocol: ProxyProtocol::HttpHttps,
            host: "127.0.0.1".to_string(),
            port: 7890,
            bypass: DEFAULT_BYPASS.to_string(),
        });
        if was_empty {
            self.draft.fallback_profile_id = Some(id.clone());
            self.draft.auto_switch = true;
            self.draft.wifi_rules.clear();
        }
        if self.rule_profile_selection.is_none() {
            self.rule_profile_selection = Some(id.clone());
        }
        self.selected_profile = Some(id);
        self.ui_dirty = true;
        self.notice = Some(Notice::info(s.notice_new_profile));
        self.focus_field = Some(Field::Name);
        self.load_editor_controls();
        self.update_edit_visibility();
        unsafe {
            SetFocus(self.edits.name);
            SendMessageW(self.edits.name, EM_SETSEL, 0, -1);
        }
    }

    fn action_duplicate_profile(&mut self) {
        let s = self.draft.language.strings();
        self.commit_editor_lenient();
        let Some(index) = self.selected_index() else {
            return;
        };
        let original = self.draft.profiles[index].clone();
        let mut base = fill(s.duplicate_suffix, &[("name", original.name.trim())]);
        if base.chars().count() > 40 {
            base = s.duplicate_fallback_name.to_string();
        }
        let name = self.draft.unique_profile_name(&base);
        let id = self.draft.next_profile_id();
        let duplicate = ProxyProfile {
            id: id.clone(),
            name,
            ..original
        };
        self.draft.profiles.insert(index + 1, duplicate);
        self.selected_profile = Some(id);
        self.ui_dirty = true;
        self.notice = Some(Notice::info(s.notice_duplicate));
        self.load_editor_controls();
        self.update_edit_visibility();
        unsafe {
            SetFocus(self.edits.name);
            SendMessageW(self.edits.name, EM_SETSEL, 0, -1);
        }
    }

    fn action_delete_profile(&mut self) {
        let s = self.draft.language.strings();
        self.commit_editor_lenient();
        let Some(index) = self.selected_index() else {
            return;
        };
        let removed = self.draft.profiles.remove(index);
        if self.draft.fallback_profile_id.as_deref() == Some(removed.id.as_str()) {
            self.draft.fallback_profile_id = None;
        }
        self.draft.repair();
        self.selected_profile = if self.draft.profiles.is_empty() {
            None
        } else {
            let next_index = index.min(self.draft.profiles.len() - 1);
            Some(self.draft.profiles[next_index].id.clone())
        };
        if self
            .rule_profile_selection
            .as_deref()
            .is_none_or(|id| self.draft.profile_by_id(id).is_none())
        {
            self.rule_profile_selection = self
                .draft
                .fallback_profile_id
                .clone()
                .or_else(|| self.draft.profiles.first().map(|p| p.id.clone()));
        }
        self.ui_dirty = true;
        self.notice = Some(Notice::info(fill(
            s.notice_profile_removed,
            &[("name", &removed.name)],
        )));
        self.load_editor_controls();
        self.update_edit_visibility();
    }

    fn action_use_current_wifi(&mut self, app: &mut App) {
        let s = self.draft.language.strings();
        let ssid = app.force_refresh_wifi(true);
        self.current_wifi = ssid.clone();
        match ssid {
            Some(name) => {
                self.set_edit_text(Field::Ssid, &name);
                self.focus_field = Some(Field::Ssid);
                unsafe {
                    SetFocus(self.edits.ssid);
                    SendMessageW(self.edits.ssid, EM_SETSEL, 0, -1);
                }
                self.notice = None;
            }
            None => {
                self.notice = Some(Notice::warning(s.notice_wifi_unavailable));
            }
        }
    }

    fn action_add_rule(&mut self) {
        let s = self.draft.language.strings();
        let ssid_raw = self.edit_text(Field::Ssid);
        let ssid = match validate_rule_ssid(&ssid_raw, &self.draft, true) {
            Ok(ssid) => ssid,
            Err(err) => {
                self.notice = Some(Notice::error(err));
                return;
            }
        };
        let Some(profile_id) = self.rule_profile_selection.clone() else {
            self.notice = Some(Notice::error(s.error_add_rule_no_profile));
            return;
        };
        let Some(profile) = self.draft.profile_by_id(&profile_id).cloned() else {
            self.notice = Some(Notice::error(s.error_selected_profile_missing));
            return;
        };
        let existed = self.draft.rule_for_ssid(&ssid).is_some();
        if let Some(rule) = self
            .draft
            .wifi_rules
            .iter_mut()
            .find(|rule| rule.ssid == ssid)
        {
            rule.profile_id = profile_id;
        } else {
            self.draft.wifi_rules.push(WifiRule {
                ssid: ssid.clone(),
                profile_id,
            });
        }
        self.ui_dirty = true;
        let l = &self.layout;
        let step = l.rule_item_h + l.rule_item_gap;
        let total_h = self.draft.wifi_rules.len() as i32 * step - l.rule_item_gap;
        self.rule_scroll = (total_h - rect_h(&l.rule_list)).max(0);
        let template = if existed {
            s.notice_rule_updated
        } else {
            s.notice_rule_added
        };
        self.notice = Some(Notice::success(fill(
            template,
            &[("ssid", &ssid), ("profile", &profile.name)],
        )));
        self.set_edit_text(Field::Ssid, "");
        self.focus_field = Some(Field::Ssid);
        unsafe {
            SetFocus(self.edits.ssid);
        }
    }

    fn try_close(&mut self, app: &mut App) {
        let s = self.draft.language.strings();
        if self.is_dirty() {
            let text = to_wide(s.confirm_discard);
            let caption = to_wide(s.dialog_title);
            let answer = unsafe {
                MessageBoxW(
                    self.hwnd,
                    text.as_ptr(),
                    caption.as_ptr(),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                )
            };
            if answer != IDYES {
                return;
            }
        }
        self.focus_field = None;
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
        // A discarded draft must not resurface on the next open (or trigger a
        // stale "unsaved changes" prompt when quitting from the tray).
        let config = app.config.clone();
        let wifi = app.current_ssid().map(str::to_string);
        self.reset_from_config(&config, wifi, None);
    }

    fn save_error(&mut self, message: String) -> Option<AppConfig> {
        self.notice = Some(Notice::error(message));
        self.invalidate();
        None
    }

    fn build_validated_config(&mut self) -> Option<AppConfig> {
        let lang = self.draft.language;
        let s = lang.strings();
        let mut new = self.draft.clone();
        if let Some(id) = self.selected_profile.clone() {
            if let Some(profile) = new.profiles.iter_mut().find(|p| p.id == id) {
                profile.name = self.edit_text(Field::Name).trim().to_string();
                let host_raw = self.edit_text(Field::Host);
                match normalize_host(&host_raw, lang) {
                    Ok(host) => profile.host = host,
                    Err(err) => {
                        return self.save_error(fill(s.error_host_prefix, &[("error", &err)]));
                    }
                }
                let port_raw = self.edit_text(Field::Port);
                match port_raw.trim().parse::<u16>() {
                    Ok(port) if port > 0 => profile.port = port,
                    _ => return self.save_error(s.error_port_range.to_string()),
                }
                profile.bypass = self.edit_text(Field::Bypass).trim().to_string();
            }
        }
        new.version = crate::config::CONFIG_VERSION;
        if new.profiles.is_empty() {
            new.repair();
        } else {
            if new
                .fallback_profile_id
                .as_deref()
                .and_then(|id| new.profile_by_id(id))
                .is_none()
            {
                new.fallback_profile_id = Some(new.profiles[0].id.clone());
            }
            let valid: Vec<String> = new.profiles.iter().map(|p| p.id.clone()).collect();
            new.wifi_rules
                .retain(|rule| valid.contains(&rule.profile_id));
            new.repair();
        }
        if !new.proxy_enabled {
            new.active_profile_id = None;
        }
        if let Err(err) = validate_config(&new) {
            return self.save_error(fill(s.error_cannot_save, &[("error", &err)]));
        }
        Some(new)
    }

    fn save(&mut self, app: &mut App) {
        // Make sure the active editor's text is reflected in the draft before
        // validation (the strict merge happens inside build_validated_config).
        let Some(new) = self.build_validated_config() else {
            return;
        };
        let s = new.language.strings();
        let was_enabled = self.baseline.proxy_enabled;
        let warning_from_commit = self.report_warning_after_commit(app, &new, was_enabled);
        match app.apply_new_config(new) {
            Ok(report) => {
                self.draft = app.config.clone();
                self.baseline = app.config.clone();
                self.ui_dirty = false;
                if self
                    .selected_profile
                    .as_deref()
                    .is_none_or(|id| self.draft.profile_by_id(id).is_none())
                {
                    self.selected_profile = initial_selected(&self.draft);
                }
                self.loading = true;
                self.load_editor_controls();
                self.update_edit_visibility();
                let warning = warning_from_commit.or(report.warning);
                if let Some(warning) = warning {
                    self.notice = Some(Notice::warning(fill(
                        s.notice_saved_with_warning,
                        &[("warning", &warning)],
                    )));
                } else if self.draft.proxy_enabled {
                    let name = self
                        .draft
                        .active_profile_id
                        .as_deref()
                        .and_then(|id| self.draft.profile_by_id(id))
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| s.current_profile_fallback.to_string());
                    self.notice = Some(Notice::success(fill(
                        s.notice_saved_active,
                        &[("name", &name)],
                    )));
                } else {
                    self.notice = Some(Notice::success(s.notice_saved));
                }
                self.invalidate();
            }
            Err(err) => {
                self.notice = Some(Notice::error(fill(
                    s.notice_save_failed,
                    &[("error", &err)],
                )));
                self.invalidate();
            }
        }
    }

    fn report_warning_after_commit(
        &self,
        _app: &App,
        new: &AppConfig,
        was_enabled: bool,
    ) -> Option<String> {
        if was_enabled && new.profiles.is_empty() {
            Some(
                new.language
                    .strings()
                    .warning_no_profiles_proxy_disabled
                    .to_string(),
            )
        } else {
            None
        }
    }

    fn on_dpi_changed(&mut self, wparam: WPARAM, lparam: LPARAM) {
        let dpi = (wparam & 0xFFFF) as u32;
        if dpi == 0 {
            return;
        }
        self.layout = Layout::new(dpi);
        let lang = self.draft.language;
        if self.fonts.rebuild(self.layout.s, lang).is_err() {
            return;
        }
        self.apply_fonts_to_edits();
        self.position_edit_controls();
        self.update_edit_visibility();
        if lparam != 0 {
            let suggested = unsafe { &*(lparam as *const RECT) };
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    ptr::null_mut(),
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        self.invalidate();
    }

    pub(crate) fn handle_message(
        &mut self,
        app: &mut App,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_PAINT => {
                self.paint();
                0
            }
            WM_ERASEBKGND => 1,
            WM_CTLCOLOREDIT => {
                let hdc = wparam as HDC;
                unsafe {
                    SetBkMode(hdc, TRANSPARENT as i32);
                    SetBkColor(hdc, C_FIELD);
                    SetTextColor(hdc, C_TEXT);
                }
                self.brush_edit as LRESULT
            }
            WM_COMMAND => {
                self.on_command(wparam, lparam);
                0
            }
            WM_MOUSEMOVE => {
                self.on_mouse_move(lparam);
                0
            }
            WM_LBUTTONDOWN => {
                self.on_lbutton_down(lparam);
                0
            }
            WM_LBUTTONUP => {
                self.on_lbutton_up(app, lparam);
                0
            }
            WM_MOUSELEAVE => {
                self.mouse_tracking = false;
                if self.pressed.is_none() && self.hover.is_some() {
                    self.hover = None;
                    self.invalidate();
                }
                0
            }
            WM_CAPTURECHANGED => {
                if self.pressed.is_some() {
                    self.pressed = None;
                    self.invalidate();
                }
                0
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
                if delta != 0 {
                    let (sx, sy) = Self::mouse_xy(lparam);
                    let mut pt = POINT { x: sx, y: sy };
                    unsafe {
                        ScreenToClient(self.hwnd, &mut pt);
                    }
                    self.scroll_list(delta / 120, pt.x, pt.y);
                }
                0
            }
            WM_SETCURSOR => {
                let hit_code = (lparam & 0xFFFF) as u32;
                if hit_code == HTCLIENT {
                    let mut pt = POINT { x: 0, y: 0 };
                    let ok = unsafe { GetCursorPos(&mut pt) };
                    if ok != 0 {
                        unsafe {
                            ScreenToClient(self.hwnd, &mut pt);
                        }
                        if self.hit_test(pt.x, pt.y).is_some() && !self.hand_cursor.is_null() {
                            unsafe {
                                SetCursor(self.hand_cursor);
                            }
                            return 1;
                        }
                    }
                }
                unsafe { DefWindowProcW(self.hwnd, msg, wparam, lparam) }
            }
            WM_KEYDOWN => {
                if wparam == VK_ESCAPE as usize {
                    self.try_close(app);
                    return 0;
                }
                let ctrl_down = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
                if ctrl_down && wparam == VK_S as usize {
                    self.save(app);
                    return 0;
                }
                unsafe { DefWindowProcW(self.hwnd, msg, wparam, lparam) }
            }
            WM_CLOSE => {
                self.try_close(app);
                0
            }
            WM_DPICHANGED => {
                self.on_dpi_changed(wparam, lparam);
                0
            }
            WM_SIZE => {
                self.invalidate();
                0
            }
            _ => unsafe { DefWindowProcW(self.hwnd, msg, wparam, lparam) },
        }
    }
}
