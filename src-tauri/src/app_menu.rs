//! The macOS application menu: Tauri's default menu with the predefined About
//! item replaced by one that opens HoploDex's own About screen (010
//! research.md §11, contracts/tauri-commands.md), and the View menu's zoom
//! items (033 FR-003, contracts/tauri-commands.md). Linux and Windows set no
//! application menu; the id and event names and the mapping between them are
//! plain data, so they compile and are tested on every OS.

use hoplodex_lib::models::appearance::ZoomStep;

/// The id of the application menu's "About HoploDex" item (010 FR-001).
pub const ABOUT_MENU_ID: &str = "about";

/// What the frontend is sent when that item is chosen: `SessionProvider`
/// shows About HoploDex, as it asks about unsaved changes for
/// `app:quit-requested`. Must equal the name `sessionService.ts` listens for.
pub const ABOUT_REQUESTED: &str = "app:about-requested";

/// The event a chosen menu item asks the frontend for, or none for an item
/// the app doesn't handle itself (the predefined ones act on their own).
pub fn requested_event(menu_id: &str) -> Option<&'static str> {
    (menu_id == ABOUT_MENU_ID).then_some(ABOUT_REQUESTED)
}

/// The View menu's zoom items: id, text and key (033 contracts/tauri-commands.md).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const ZOOM_ITEMS: [(&str, &str, &str); 3] = [
    ("zoom-in", "Zoom In", "CmdOrCtrl+="),
    ("zoom-out", "Zoom Out", "CmdOrCtrl+-"),
    ("zoom-reset", "Actual Size", "CmdOrCtrl+0"),
];

/// The step a chosen zoom item asks for, or none for any other item.
pub fn zoom_step(menu_id: &str) -> Option<ZoomStep> {
    match menu_id {
        "zoom-in" => Some(ZoomStep::In),
        "zoom-out" => Some(ZoomStep::Out),
        "zoom-reset" => Some(ZoomStep::Reset),
        _ => None,
    }
}

/// Whether `text` is what muda gives the predefined About item in Tauri's
/// default macOS menu: "About " and the running application's localized
/// name, which is the bundle's name in an app bundle but the executable's
/// ("hoplodex") for a bare binary, and so is not always
/// `app.package_info().name` ("HoploDex"). That text is the only way to tell
/// the item from another predefined one, since a `PredefinedMenuItem` exposes
/// its id and text and no kind (tauri 2.11.5, `menu/predefined.rs`; muda
/// 0.19.3, `platform_impl/macos/mod.rs`, `new_predefined`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn is_default_about_text(text: &str) -> bool {
    text == "About" || text.starts_with("About ")
}

/// Tauri's default macOS menu, with the application submenu's predefined
/// About item replaced, at the same position, by an item of id
/// [`ABOUT_MENU_ID`]. Every other item is left as Tauri builds it. The first
/// item is replaced only when it is the predefined About (a predefined item
/// whose text is [`is_default_about_text`]); otherwise a warning is logged and
/// the default menu is returned as it is.
#[cfg(target_os = "macos")]
pub fn build<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<tauri::menu::Menu<R>> {
    use tauri::menu::{Menu, MenuItem};

    /// Where `Menu::default` puts About: first in the first submenu.
    const ABOUT_POSITION: usize = 0;

    let menu = Menu::default(app)?;
    let Some(application) =
        menu.items()?.into_iter().next().and_then(|kind| kind.as_submenu().cloned())
    else {
        log::warn!("the default menu has no application submenu; left as is");
        return Ok(menu);
    };
    let is_about = match application.items()?.get(ABOUT_POSITION) {
        Some(kind) => match kind.as_predefined_menuitem() {
            Some(item) => is_default_about_text(&item.text()?),
            None => false,
        },
        None => false,
    };
    if !is_about {
        log::warn!("the default menu's first item is not the predefined About; left as is");
        return Ok(menu);
    }
    let text = format!("About {}", app.package_info().name);
    let about = MenuItem::with_id(app, ABOUT_MENU_ID, text, true, None::<&str>)?;
    application.remove_at(ABOUT_POSITION)?;
    application.insert(&about, ABOUT_POSITION)?;
    add_zoom_items(app, &menu)?;
    Ok(menu)
}

/// Puts [`ZOOM_ITEMS`] at the top of the default menu's View submenu, with a
/// separator before its Enter Full Screen (033 research.md §4). Without a View
/// submenu, a warning is logged and the keys still zoom through the page.
#[cfg(target_os = "macos")]
fn add_zoom_items<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    menu: &tauri::menu::Menu<R>,
) -> tauri::Result<()> {
    use tauri::menu::{MenuItem, PredefinedMenuItem};

    let mut view = None;
    for kind in menu.items()? {
        if let Some(submenu) = kind.as_submenu()
            && submenu.text()? == "View"
        {
            view = Some(submenu.clone());
            break;
        }
    }
    let Some(view) = view else {
        log::warn!("the default menu has no View submenu; no zoom items");
        return Ok(());
    };
    for (position, (id, text, key)) in ZOOM_ITEMS.into_iter().enumerate() {
        view.insert(&MenuItem::with_id(app, id, text, true, Some(key))?, position)?;
    }
    view.insert(&PredefinedMenuItem::separator(app)?, ZOOM_ITEMS.len())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // 010 US1-7: the application menu's item id and the event it raises are
    // fixed by 010 contracts/tauri-commands.md; this module compiles on every OS.
    #[test]
    fn about_item_and_event_names_are_the_contracts() {
        assert_eq!(ABOUT_MENU_ID, "about");
        assert_eq!(ABOUT_REQUESTED, "app:about-requested");
    }

    // 010 US1-7: the replaced item is recognized by the text muda gives the
    // predefined About item, whatever name the running application has.
    #[test]
    fn the_default_about_item_text_is_recognized() {
        assert!(is_default_about_text("About HoploDex"));
        assert!(is_default_about_text("About hoplodex"));
        assert!(is_default_about_text("About"));
        assert!(!is_default_about_text("Services"));
        assert!(!is_default_about_text("Aboutness"));
        assert!(!is_default_about_text(""));
    }

    #[test]
    fn only_the_about_item_raises_the_event() {
        assert_eq!(requested_event("about"), Some(ABOUT_REQUESTED));
        assert_eq!(requested_event("quit"), None);
        assert_eq!(requested_event(""), None);
        assert_eq!(requested_event("About"), None);
    }

    // 033 US1-5, FR-003: each zoom item does what its key does, and no other
    // item zooms; About still raises its event.
    #[test]
    fn the_zoom_items_map_to_their_steps() {
        let steps: Vec<_> = ZOOM_ITEMS.iter().map(|(id, _, _)| zoom_step(id)).collect();
        assert_eq!(steps, [Some(ZoomStep::In), Some(ZoomStep::Out), Some(ZoomStep::Reset)]);
        let texts: Vec<_> = ZOOM_ITEMS.iter().map(|(_, text, _)| *text).collect();
        assert_eq!(texts, ["Zoom In", "Zoom Out", "Actual Size"]);
        for id in [ABOUT_MENU_ID, "quit", "", "zoom", "Zoom In"] {
            assert_eq!(zoom_step(id), None, "{id}");
        }
        for (id, _, _) in ZOOM_ITEMS {
            assert_eq!(requested_event(id), None);
        }
    }

    // 010 US1-7: the frontend listens for the same event name, so the two
    // sides can't drift apart.
    #[test]
    fn the_frontend_listens_for_the_same_event() {
        let service = include_str!("../../src/features/session/sessionService.ts");
        let listening = format!("listen<unknown>(\"{ABOUT_REQUESTED}\"");
        assert!(service.contains(&listening), "sessionService.ts must contain {listening}");
    }
}
