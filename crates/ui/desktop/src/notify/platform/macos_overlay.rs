use std::ffi::c_void;

use calling::ShareKind;
use core_foundation::array::CFArray;
use core_foundation::base::TCFType;
use core_foundation::dictionary::CFDictionary;
use core_foundation::string::CFString;
use gpui_kit::Window;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSFloatingWindowLevel, NSScreen, NSView, NSWindow, NSWindowCollectionBehavior,
    NSWindowSharingType,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{NativeHandle, ScreenRect, ShareGeometry, WorkArea};

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}

const K_CG_WINDOW_LIST_OPTION_INCLUDING_WINDOW: u32 = 1 << 3;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGMainDisplayID() -> u32;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> *const c_void;
    fn CGRectMakeWithDictionaryRepresentation(dict: *const c_void, rect: *mut CGRect) -> bool;
}

fn ns_window_from_view(window: &Window) -> Option<*const NSWindow> {
    let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
    else {
        return None;
    };
    let view = unsafe { &*(handle.ns_view.as_ptr() as *const NSView) };
    view.window().map(|win| objc2::rc::Retained::as_ptr(&win))
}

pub fn native_handle(window: &Window) -> Option<NativeHandle> {
    ns_window_from_view(window).map(|ptr| ptr as NativeHandle)
}

unsafe fn ns_window(handle: NativeHandle) -> Option<&'static NSWindow> {
    if handle == 0 {
        return None;
    }
    Some(unsafe { &*(handle as *const NSWindow) })
}

fn primary_screen_height() -> f64 {
    let bounds = unsafe { CGDisplayBounds(CGMainDisplayID()) };
    bounds.size.height
}

pub fn prepare_overlay_window(handle: NativeHandle) {
    let Some(win) = (unsafe { ns_window(handle) }) else {
        return;
    };
    win.setLevel(NSFloatingWindowLevel);
    win.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
}

pub fn make_window_click_through(window: &Window) {
    if let Some(handle) = native_handle(window)
        && let Some(win) = (unsafe { ns_window(handle) })
    {
        win.setIgnoresMouseEvents(true);
    }
}

pub fn exclude_from_capture(handle: NativeHandle) {
    if let Some(win) = (unsafe { ns_window(handle) }) {
        win.setSharingType(NSWindowSharingType::None);
    }
}

pub fn place_rect(handle: NativeHandle, x: i32, y: i32, width: i32, height: i32) {
    let Some(win) = (unsafe { ns_window(handle) }) else {
        return;
    };
    let screen_h = primary_screen_height();
    let appkit_y = screen_h - f64::from(y + height);
    let frame = NSRect::new(
        NSPoint::new(f64::from(x), appkit_y),
        NSSize::new(f64::from(width.max(1)), f64::from(height.max(1))),
    );
    win.setFrame_display(frame, true);
}

pub fn show_window_inactive(handle: NativeHandle) {
    if let Some(win) = (unsafe { ns_window(handle) }) {
        win.orderFrontRegardless();
    }
}

pub fn hide_window(handle: NativeHandle) {
    if let Some(win) = (unsafe { ns_window(handle) }) {
        win.orderOut(None);
    }
}

fn cg_rect_to_screen_rect(rect: CGRect) -> Option<ScreenRect> {
    let width = rect.size.width.round() as i32;
    let height = rect.size.height.round() as i32;
    if width <= 0 || height <= 0 {
        return None;
    }
    let left = rect.origin.x.round() as i32;
    let top = rect.origin.y.round() as i32;
    Some(ScreenRect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    })
}

fn cg_window_rect(window_id: u32) -> Option<ScreenRect> {
    let list_ptr =
        unsafe { CGWindowListCopyWindowInfo(K_CG_WINDOW_LIST_OPTION_INCLUDING_WINDOW, window_id) };
    if list_ptr.is_null() {
        return None;
    }
    let list: CFArray<CFDictionary<CFString, *const c_void>> =
        unsafe { CFArray::wrap_under_create_rule(list_ptr as *const _) };
    let first = list.get(0)?;
    let key = CFString::from_static_string("kCGWindowBounds");
    let bounds_dict = first.find(&key)?;
    let mut rect = CGRect {
        origin: CGPoint { x: 0., y: 0. },
        size: CGSize {
            width: 0.,
            height: 0.,
        },
    };
    if unsafe { CGRectMakeWithDictionaryRepresentation(*bounds_dict, &mut rect) } {
        cg_rect_to_screen_rect(rect)
    } else {
        None
    }
}

fn work_area_for(target: ScreenRect) -> WorkArea {
    let scale = MainThreadMarker::new()
        .and_then(NSScreen::mainScreen)
        .map(|s| s.backingScaleFactor() as f32)
        .filter(|s| *s > 0.)
        .unwrap_or(1.);
    WorkArea {
        left: target.left,
        top: target.top,
        right: target.right,
        bottom: target.bottom,
        scale,
    }
}

pub fn share_geometry(kind: ShareKind, id: u64) -> Option<ShareGeometry> {
    let cg_id = u32::try_from(id).ok()?;
    let target = match kind {
        ShareKind::Screen => cg_rect_to_screen_rect(unsafe { CGDisplayBounds(cg_id) })?,
        ShareKind::Window => cg_window_rect(cg_id)?,
        ShareKind::Camera => return None,
    };
    Some(ShareGeometry {
        target,
        work: work_area_for(target),
    })
}
