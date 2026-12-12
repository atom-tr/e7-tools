use anyhow::{Context, Result};
use core_foundation::base::CFType;
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_graphics::geometry::CGRect;
use core_graphics::window::{
    create_description_from_array, create_window_list, kCGNullWindowID, kCGWindowListExcludeDesktopElements,
    kCGWindowListOptionIncludingWindow, kCGWindowListOptionOnScreenOnly, CGWindowID, CGWindowListOption,
};

use super::{ScreenRect, WindowInfo};

pub type Handle = CGWindowID;

const MAX_TITLE_BAR: i32 = 60;

struct Description(CFDictionary<CFString, CFType>);

impl Description {
    fn value(&self, key: &str) -> Option<CFType> {
        self.0.find(CFString::new(key)).map(|v| v.clone())
    }

    fn number(&self, key: &str) -> Option<i64> {
        self.value(key)?.downcast::<CFNumber>()?.to_i64()
    }

    fn text(&self, key: &str) -> String {
        self.value(key).and_then(|v| v.downcast::<CFString>()).map(|s| s.to_string()).unwrap_or_default()
    }

    fn bounds(&self) -> Option<CGRect> {
        let dict = self.value("kCGWindowBounds")?.downcast::<CFDictionary>()?;
        CGRect::from_dict_representation(&dict)
    }
}

fn descriptions(option: CGWindowListOption, relative_to: CGWindowID) -> Vec<Description> {
    let Some(ids) = create_window_list(option, relative_to) else { return Vec::new() };
    let Some(list) = create_description_from_array(ids) else { return Vec::new() };
    list.iter().map(|d| Description(d.clone())).collect()
}

fn describe(handle: Handle) -> Option<Description> {
    descriptions(kCGWindowListOptionIncludingWindow, handle).into_iter().next()
}

pub fn enable_dpi_awareness() {}

pub fn window_title(handle: Handle) -> String {
    describe(handle).map(|d| title_of(&d)).unwrap_or_default()
}

pub fn window_class(handle: Handle) -> String {
    describe(handle).map(|d| d.text("kCGWindowOwnerName")).unwrap_or_default()
}

fn title_of(d: &Description) -> String {
    let name = d.text("kCGWindowName");
    if name.is_empty() {
        d.text("kCGWindowOwnerName")
    } else {
        name
    }
}

pub fn list_windows() -> Vec<WindowInfo> {
    descriptions(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID)
        .into_iter()
        .filter(|d| d.number("kCGWindowLayer") == Some(0))
        .filter_map(|d| {
            let handle = d.number("kCGWindowNumber")? as Handle;
            let title = title_of(&d);
            (!title.is_empty()).then(|| WindowInfo { handle, title, class: d.text("kCGWindowOwnerName") })
        })
        .collect()
}

pub fn owner_pid(handle: Handle) -> Option<i32> {
    describe(handle)?.number("kCGWindowOwnerPID").map(|p| p as i32)
}

pub fn window_rect(handle: Handle) -> Result<ScreenRect> {
    let r = describe(handle).and_then(|d| d.bounds()).context("the game window is gone")?;
    Ok(ScreenRect {
        left: r.origin.x.round() as i32,
        top: r.origin.y.round() as i32,
        width: r.size.width.round() as i32,
        height: r.size.height.round() as i32,
    })
}

pub fn title_bar_height(r: &ScreenRect) -> i32 {
    let extra = r.height - (r.width as f64 * 9.0 / 16.0).round() as i32;
    if (1..=MAX_TITLE_BAR).contains(&extra) {
        extra
    } else {
        0
    }
}

pub fn client_rect_on_screen(handle: Handle) -> Result<ScreenRect> {
    let r = window_rect(handle)?;
    let bar = title_bar_height(&r);
    Ok(ScreenRect { top: r.top + bar, height: r.height - bar, ..r })
}

pub fn find_game_surface(top: Handle, _class_override: Option<&str>) -> Result<Handle> {
    Ok(top)
}

pub fn print_children(_parent: Handle, _depth: usize) {}

pub fn is_elevated() -> bool {
    false
}

pub fn runs_elevated(_handle: Handle) -> Option<bool> {
    Some(false)
}

pub fn is_alive(handle: Handle) -> bool {
    describe(handle).is_some()
}

pub fn restore_if_minimized(_handle: Handle) -> bool {
    false
}
