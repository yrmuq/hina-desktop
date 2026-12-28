use gpui::{AssetSource, Result, SharedString, Styled, Svg, px, rgb, svg};
use std::borrow::Cow;

pub struct HinaAssets;

const ICON_SUN_PNG: &[u8] = include_bytes!("../assets/sun.png");
pub const APP_ICON_SQUARE: &[u8] = include_bytes!("../assets/icon-square.png");
pub const APP_ICON_ROUND: &[u8] = include_bytes!("../assets/icon-round.png");

// Lucide and custom controls. See assets/NOTICE for licenses.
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
    "clock" => r#"
        <circle cx="12" cy="12" r="10" />
        <path d="M12 6v6l4 2" />
    "#,
    "arrow-turn-down-right" => r#"<path d="M4 4v8a4 4 0 0 0 4 4h12m-5-5 5 5-5 5" />"#,
    "alarm-clock" => r#"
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
    "arrow-down-wide-narrow" => r#"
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
    "panel-left" => r#"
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
    "minimize" => r#"<path d="M7 17h10" />"#,
    "maximize" => r#"<path d="M6 11v7h7l-7-7zM18 13V6h-7l7 7z" fill="black" stroke-width="1" />"#,
    "restore" => r#"<path d="M9 8V5h10v10h-3M5 9h10v10H5z" stroke-width="2" />"#,
    "arrow-right" => r#"<path d="M4 12h16m-7-7 7 7-7 7" />"#,
    "arrow-down" => r#"<path d="M12 4v16m7-7-7 7-7-7" />"#,
    "chevron-up" => r#"<path d="m6 15 6-6 6 6" />"#,
    "paper" => r#"<path d="M5 2h9l5 5v15H5zM14 2v5h5" stroke-width="2" />"#,
    "paperclip" => r#"<path d="m20 11-9 9a6 6 0 0 1-8-9l9-9a4 4 0 0 1 6 6l-9 9a2 2 0 0 1-3-3l9-9" stroke-width="2" />"#,
    "palette" => r#"
        <path d="M12 22A10 10 0 1 1 22 12c0 3-2 4-5 4h-2c-2 0-3 1-2 3s0 3-1 3Z" stroke-width="2"/>
        <path d="M6 12h.1M9 7h.1M14 6h.1M18 10h.1" />
    "#,
    "x" | "close" => r#"
        <path d="M18 6 6 18" />
        <path d="m6 6 12 12" />
    "#,
}

// Symbolic icons from Planlet (see assets/NOTICE). Keep their 16-unit viewBox
// and filled contours separate from the 24-unit stroked controls above.
macro_rules! symbol {
    ($name:literal, $body:literal) => {
        (
            concat!("icons/", $name, ".svg"),
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">"#,
                $body,
                "</svg>"
            )
            .as_bytes(),
        )
    };
}

const EMBEDDED_ASSETS: &[(&str, &[u8])] = &[
    symbol!(
        "mailbox",
        r#"
        <path d="m2.188 2c-1.207 0-2.188 0.801-2.188 2v9.977c0 1.203 0.98 2 2.188 2h11.625c1.207 0 2.188-1.016 2.188-2.219v-9.539c0-1.199-0.98-2.219-2.188-2.219zm-0.188 2h12v10h-12z"/>
        <path d="m1 8v1h3.625c0.023 0.301-0.008 0.605 0.301 1.223c0.438 0.871 1.406 1.777 3.074 1.777s2.637-0.906 3.07-1.777c0.309-0.617 0.281-0.922 0.305-1.223h2.625v-1h-3.5v0.5s-0.008 0.648-0.324 1.277c-0.312 0.629-0.844 1.223-2.176 1.223s-1.863-0.594-2.18-1.223c-0.312-0.629-0.32-1.277-0.32-1.277v-0.5z"/>
    "#
    ),
    symbol!(
        "month",
        r#"
        <path d="m4 0v1c-1.645 0-3 1.355-3 3v8c0 1.645 1.355 3 3 3h8c1.645 0 3-1.355 3-3v-8c0-1.645-1.355-3-3-3v-1h-1v1h-6v-1zm-1 6h10v6c0 0.57-0.43 1-1 1h-8c-0.57 0-1-0.43-1-1zm1 1v2h2v-2zm3 0v2h2v-2zm3 0v2h2v-2zm-6 3v2h2v-2zm3 0v2h2v-2z"/>
    "#
    ),
    symbol!(
        "check-round",
        r#"
        <path d="m9.492 0.141c-0.852-0.164-1.723-0.184-2.574-0.066c-1.699 0.23-3.328 1.008-4.602 2.293c-2.547 2.566-3.051 6.539-1.23 9.664c1.824 3.121 5.531 4.637 9.02 3.684c3.488-0.949 5.906-4.133 5.891-7.75c0-0.551-0.453-1-1.004-0.996c-0.551 0.004-0.996 0.453-0.996 1.004c0.016 2.723-1.793 5.098-4.418 5.816c-2.625 0.715-5.391-0.418-6.762-2.766c-1.371-2.352-0.996-5.316 0.922-7.25c1.914-1.93 4.875-2.336 7.238-0.984c0.477 0.273 1.09 0.109 1.363-0.371c0.273-0.48 0.109-1.09-0.371-1.367c-0.785-0.445-1.621-0.75-2.477-0.91z"/>
        <path d="m15.754 3.656c0.176-0.199 0.262-0.461 0.246-0.723c-0.02-0.266-0.141-0.512-0.34-0.688c-0.199-0.176-0.461-0.266-0.727-0.246c-0.266 0.016-0.512 0.141-0.688 0.34l-6.297 7.195l-2.242-2.246c-0.391-0.391-1.023-0.391-1.414 0c-0.188 0.188-0.293 0.445-0.293 0.711s0.105 0.52 0.293 0.707l3 3c0.195 0.195 0.465 0.301 0.742 0.293c0.277-0.012 0.535-0.133 0.719-0.344z"/>
    "#
    ),
    symbol!(
        "star-outline",
        r#"
        <path d="m7.977 0.164l-2.457 4.93l-5.461 0.84l3.93 3.863l-0.887 5.449l4.887-2.547l4.91 2.531l-0.332-1.969l-0.578-3.469l3.922-3.883l-5.449-0.816zm0.008 4.465l1.156 2.289l2.523 0.379l-1.82 1.805l0.422 2.52l-2.281-1.176l-2.266 1.18l0.414-2.531l-1.824-1.789l2.539-0.391z"/>
    "#
    ),
    symbol!(
        "tag-outline",
        r#"
        <path d="m6 4.5c0 0.828-0.672 1.5-1.5 1.5s-1.5-0.672-1.5-1.5s0.672-1.5 1.5-1.5s1.5 0.672 1.5 1.5z"/>
        <path d="m0 7.09c0 0.848 0.336 1.66 0.938 2.262l5.383 5.383c0.93 0.934 2.43 0.934 3.359 0l4.965-4.965c0.98-0.98 0.98-2.559 0-3.539l-5.418-5.418c-0.52-0.52-1.227-0.812-1.961-0.812h-3.266c-2.215 0-4 1.785-4 4zm4-5.09h3.266c0.207 0 0.402 0.082 0.547 0.227l5.418 5.418c0.191 0.191 0.191 0.52 0 0.711l-4.965 4.965c-0.145 0.145-0.387 0.145-0.531 0l-5.383-5.383c-0.227-0.227-0.352-0.531-0.352-0.848v-3.09c0-1.098 0.902-2 2-2z"/>
    "#
    ),
    symbol!(
        "plus-large",
        r#"
        <path d="m7 1v6h-6v2h6v6h2v-6h6v-2h-6v-6z"/>
    "#
    ),
    symbol!(
        "panel",
        r#"
        <path d="m9.5 14v-12h5v12z" fill-opacity="0.34902"/>
        <path d="m13 1c1.645 0 3 1.355 3 3v8c0 1.645-1.355 3-3 3h-10c-1.645 0-3-1.355-3-3v-8c0-1.645 1.355-3 3-3zm0 2h-10c-0.57 0-1 0.43-1 1v8c0 0.57 0.43 1 1 1h10c0.57 0 1-0.43 1-1v-8c0-0.57-0.43-1-1-1z"/>
        <path d="m10 2h-1v12h1z"/>
    "#
    ),
    symbol!(
        "panel-open",
        r#"
        <path d="m6.5 14v-12h-5v12z" fill-opacity="0.34902"/>
        <path d="m3 1c-1.645 0-3 1.355-3 3v8c0 1.645 1.355 3 3 3h10c1.645 0 3-1.355 3-3v-8c0-1.645-1.355-3-3-3zm0 2h10c0.57 0 1 0.43 1 1v8c0 0.57-0.43 1-1 1h-10c-0.57 0-1-0.43-1-1v-8c0-0.57 0.43-1 1-1z"/>
        <path d="m6 2h1v12h-1z"/>
    "#
    ),
    symbol!(
        "sort",
        r#"
        <path d="m13 0c0.551 0 1 0.449 1 1v11h2v1h-0.008c0.004 0.266-0.102 0.52-0.285 0.707l-2 2c-0.391 0.391-1.023 0.391-1.414 0l-2-2c-0.184-0.188-0.289-0.441-0.289-0.707h-0.004v-1h2v-11c0-0.551 0.449-1 1-1z"/>
        <path d="m9.5 10c0.277 0 0.5-0.223 0.5-0.5v-1c0-0.277-0.223-0.5-0.5-0.5h-5c-0.277 0-0.5 0.223-0.5 0.5v1c0 0.277 0.223 0.5 0.5 0.5zm0-3c0.277 0 0.5-0.223 0.5-0.5v-1c0-0.277-0.223-0.5-0.5-0.5h-7c-0.277 0-0.5 0.223-0.5 0.5v1c0 0.277 0.223 0.5 0.5 0.5zm0-3c0.277 0 0.5-0.223 0.5-0.5v-1c0-0.277-0.223-0.5-0.5-0.5h-9c-0.277 0-0.5 0.223-0.5 0.5v1c0 0.277 0.223 0.5 0.5 0.5z"/>
    "#
    ),
    ("icons/sun.png", ICON_SUN_PNG),
    ("icons/hina-square.png", APP_ICON_SQUARE),
    ("icons/hina-round.png", APP_ICON_ROUND),
];

impl AssetSource for HinaAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes = svg_bytes(path).or_else(|| {
            EMBEDDED_ASSETS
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
            .chain(EMBEDDED_ASSETS.iter().map(|(name, _)| *name))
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
