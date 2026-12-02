//! How the page looks on this computer: its color mode, the collection's
//! layout and the slideshow's two remembered options. It lives in
//! `machine.json` and never travels with a database. The main web view keeps no
//! storage of its own (it is incognito, code scanning alert
//! `plaintext-lifetime/cwe-922`), so the page is handed this at start
//! (`main.rs`) and saves it with `set_appearance`.

use serde::{Deserialize, Deserializer, Serialize};

/// Serialized as `"auto"` | `"light"` | `"dark"`, as the frontend's
/// `ThemePreference` has it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the OS's light or dark setting.
    #[default]
    Auto,
    Light,
    Dark,
}

/// Serialized as `"list"` | `"tile"`, as the frontend's `BrowseState["view"]`
/// has it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BrowseView {
    #[default]
    List,
    Tile,
}

/// How long the slideshow keeps a photo up: 5, 8, 15 or 30 seconds, and no
/// other number (030 FR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct SlideshowSeconds(u8);

impl Default for SlideshowSeconds {
    fn default() -> Self {
        Self(8)
    }
}

impl TryFrom<u8> for SlideshowSeconds {
    type Error = &'static str;

    fn try_from(seconds: u8) -> Result<Self, Self::Error> {
        match seconds {
            5 | 8 | 15 | 30 => Ok(Self(seconds)),
            _ => Err("not one of the slideshow's times"),
        }
    }
}

impl From<SlideshowSeconds> for u8 {
    fn from(seconds: SlideshowSeconds) -> Self {
        seconds.0
    }
}

/// Each field is read on its own, with its default for a value this version
/// doesn't know (009 research.md §15), so a later version's value for one
/// doesn't cost the others.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Appearance {
    #[serde(default, deserialize_with = "lenient")]
    pub theme: Theme,
    #[serde(default, deserialize_with = "lenient")]
    pub browse_view: BrowseView,
    #[serde(default, deserialize_with = "lenient")]
    pub slideshow_seconds: SlideshowSeconds,
    /// Whether the slideshow shows accessory photos (030 FR-006).
    #[serde(default, deserialize_with = "lenient")]
    pub slideshow_accessories: bool,
}

/// Reads `T`, with its default for a value this version doesn't know.
pub fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_this_version_doesnt_know_reads_as_the_default_and_keeps_the_other() {
        let read: Appearance =
            serde_json::from_str(r#"{"theme":"sepia","browseView":"tile"}"#).unwrap();
        assert_eq!(read, Appearance { browse_view: BrowseView::Tile, ..Appearance::default() });
        let read: Appearance = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(read, Appearance { theme: Theme::Dark, ..Appearance::default() });
    }

    #[test]
    fn the_slideshows_options_default_to_8_seconds_and_no_accessories_and_are_kept() {
        let read: Appearance = serde_json::from_str("{}").unwrap();
        assert_eq!((u8::from(read.slideshow_seconds), read.slideshow_accessories), (8, false));
        let written = r#"{"theme":"auto","browseView":"list","slideshowSeconds":15,"slideshowAccessories":true}"#;
        let read: Appearance = serde_json::from_str(written).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), written);
    }

    #[test]
    fn a_slideshow_time_that_isnt_offered_reads_as_8_seconds() {
        for bad in ["0", "7", "31", "-5", "1000", r#""15""#, "null"] {
            let json = format!(r#"{{"slideshowSeconds":{bad},"slideshowAccessories":"yes"}}"#);
            let read: Appearance = serde_json::from_str(&json).unwrap();
            assert_eq!(read, Appearance::default(), "{bad}");
        }
    }
}
