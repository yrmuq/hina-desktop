use crate::ics;
use crate::store::{import_targets, private_project, private_tasks, rows, txt, uid};
use serde_json::{Value as V, json};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ureq::http;
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DavProgress {
    Connecting {
        endpoint: String,
    },
    FindingHome,
    ListingCollections,
    FetchingList {
        index: usize,
        total: usize,
        name: String,
    },
    ParsingList {
        index: usize,
        total: usize,
        name: String,
    },
    LinkingSubtasks {
        total_lists: usize,
    },
}

const MAX_XML_BYTES: u64 = 32_000_000;
const MAX_REDIRECTS: usize = 3;

#[derive(Clone, Debug, Default)]
struct DavCollection {
    href: String,
    name: String,
    color: String,
    is_calendar: bool,
    supports_vtodo: bool,
    has_component_set: bool,
    is_scheduling: bool,
}

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn basic_auth(user: &str, pass: &str) -> String {
    format!("Basic {}", b64_encode(format!("{user}:{pass}").as_bytes()))
}

fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == "https"
        && b.scheme() == "https"
        && b.username().is_empty()
        && b.password().is_none()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

fn normalize_color(raw: &str) -> String {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return format!("#{}", hex.to_ascii_uppercase());
        }
        if hex.len() == 8 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return format!("#{}", hex[..6].to_ascii_uppercase());
        }
    }
    String::new()
}

fn xml_unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        if let Some(semi) = after.find(';') {
            let ent = &after[..semi];
            let decoded = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn reject_unsafe_xml(xml: &str) -> Result<(), String> {
    let upper = xml.to_ascii_uppercase();
    if upper.contains("<!DOCTYPE") || upper.contains("<!ENTITY") {
        return Err("HINA-DESK09 Unsafe XML response rejected".into());
    }
    Ok(())
}

fn local_tag_name(raw_name: &str) -> &str {
    raw_name.rsplit(':').next().unwrap_or(raw_name)
}

/// Extract text content of all elements matching `target_local` (namespace-agnostic).
fn xml_extract_texts(xml: &str, target_local: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut capture_depth: Option<usize> = None;
    let mut buf = String::new();
    let mut i = 0usize;
    let bytes = xml.as_bytes();

    while i < bytes.len() {
        if bytes[i] == b'<' {
            if xml[i..].starts_with("<!--") {
                if let Some(end) = xml[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                }
                break;
            }
            if xml[i..].starts_with("<![CDATA[") {
                if let Some(end) = xml[i + 9..].find("]]>") {
                    if capture_depth.is_some() {
                        buf.push_str(&xml[i + 9..i + 9 + end]);
                    }
                    i += 9 + end + 3;
                    continue;
                }
                break;
            }
            if xml[i..].starts_with("<?") {
                if let Some(end) = xml[i + 2..].find("?>") {
                    i += 2 + end + 2;
                    continue;
                }
                break;
            }
            let Some(close) = xml[i..].find('>') else {
                break;
            };
            let tag_body = xml[i + 1..i + close].trim();
            i += close + 1;
            if let Some(closing) = tag_body.strip_prefix('/') {
                let lname = local_tag_name(closing.trim());
                while let Some(top) = stack.pop() {
                    if capture_depth == Some(stack.len() + 1) {
                        out.push(xml_unescape(&buf));
                        buf.clear();
                        capture_depth = None;
                    }
                    if top.eq_ignore_ascii_case(lname) {
                        break;
                    }
                }
            } else {
                let self_closing = tag_body.ends_with('/');
                let inner = tag_body.trim_end_matches('/').trim();
                let name_end = inner
                    .find(|c: char| c.is_whitespace())
                    .unwrap_or(inner.len());
                let lname = local_tag_name(&inner[..name_end]);
                if !self_closing {
                    stack.push(lname.to_owned());
                    if capture_depth.is_none() && lname.eq_ignore_ascii_case(target_local) {
                        capture_depth = Some(stack.len());
                        buf.clear();
                    }
                }
            }
        } else {
            let next_lt = xml[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
            if capture_depth.is_some() {
                buf.push_str(&xml[i..next_lt]);
            }
            i = next_lt;
        }
    }
    out
}

/// Extract inner XML chunks for each `<...:response>...</...:response>`.
fn xml_split_blocks(xml: &str, block_local: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut i = 0usize;
    let mut start: Option<usize> = None;
    let mut depth = 0usize;
    let bytes = xml.as_bytes();

    while i < bytes.len() {
        if bytes[i] == b'<' {
            if xml[i..].starts_with("<!--") {
                if let Some(end) = xml[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                }
                break;
            }
            if xml[i..].starts_with("<![CDATA[") {
                if let Some(end) = xml[i + 9..].find("]]>") {
                    i += 9 + end + 3;
                    continue;
                }
                break;
            }
            let Some(close) = xml[i..].find('>') else {
                break;
            };
            let tag_body = xml[i + 1..i + close].trim();
            let next_i = i + close + 1;
            if let Some(closing) = tag_body.strip_prefix('/') {
                if local_tag_name(closing.trim()).eq_ignore_ascii_case(block_local) && depth > 0 {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(s) = start.take() {
                            blocks.push(xml[s..i].to_owned());
                        }
                    }
                }
            } else if !tag_body.ends_with('/') {
                let name_end = tag_body
                    .find(|c: char| c.is_whitespace())
                    .unwrap_or(tag_body.len());
                if local_tag_name(&tag_body[..name_end]).eq_ignore_ascii_case(block_local) {
                    if depth == 0 {
                        start = Some(next_i);
                    }
                    depth += 1;
                }
            }
            i = next_i;
        } else {
            i = xml[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
        }
    }
    blocks
}

fn xml_has_tag(xml: &str, target_local: &str) -> bool {
    let mut i = 0usize;
    let bytes = xml.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let Some(close) = xml[i..].find('>') else {
                break;
            };
            let tag_body = xml[i + 1..i + close].trim();
            i += close + 1;
            if tag_body.starts_with('/') || tag_body.starts_with('!') || tag_body.starts_with('?') {
                continue;
            }
            let inner = tag_body.trim_end_matches('/').trim();
            let name_end = inner
                .find(|c: char| c.is_whitespace())
                .unwrap_or(inner.len());
            if local_tag_name(&inner[..name_end]).eq_ignore_ascii_case(target_local) {
                return true;
            }
        } else {
            i = xml[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
        }
    }
    false
}

fn xml_has_vtodo_comp(xml: &str) -> bool {
    let mut i = 0usize;
    let bytes = xml.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let Some(close) = xml[i..].find('>') else {
                break;
            };
            let tag_body = xml[i + 1..i + close].trim();
            i += close + 1;
            if tag_body.starts_with('/') || tag_body.starts_with('!') || tag_body.starts_with('?') {
                continue;
            }
            let inner = tag_body.trim_end_matches('/').trim();
            let name_end = inner
                .find(|c: char| c.is_whitespace())
                .unwrap_or(inner.len());
            if local_tag_name(&inner[..name_end]).eq_ignore_ascii_case("comp") {
                let attrs = inner[name_end..].to_ascii_uppercase();
                if attrs.contains("NAME=\"VTODO\"") || attrs.contains("NAME='VTODO'") {
                    return true;
                }
            }
        } else {
            i = xml[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
        }
    }
    false
}

fn parse_first_href(xml: &str, wrapper_local: &str) -> Option<String> {
    for block in xml_split_blocks(xml, wrapper_local) {
        if let Some(h) = xml_extract_texts(&block, "href")
            .into_iter()
            .map(|s| s.trim().to_owned())
            .find(|s| !s.is_empty())
        {
            return Some(h);
        }
    }
    None
}

fn parse_collections(xml: &str) -> Vec<DavCollection> {
    let mut cols = Vec::new();
    for resp in xml_split_blocks(xml, "response") {
        let Some(href) = xml_extract_texts(&resp, "href")
            .into_iter()
            .map(|s| s.trim().to_owned())
            .find(|s| !s.is_empty())
        else {
            continue;
        };
        let propstats = xml_split_blocks(&resp, "propstat");
        let ok_xml = if !propstats.is_empty() {
            let ok_blocks: Vec<String> = propstats
                .into_iter()
                .filter(|ps| {
                    let sts = xml_extract_texts(ps, "status");
                    sts.is_empty()
                        || sts.iter().any(|s| {
                            s.contains(" 200 ") || s.ends_with(" 200") || s.contains(" 200 OK")
                        })
                })
                .collect();
            if ok_blocks.is_empty() {
                continue;
            }
            ok_blocks.join("\n")
        } else {
            let status_ok = xml_extract_texts(&resp, "status")
                .iter()
                .any(|s| s.contains(" 200 ") || s.ends_with(" 200") || s.contains(" 200 OK"));
            if !status_ok && xml_has_tag(&resp, "status") {
                continue;
            }
            resp.clone()
        };
        let mut col = DavCollection {
            href,
            ..Default::default()
        };
        if let Some(rt) = xml_split_blocks(&ok_xml, "resourcetype").into_iter().next() {
            col.is_calendar = xml_has_tag(&rt, "calendar");
            col.is_scheduling =
                xml_has_tag(&rt, "schedule-inbox") || xml_has_tag(&rt, "schedule-outbox");
        }
        if let Some(name) = xml_extract_texts(&resp, "displayname")
            .into_iter()
            .map(|s| s.trim().to_owned())
            .find(|s| !s.is_empty())
        {
            col.name = name;
        }
        if let Some(color) = xml_extract_texts(&resp, "calendar-color")
            .into_iter()
            .map(|s| normalize_color(&s))
            .find(|s| !s.is_empty())
        {
            col.color = color;
        }
        if let Some(ccs) = xml_split_blocks(&resp, "supported-calendar-component-set")
            .into_iter()
            .next()
        {
            col.has_component_set = true;
            col.supports_vtodo = xml_has_vtodo_comp(&ccs);
        }
        if col.is_calendar && !col.is_scheduling && (!col.has_component_set || col.supports_vtodo) {
            cols.push(col);
        }
    }
    cols
}

fn build_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn read_bounded(resp: &mut http::Response<ureq::Body>) -> Result<String, String> {
    let mut buf = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(MAX_XML_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|_| "HINA-DESK09 Failed reading CalDAV response")?;
    if buf.len() as u64 > MAX_XML_BYTES {
        return Err("HINA-DESK09 CalDAV response exceeds 32 MB limit".into());
    }
    String::from_utf8(buf).map_err(|_| "HINA-DESK09 Invalid UTF-8 in CalDAV response".into())
}

fn dav_request(
    agent: &ureq::Agent,
    method: &str,
    target: &Url,
    auth: &str,
    depth: Option<&str>,
    body: Option<&str>,
) -> Result<(u16, String, Url), String> {
    let mut current = target.clone();
    for _ in 0..=MAX_REDIRECTS {
        if !same_origin(target, &current) {
            return Err("HINA-DESK10 HTTPS required for CalDAV".into());
        }
        let m = http::Method::from_bytes(method.as_bytes())
            .map_err(|_| "HINA-DESK09 Invalid HTTP method")?;
        let mut builder = http::Request::builder()
            .method(m)
            .uri(current.as_str())
            .header("authorization", auth)
            .header("accept", "application/xml, text/xml, text/calendar, */*");
        if let Some(d) = depth {
            builder = builder.header("depth", d);
        }
        let mut resp = if let Some(b) = body {
            let req = builder
                .header("content-type", "application/xml; charset=utf-8")
                .body(b.to_owned())
                .map_err(|_| "HINA-DESK09 Invalid request")?;
            agent.run(req)
        } else {
            let req = builder
                .body(())
                .map_err(|_| "HINA-DESK09 Invalid request")?;
            agent.run(req)
        }
        .map_err(|e| format!("HINA-DESK09 Network error: {e}"))?;

        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let Some(loc) = resp.headers().get("location").and_then(|v| v.to_str().ok()) else {
                return Err(format!("HINA-DESK09 Redirect without Location ({status})"));
            };
            let next = current
                .join(loc)
                .map_err(|_| "HINA-DESK09 Invalid redirect URL")?;
            if !same_origin(&current, &next) {
                return Err("HINA-DESK09 Cross-origin redirect blocked".into());
            }
            current = next;
            continue;
        }
        let text = read_bounded(&mut resp)?;
        return Ok((status, text, current));
    }
    Err("HINA-DESK09 Too many redirects".into())
}

fn validate_server_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("HINA-DESK09 Enter a CalDAV server URL".into());
    }
    let parsed = Url::parse(trimmed).map_err(|_| "HINA-DESK09 Invalid CalDAV URL")?;
    if parsed.scheme() != "https" {
        return Err("HINA-DESK10 HTTPS required for CalDAV".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("HINA-DESK09 Do not embed credentials in URL".into());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("HINA-DESK09 Remove query parameters from CalDAV URL".into());
    }
    Ok(parsed)
}

fn entry_candidates(base: &Url) -> Vec<Url> {
    let mut list = Vec::new();
    let mut push_unique = |u: Url| {
        if !list.iter().any(|x: &Url| x.as_str() == u.as_str()) {
            list.push(u);
        }
    };
    push_unique(base.clone());
    let path = base.path().trim_end_matches('/');
    if !path.ends_with(".php") {
        if let Ok(u) = base.join(&format!("{path}/dav.php/")) {
            push_unique(u);
        }
        if let Ok(u) = base.join(&format!("{path}/cal.php/")) {
            push_unique(u);
        }
    }
    if let Ok(u) = base.join("/.well-known/caldav") {
        push_unique(u);
    }
    list
}

fn fallback_name_from_href(href: &str) -> String {
    href.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("Imported")
        .replace("%20", " ")
        .trim()
        .to_owned()
}

pub fn fetch_preview_with_progress<F>(
    raw_url: &str,
    username: &str,
    password: &str,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<V, String>
where
    F: FnMut(DavProgress),
{
    let is_cancelled = || cancel.is_some_and(|c| c.load(Ordering::Relaxed));
    let base = validate_server_url(raw_url)?;
    if username.trim().is_empty() || password.is_empty() {
        return Err("HINA-DESK09 Username and password are required".into());
    }
    let auth = basic_auth(username.trim(), password);
    let agent = build_agent();

    const DISCOVER_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
  <d:prop>
    <d:current-user-principal/>
    <c:calendar-home-set/>
  </d:prop>
</d:propfind>"#;

    const LIST_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav" xmlns:x="http://apple.com/ns/ical/">
  <d:prop>
    <d:resourcetype/>
    <d:displayname/>
    <x:calendar-color/>
    <c:supported-calendar-component-set/>
  </d:prop>
</d:propfind>"#;

    const REPORT_VTODO_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
  <d:prop>
    <d:getetag/>
    <c:calendar-data/>
  </d:prop>
  <c:filter>
    <c:comp-filter name="VCALENDAR">
      <c:comp-filter name="VTODO"/>
    </c:comp-filter>
  </c:filter>
</c:calendar-query>"#;

    let mut home_url: Option<Url> = None;
    let mut direct_collections: Vec<(Url, DavCollection)> = Vec::new();
    let mut saw_auth_err = false;

    for cand in entry_candidates(&base) {
        if is_cancelled() {
            return Err("cancelled".into());
        }
        on_progress(DavProgress::Connecting {
            endpoint: cand.path().to_owned(),
        });
        let Ok((status, xml, final_url)) = dav_request(
            &agent,
            "PROPFIND",
            &cand,
            &auth,
            Some("0"),
            Some(DISCOVER_XML),
        ) else {
            continue;
        };
        if status == 401 || status == 403 {
            saw_auth_err = true;
            continue;
        }
        if !(200..300).contains(&status) {
            continue;
        }
        if reject_unsafe_xml(&xml).is_err() {
            continue;
        }
        if let Some(h) = parse_first_href(&xml, "calendar-home-set") {
            if let Ok(resolved) = final_url.join(&h) {
                if same_origin(&base, &resolved) {
                    home_url = Some(resolved);
                    break;
                }
            }
        }
        if let Some(p) = parse_first_href(&xml, "current-user-principal") {
            if let Ok(principal_url) = final_url.join(&p) {
                if same_origin(&base, &principal_url) {
                    if is_cancelled() {
                        return Err("cancelled".into());
                    }
                    on_progress(DavProgress::FindingHome);
                    if let Ok((st2, xml2, purl2)) = dav_request(
                        &agent,
                        "PROPFIND",
                        &principal_url,
                        &auth,
                        Some("0"),
                        Some(DISCOVER_XML),
                    ) {
                        if st2 == 401 || st2 == 403 {
                            saw_auth_err = true;
                            continue;
                        }
                        if (200..300).contains(&st2) && reject_unsafe_xml(&xml2).is_ok() {
                            if let Some(h) = parse_first_href(&xml2, "calendar-home-set") {
                                if let Ok(resolved) = purl2.join(&h) {
                                    if same_origin(&base, &resolved) {
                                        home_url = Some(resolved);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        // Fallback: user may have pasted a calendar home or single task list URL directly.
        if is_cancelled() {
            return Err("cancelled".into());
        }
        on_progress(DavProgress::ListingCollections);
        if let Ok((st3, xml3, lurl)) = dav_request(
            &agent,
            "PROPFIND",
            &final_url,
            &auth,
            Some("1"),
            Some(LIST_XML),
        ) {
            if (200..300).contains(&st3) && reject_unsafe_xml(&xml3).is_ok() {
                let cols = parse_collections(&xml3);
                if !cols.is_empty() {
                    for c in cols {
                        if let Ok(cu) = lurl.join(&c.href) {
                            if same_origin(&base, &cu) {
                                direct_collections.push((cu, c));
                            }
                        }
                    }
                    break;
                }
            }
        }
    }

    if let Some(home) = home_url {
        if is_cancelled() {
            return Err("cancelled".into());
        }
        on_progress(DavProgress::ListingCollections);
        let (st, xml, hurl) =
            dav_request(&agent, "PROPFIND", &home, &auth, Some("1"), Some(LIST_XML))?;
        if st == 401 || st == 403 {
            return Err("HINA-DESK09 Invalid username or password".into());
        }
        if !(200..300).contains(&st) {
            return Err(format!(
                "HINA-DESK09 Failed listing task collections (HTTP {st})"
            ));
        }
        reject_unsafe_xml(&xml)?;
        for c in parse_collections(&xml) {
            let Ok(cu) = hurl.join(&c.href) else {
                continue;
            };
            if same_origin(&base, &cu) {
                direct_collections.push((cu, c));
            }
        }
    } else if direct_collections.is_empty() {
        if saw_auth_err {
            return Err("HINA-DESK09 Invalid username or password".into());
        }
        return Err("HINA-DESK09 Could not discover CalDAV calendar home at that URL".into());
    }

    // Deduplicate collections by resolved URL.
    let mut seen_urls = HashSet::new();
    direct_collections
        .retain(|(u, _)| seen_urls.insert(u.as_str().trim_end_matches('/').to_owned()));

    let mut raw_groups: Vec<(String, String, Vec<(V, Option<String>)>, usize)> = Vec::new();
    let mut total_skipped = 0usize;
    let mut warnings: Vec<String> = Vec::new();

    let total_lists = direct_collections.len();
    for (idx, (col_url, col)) in direct_collections.into_iter().enumerate() {
        if is_cancelled() {
            return Err("cancelled".into());
        }
        let list_name = {
            let n = if col.name.is_empty() {
                fallback_name_from_href(&col.href)
            } else {
                col.name.clone()
            };
            n.chars().take(200).collect::<String>()
        };
        on_progress(DavProgress::FetchingList {
            index: idx + 1,
            total: total_lists,
            name: list_name.clone(),
        });
        let mut combined_ical = String::new();
        let mut fetched = false;

        if let Ok((st, xml, _)) = dav_request(
            &agent,
            "REPORT",
            &col_url,
            &auth,
            Some("1"),
            Some(REPORT_VTODO_XML),
        ) {
            if st == 401 || st == 403 {
                return Err("HINA-DESK09 Invalid username or password".into());
            }
            if (200..300).contains(&st) && reject_unsafe_xml(&xml).is_ok() {
                for blob in xml_extract_texts(&xml, "calendar-data") {
                    if !blob.trim().is_empty() {
                        combined_ical.push_str(&blob);
                        if !combined_ical.ends_with('\n') {
                            combined_ical.push('\n');
                        }
                    }
                }
                fetched = true;
            }
        }

        // Fallback for Baikal / SabreDAV ICSExportPlugin if REPORT is unsupported.
        if !fetched {
            if is_cancelled() {
                return Err("cancelled".into());
            }
            let mut export_url = col_url.clone();
            export_url.set_query(Some("export"));
            match dav_request(&agent, "GET", &export_url, &auth, None, None) {
                Ok((st, ical, _))
                    if (200..300).contains(&st) && ical.contains("BEGIN:VCALENDAR") =>
                {
                    combined_ical = ical;
                }
                Ok((st, _, _)) => {
                    warnings.push(format!("Could not fetch list '{list_name}' (HTTP {st})"));
                    continue;
                }
                Err(e) => {
                    warnings.push(format!("Could not fetch list '{list_name}': {e}"));
                    continue;
                }
            }
        }

        if !combined_ical.contains("BEGIN:VTODO") {
            continue;
        }
        on_progress(DavProgress::ParsingList {
            index: idx + 1,
            total: total_lists,
            name: list_name.clone(),
        });
        let (items, skipped, list_warnings) = ics::parse_raw(&combined_ical)?;
        total_skipped += skipped;
        for w in list_warnings {
            warnings.push(format!("{list_name}: {w}"));
        }
        raw_groups.push((list_name, col.color, items, skipped));
    }

    on_progress(DavProgress::LinkingSubtasks {
        total_lists: raw_groups.len(),
    });
    // Link RELATED-TO subtasks globally across all fetched CalDAV lists.
    let (lists, all_tasks, total_subtasks, total_done, link_warnings) =
        ics::resolve_subtasks_grouped(raw_groups);
    warnings.extend(link_warnings);

    Ok(json!({
        "source": "caldav",
        "lists": lists,
        "tasks": all_tasks,
        "skipped": total_skipped,
        "subtasks": total_subtasks,
        "done": total_done,
        "warnings": warnings,
    }))
}

pub fn count_duplicates(state: &V, preview: &V) -> usize {
    let existing: HashSet<String> = private_tasks(state)
        .map(|t| txt(t, "icsUid").to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    let mut seen = existing;
    let mut dups = 0usize;
    let lists = rows(preview, "lists");
    if lists.is_empty() {
        for item in rows(preview, "tasks") {
            let u = txt(item, "icsUid");
            if !u.is_empty() && !seen.insert(u.to_owned()) {
                dups += 1;
            }
        }
    } else {
        for list in lists {
            for item in rows(list, "tasks") {
                let u = txt(item, "icsUid");
                if !u.is_empty() && !seen.insert(u.to_owned()) {
                    dups += 1;
                }
            }
        }
    }
    dups
}

/// Import grouped CalDAV lists, reusing matching root project names and skipping duplicate `icsUid`s.
pub fn include_grouped(state: &mut V, preview: &V) -> (usize, usize) {
    let Some((inbox, date)) = import_targets(state) else {
        return (0, 0);
    };
    let mut uid_to_id: HashMap<String, String> = private_tasks(state)
        .filter_map(|t| {
            let u = txt(t, "icsUid");
            if u.is_empty() {
                None
            } else {
                Some((u.to_owned(), txt(t, "id").to_owned()))
            }
        })
        .collect();
    let mut id_remap: HashMap<String, String> = HashMap::new();
    let mut id_to_proj: HashMap<String, String> = private_tasks(state)
        .map(|t| (txt(t, "id").to_owned(), txt(t, "project").to_owned()))
        .collect();
    let mut name_to_project: HashMap<String, String> = HashMap::new();
    for p in rows(state, "projects") {
        if !private_project(state, p) || !txt(p, "parent").is_empty() {
            continue;
        }
        let nm = txt(p, "name").trim().to_lowercase();
        if !nm.is_empty() && nm != "inbox" && nm != "date" {
            name_to_project.insert(nm, txt(p, "id").to_owned());
        }
    }

    let online = state["id"] != "local";
    let mut added_tasks = 0usize;
    let mut added_projects = 0usize;
    let mut new_tasks = Vec::new();
    let mut new_projects = Vec::new();
    let mut create_queue = Vec::new();
    let mut pending_queue = Vec::new();

    for list in rows(preview, "lists") {
        let items = rows(list, "tasks");
        if items.is_empty() {
            continue;
        }
        let raw_name = txt(list, "name").trim();
        let norm_name = raw_name.to_lowercase();
        let target_project = if norm_name.is_empty()
            || norm_name == "inbox"
            || norm_name == "входящие"
            || norm_name == "date"
        {
            inbox.clone()
        } else if let Some(pid) = name_to_project.get(&norm_name) {
            pid.clone()
        } else {
            let pid = uid();
            let color = normalize_color(txt(list, "color"));
            let mut proj = json!({
                "id": pid,
                "name": raw_name.chars().take(200).collect::<String>(),
                "icon": "",
                "color": color,
                "sortOrder": format!("n{:06}", rows(state, "projects").len() + new_projects.len())
            });
            name_to_project.insert(norm_name, pid.clone());
            if online {
                create_queue.push(proj.clone());
                proj["owner"] = json!(txt(state, "id").rsplit('|').next());
                proj["shared"] = json!(false);
            }
            new_projects.push(proj);
            added_projects += 1;
            pid
        };

        for item in items {
            let orig_id = txt(item, "id").to_owned();
            let ics_uid = txt(item, "icsUid");
            if !ics_uid.is_empty() {
                if let Some(existing_id) = uid_to_id.get(ics_uid) {
                    id_remap.insert(orig_id, existing_id.clone());
                    continue;
                }
                uid_to_id.insert(ics_uid.to_owned(), orig_id.clone());
            }
            let mut b = item.clone();
            let raw_par = txt(&b, "parent").to_owned();
            let eff_par = id_remap.get(&raw_par).cloned().unwrap_or(raw_par);
            let eff_proj = if !eff_par.is_empty() {
                if let Some(pp) = id_to_proj.get(&eff_par) {
                    b["parent"] = json!(eff_par);
                    pp.clone()
                } else {
                    if let Some(o) = b.as_object_mut() {
                        o.remove("parent");
                    }
                    target_project.clone()
                }
            } else if target_project == inbox && !txt(item, "day").is_empty() {
                date.clone()
            } else {
                target_project.clone()
            };
            b["project"] = json!(eff_proj);
            id_to_proj.insert(orig_id, eff_proj);
            if online {
                pending_queue.push(json!({"mutation": uid(), "body": b, "privateOnly":true}));
            }
            new_tasks.push(b);
            added_tasks += 1;
        }
    }

    if !state["projects"].is_array() {
        state["projects"] = json!([]);
    }
    if !state["tasks"].is_array() {
        state["tasks"] = json!([]);
    }
    if let Some(arr) = state["projects"].as_array_mut() {
        arr.extend(new_projects);
    }
    if let Some(arr) = state["tasks"].as_array_mut() {
        arr.extend(new_tasks);
    }
    if online {
        if !state["create"].is_array() {
            state["create"] = json!([]);
        }
        if !state["pending"].is_array() {
            state["pending"] = json!([]);
        }
        if let Some(arr) = state["create"].as_array_mut() {
            arr.extend(create_queue);
        }
        if let Some(arr) = state["pending"].as_array_mut() {
            arr.extend(pending_queue);
        }
    }
    (added_projects, added_tasks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_baikal_multistatus_and_filters_vtodo_collections() {
        let xml = r#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:" xmlns:cal="urn:ietf:params:xml:ns:caldav" xmlns:x="http://apple.com/ns/ical/">
  <d:response>
    <d:href>/dav.php/calendars/alice/work/</d:href>
    <d:propstat><d:prop>
      <d:resourcetype><d:collection/><cal:calendar/></d:resourcetype>
      <d:displayname>Work &amp; Ops</d:displayname>
      <x:calendar-color>#336699ff</x:calendar-color>
      <cal:supported-calendar-component-set><cal:comp name="VTODO"/></cal:supported-calendar-component-set>
    </d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>
  </d:response>
  <d:response>
    <d:href>/dav.php/calendars/alice/events/</d:href>
    <d:propstat><d:prop>
      <d:resourcetype><d:collection/><cal:calendar/></d:resourcetype>
      <d:displayname>Birthdays</d:displayname>
      <cal:supported-calendar-component-set><cal:comp name="VEVENT"/></cal:supported-calendar-component-set>
    </d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>
  </d:response>
</d:multistatus>"#;
        let cols = parse_collections(xml);
        assert_eq!(cols.len(), 1);
        assert_eq!(cols[0].name, "Work & Ops");
        assert_eq!(cols[0].color, "#336699");
        assert_eq!(cols[0].href, "/dav.php/calendars/alice/work/");
    }

    #[test]
    fn rejects_xxe_doctype_and_embedded_url_credentials() {
        assert!(reject_unsafe_xml("<!DOCTYPE foo [<!ENTITY x 'y'>]>").is_err());
        assert!(validate_server_url("https://user:pass@example.com/dav.php/").is_err());
        assert!(validate_server_url("ftp://example.com").is_err());
        assert!(validate_server_url("http://example.com").is_err());
        let base = Url::parse("https://example.com").unwrap();
        assert!(!same_origin(
            &base,
            &Url::parse("http://example.com").unwrap()
        ));
        assert!(!same_origin(
            &base,
            &Url::parse("https://user@example.com").unwrap()
        ));
        assert!(validate_server_url("https://baikal.example.org/dav.php/").is_ok());
    }

    #[test]
    fn private_import_avoids_shared_names_bindings_and_parent_matches() {
        let mut state = crate::store::empty();
        state["id"] = json!("srv|u");
        state["projects"] = json!([
            {"id":"i","name":"inbox","owner":"u","shared":false},
            {"id":"d","name":"date","owner":"u","shared":false},
            {"id":"s","name":"Work","owner":"u","shared":true}
        ]);
        state["preferences"] = json!({"inboxProject":"s","dateProject":"s"});
        state["tasks"] = json!([{"id":"s-task","project":"s","icsUid":"uid"}]);
        let preview = json!({"lists":[
            {"name":"Work","tasks":[{"id":"p","icsUid":"uid"},{"id":"c","parent":"p","icsUid":"child"}]},
            {"name":"Inbox","tasks":[{"id":"a","day":"2026-12-21"},{"id":"b"}]}
        ]});
        let unchanged = state.clone();
        assert_eq!(include_grouped(&mut state, &preview), (0, 0));
        assert_eq!(state, unchanged);
        state["supportsPrivateOnly"] = json!(true);
        assert_eq!(include_grouped(&mut state, &preview), (1, 4));
        let commands = rows(&state, "pending");
        assert!(
            commands
                .iter()
                .all(|c| c["privateOnly"] == true && c["body"]["project"] != "s")
        );
        assert_eq!(
            commands[0]["body"]["project"],
            commands[1]["body"]["project"]
        );
        assert_eq!(commands[1]["body"]["parent"], "p");
        assert_eq!(commands[2]["body"]["project"], "d");
        assert_eq!(commands[3]["body"]["project"], "i");
        assert_eq!(count_duplicates(&state, &preview), 2);
        crate::ics::include(
            &mut state,
            &json!({"tasks":[{"id":"ics","parent":"s-task"}]}),
        );
        assert_eq!(state["pending"][4]["body"]["project"], "i");
        assert!(state["pending"][4]["body"].get("parent").is_none());
        assert_eq!(state["pending"][4]["privateOnly"], true);
    }

    #[test]
    fn reuses_existing_projects_and_skips_duplicate_uids() {
        let mut state = crate::store::empty();
        state["projects"].as_array_mut().unwrap().push(json!({
            "id": "p-work",
            "name": "Work",
            "icon": "",
            "sortOrder": "c"
        }));
        let preview = json!({
            "lists": [
                {
                    "name": "work",
                    "color": "#112233",
                    "tasks": [
                        {"id": "t1", "icsUid": "u1", "title": "First"},
                        {"id": "t2", "icsUid": "u1", "title": "Dup"}
                    ]
                },
                {
                    "name": "Home",
                    "color": "#445566",
                    "tasks": [
                        {"id": "t3", "icsUid": "u2", "title": "Vacuum"}
                    ]
                }
            ]
        });
        assert_eq!(include_grouped(&mut state, &preview), (1, 2));
        assert_eq!(count_duplicates(&state, &preview), 3);
        assert_eq!(include_grouped(&mut state, &preview), (0, 0));
        assert_eq!(rows(&state, "tasks")[0]["project"], "p-work");
        assert_ne!(rows(&state, "tasks")[1]["project"], "p-work");
    }
}
