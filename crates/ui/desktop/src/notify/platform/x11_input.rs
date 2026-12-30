use std::sync::OnceLock;

use calling::ShareKind;
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ClipOrdering, ConfigureWindowAux, ConnectionExt as _, PropMode, StackMode,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{NativeHandle, ScreenRect, ShareGeometry, WorkArea};

const WINDOW_ICON_SIZES: [u32; 3] = [32, 64, 128];

fn x11_window_id(window: &Window) -> Option<u32> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
        _ => None,
    }
}

pub fn empty_input_region(
    display: Option<&str>,
    window: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let (connection, _) = RustConnection::connect(display)?;
    connection
        .shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[],
        )?
        .check()?;
    Ok(())
}

pub fn make_input_transparent(window: &Window) {
    if let Some(id) = x11_window_id(window) {
        let _ = empty_input_region(None, id);
    }
}

pub fn compositor_running(display: Option<&str>) -> Result<bool, Box<dyn std::error::Error>> {
    let (connection, screen_number) = RustConnection::connect(display)?;
    let selection = format!("_NET_WM_CM_S{screen_number}");
    let atom = connection
        .intern_atom(false, selection.as_bytes())?
        .reply()?
        .atom;
    let owner = connection.get_selection_owner(atom)?.reply()?.owner;
    Ok(owner != x11rb::NONE)
}

pub fn window_transparency_available(window: &Window) -> bool {
    static COMPOSITED: OnceLock<bool> = OnceLock::new();
    match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xcb(_) | RawWindowHandle::Xlib(_)) => {
            *COMPOSITED.get_or_init(|| compositor_running(None).unwrap_or(false))
        }
        _ => true,
    }
}

pub fn window_icon_property(png: &[u8]) -> Option<Vec<u32>> {
    let decoded = image::load_from_memory(png).ok()?;
    let mut property = Vec::new();
    for size in WINDOW_ICON_SIZES {
        let resized = decoded
            .resize_exact(size, size, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        property.extend([size, size]);
        property.extend(resized.pixels().map(|pixel| {
            let [red, green, blue, alpha] = pixel.0;
            u32::from_le_bytes([blue, green, red, alpha])
        }));
    }
    Some(property)
}

pub fn write_window_icon(
    display: Option<&str>,
    window: u32,
    property: &[u32],
) -> Result<(), Box<dyn std::error::Error>> {
    let (connection, _) = RustConnection::connect(display)?;
    let atom = connection
        .intern_atom(false, b"_NET_WM_ICON")?
        .reply()?
        .atom;
    connection
        .change_property32(
            PropMode::REPLACE,
            window,
            atom,
            AtomEnum::CARDINAL,
            property,
        )?
        .check()?;
    connection.flush()?;
    Ok(())
}

pub fn set_window_icon(window: &Window, png: &[u8]) {
    if let (Some(id), Some(property)) = (x11_window_id(window), window_icon_property(png)) {
        let _ = write_window_icon(None, id, &property);
    }
}

pub fn native_handle(window: &Window) -> Option<NativeHandle> {
    x11_window_id(window).map(|id| id as NativeHandle)
}

pub fn prepare_overlay_window(handle: NativeHandle) {
    let Ok(window) = u32::try_from(handle) else {
        return;
    };
    let Ok((connection, _)) = RustConnection::connect(None) else {
        return;
    };
    let intern = |name: &[u8]| {
        connection
            .intern_atom(false, name)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.atom)
    };
    let Some(wm_state) = intern(b"_NET_WM_STATE") else {
        return;
    };
    let states: Vec<u32> = [
        b"_NET_WM_STATE_ABOVE".as_slice(),
        b"_NET_WM_STATE_SKIP_TASKBAR".as_slice(),
        b"_NET_WM_STATE_SKIP_PAGER".as_slice(),
    ]
    .into_iter()
    .filter_map(intern)
    .collect();
    if states.is_empty() {
        return;
    }
    let _ =
        connection.change_property32(PropMode::REPLACE, window, wm_state, AtomEnum::ATOM, &states);
    let _ = connection.flush();
}

pub fn place_rect(handle: NativeHandle, x: i32, y: i32, width: i32, height: i32) {
    let Ok(window) = u32::try_from(handle) else {
        return;
    };
    let Ok((connection, _)) = RustConnection::connect(None) else {
        return;
    };
    let aux = ConfigureWindowAux::new()
        .x(x)
        .y(y)
        .width(width.max(1) as u32)
        .height(height.max(1) as u32)
        .stack_mode(StackMode::ABOVE);
    let _ = connection.configure_window(window, &aux);
    let _ = connection.flush();
}

pub fn show_window(handle: NativeHandle) {
    let Ok(window) = u32::try_from(handle) else {
        return;
    };
    let Ok((connection, _)) = RustConnection::connect(None) else {
        return;
    };
    let _ = connection.map_window(window);
    let _ = connection.flush();
}

pub fn hide_window(handle: NativeHandle) {
    let Ok(window) = u32::try_from(handle) else {
        return;
    };
    let Ok((connection, _)) = RustConnection::connect(None) else {
        return;
    };
    let _ = connection.unmap_window(window);
    let _ = connection.flush();
}

pub fn window_rect(handle: NativeHandle) -> Option<ScreenRect> {
    let window = u32::try_from(handle).ok()?;
    let (connection, screen_number) = RustConnection::connect(None).ok()?;
    let root = connection.setup().roots.get(screen_number)?.root;
    let geom = connection.get_geometry(window).ok()?.reply().ok()?;
    let translated = connection
        .translate_coordinates(window, root, 0, 0)
        .ok()?
        .reply()
        .ok()?;
    let left = i32::from(translated.dst_x);
    let top = i32::from(translated.dst_y);
    let width = i32::from(geom.width);
    let height = i32::from(geom.height);
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(ScreenRect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    })
}

fn x11_screen_rect(id: u64) -> Option<ScreenRect> {
    let (connection, screen_number) = RustConnection::connect(None).ok()?;
    let screen = connection.setup().roots.get(screen_number)?;
    if let Ok(cookie) = connection.randr_get_monitors(screen.root, true)
        && let Ok(reply) = cookie.reply()
        && !reply.monitors.is_empty()
    {
        let chosen = reply
            .monitors
            .get(id as usize)
            .or_else(|| reply.monitors.iter().find(|m| m.primary))
            .or_else(|| reply.monitors.first())?;
        let left = i32::from(chosen.x);
        let top = i32::from(chosen.y);
        let width = i32::from(chosen.width);
        let height = i32::from(chosen.height);
        if width > 0 && height > 0 {
            return Some(ScreenRect {
                left,
                top,
                right: left + width,
                bottom: top + height,
            });
        }
    }
    Some(ScreenRect {
        left: 0,
        top: 0,
        right: i32::from(screen.width_in_pixels),
        bottom: i32::from(screen.height_in_pixels),
    })
}

fn work_area_for(target: ScreenRect) -> WorkArea {
    WorkArea {
        left: target.left,
        top: target.top,
        right: target.right,
        bottom: target.bottom,
        scale: 1.,
    }
}

pub fn share_geometry(kind: ShareKind, id: u64) -> Option<ShareGeometry> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        if kind == ShareKind::Screen
            && let Some((x, y, w, h)) = calling::wayland_dmabuf::active_portal_share_rect()
        {
            let target = ScreenRect {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            return Some(ShareGeometry {
                target,
                work: work_area_for(target),
            });
        }
        return None;
    }
    let target = match kind {
        ShareKind::Screen => x11_screen_rect(id)?,
        ShareKind::Window => window_rect(id as NativeHandle)?,
    };
    Some(ShareGeometry {
        target,
        work: work_area_for(target),
    })
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    use x11rb::COPY_DEPTH_FROM_PARENT;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};

    use super::*;

    const SERVER_START_TIMEOUT: Duration = Duration::from_secs(5);

    struct Server(Child);

    impl Drop for Server {
        fn drop(&mut self) {
            // SIGKILL leaves /tmp/.X<n>-lock behind, and the next run then cannot claim that display.
            let _ = Command::new("kill").arg(self.0.id().to_string()).status();
            let _ = self.0.wait();
        }
    }

    fn start_server() -> Option<(Server, String)> {
        let mut child = Command::new("Xvfb")
            .args([
                "-displayfd",
                "1",
                "-screen",
                "0",
                "320x200x24",
                "-nolisten",
                "tcp",
                "-noreset",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdout = child.stdout.take()?;
        let server = Server(child);
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let mut number = String::new();
            let _ = BufReader::new(stdout).read_line(&mut number);
            let _ = sender.send(number);
        });
        let number = receiver.recv_timeout(SERVER_START_TIMEOUT).ok()?;
        let display = format!(":{}", number.trim());
        RustConnection::connect(Some(&display)).ok()?;
        Some((server, display))
    }

    #[test]
    fn the_border_window_gets_an_empty_input_region() {
        let Some((_server, display)) = start_server() else {
            return;
        };
        let (connection, screen_number) = RustConnection::connect(Some(&display)).unwrap();
        let root = connection.setup().roots[screen_number].root;
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                100,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new(),
            )
            .unwrap();
        connection.flush().unwrap();
        let before = connection
            .shape_get_rectangles(window, SK::INPUT)
            .unwrap()
            .reply()
            .unwrap();
        assert_eq!(before.rectangles.len(), 1);
        empty_input_region(Some(&display), window).unwrap();
        let after = connection
            .shape_get_rectangles(window, SK::INPUT)
            .unwrap()
            .reply()
            .unwrap();
        assert!(after.rectangles.is_empty());
    }

    #[test]
    fn transparency_needs_a_compositor_owning_the_cm_selection() {
        let Some((_server, display)) = start_server() else {
            return;
        };
        assert!(!compositor_running(Some(&display)).unwrap());
        let (connection, screen_number) = RustConnection::connect(Some(&display)).unwrap();
        let root = connection.setup().roots[screen_number].root;
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new(),
            )
            .unwrap();
        let selection = format!("_NET_WM_CM_S{screen_number}");
        let atom = connection
            .intern_atom(false, selection.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom;
        connection
            .set_selection_owner(window, atom, x11rb::CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
        assert!(compositor_running(Some(&display)).unwrap());
    }

    #[test]
    fn the_window_icon_property_holds_every_size_in_argb() {
        let png = app_base::app_icon::AppIcon::RustyTeams.png();
        let property = window_icon_property(png).unwrap();
        let expected: usize = WINDOW_ICON_SIZES
            .iter()
            .map(|size| 2 + (size * size) as usize)
            .sum();
        assert_eq!(property.len(), expected);
        assert_eq!(&property[..2], &[32, 32]);
        assert!(window_icon_property(b"not a png").is_none());
    }

    #[test]
    fn the_window_icon_lands_in_net_wm_icon() {
        let Some((_server, display)) = start_server() else {
            return;
        };
        let (connection, screen_number) = RustConnection::connect(Some(&display)).unwrap();
        let root = connection.setup().roots[screen_number].root;
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                100,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new(),
            )
            .unwrap();
        connection.flush().unwrap();
        let property = window_icon_property(app_base::app_icon::AppIcon::RustyTeams.png()).unwrap();
        write_window_icon(Some(&display), window, &property).unwrap();
        let atom = connection
            .intern_atom(false, b"_NET_WM_ICON")
            .unwrap()
            .reply()
            .unwrap()
            .atom;
        let reply = connection
            .get_property(false, window, atom, AtomEnum::CARDINAL, 0, u32::MAX)
            .unwrap()
            .reply()
            .unwrap();
        let stored: Vec<u32> = reply.value32().unwrap().collect();
        assert_eq!(stored, property);
    }
}
