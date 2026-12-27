use gpui::{AssetSource, Result, SharedString, Styled, Svg, px, rgb, svg};
use std::borrow::Cow;

pub struct HinaAssets;

const ICON_SUN_PNG: &[u8] = include_bytes!("../assets/sun.png");
pub const APP_ICON_SQUARE: &[u8] = include_bytes!("../assets/icon-square.png");
pub const APP_ICON_ROUND: &[u8] = include_bytes!("../assets/icon-round.png");

// Lucide paths from the approved Hina layouts. See assets/NOTICE for licenses.
// A legacy name in the same arm resolves to the same static SVG data.
macro_rules! svg_assets {
    ($( $name:literal $(| $alias:literal)? => $body:literal ),+ $(,)?) => {
        const SVG_PATHS: &[&str] = &[
            $(concat!("icons/", $name, ".svg"), $(concat!("icons/", $alias, ".svg"),)?)+
        ];

        fn svg_bytes(path: &str) -> Option<&'static [u8]> {
            match path {
                $(
                    concat!("icons/", $name, ".svg") $(| concat!("icons/", $alias, ".svg"))? =>
                        Some(concat!(
                            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" "#,
                            r#"fill="none" stroke="black" stroke-width="2.45" "#,
                            r#"stroke-linecap="round" stroke-linejoin="round">"#,
                            $body,
                            "</svg>"
                        ).as_bytes()),
                )+
                _ => None,
            }
        }
    };
}

svg_assets! {
    "alarm-clock" | "clock" => r#"
        <circle cx="12" cy="13" r="8" />
        <path d="M12 9v4l2 2" />
        <path d="M5 3 2 6" />
        <path d="m22 6-3-3" />
        <path d="M6.38 18.7 4 21" />
        <path d="M17.64 18.67 20 21" />
    "#,
    "archive" => r#"
        <rect width="20" height="5" x="2" y="3" rx="1" />
        <path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8" />
        <path d="M10 12h4" />
    "#,
    "archive-restore" => r#"
        <path d="M12 13v8" />
        <path d="M20 8v11a2 2 0 0 1-2 2h-2" />
        <path d="M4 8v11a2 2 0 0 0 2 2h2" />
        <path d="m9 16 3-3 3 3" />
        <rect x="2" y="3" width="20" height="5" rx="1" />
    "#,
    "arrow-down-wide-narrow" | "sort" => r#"
        <path d="m3 16 4 4 4-4" />
        <path d="M7 20V4" />
        <path d="M11 4h10" />
        <path d="M11 8h7" />
        <path d="M11 12h4" />
    "#,
    "blocks" => r#"
        <path d="M10 22V7a1 1 0 0 0-1-1H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5a1 1 0 0
            0-1-1H2" />
        <rect x="14" y="2" width="8" height="8" rx="1" />
    "#,
    "calendar-days" | "calendar" => r#"
        <path d="M8 2v3" />
        <path d="M16 2v3" />
        <rect x="3" y="3" width="18" height="18" rx="2" />
        <path d="M3 9h18" />
        <path d="M8 13h.01" />
        <path d="M12 13h.01" />
        <path d="M16 13h.01" />
        <path d="M8 17h.01" />
        <path d="M12 17h.01" />
        <path d="M16 17h.01" />
    "#,
    "check" => r#"
        <path d="M20 6 9 17l-5-5" />
    "#,
    "chevron-down" => r#"
        <path d="m6 9 6 6 6-6" />
    "#,
    "chevron-left" | "back" => r#"
        <path d="m15 18-6-6 6-6" />
    "#,
    "chevron-right" => r#"
        <path d="m9 18 6-6-6-6" />
    "#,
    "circle-arrow-right" => r#"
        <circle cx="12" cy="12" r="10" />
        <path d="m12 16 4-4-4-4" />
        <path d="M8 12h8" />
    "#,
    "circle-check-big" | "done" => r#"
        <path d="M21.801 10A10 10 0 1 1 17 3.335" />
        <path d="m9 11 3 3L22 4" />
    "#,
    "circle-user-round" => r#"
        <path d="M17.925 20.056a6 6 0 0 0-11.851.001" />
        <circle cx="12" cy="11" r="4" />
        <circle cx="12" cy="12" r="10" />
    "#,
    "delete" => r#"
        <path d="M10 5a2 2 0 0 0-1.344.519l-6.328 5.74a1 1 0 0 0 0 1.481l6.328 5.741A2 2 0 0 0 10
            19h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2z" />
        <path d="m12 9 6 6" />
        <path d="m18 9-6 6" />
    "#,
    "edit" => r#"
        <path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" />
        <path d="M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.84a.5.5 0 0
            1-.62-.62l.84-2.873a2 2 0 0 1 .506-.852z" />
    "#,
    "ellipsis-vertical" | "more" => r#"
        <circle cx="12" cy="12" r="1" />
        <circle cx="12" cy="5" r="1" />
        <circle cx="12" cy="19" r="1" />
    "#,
    "expand" => r#"
        <path d="m15 15 6 6" />
        <path d="m15 9 6-6" />
        <path d="M21 16v5h-5" />
        <path d="M21 8V3h-5" />
        <path d="M3 16v5h5" />
        <path d="m3 21 6-6" />
        <path d="M3 8V3h5" />
        <path d="M9 9 3 3" />
    "#,
    "file-down" => r#"
        <path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0
            0 1 20 8v12a2 2 0 0 1-2 2z" />
        <path d="M14 2v5a1 1 0 0 0 1 1h5" />
        <path d="M12 18v-6" />
        <path d="m9 15 3 3 3-3" />
    "#,
    "flag" => r#"
        <path d="M4 22V4a1 1 0 0 1 .4-.8A6 6 0 0 1 8 2c3 0 5 2 7.333 2q2 0 3.067-.8A1 1 0 0 1 20
            4v10a1 1 0 0 1-.4.8A6 6 0 0 1 16 16c-3 0-5-2-8-2a6 6 0 0 0-4 1.528" />
    "#,
    "folder" => r#"
        <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93
            3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />
    "#,
    "folder-plus" => r#"
        <path d="M12 10v6" />
        <path d="M9 13h6" />
        <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93
            3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />
    "#,
    "globe" => r#"
        <circle cx="12" cy="12" r="10" />
        <path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" />
        <path d="M2 12h20" />
    "#,
    "home" => r#"
        <path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8" />
        <path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2
            2H5a2 2 0 0 1-2-2z" />
    "#,
    "inbox" => r#"
        <polyline points="22 12 16 12 14 15 10 15 8 12 2 12" />
        <path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76
            4H7.24a2 2 0 0 0-1.79 1.11" />
    "#,
    "link" => r#"
        <path d="m11 6 1.5-1.5a5 5 0 0 1 8.415 3.51A5 5 0 0 1 19.5 11.5L18 13" />
        <path d="m13 18-1.5 1.5a5 5 0 0 1-8.415-3.51A5 5 0 0 1 4.5 12.5L6 11" />
        <path d="m9 15 6-6" />
    "#,
    "maximize-2" => r#"
        <path d="M15 3h6v6" />
        <path d="m21 3-7 7" />
        <path d="m3 21 7-7" />
        <path d="M9 21H3v-6" />
    "#,
    "menu" => r#"
        <path d="M4 5h16" />
        <path d="M4 12h16" />
        <path d="M4 19h16" />
    "#,
    "minimize-2" => r#"
        <path d="m14 10 7-7" />
        <path d="M20 10h-6V4" />
        <path d="m3 21 7-7" />
        <path d="M4 14h6v6" />
    "#,
    "panel-left" | "panel" => r#"
        <rect width="18" height="18" x="3" y="3" rx="2" />
        <path d="M9 3v18" />
    "#,
    "pencil" => r#"
        <path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5
            0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" />
        <path d="m15 5 4 4" />
    "#,
    "plus" => r#"
        <path d="M5 12h14" />
        <path d="M12 5v14" />
    "#,
    "refresh-cw" | "refresh" => r#"
        <path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" />
        <path d="M21 3v5h-5" />
        <path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" />
        <path d="M8 16H3v5" />
    "#,
    "repeat" => r#"
        <path d="m17 2 4 4-4 4" />
        <path d="M3 11v-1a4 4 0 0 1 4-4h14" />
        <path d="m7 22-4-4 4-4" />
        <path d="M21 13v1a4 4 0 0 1-4 4H3" />
    "#,
    "repeat-2" => r#"
        <path d="m2 9 3-3 3 3" />
        <path d="M13 18H7a2 2 0 0 1-2-2V6" />
        <path d="m22 15-3 3-3-3" />
        <path d="M11 6h6a2 2 0 0 1 2 2v10" />
    "#,
    "rotate-ccw" => r#"
        <path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
        <path d="M3 3v5h5" />
    "#,
    "search" => r#"
        <path d="m21 21-4.34-4.34" />
        <circle cx="11" cy="11" r="8" />
    "#,
    "send" => r#"
        <path d="M10.03 15.76a3 3 0 0 0-1.8-1.8l-5.71-2.08a1 1 0 0 1 .1-1.8l17-7a1 1 0 0 1 1.3
            1.3l-7 17a1 1 0 0 1-1.86-.04z" />
        <path d="M20.7 3.3 9.34 14.66" />
    "#,
    "server" => r#"
        <rect width="20" height="8" x="2" y="2" rx="2" ry="2" />
        <rect width="20" height="8" x="2" y="14" rx="2" ry="2" />
        <line x1="6" x2="6.01" y1="6" y2="6" />
        <line x1="6" x2="6.01" y1="18" y2="18" />
    "#,
    "settings" => r#"
        <path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1
            2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319
            1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34
            2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915" />
        <circle cx="12" cy="12" r="3" />
    "#,
    "share" => r#"
        <path d="M12 2v13" />
        <path d="m16 6-4-4-4 4" />
        <path d="M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8" />
    "#,
    "star" => r#"
        <path d="M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.12 2.12 0 0 0 1.595
            1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.12 2.12 0 0 0-.611 1.878l.882
            5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.12 2.12 0 0 0-1.973 0L6.396 21.01a.53.53 0 0
            1-.77-.56l.881-5.139a2.12 2.12 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1
            .294-.906l5.165-.755a2.12 2.12 0 0 0 1.597-1.16z" />
    "#,
    "sunrise" => r#"
        <path d="M12 3v6" />
        <path d="M16 17a4 4 0 0 0-8 0" />
        <path d="m19.07 9.93-1.41 1.41" />
        <path d="M2 17h2" />
        <path d="M20 17h2" />
        <path d="M22 21H2" />
        <path d="m4.93 9.93 1.41 1.41" />
        <path d="m9 6 3-3 3 3" />
    "#,
    "tag" => r#"
        <path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704
            8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z" />
        <circle cx="7.5" cy="7.5" r=".5" fill="currentColor" />
    "#,
    "tags" => r#"
        <path d="M13.172 2a2 2 0 0 1 1.414.586l6.71 6.71a2.4 2.4 0 0 1 0 3.408l-4.592 4.592a2.4 2.4
            0 0 1-3.408 0l-6.71-6.71A2 2 0 0 1 6 9.172V3a1 1 0 0 1 1-1z" />
        <path d="M2 7v6.172a2 2 0 0 0 .586 1.414l6.71 6.71a2.4 2.4 0 0 0 3.191.193" />
        <circle cx="10.5" cy="6.5" r=".5" fill="currentColor" />
    "#,
    "text" => r#"
        <path d="M21 5H3" />
        <path d="M15 12H3" />
        <path d="M17 19H3" />
    "#,
    "trash" => r#"
        <path d="M10 11v6" />
        <path d="M14 11v6" />
        <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
        <path d="M3 6h18" />
        <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
    "#,
    "trash-2" => r#"
        <path d="M10 11v6" />
        <path d="M14 11v6" />
        <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
        <path d="M3 6h18" />
        <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
    "#,
    "type" => r#"
        <path d="M12 4v16" />
        <path d="M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2" />
        <path d="M9 20h6" />
    "#,
    "undo" => r#"
        <path d="M3 7v6h6" />
        <path d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13" />
    "#,
    "users" => r#"
        <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
        <path d="M16 3.128a4 4 0 0 1 0 7.744" />
        <path d="M22 21v-2a4 4 0 0 0-3-3.87" />
        <circle cx="9" cy="7" r="4" />
    "#,
    "x" | "close" => r#"
        <path d="M18 6 6 18" />
        <path d="m6 6 12 12" />
    "#,
}

const PNG_ASSETS: &[(&str, &[u8])] = &[
    ("icons/sun.png", ICON_SUN_PNG),
    ("icons/hina-square.png", APP_ICON_SQUARE),
    ("icons/hina-round.png", APP_ICON_ROUND),
];

impl AssetSource for HinaAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes = svg_bytes(path).or_else(|| {
            PNG_ASSETS
                .iter()
                .find(|(name, _)| *name == path)
                .map(|(_, data)| *data)
        });
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(SVG_PATHS
            .iter()
            .copied()
            .chain(PNG_ASSETS.iter().map(|(name, _)| *name))
            .map(SharedString::from)
            .collect())
    }
}

pub fn icon(name: &'static str, size_px: f32, color: u32) -> Svg {
    svg().path(name).size(px(size_px)).text_color(rgb(color))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_paths_aliases_and_pngs_resolve() {
        let assets = HinaAssets;
        let svg = assets.load("icons/circle-check-big.svg").unwrap().unwrap();
        let body = std::str::from_utf8(svg.as_ref()).unwrap();
        assert!(body.contains(r#"stroke-width="2.45""#));
        assert!(body.contains("<path "));
        assert_eq!(assets.load("icons/done.svg").unwrap().unwrap(), svg);
        assert!(assets.load("icons/unknown.svg").unwrap().is_none());
        let png = assets.load("icons/hina-round.png").unwrap().unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        for path in assets.list("icons").unwrap() {
            assert!(assets.load(&path).unwrap().is_some(), "missing {path}");
        }
    }
}
