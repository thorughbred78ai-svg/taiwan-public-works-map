// Taiwan public works map & construction status platform
// (taiwan-public-works-map).
//
// Live-integrated open data (no API key, tested 2026-12-25):
//   - New Taipei City road excavation works (data.ntpc.gov.tw dataset
//     96b6101b-c033-4834-8bd5-e312651db7a0, JSON API, daily): project name,
//     site address, district, case type, approved period, supervising agency,
//     contractor company name, TWD97 coordinates, permit status.
// Sources that could not be integrated as a stable no-key API are listed in
// /api/sources with their tested status and an official link instead of
// fabricated data (PCC public-works summary search / tender search /
// citizen oversight, Taipei today
// construction, Taichung traffic-maintenance & road excavation, Taoyuan and
// Kaohsiung road excavation).
//
// Privacy: personal fields in the source (contact person names, phone /
// mobile numbers of contractor and applicant) are discarded at parse time
// and never stored or returned. Only company / agency names are kept.
//
// Construction status (ongoing / not started / ended) is derived from the
// approved start/end dates versus today (Asia/Taipei); it is not an official
// progress percentage and is labelled as derived in the UI and API.
//
// v1.3.0: OGC API - Features (/ogc), WFS 2.0 (/wfs) and WMS 1.3.0 (/wms)
// over four collections split by derived status (all / ongoing / future /
// ended); see the OGC section below.
//
// This is an unofficial platform, not affiliated with the Public Construction
// Commission or any local government. Results are for reference and must not
// be the sole basis for administrative decisions. To report a defect, use
// the official citizen-oversight channel (0800-009-609) or local 1999.

#[cfg(feature = "mimalloc")]
service_core::define_global_allocator!();

use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Json},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

const INDEX: &str = include_str!("index.html");
const NTPC_URL: &str =
    "https://data.ntpc.gov.tw/api/datasets/96b6101b-c033-4834-8bd5-e312651db7a0/json";
const CACHE_SECS: u64 = 1800;
const MAP_LIMIT: usize = 3000;
const TABLE_LIMIT: usize = 300;

#[derive(Clone, Debug, Serialize)]
pub struct Work {
    pub id: String,
    pub name: String,       // 工程名稱 constname
    pub county: String,     // 新北市
    pub district: String,   // 行政區
    pub village: String,    // 里
    pub address: String,    // 施工地點 digsite
    pub case_type: String,  // 案件類別 casetype
    pub agency: String,     // 申請/主辦單位 supervise (agency name only)
    pub contractor: String, // 施工廠商公司名稱 constructionunit
    pub exam_unit: String,  // 核准路權機關 examunit
    pub start: String,      // YYYY-MM-DD (converted from ROC)
    pub end: String,        // YYYY-MM-DD
    pub work_period: String,
    pub permit_status: String, // statdesc, e.g. 已核發許可證
    pub status: String,        // derived: ongoing | future | ended | unknown
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub source: String, // ntpc-road-excavation
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Civil date (y, m, d) for days since Unix epoch (Howard Hinnant algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    tw_data_utils::civil_from_days(z)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    tw_data_utils::days_from_civil(y, m, d)
}

/// Today in Asia/Taipei as days since epoch.
fn today_taipei_days() -> i64 {
    ((now_secs() as i64) + 8 * 3600).div_euclid(86_400)
}

fn iso_of_days(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// ROC date string "1111212" (yyyMMdd) -> days since epoch.
fn roc_to_days(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.len() != 7 || !s.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let roc: i64 = s[0..3].parse().ok()?;
    let m: u32 = s[3..5].parse().ok()?;
    let d: u32 = s[5..7].parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(roc + 1911, m, d))
}

fn derive_status(start: Option<i64>, end: Option<i64>, today: i64) -> &'static str {
    match (start, end) {
        (Some(a), Some(b)) if a <= today && today <= b => "ongoing",
        (Some(a), _) if a > today => "future",
        (_, Some(b)) if b < today => "ended",
        _ => "unknown",
    }
}

/// TWD97 TM2 (GRS80, central meridian 121E, k0=0.9999, false easting
/// 250000 m) -> WGS84 (lat, lng). Standard inverse transverse Mercator.
fn twd97_to_wgs84(x: f64, y: f64) -> Option<(f64, f64)> {
    if !(100_000.0..=450_000.0).contains(&x) || !(2_300_000.0..=2_900_000.0).contains(&y) {
        return None;
    }
    let a = 6_378_137.0_f64;
    let b = 6_356_752.314_245_f64;
    let k0 = 0.9999_f64;
    let dx = 250_000.0_f64;
    let e2 = 1.0 - (b * b) / (a * a);
    let e = e2.sqrt();
    let m = y / k0;
    let mu = m / (a * (1.0 - e2 / 4.0 - 3.0 * e2 * e2 / 64.0 - 5.0 * e2.powi(3) / 256.0));
    let e1 = (1.0 - (1.0 - e2).sqrt()) / (1.0 + (1.0 - e2).sqrt());
    let fp = mu
        + (3.0 * e1 / 2.0 - 27.0 * e1.powi(3) / 32.0) * (2.0 * mu).sin()
        + (21.0 * e1 * e1 / 16.0 - 55.0 * e1.powi(4) / 32.0) * (4.0 * mu).sin()
        + (151.0 * e1.powi(3) / 96.0) * (6.0 * mu).sin()
        + (1097.0 * e1.powi(4) / 512.0) * (8.0 * mu).sin();
    let ep2 = e2 / (1.0 - e2);
    let c1 = ep2 * fp.cos().powi(2);
    let t1 = fp.tan().powi(2);
    let n1 = a / (1.0 - e2 * fp.sin().powi(2)).sqrt();
    let r1 = a * (1.0 - e2) / (1.0 - e2 * fp.sin().powi(2)).powf(1.5);
    let d = (x - dx) / (n1 * k0);
    let lat = fp
        - (n1 * fp.tan() / r1)
            * (d * d / 2.0
                - (5.0 + 3.0 * t1 + 10.0 * c1 - 4.0 * c1 * c1 - 9.0 * ep2) * d.powi(4) / 24.0
                + (61.0 + 90.0 * t1 + 298.0 * c1 + 45.0 * t1 * t1 - 252.0 * ep2 - 3.0 * c1 * c1)
                    * d.powi(6)
                    / 720.0);
    let lng = 121.0_f64.to_radians()
        + (d - (1.0 + 2.0 * t1 + c1) * d.powi(3) / 6.0
            + (5.0 - 2.0 * c1 + 28.0 * t1 - 8.0 * ep2 + 8.0 * c1 * c1 + 24.0 * t1 * t1
                - 4.0 * ep2)
                * d.powi(5)
                / 120.0)
            / fp.cos();
    let _ = e;
    Some((lat.to_degrees(), lng.to_degrees()))
}

fn s(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(t)) => t.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// Parse one NTPC record. Personal fields (construction_man,
/// construction_*tel*, supervise_man, supervise_*tel*) are never read.
fn parse_ntpc(v: &Value, today: i64) -> Option<Work> {
    let name = s(v, "constname");
    if name.is_empty() {
        return None;
    }
    let start_d = roc_to_days(&s(v, "casestartdate_yyymmddroc"));
    let end_d = roc_to_days(&s(v, "caseenddate_yyymmddroc"));
    let x: f64 = s(v, "twd97x").parse().unwrap_or(0.0);
    let y: f64 = s(v, "twd97y").parse().unwrap_or(0.0);
    let (lat, lng) = match twd97_to_wgs84(x, y) {
        Some((la, ln)) => (
            Some((la * 1e6).round() / 1e6),
            Some((ln * 1e6).round() / 1e6),
        ),
        None => (None, None),
    };
    Some(Work {
        id: s(v, "caseid"),
        name,
        county: "新北市".to_string(),
        district: s(v, "district"),
        village: s(v, "village"),
        address: s(v, "digsite"),
        case_type: s(v, "casetype"),
        agency: s(v, "supervise"),
        contractor: s(v, "constructionunit"),
        exam_unit: s(v, "examunit"),
        start: start_d.map(iso_of_days).unwrap_or_default(),
        end: end_d.map(iso_of_days).unwrap_or_default(),
        work_period: s(v, "workperiod"),
        permit_status: s(v, "statdesc"),
        status: derive_status(start_d, end_d, today).to_string(),
        lat,
        lng,
        source: "ntpc-road-excavation".to_string(),
    })
}

#[derive(Clone, Default)]
struct Cache {
    fetched_at: u64,
    works: Vec<Work>,
    total_upstream: usize,
}

#[derive(Clone, Default)]
struct AppState {
    cache: Arc<RwLock<Cache>>,
}

fn fetch_ntpc() -> Result<Vec<Work>, String> {
    let today = today_taipei_days();
    let mut works = Vec::new();
    for page in 0..3 {
        let url = format!("{NTPC_URL}?page={page}&size=3000");
        // IPv4 only: the upstream AAAA route timed out in live tests
        // (2026-12-25, ~87 s stall) while IPv4 answered in <6 s.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .ip_family(ureq::config::IpFamily::Ipv4Only)
            .timeout_global(Some(std::time::Duration::from_secs(120)))
            .build()
            .into();
        let mut resp = agent
            .get(&url)
            .header(
                "User-Agent",
                concat!(
                    "taiwan-public-works-map/",
                    env!("CARGO_PKG_VERSION"),
                    " (open data client)"
                ),
            )
            .call()
            .map_err(|e| format!("upstream request failed: {e}"))?;
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("upstream read failed: {e}"))?;
        let arr: Vec<Value> =
            serde_json::from_str(&body).map_err(|e| format!("upstream JSON parse failed: {e}"))?;
        let n = arr.len();
        works.extend(arr.iter().filter_map(|v| parse_ntpc(v, today)));
        if n < 3000 {
            break;
        }
    }
    if works.is_empty() {
        return Err("upstream returned no records".to_string());
    }
    Ok(works)
}

fn get_works(state: &AppState, refresh: bool) -> Result<(Vec<Work>, u64, usize), String> {
    {
        let c = state.cache.read().unwrap();
        if !refresh && !c.works.is_empty() && now_secs().saturating_sub(c.fetched_at) < CACHE_SECS {
            return Ok((c.works.clone(), c.fetched_at, c.total_upstream));
        }
    }
    let works = fetch_ntpc()?;
    let total = works.len();
    let fetched_at = now_secs();
    {
        let mut c = state.cache.write().unwrap();
        c.fetched_at = fetched_at;
        c.total_upstream = total;
        c.works = works.clone();
    }
    Ok((works, fetched_at, total))
}

#[derive(Deserialize, Default)]
struct WorksQuery {
    q: Option<String>,
    district: Option<String>,
    #[serde(rename = "type")]
    case_type: Option<String>,
    status: Option<String>,
    refresh: Option<String>,
}

fn filter_works(works: &[Work], query: &WorksQuery) -> Vec<Work> {
    let q = query.q.clone().unwrap_or_default().trim().to_lowercase();
    let district = query.district.clone().unwrap_or_default();
    let case_type = query.case_type.clone().unwrap_or_default();
    let status = query
        .status
        .clone()
        .unwrap_or_else(|| "ongoing".to_string());
    works
        .iter()
        .filter(|w| {
            (status == "all" || w.status == status)
                && (district.is_empty() || w.district == district)
                && (case_type.is_empty() || w.case_type == case_type)
                && (q.is_empty()
                    || w.name.to_lowercase().contains(&q)
                    || w.address.to_lowercase().contains(&q)
                    || w.agency.to_lowercase().contains(&q)
                    || w.contractor.to_lowercase().contains(&q)
                    || w.district.contains(&q))
        })
        .cloned()
        .collect()
}

fn stats(works: &[Work]) -> Value {
    let mut by_status: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_type: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_district: BTreeMap<String, usize> = BTreeMap::new();
    for w in works {
        *by_status.entry(w.status.clone()).or_default() += 1;
        *by_type.entry(w.case_type.clone()).or_default() += 1;
        *by_district.entry(w.district.clone()).or_default() += 1;
    }
    let mut districts: Vec<(String, usize)> = by_district.into_iter().collect();
    districts.sort_by(|a, b| b.1.cmp(&a.1));
    json!({
        "by_status": by_status,
        "by_type": by_type,
        "top_districts": districts.iter().take(15).map(|(k, v)| json!({"district": k, "count": v})).collect::<Vec<_>>(),
        "districts_all": districts.iter().map(|(k, v)| json!({"district": k, "count": v})).collect::<Vec<_>>(),
        "with_coords": works.iter().filter(|w| w.lat.is_some()).count(),
    })
}

async fn works_handler(
    State(state): State<AppState>,
    Query(query): Query<WorksQuery>,
) -> impl IntoResponse {
    touch_activity();
    let refresh = query.refresh.as_deref() == Some("1");
    let state2 = state.clone();
    let fetched = tokio::task::spawn_blocking(move || get_works(&state2, refresh))
        .await
        .unwrap_or_else(|e| Err(format!("fetch task failed: {e}")));
    match fetched {
        Ok((all, fetched_at, total)) => {
            let filtered = filter_works(&all, &query);
            let map: Vec<&Work> = filtered.iter().filter(|w| w.lat.is_some()).take(MAP_LIMIT).collect();
            Json(json!({
                "source": "ntpc-road-excavation",
                "source_label_zh": "新北市政府道路挖掘資訊（新北市資料開放平臺）",
                "source_label_en": "New Taipei City road excavation works (NTPC open data)",
                "source_url": "https://data.ntpc.gov.tw/datasets/96b6101b-c033-4834-8bd5-e312651db7a0",
                "fetched_at_unix": fetched_at,
                "today_taipei": iso_of_days(today_taipei_days()),
                "total_upstream": total,
                "matched": filtered.len(),
                "map_points": map.len(),
                "map_truncated": filtered.iter().filter(|w| w.lat.is_some()).count() > MAP_LIMIT,
                "status_note_zh": "施工狀態依核准起訖日期與今日比較推導，非官方進度百分比",
                "status_note_en": "Status is derived from approved start/end dates vs today; it is not an official progress percentage",
                "stats_all": stats(&all),
                "stats_matched": stats(&filtered),
                "works": filtered.iter().take(TABLE_LIMIT).collect::<Vec<_>>(),
                "points": map,
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({"error": e, "hint_zh": "上游開放資料暫時無法取得，請稍後再試或至官方資料集頁面查詢", "hint_en": "Upstream open data unavailable; retry later or use the official dataset page"})),
        )
            .into_response(),
    }
}

fn csv_escape(t: &str) -> String {
    tw_data_utils::csv_escape(t)
}

async fn export_csv(
    State(state): State<AppState>,
    Query(query): Query<WorksQuery>,
) -> impl IntoResponse {
    touch_activity();
    let state2 = state.clone();
    let fetched = tokio::task::spawn_blocking(move || get_works(&state2, false))
        .await
        .unwrap_or_else(|e| Err(format!("fetch task failed: {e}")));
    match fetched {
        Ok((all, _, _)) => {
            let filtered = filter_works(&all, &query);
            let mut out = String::from(
                "id,name,county,district,village,address,case_type,agency,contractor,exam_unit,start,end,permit_status,status_derived,lat,lng,source\n",
            );
            for w in &filtered {
                let row = [
                    w.id.clone(),
                    w.name.clone(),
                    w.county.clone(),
                    w.district.clone(),
                    w.village.clone(),
                    w.address.clone(),
                    w.case_type.clone(),
                    w.agency.clone(),
                    w.contractor.clone(),
                    w.exam_unit.clone(),
                    w.start.clone(),
                    w.end.clone(),
                    w.permit_status.clone(),
                    w.status.clone(),
                    w.lat.map(|v| v.to_string()).unwrap_or_default(),
                    w.lng.map(|v| v.to_string()).unwrap_or_default(),
                    w.source.clone(),
                ];
                out.push_str(
                    &row.iter()
                        .map(|c| csv_escape(c))
                        .collect::<Vec<_>>()
                        .join(","),
                );
                out.push('\n');
            }
            (
                [
                    (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                    (
                        header::CONTENT_DISPOSITION,
                        "attachment; filename=\"public-works.csv\"",
                    ),
                ],
                out,
            )
                .into_response()
        }
        Err(e) => (StatusCode::BAD_GATEWAY, Json(json!({"error": e}))).into_response(),
    }
}

// ---- v1.3.0 OGC API - Features / WFS 2.0 / WMS 1.3.0 ----
//
// Four collections over the live NTPC road-excavation data, split by the
// derived construction status (approved dates vs today, Asia/Taipei):
// all / ongoing / future (not started) / ended. The "all" collection also
// holds any record whose status could not be derived ("unknown"); such
// records appear in no status collection. Absence of a feature never
// means no works exist: coverage is NTPC approved road-excavation cases
// only, and upstream failure returns 502 instead of an empty collection.
// Personal fields are already discarded at parse time (see parse_ntpc),
// so OGC/WFS/WMS outputs carry company/agency names only.
// Pattern follows taiwan-water-hub / taiwan-gis-ai OGC implementations.

/// (collection id, derived status filter, title zh-TW, title en)
const COLLECTIONS: &[(&str, &str, &str, &str)] = &[
    (
        "ntpc-road-excavation",
        "all",
        "新北市道路挖掘（全部）",
        "New Taipei City road excavation works (all)",
    ),
    (
        "ntpc-road-excavation-ongoing",
        "ongoing",
        "新北市道路挖掘（施工中）",
        "New Taipei City road excavation works (ongoing)",
    ),
    (
        "ntpc-road-excavation-future",
        "future",
        "新北市道路挖掘（未開工）",
        "New Taipei City road excavation works (not started)",
    ),
    (
        "ntpc-road-excavation-ended",
        "ended",
        "新北市道路挖掘（已結束）",
        "New Taipei City road excavation works (ended)",
    ),
];
/// Fallback extent (minLon, minLat, maxLon, maxLat) for New Taipei City,
/// used only when a collection has no coordinates to derive one from.
const NTPC_BBOX: (f64, f64, f64, f64) = (121.28, 24.67, 122.01, 25.30);
const OGC_NS: &str = "https://github.com/thorughbred78ai-svg/taiwan-public-works-map";

fn collection_status(id: &str) -> Option<&'static str> {
    COLLECTIONS.iter().find(|c| c.0 == id).map(|c| c.1)
}

fn collection_title(id: &str) -> (&'static str, &'static str) {
    COLLECTIONS
        .iter()
        .find(|c| c.0 == id)
        .map(|c| (c.2, c.3))
        .unwrap_or(("", ""))
}

fn collection_works(works: &[Work], id: &str) -> Vec<Work> {
    let status = collection_status(id).unwrap_or("all");
    works
        .iter()
        .filter(|w| status == "all" || w.status == status)
        .cloned()
        .collect()
}

fn bbox_of(works: &[Work]) -> (f64, f64, f64, f64) {
    let mut bb: Option<(f64, f64, f64, f64)> = None;
    for w in works {
        if let (Some(lat), Some(lng)) = (w.lat, w.lng) {
            bb = Some(match bb {
                None => (lng, lat, lng, lat),
                Some((a, b, c, d)) => (a.min(lng), b.min(lat), c.max(lng), d.max(lat)),
            });
        }
    }
    bb.unwrap_or(NTPC_BBOX)
}

fn collection_json(id: &str, works: &[Work]) -> Value {
    let (zh, en) = collection_title(id);
    let (minx, miny, maxx, maxy) = bbox_of(works);
    json!({"id": id, "title": format!("{en} / {zh}"), "itemType": "feature",
        "description": "NTPC approved road-excavation cases; status derived from approved start/end dates vs today (Asia/Taipei), not an official progress percentage. No feature here never means no works exist. / 新北市道路挖掘核准案件；施工狀態依核准起訖日期推導，非官方進度百分比；查無資料不代表無工程。",
        "crs": ["http://www.opengis.net/def/crs/OGC/1.3/CRS84"],
        "extent": {"spatial": {"bbox": [[minx, miny, maxx, maxy]],
            "crs": "http://www.opengis.net/def/crs/OGC/1.3/CRS84"}},
        "numberMatched": works.len(),
        "links": [
            {"href": format!("/ogc/collections/{id}/items"), "rel": "items",
             "type": "application/geo+json", "title": "Features"},
            {"href": format!("/ogc/collections/{id}"), "rel": "self",
             "type": "application/json"},
            {"href": format!("/wfs?service=WFS&version=2.0.0&request=GetFeature&typeNames=publicworks:{id}&outputFormat=application/geo+json"),
             "rel": "alternate", "type": "application/geo+json", "title": "WFS 2.0 GetFeature"},
            {"href": format!("/wms?service=WMS&version=1.3.0&request=GetCapabilities"),
             "rel": "alternate", "type": "application/xml", "title": "WMS 1.3.0 GetCapabilities"}]})
}

fn parse_bbox(s: &str) -> Option<(f64, f64, f64, f64)> {
    ogc_features::parse_bbox_tuple(s)
}

fn in_bbox(w: &Work, bb: Option<(f64, f64, f64, f64)>) -> bool {
    match bb {
        None => true,
        Some((minx, miny, maxx, maxy)) => match (w.lng, w.lat) {
            (Some(lng), Some(lat)) => lng >= minx && lng <= maxx && lat >= miny && lat <= maxy,
            _ => false,
        },
    }
}

fn feature_geojson(w: &Work) -> Value {
    let geometry = match (w.lng, w.lat) {
        (Some(lng), Some(lat)) => json!({"type": "Point", "coordinates": [lng, lat]}),
        _ => Value::Null,
    };
    json!({"type": "Feature", "id": w.id, "geometry": geometry,
           "properties": serde_json::to_value(w).unwrap_or_else(|_| json!({}))})
}

#[derive(Deserialize, Default)]
struct OgcQ {
    limit: Option<usize>,
    offset: Option<usize>,
    bbox: Option<String>,
    q: Option<String>,
    district: Option<String>,
    #[serde(rename = "type")]
    case_type: Option<String>,
}

/// Keyword / district / case-type / bbox filter shared by OGC items and
/// WFS GetFeature. A bbox excludes records without coordinates.
fn ogc_filter(works: Vec<Work>, q: &OgcQ) -> Result<Vec<Work>, String> {
    let bb = match q.bbox.as_deref() {
        None => None,
        Some(s) => Some(
            parse_bbox(s)
                .ok_or_else(|| "invalid bbox; expected minLon,minLat,maxLon,maxLat".to_string())?,
        ),
    };
    let kw = q.q.clone().unwrap_or_default().trim().to_lowercase();
    let district = q.district.clone().unwrap_or_default();
    let case_type = q.case_type.clone().unwrap_or_default();
    Ok(works
        .into_iter()
        .filter(|w| {
            in_bbox(w, bb)
                && (district.is_empty() || w.district == district)
                && (case_type.is_empty() || w.case_type == case_type)
                && (kw.is_empty()
                    || w.name.to_lowercase().contains(&kw)
                    || w.address.to_lowercase().contains(&kw)
                    || w.agency.to_lowercase().contains(&kw)
                    || w.contractor.to_lowercase().contains(&kw)
                    || w.district.contains(&kw))
        })
        .collect())
}

async fn ogc_fetch(state: &AppState) -> Result<Vec<Work>, String> {
    let state2 = state.clone();
    tokio::task::spawn_blocking(move || get_works(&state2, false))
        .await
        .unwrap_or_else(|e| Err(format!("fetch task failed: {e}")))
        .map(|(works, _, _)| works)
}

fn ogc_error(status: StatusCode, code: &str, description: &str) -> axum::response::Response {
    (
        status,
        Json(json!({"code": code, "description": description})),
    )
        .into_response()
}

fn pct_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b',') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn ogc_landing() -> impl IntoResponse {
    touch_activity();
    Json(
        json!({"title": "Taiwan Public Works Map OGC API - Features",
        "description": "New Taipei City road excavation works as four OGC collections (all / ongoing / not started / ended; status derived from approved dates, not an official progress percentage). Coverage is NTPC approved road-excavation cases only; absence never means no works exist, and upstream failure returns 502 rather than an empty collection.",
        "links": [
            {"href": "/ogc", "rel": "self", "type": "application/json"},
            {"href": "/ogc/conformance", "rel": "conformance", "type": "application/json"},
            {"href": "/ogc/collections", "rel": "data", "type": "application/json"},
            {"href": "/wfs?service=WFS&version=2.0.0&request=GetCapabilities", "rel": "wfs", "type": "application/xml"},
            {"href": "/wms?service=WMS&version=1.3.0&request=GetCapabilities", "rel": "wms", "type": "application/xml"}]}),
    )
}

async fn ogc_conformance() -> impl IntoResponse {
    touch_activity();
    Json(json!({"conformsTo": [
        "http://www.opengis.net/spec/ogcapi-features-1/1.0/conf/core",
        "http://www.opengis.net/spec/ogcapi-features-1/1.0/conf/geojson"]}))
}

async fn ogc_collections(State(state): State<AppState>) -> axum::response::Response {
    touch_activity();
    match ogc_fetch(&state).await {
        Ok(works) => {
            let cols: Vec<Value> = COLLECTIONS
                .iter()
                .map(|c| collection_json(c.0, &collection_works(&works, c.0)))
                .collect();
            Json(json!({"collections": cols,
                "links": [{"href": "/ogc/collections", "rel": "self", "type": "application/json"}]}))
            .into_response()
        }
        Err(e) => ogc_error(
            StatusCode::BAD_GATEWAY,
            "UpstreamUnavailable",
            &format!("upstream open data unavailable, cannot judge (無法判讀): {e}"),
        ),
    }
}

async fn ogc_collection(
    State(state): State<AppState>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> axum::response::Response {
    touch_activity();
    if collection_status(&id).is_none() {
        return ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown collection");
    }
    match ogc_fetch(&state).await {
        Ok(works) => Json(collection_json(&id, &collection_works(&works, &id))).into_response(),
        Err(e) => ogc_error(
            StatusCode::BAD_GATEWAY,
            "UpstreamUnavailable",
            &format!("upstream open data unavailable, cannot judge (無法判讀): {e}"),
        ),
    }
}

async fn ogc_items(
    State(state): State<AppState>,
    axum::extract::Path(id): axum::extract::Path<String>,
    Query(q): Query<OgcQ>,
) -> axum::response::Response {
    touch_activity();
    if collection_status(&id).is_none() {
        return ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown collection");
    }
    let works = match ogc_fetch(&state).await {
        Ok(w) => w,
        Err(e) => {
            return ogc_error(
                StatusCode::BAD_GATEWAY,
                "UpstreamUnavailable",
                &format!("upstream open data unavailable, cannot judge (無法判讀): {e}"),
            )
        }
    };
    let rows = match ogc_filter(collection_works(&works, &id), &q) {
        Ok(r) => r,
        Err(e) => return ogc_error(StatusCode::BAD_REQUEST, "InvalidParameterValue", &e),
    };
    let matched = rows.len();
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let offset = q.offset.unwrap_or(0);
    let page: Vec<Value> = rows
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|w| feature_geojson(&w))
        .collect();
    let returned = page.len();
    let mut extra = String::new();
    for (k, v) in [
        ("bbox", &q.bbox),
        ("q", &q.q),
        ("district", &q.district),
        ("type", &q.case_type),
    ] {
        if let Some(v) = v {
            extra.push_str(&format!("&{k}={}", pct_encode(v)));
        }
    }
    let mut links = vec![
        json!({"href": format!("/ogc/collections/{id}/items?limit={limit}&offset={offset}{extra}"),
        "rel": "self", "type": "application/geo+json"}),
    ];
    if offset + returned < matched {
        links.push(json!({"href": format!("/ogc/collections/{id}/items?limit={limit}&offset={}{extra}", offset + returned),
            "rel": "next", "type": "application/geo+json"}));
    }
    if offset > 0 {
        links.push(json!({"href": format!("/ogc/collections/{id}/items?limit={limit}&offset={}{extra}", offset.saturating_sub(limit)),
            "rel": "prev", "type": "application/geo+json"}));
    }
    (
        [(header::CONTENT_TYPE, "application/geo+json")],
        Json(json!({"type": "FeatureCollection", "features": page,
            "numberMatched": matched, "numberReturned": returned, "links": links})),
    )
        .into_response()
}

async fn ogc_item(
    State(state): State<AppState>,
    axum::extract::Path((id, fid)): axum::extract::Path<(String, String)>,
) -> axum::response::Response {
    touch_activity();
    if collection_status(&id).is_none() {
        return ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown collection");
    }
    match ogc_fetch(&state).await {
        Ok(works) => match collection_works(&works, &id).iter().find(|w| w.id == fid) {
            Some(w) => (
                [(header::CONTENT_TYPE, "application/geo+json")],
                Json(feature_geojson(w)),
            )
                .into_response(),
            None => ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown feature"),
        },
        Err(e) => ogc_error(
            StatusCode::BAD_GATEWAY,
            "UpstreamUnavailable",
            &format!("upstream open data unavailable, cannot judge (無法判讀): {e}"),
        ),
    }
}

fn xml_escape(s: &str) -> String {
    tw_data_utils::xml_escape(s)
}

fn kv_lower(
    q: &std::collections::HashMap<String, String>,
) -> std::collections::HashMap<String, String> {
    q.iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .collect()
}

fn xml_response(body: String) -> axum::response::Response {
    (
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        body,
    )
        .into_response()
}

fn ows_exception(status: StatusCode, msg: &str) -> axum::response::Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><ows:ExceptionReport xmlns:ows=\"http://www.opengis.net/ows/1.1\" version=\"1.1.0\"><ows:Exception exceptionCode=\"InvalidParameterValue\"><ows:ExceptionText>{}</ows:ExceptionText></ows:Exception></ows:ExceptionReport>",
            xml_escape(msg)),
    )
        .into_response()
}

async fn wfs(
    State(state): State<AppState>,
    Query(raw): Query<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    touch_activity();
    let q = kv_lower(&raw);
    let req = q
        .get("request")
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    match req.as_str() {
        "getcapabilities" => {
            let (minx, miny, maxx, maxy) = NTPC_BBOX;
            let types: String = COLLECTIONS
                .iter()
                .map(|c| {
                    format!("<FeatureType><Name>publicworks:{}</Name><Title>{} / {}</Title><DefaultCRS>urn:ogc:def:crs:OGC:1.3:CRS84</DefaultCRS><WGS84BoundingBox><LowerCorner>{minx} {miny}</LowerCorner><UpperCorner>{maxx} {maxy}</UpperCorner></WGS84BoundingBox></FeatureType>",
                        c.0, xml_escape(c.3), xml_escape(c.2))
                })
                .collect();
            xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><WFS_Capabilities xmlns=\"http://www.opengis.net/wfs/2.0\" xmlns:ows=\"http://www.opengis.net/ows/1.1\" xmlns:publicworks=\"{OGC_NS}\" version=\"2.0.0\"><ows:ServiceIdentification><ows:Title>Taiwan Public Works Map WFS</ows:Title><ows:Abstract>New Taipei City road excavation works in four collections (all / ongoing / not started / ended; status derived from approved dates). Absence never means no works exist.</ows:Abstract></ows:ServiceIdentification><ows:OperationsMetadata><ows:Operation name=\"GetCapabilities\"/><ows:Operation name=\"DescribeFeatureType\"/><ows:Operation name=\"GetFeature\"/></ows:OperationsMetadata><FeatureTypeList>{types}</FeatureTypeList></WFS_Capabilities>"))
        }
        "describefeaturetype" => xml_response(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><xsd:schema xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:gml=\"http://www.opengis.net/gml/3.2\" xmlns:publicworks=\"{OGC_NS}\" targetNamespace=\"{OGC_NS}\" elementFormDefault=\"qualified\"><xsd:element name=\"feature\" type=\"publicworks:FeatureType\"/><xsd:complexType name=\"FeatureType\"><xsd:sequence><xsd:element name=\"geometry\" type=\"gml:PointPropertyType\" minOccurs=\"0\"/><xsd:element name=\"name\" type=\"xsd:string\"/><xsd:element name=\"county\" type=\"xsd:string\"/><xsd:element name=\"district\" type=\"xsd:string\"/><xsd:element name=\"village\" type=\"xsd:string\"/><xsd:element name=\"address\" type=\"xsd:string\"/><xsd:element name=\"case_type\" type=\"xsd:string\"/><xsd:element name=\"agency\" type=\"xsd:string\"/><xsd:element name=\"contractor\" type=\"xsd:string\"/><xsd:element name=\"exam_unit\" type=\"xsd:string\"/><xsd:element name=\"start\" type=\"xsd:string\"/><xsd:element name=\"end\" type=\"xsd:string\"/><xsd:element name=\"work_period\" type=\"xsd:string\"/><xsd:element name=\"permit_status\" type=\"xsd:string\"/><xsd:element name=\"status\" type=\"xsd:string\"/><xsd:element name=\"source\" type=\"xsd:string\"/></xsd:sequence></xsd:complexType></xsd:schema>"
        )),
        "getfeature" => {
            let type_names = q
                .get("typenames")
                .or_else(|| q.get("typename"))
                .cloned()
                .unwrap_or_else(|| "ntpc-road-excavation".into());
            let ids: Vec<String> = if type_names == "all" {
                COLLECTIONS.iter().map(|c| c.0.to_string()).collect()
            } else {
                type_names
                    .split(',')
                    .map(|t| t.trim().rsplit(':').next().unwrap_or("").to_string())
                    .collect()
            };
            if ids.iter().any(|id| collection_status(id).is_none()) {
                return ows_exception(StatusCode::BAD_REQUEST, "unknown typeNames");
            }
            let works = match ogc_fetch(&state).await {
                Ok(w) => w,
                Err(e) => {
                    return ows_exception(
                        StatusCode::BAD_GATEWAY,
                        &format!("upstream open data unavailable, cannot judge: {e}"),
                    )
                }
            };
            let oq = OgcQ {
                limit: None,
                offset: None,
                bbox: q.get("bbox").cloned(),
                q: q.get("q").cloned(),
                district: q.get("district").cloned(),
                case_type: q.get("type").cloned(),
            };
            let mut rows: Vec<Work> = Vec::new();
            for id in &ids {
                match ogc_filter(collection_works(&works, id), &oq) {
                    Ok(r) => rows.extend(r),
                    Err(e) => return ows_exception(StatusCode::BAD_REQUEST, &e),
                }
            }
            let matched = rows.len();
            let count = q
                .get("count")
                .or_else(|| q.get("maxfeatures"))
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(1000)
                .clamp(1, 10000);
            let start = q
                .get("startindex")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
            let page: Vec<Work> = rows.into_iter().skip(start).take(count).collect();
            let fmt = q
                .get("outputformat")
                .map(|s| s.to_lowercase())
                .unwrap_or_default();
            if fmt.contains("json") {
                let feats: Vec<Value> = page.iter().map(feature_geojson).collect();
                (
                    [(header::CONTENT_TYPE, "application/geo+json")],
                    Json(json!({"type": "FeatureCollection", "features": feats,
                        "numberMatched": matched, "numberReturned": feats.len()})),
                )
                    .into_response()
            } else {
                let members: String = page
                    .iter()
                    .map(|w| {
                        let geom = match (w.lat, w.lng) {
                            (Some(lat), Some(lng)) => format!("<publicworks:geometry><gml:Point srsName=\"urn:ogc:def:crs:OGC:1.3:CRS84\"><gml:pos>{lng} {lat}</gml:pos></gml:Point></publicworks:geometry>"),
                            _ => String::new(),
                        };
                        format!("<wfs:member><publicworks:feature gml:id=\"f{}\">{geom}<publicworks:name>{}</publicworks:name><publicworks:county>{}</publicworks:county><publicworks:district>{}</publicworks:district><publicworks:village>{}</publicworks:village><publicworks:address>{}</publicworks:address><publicworks:case_type>{}</publicworks:case_type><publicworks:agency>{}</publicworks:agency><publicworks:contractor>{}</publicworks:contractor><publicworks:exam_unit>{}</publicworks:exam_unit><publicworks:start>{}</publicworks:start><publicworks:end>{}</publicworks:end><publicworks:work_period>{}</publicworks:work_period><publicworks:permit_status>{}</publicworks:permit_status><publicworks:status>{}</publicworks:status><publicworks:source>{}</publicworks:source></publicworks:feature></wfs:member>",
                            xml_escape(&w.id),
                            xml_escape(&w.name), xml_escape(&w.county),
                            xml_escape(&w.district), xml_escape(&w.village),
                            xml_escape(&w.address), xml_escape(&w.case_type),
                            xml_escape(&w.agency), xml_escape(&w.contractor),
                            xml_escape(&w.exam_unit), xml_escape(&w.start),
                            xml_escape(&w.end), xml_escape(&w.work_period),
                            xml_escape(&w.permit_status), xml_escape(&w.status),
                            xml_escape(&w.source))
                    })
                    .collect();
                xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><wfs:FeatureCollection xmlns:wfs=\"http://www.opengis.net/wfs/2.0\" xmlns:gml=\"http://www.opengis.net/gml/3.2\" xmlns:publicworks=\"{OGC_NS}\" numberMatched=\"{matched}\" numberReturned=\"{}\">{members}</wfs:FeatureCollection>", page.len()))
            }
        }
        _ => ows_exception(
            StatusCode::BAD_REQUEST,
            "unsupported WFS request; use GetCapabilities, DescribeFeatureType or GetFeature",
        ),
    }
}

fn wms_bbox(q: &std::collections::HashMap<String, String>) -> Option<(f64, f64, f64, f64)> {
    let bb = parse_bbox(q.get("bbox")?)?;
    let crs = q
        .get("crs")
        .or_else(|| q.get("srs"))
        .map(|s| s.to_uppercase())
        .unwrap_or_default();
    // WMS 1.3.0 EPSG:4326 axis order is lat,lon; CRS:84 is lon,lat.
    if crs.contains("4326") {
        Some((bb.1, bb.0, bb.3, bb.2))
    } else {
        Some(bb)
    }
}

fn wms_layers(q: &std::collections::HashMap<String, String>) -> Vec<String> {
    let raw = q
        .get("layers")
        .or_else(|| q.get("query_layers"))
        .cloned()
        .unwrap_or_else(|| "ntpc-road-excavation".into());
    if raw == "all" {
        COLLECTIONS.iter().map(|c| c.0.to_string()).collect()
    } else {
        raw.split(',')
            .map(|t| t.trim().rsplit(':').next().unwrap_or("").to_string())
            .collect()
    }
}

fn status_color(status: &str) -> (&'static str, (u8, u8, u8)) {
    // (SVG hex, BMP (b, g, r)); matches the web map legend colours.
    match status {
        "ongoing" => ("#16a34a", (74, 163, 22)),
        "future" => ("#2563eb", (235, 99, 37)),
        "ended" => ("#94a3b8", (184, 163, 148)),
        _ => ("#f59e0b", (11, 158, 245)),
    }
}

async fn wms(
    State(state): State<AppState>,
    Query(raw): Query<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    touch_activity();
    let q = kv_lower(&raw);
    let req = q
        .get("request")
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    match req.as_str() {
        "getcapabilities" => {
            let (minx, miny, maxx, maxy) = NTPC_BBOX;
            let layers: String = COLLECTIONS
                .iter()
                .map(|c| {
                    format!("<Layer queryable=\"1\"><Name>{}</Name><Title>{} / {}</Title><CRS>EPSG:4326</CRS><CRS>CRS:84</CRS><EX_GeographicBoundingBox><westBoundLongitude>{minx}</westBoundLongitude><eastBoundLongitude>{maxx}</eastBoundLongitude><southBoundLatitude>{miny}</southBoundLatitude><northBoundLatitude>{maxy}</northBoundLatitude></EX_GeographicBoundingBox></Layer>",
                        c.0, xml_escape(c.3), xml_escape(c.2))
                })
                .collect();
            xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><WMS_Capabilities xmlns=\"http://www.opengis.net/wms\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" version=\"1.3.0\"><Service><Name>WMS</Name><Title>Taiwan Public Works Map WMS</Title><Abstract>New Taipei City road excavation works as point layers (all / ongoing / not started / ended; status derived from approved dates). Absence never means no works exist.</Abstract></Service><Capability><Request><GetCapabilities><Format>text/xml</Format></GetCapabilities><GetMap><Format>image/svg+xml</Format><Format>image/bmp</Format></GetMap><GetFeatureInfo><Format>application/json</Format></GetFeatureInfo></Request><Exception><Format>XML</Format></Exception><Layer><Title>Taiwan Public Works Map</Title><CRS>EPSG:4326</CRS><CRS>CRS:84</CRS>{layers}</Layer></Capability></WMS_Capabilities>"))
        }
        "getmap" | "getfeatureinfo" => {
            let ids = wms_layers(&q);
            if ids.iter().any(|id| collection_status(id).is_none()) {
                return ows_exception(StatusCode::BAD_REQUEST, "unknown layers");
            }
            let Some(bb) = wms_bbox(&q) else {
                return ows_exception(
                    StatusCode::BAD_REQUEST,
                    "invalid bbox; WMS 1.3.0 EPSG:4326 is minLat,minLon,maxLat,maxLon, CRS:84 is minLon,minLat,maxLon,maxLat",
                );
            };
            let width = q
                .get("width")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(800)
                .clamp(64, 2048);
            let height = q
                .get("height")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(600)
                .clamp(64, 2048);
            let works = match ogc_fetch(&state).await {
                Ok(w) => w,
                Err(e) => {
                    return ows_exception(
                        StatusCode::BAD_GATEWAY,
                        &format!("upstream open data unavailable, cannot judge: {e}"),
                    )
                }
            };
            let rows: Vec<Work> = works
                .into_iter()
                .filter(|w| {
                    ids.iter().any(|id| {
                        collection_status(id) == Some("all")
                            || collection_status(id) == Some(w.status.as_str())
                    }) && in_bbox(w, Some(bb))
                })
                .collect();
            if req == "getfeatureinfo" {
                let px = q
                    .get("i")
                    .or_else(|| q.get("x"))
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(-1.0);
                let py = q
                    .get("j")
                    .or_else(|| q.get("y"))
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(-1.0);
                let mut best: Option<(f64, Value)> = None;
                for w in &rows {
                    let (Some(lat), Some(lng)) = (w.lat, w.lng) else {
                        continue;
                    };
                    let x = (lng - bb.0) / (bb.2 - bb.0) * width as f64;
                    let y = (bb.3 - lat) / (bb.3 - bb.1) * height as f64;
                    let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
                    if d <= 12.0 && best.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                        best = Some((d, feature_geojson(w)));
                    }
                }
                let feats: Vec<Value> = best.into_iter().map(|(_, f)| f).collect();
                return Json(json!({"type": "FeatureCollection", "features": feats}))
                    .into_response();
            }
            let fmt = q
                .get("format")
                .map(|s| s.to_lowercase())
                .unwrap_or_else(|| "image/svg+xml".into());
            if fmt.contains("bmp") {
                // 24-bit BMP point rendering (no image dependency).
                let row_bytes = ((width * 3 + 3) / 4) * 4;
                let img_size = row_bytes * height;
                let mut bmp = Vec::with_capacity(54 + img_size);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&((54 + img_size) as u32).to_le_bytes());
                bmp.extend_from_slice(&[0; 4]);
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&(width as i32).to_le_bytes());
                bmp.extend_from_slice(&(height as i32).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&24u16.to_le_bytes());
                bmp.extend_from_slice(&[0; 24]);
                bmp.extend_from_slice(&(img_size as u32).to_le_bytes());
                bmp.extend_from_slice(&[0; 16]);
                let mut pixels = vec![255u8; img_size];
                for w in &rows {
                    let (Some(lat), Some(lng)) = (w.lat, w.lng) else {
                        continue;
                    };
                    let cx = ((lng - bb.0) / (bb.2 - bb.0) * width as f64) as i32;
                    let cy = ((bb.3 - lat) / (bb.3 - bb.1) * height as f64) as i32;
                    let (b, g, r) = status_color(&w.status).1;
                    for dy in -3..=3 {
                        for dx in -3..=3 {
                            let (x, y) = (cx + dx, cy + dy);
                            if x >= 0
                                && y >= 0
                                && (x as usize) < width
                                && (y as usize) < height
                                && dx * dx + dy * dy <= 9
                            {
                                let row = height - 1 - y as usize;
                                let i = row * row_bytes + x as usize * 3;
                                pixels[i] = b;
                                pixels[i + 1] = g;
                                pixels[i + 2] = r;
                            }
                        }
                    }
                }
                bmp.extend_from_slice(&pixels);
                ([(header::CONTENT_TYPE, "image/bmp")], bmp).into_response()
            } else if fmt.contains("svg") {
                let circles: String = rows
                    .iter()
                    .filter_map(|w| {
                        let (lat, lng) = (w.lat?, w.lng?);
                        let x = (lng - bb.0) / (bb.2 - bb.0) * width as f64;
                        let y = (bb.3 - lat) / (bb.3 - bb.1) * height as f64;
                        Some(format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"4\" fill=\"{}\"><title>{} ({})</title></circle>",
                            status_color(&w.status).0,
                            xml_escape(&w.name), xml_escape(&w.status)))
                    })
                    .collect();
                (
                    [(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")],
                    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><rect width=\"100%\" height=\"100%\" fill=\"#f0f9ff\"/>{circles}</svg>"),
                )
                    .into_response()
            } else {
                ows_exception(
                    StatusCode::BAD_REQUEST,
                    "unsupported format; use image/svg+xml or image/bmp",
                )
            }
        }
        _ => ows_exception(
            StatusCode::BAD_REQUEST,
            "unsupported WMS request; use GetCapabilities, GetMap or GetFeatureInfo",
        ),
    }
}

/// County directory: 1999 citizen hotline exists in all 22 counties/cities
/// (NCC short code; dialled inside the county it reaches that county).
/// Out-of-county numbers are only listed where verified from an official
/// page on 2026-12-25; otherwise the official homepage is given.
fn counties() -> Value {
    // (zh, en, homepage, out_of_county_number_or_empty)
    let rows: &[(&str, &str, &str, &str)] = &[
        (
            "臺北市",
            "Taipei City",
            "https://www.gov.taipei",
            "02-27208889",
        ),
        (
            "新北市",
            "New Taipei City",
            "https://www.ntpc.gov.tw",
            "02-29603456",
        ),
        (
            "桃園市",
            "Taoyuan City",
            "https://www.tycg.gov.tw",
            "03-2189000",
        ),
        ("臺中市", "Taichung City", "https://www.taichung.gov.tw", ""),
        ("臺南市", "Tainan City", "https://www.tainan.gov.tw", ""),
        ("高雄市", "Kaohsiung City", "https://www.kcg.gov.tw", ""),
        ("基隆市", "Keelung City", "https://www.klcg.gov.tw", ""),
        ("新竹市", "Hsinchu City", "https://www.hccg.gov.tw", ""),
        ("嘉義市", "Chiayi City", "https://www.chiayi.gov.tw", ""),
        ("新竹縣", "Hsinchu County", "https://www.hsinchu.gov.tw", ""),
        ("苗栗縣", "Miaoli County", "https://www.miaoli.gov.tw", ""),
        (
            "彰化縣",
            "Changhua County",
            "https://www.chcg.gov.tw",
            "04-7531999",
        ),
        ("南投縣", "Nantou County", "https://www.nantou.gov.tw", ""),
        ("雲林縣", "Yunlin County", "https://www.yunlin.gov.tw", ""),
        ("嘉義縣", "Chiayi County", "https://www.cyhg.gov.tw", ""),
        ("屏東縣", "Pingtung County", "https://www.pthg.gov.tw", ""),
        ("宜蘭縣", "Yilan County", "https://www.e-land.gov.tw", ""),
        ("花蓮縣", "Hualien County", "https://www.hl.gov.tw", ""),
        ("臺東縣", "Taitung County", "https://www.taitung.gov.tw", ""),
        ("澎湖縣", "Penghu County", "https://www.penghu.gov.tw", ""),
        ("金門縣", "Kinmen County", "https://www.kinmen.gov.tw", ""),
        (
            "連江縣",
            "Lienchiang County",
            "https://www.matsu.gov.tw",
            "",
        ),
    ];
    json!(rows
        .iter()
        .map(|(zh, en, url, out)| json!({
            "county_zh": zh, "county_en": en, "homepage": url,
            "hotline_in_county": "1999",
            "hotline_out_of_county": if out.is_empty() { Value::Null } else { json!(out) },
        }))
        .collect::<Vec<_>>())
}

fn sources() -> Value {
    json!({
        "tested_at": "2026-12-25",
        "integrated": [{
            "key": "ntpc-road-excavation",
            "label_zh": "新北市政府道路挖掘資訊",
            "label_en": "New Taipei City road excavation works",
            "agency_zh": "新北市政府工務局（養護工程處）",
            "agency_en": "NTPC Public Works Department",
            "url": "https://data.ntpc.gov.tw/datasets/96b6101b-c033-4834-8bd5-e312651db7a0",
            "api": "https://data.ntpc.gov.tw/api/datasets/96b6101b-c033-4834-8bd5-e312651db7a0/json?page=0&size=3000",
            "license": "OGDL-1.0",
            "key_required": false,
            "tested_zh": "實測 200 JSON，1,867 筆（size=3000 一次取得），含工程名稱、施工地點、行政區、案件類別、核准起訖（民國年）、申請單位、施工廠商公司名稱、TWD97 座標、案件狀態；聯絡人姓名與電話欄位於解析時捨棄",
            "tested_en": "Tested 200 JSON, 1,867 records in one page, with project name, site, district, case type, approved ROC dates, agency, contractor company, TWD97 coordinates and permit status; contact names/phones discarded at parse time"
        }],
        "link_only": [
            {
                "key": "pcc-public-works-summary",
                "label_zh": "行政院公共工程委員會 公共工程概要查詢",
                "label_en": "PCC public-works summary search",
                "url": "https://pcic.pcc.gov.tw/pwc-web/service/bidCaa001",
                "api_available": false,
                "scope_zh": "僅限 100 萬元以上在建工程，由執行機關按月填報",
                "scope_en": "In-construction projects of NT$1 million or more only, reported monthly by the executing agency",
                "tested_zh": "入口實測 200（公共工程雲端服務網）；可依標案名稱／執行機關查詢工程概要、施工地點與進度。僅限 100 萬元以上在建工程、機關按月填報；無公開 API，本平台僅官方連結導向，不串接、不代查、不儲存查詢結果",
                "tested_en": "Entry tested 200 (PCC cloud service); search by tender name or executing agency for the project summary, construction site and progress. In-construction projects of NT$1 million or more only, reported monthly by agencies; no public API, so this platform only links to the official entry and does not integrate, query on your behalf, or store results"
            },
            {
                "key": "pcc-citizen-oversight",
                "label_zh": "行政院公共工程委員會 全民督工通報",
                "label_en": "PCC citizen oversight reporting (Quanmin Dugong)",
                "url": "https://pcic.pcc.gov.tw/pwc-web/service/ins07",
                "phone": "0800-009-609",
                "tested_zh": "通報網頁實測 200；專線 0800-009-609 經工程會服務專線頁確認。本平台不代送通報，請至官方系統填寫並確認送出",
                "tested_en": "Reporting page tested 200; hotline 0800-009-609 confirmed on the PCC service page. This platform does not submit reports; file and confirm on the official system"
            },
            {
                "key": "pcc-tender",
                "label_zh": "政府電子採購網（招標／決標查詢）",
                "label_en": "Government e-Procurement (tender / award search)",
                "url": "https://web.pcc.gov.tw/pis/",
                "phone": "0800-080-512",
                "tested_zh": "首頁實測 200；標案查詢為網頁表單、無座標欄位，未找到穩定免金鑰 API，故僅導向官方查詢，不假造分布資料",
                "tested_en": "Homepage tested 200; tender search is a web form without coordinates and no stable no-key API was found, so this links to the official search instead of fabricating distribution data"
            },
            {
                "key": "taipei-today-construction",
                "label_zh": "臺北市今日施工資訊／明日道路施工預約資訊",
                "label_en": "Taipei today construction / tomorrow roadworks reservations",
                "url": "https://data.taipei/dataset/detail?id=c208dabd-2da0-4e6d-8dbd-a004b9782b0a",
                "tested_zh": "資料集頁實測 200、詮釋資料 API 可查；resourceAquire 實測回空陣列 []，無法穩定串接，僅導向官方資料集頁",
                "tested_en": "Dataset page tested 200 and metadata API responds, but resourceAquire returned an empty array, so it is not integrated; link to the official dataset page"
            },
            {
                "key": "taichung-roadworks",
                "label_zh": "臺中市道路挖掘當日施工資訊／交通維持計畫資料集",
                "label_en": "Taichung daily road excavation / traffic maintenance plans",
                "url": "https://opendata.taichung.gov.tw/search/592b859e-2308-4c1d-a21d-90c350d40394",
                "tested_zh": "資料集頁實測 200（含工程名稱、地點、是否開工、經緯度欄位）；CKAN API 實測回 NO_AUTH，無法免金鑰串接，僅導向官方頁",
                "tested_en": "Dataset page tested 200 (project name, site, started flag, lat/lng fields); CKAN API returned NO_AUTH, so no no-key integration; link only"
            },
            {
                "key": "taoyuan-road-excavation",
                "label_zh": "桃園市道路挖掘資訊",
                "label_en": "Taoyuan road excavation works",
                "url": "https://opendata.tycg.gov.tw/datalist/56c616fe-07d7-4b0c-bb75-e8f8cd75500a",
                "tested_zh": "資料集頁實測 200；CKAN API 路徑實測 404，未找到穩定免金鑰端點，僅導向官方頁",
                "tested_en": "Dataset page tested 200; CKAN API path returned 404 and no stable no-key endpoint was found; link only"
            },
            {
                "key": "kaohsiung-road-excavation",
                "label_zh": "高雄市道路挖掘資訊",
                "label_en": "Kaohsiung road excavation works",
                "url": "https://data.gov.tw",
                "tested_zh": "政府資料開放平臺收錄（含施工地點、核准起訖、案件狀態、WGS84 經緯度欄位說明）；未實測到穩定免金鑰下載端點，僅導向平臺搜尋",
                "tested_en": "Listed on data.gov.tw (site, approved dates, case status, WGS84 lat/lng fields); no stable no-key download endpoint verified; link to the portal"
            }
        ],
        "hotlines": {
            "citizen_oversight": {"label_zh": "全民督工通報專線（行政院公共工程委員會）", "label_en": "Citizen oversight hotline (PCC)", "phone": "0800-009-609", "url": "https://pcic.pcc.gov.tw/pwc-web/service/ins07"},
            "pcc_main": {"label_zh": "公共工程委員會總機", "label_en": "PCC switchboard", "phone": "02-8789-7500", "url": "https://www.pcc.gov.tw/content/cp.aspx?n=1FB06CD99C2B6083&lang=1"},
            "eprocurement": {"label_zh": "政府電子採購網客服", "label_en": "Government e-Procurement support", "phone": "0800-080-512", "url": "https://web.pcc.gov.tw/pis/"},
            "idle_works": {"label_zh": "閒置公共設施通報專線", "label_en": "Idle public facilities hotline", "phone": "0800-085-854", "url": "https://www.pcc.gov.tw/content/cp.aspx?n=1FB06CD99C2B6083&lang=1"},
            "county_1999_note_zh": "1999 為各縣市政府便民專線簡碼，於該縣市境內撥打即接通該縣市政府；外縣市請撥下表已查證號碼或至縣市政府官網查詢。緊急報案 110、救災救護 119",
            "county_1999_note_en": "1999 is each county/city government's short code and reaches that government when dialled inside it; from elsewhere use a verified number below or the official homepage. Emergency: 110 police, 119 fire/ambulance",
            "counties": counties()
        },
        "privacy_zh": "來源中的聯絡人姓名、電話、手機欄位於解析時即捨棄，不儲存、不回傳、不進 CSV；僅保留機關與廠商公司名稱",
        "privacy_en": "Contact names and phone/mobile fields are discarded at parse time, never stored, returned or exported; only agency and company names are kept",
        "write_endpoints_zh": "本平台無任何寫入端點，不代送陳情或通報；通報請至全民督工官方系統或撥 1999，由使用者本人確認送出",
        "write_endpoints_en": "This platform has no write endpoints and does not submit petitions or reports; report via the official citizen-oversight system or 1999 and confirm submission yourself"
    })
}

async fn health() -> impl IntoResponse {
    touch_activity();
    Json(
        json!({"status": "ok", "service": "taiwan-public-works-map", "version": env!("CARGO_PKG_VERSION")}),
    )
}

async fn sources_handler() -> impl IntoResponse {
    touch_activity();
    Json(sources())
}

async fn index() -> impl IntoResponse {
    touch_activity();
    Html(INDEX)
}

// systemd socket activation + idle auto-exit via service-core.
fn activity() -> &'static std::sync::Arc<service_core::Activity> {
    static ACT: std::sync::OnceLock<std::sync::Arc<service_core::Activity>> = std::sync::OnceLock::new();
    ACT.get_or_init(|| std::sync::Arc::new(service_core::Activity::new()))
}

fn touch_activity() {
    activity().touch();
}


// ---- Batch C flagship parity: local AI gate + evidence labelling ----
// Start/stop toggles only this service's AI gate (shared Ollama untouched).
// Load/temperature: >=90C defers, >=85C downshifts (see ai_status.rs);
// unreadable load/temperature is cannot_judge, never "idle/safe".
mod ai_status;
static AI_GATE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);
async fn ai_status_h() -> axum::Json<serde_json::Value> {
    axum::Json(ai_status::status_json(
        AI_GATE.load(std::sync::atomic::Ordering::Relaxed)))
}
async fn ai_start_h() -> axum::Json<serde_json::Value> {
    AI_GATE.store(true, std::sync::atomic::Ordering::Relaxed);
    ai_status_h().await
}
async fn ai_stop_h() -> axum::Json<serde_json::Value> {
    AI_GATE.store(false, std::sync::atomic::Ordering::Relaxed);
    ai_status_h().await
}
async fn evidence_h() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "schema": "tw-evidence-label/1",
        "evidence_classes": ["observed","satellite","model","registry",
                             "statistics","cannot_judge"],
        "pmtiles": "available",
        "pmtiles_note_zh": "PMTiles 單檔圖磚見 /api/pmtiles 與 /pmtiles/{collection}.pmtiles；無幾何/超上限回 cannot_judge，不假造空檔",
        "pmtiles_note_en": "PMTiles single-file tiles: /api/pmtiles and /pmtiles/{collection}.pmtiles; no-geometry/over-cap returns cannot_judge, never an empty archive",
        "cannot_judge_note": "cannot_judge 不代表安全/良好；缺資料不臆測",
        "creator": "HHHuang", "license": "MIT"
    }))
}


// ---- Batch C: PMTiles v3 (flagship parity, GIS-applicable package) ----
// GET /pmtiles/{id}.pmtiles?max_zoom=10 generated on demand from the same
// live OGC collection features; Range supported. No geometry / over cap /
// upstream failure => cannot_judge, never an empty or guessed archive.
mod pmtiles;
#[derive(Deserialize, Default)]
struct PmtilesQ { max_zoom: Option<u32> }
fn pmtiles_cannot_judge(msg: &str) -> axum::response::Response {
    (StatusCode::UNPROCESSABLE_ENTITY,
     Json(json!({"code": "cannot_judge", "judgeable": false,
                 "status": "cannot_judge", "description": msg}))).into_response()
}
async fn pmtiles_h(State(state): State<AppState>,
                   axum::extract::Path(id): axum::extract::Path<String>,
                   Query(q): Query<PmtilesQ>,
                   headers: axum::http::HeaderMap) -> axum::response::Response {
    let id = id.strip_suffix(".pmtiles").unwrap_or(&id).to_string();
    if collection_status(&id).is_none() {
        return pmtiles_cannot_judge("unknown collection; cannot_judge");
    }
    let max_zoom = q.max_zoom.unwrap_or(pmtiles::PMTILES_DEFAULT_MAX_ZOOM);
    if max_zoom > pmtiles::PMTILES_MAX_ZOOM {
        return pmtiles_cannot_judge("max_zoom out of range (0-14); cannot_judge");
    }
    let works = match ogc_fetch(&state).await {
        Ok(w) => collection_works(&w, &id),
        Err(e) => return pmtiles_cannot_judge(&format!("upstream fetch failed ({e}); cannot_judge, not empty/safe")),
    };
    let features: Vec<Value> = works.iter().map(feature_geojson).collect();
    let Some(bbox) = geo_formats::features_bbox(&features) else {
        return pmtiles_cannot_judge("collection has no geometry to tile; cannot_judge (not empty/safe)");
    };
    let feat_bboxes: Vec<[f64; 4]> = features.iter()
        .filter_map(|f| f.get("geometry").and_then(geo_formats::geometry_bbox)).collect();
    let mut candidates = 0usize;
    for z in 0..=max_zoom {
        let (x0, y0, x1, y1) = pmtiles::tile_range(bbox, z);
        candidates += ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
    }
    if candidates > pmtiles::PMTILES_MAX_TILES {
        return pmtiles_cannot_judge("tile count would exceed cap; retry with a lower max_zoom; cannot_judge");
    }
    let mut tiles = Vec::new();
    for z in 0..=max_zoom {
        let (x0, y0, x1, y1) = pmtiles::tile_range(bbox, z);
        for x in x0..=x1 { for y in y0..=y1 {
            let Some(tb) = geo_formats::mercator_tile_bbox(z, x, y) else { continue };
            if !feat_bboxes.iter().any(|fb| geo_formats::bbox_intersects(*fb, tb)) { continue; }
            if let Some(bytes) = geo_formats::encode_mvt(&id, &features, z, x, y) {
                tiles.push((z, x, y, bytes));
            }
        }}
    }
    if tiles.is_empty() {
        return pmtiles_cannot_judge("no tiles generated; cannot_judge (not empty/safe)");
    }
    let metadata = json!({
        "name": id, "format": "pbf", "type": "overlay",
        "description": "Generated on demand from live NTPC road-excavation collection features. Features without geometry are excluded and never guessed; missing data is cannot_judge, never safe. Status is date-derived, not official progress. Not certified.",
        "vector_layers": [{"id": id, "fields": {}}],
        "languages": ["zh-TW", "en", "ja", "ko", "fr", "de"],
        "i18n_note": "Six-language UI is partial (AI card + main copy); untranslated content remains zh-TW/en, labelled in UI.",
        "evidence_classes": ["registry", "cannot_judge"],
    }).to_string();
    let archive = pmtiles::build_pmtiles(tiles, &metadata, bbox, 0, max_zoom);
    pmtiles::pmtiles_response(archive, &format!("{id}.pmtiles"), &headers)
}
async fn pmtiles_info_h() -> Json<Value> {
    Json(json!({
        "service": "taiwan-public-works-map",
        "format": "PMTiles v3 (MVT, uncompressed, generated on demand)",
        "endpoint": "/pmtiles/{collection}.pmtiles?max_zoom=10",
        "max_zoom_range": [0, pmtiles::PMTILES_MAX_ZOOM],
        "range_requests": "supported (single range, 206)",
        "collections": COLLECTIONS.iter().map(|c| c.0).collect::<Vec<_>>(),
        "languages": ["zh-TW", "en", "ja", "ko", "fr", "de"],
        "limitations": "Features without geometry are excluded and never guessed; no-geometry / over-cap / upstream-failure requests return cannot_judge, never an empty archive. Self-tested locally only, not certified.",
        "judgeable": true,
    }))
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8919);
    let app = Router::new().route("/api/ai/status", axum::routing::get(ai_status_h)).route("/api/ai/start", axum::routing::post(ai_start_h)).route("/api/ai/stop", axum::routing::post(ai_stop_h)).route("/api/evidence", axum::routing::get(evidence_h)).route("/api/pmtiles", axum::routing::get(pmtiles_info_h)).route("/pmtiles/{id}", axum::routing::get(pmtiles_h))
        .route("/", get(index))
        .route("/api/health", get(health))
        .route("/api/sources", get(sources_handler))
        .route("/api/works", get(works_handler))
        .route("/api/export.csv", get(export_csv))
        .route("/ogc", get(ogc_landing))
        .route("/ogc/conformance", get(ogc_conformance))
        .route("/ogc/collections", get(ogc_collections))
        .route("/ogc/collections/{id}", get(ogc_collection))
        .route("/ogc/collections/{id}/items", get(ogc_items))
        .route("/ogc/collections/{id}/items/{fid}", get(ogc_item))
        .route("/wfs", get(wfs))
        .route("/wms", get(wms))
        .with_state(AppState::default());
    let idle_secs = service_core::idle_secs_from_env();
    let act = activity().clone();
    let addr = service_core::resolve_bind(std::env::var("BIND_ADDR").ok().as_deref(), None, port);
    let listener = match service_core::runtime::make_listener(&addr).await {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: cannot bind {addr}: {e} (address already in use or invalid; set PORT or BIND_ADDR to a free address)");
            std::process::exit(1);
        }
    };
    println!("taiwan-public-works-map listening on http://{addr}");
    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(service_core::runtime::shutdown_signal(act, idle_secs))
        .await
    {
        eprintln!("error: server failed: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roc_date_conversion() {
        assert_eq!(iso_of_days(roc_to_days("1111212").unwrap()), "2022-12-12");
        assert_eq!(iso_of_days(roc_to_days("1151225").unwrap()), "2026-12-25");
        assert!(roc_to_days("").is_none());
        assert!(roc_to_days("1111332").is_none());
    }

    #[test]
    fn status_derivation() {
        let today = days_from_civil(2026, 12, 25);
        assert_eq!(
            derive_status(
                Some(days_from_civil(2026, 1, 1)),
                Some(days_from_civil(2027, 1, 1)),
                today
            ),
            "ongoing"
        );
        assert_eq!(
            derive_status(
                Some(days_from_civil(2027, 2, 1)),
                Some(days_from_civil(2027, 3, 1)),
                today
            ),
            "future"
        );
        assert_eq!(
            derive_status(
                Some(days_from_civil(2025, 1, 1)),
                Some(days_from_civil(2025, 6, 1)),
                today
            ),
            "ended"
        );
        assert_eq!(derive_status(None, None, today), "unknown");
    }

    #[test]
    fn twd97_conversion_tucheng() {
        // Sample record: Tucheng District, Central Rd Sec. 2.
        let (lat, lng) = twd97_to_wgs84(294_838.077, 2_763_949.252).unwrap();
        assert!((lat - 24.973).abs() < 0.01, "lat={lat}");
        assert!((lng - 121.443).abs() < 0.01, "lng={lng}");
        assert!(twd97_to_wgs84(0.0, 0.0).is_none());
    }

    #[test]
    fn parse_discards_personal_fields() {
        let v = json!({
            "caseid": 296348, "casetype": "計畫",
            "constname": "測試工程", "digsite": "土城區中央路二段252號",
            "district": "土城區", "village": "員福里",
            "casestartdate_yyymmddroc": "1111212", "caseenddate_yyymmddroc": "1160113",
            "workperiod": "日間施工", "constructionunit": "測試營造有限公司",
            "construction_man": "王小明", "construction_mobiletelephone": "09xxxxxxxx",
            "supervise": "新北市政府水利局", "supervise_man": "李小華",
            "supervise_mobiletelephone": "09yyyyyyyy",
            "examunit": "土城區公所", "statdesc": "已核發許可證",
            "twd97x": "294838.0771300226", "twd97y": "2763949.2520344318"
        });
        let w = parse_ntpc(&v, days_from_civil(2026, 12, 25)).unwrap();
        assert_eq!(w.status, "ongoing");
        assert_eq!(w.start, "2022-12-12");
        assert_eq!(w.end, "2027-01-13");
        let out = serde_json::to_string(&w).unwrap();
        assert!(!out.contains("王小明") && !out.contains("09xxxxxxxx"));
        assert!(!out.contains("李小華") && !out.contains("09yyyyyyyy"));
    }

    #[test]
    fn counties_directory_complete() {
        let c = counties();
        assert_eq!(c.as_array().unwrap().len(), 22);
        assert!(c
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["hotline_in_county"] == "1999"));
    }

    #[test]
    fn sources_mark_link_only_honestly() {
        let src = sources();
        assert_eq!(src["integrated"].as_array().unwrap().len(), 1);
        assert!(src["link_only"].as_array().unwrap().len() >= 6);
        assert_eq!(
            src["hotlines"]["citizen_oversight"]["phone"],
            "0800-009-609"
        );
        let summary = src["link_only"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["key"] == "pcc-public-works-summary")
            .unwrap();
        assert_eq!(
            summary["url"],
            "https://pcic.pcc.gov.tw/pwc-web/service/bidCaa001"
        );
        assert_eq!(summary["api_available"], false);
    }
    fn sample_work(id: &str, status: &str, lat: Option<f64>, lng: Option<f64>) -> Work {
        Work {
            id: id.to_string(),
            name: format!("工程{id}"),
            county: "新北市".to_string(),
            district: "土城區".to_string(),
            village: "員福里".to_string(),
            address: "土城區中央路二段".to_string(),
            case_type: "計畫".to_string(),
            agency: "新北市政府水利局".to_string(),
            contractor: "測試營造有限公司".to_string(),
            exam_unit: "土城區公所".to_string(),
            start: "2022-12-12".to_string(),
            end: "2027-01-13".to_string(),
            work_period: "日間施工".to_string(),
            permit_status: "已核發許可證".to_string(),
            status: status.to_string(),
            lat,
            lng,
            source: "ntpc-road-excavation".to_string(),
        }
    }

    #[test]
    fn ogc_collections_split_by_derived_status() {
        let works = vec![
            sample_work("1", "ongoing", Some(24.97), Some(121.44)),
            sample_work("2", "future", Some(25.01), Some(121.46)),
            sample_work("3", "ended", None, None),
            sample_work("4", "unknown", Some(24.90), Some(121.40)),
        ];
        assert_eq!(COLLECTIONS.len(), 4);
        assert_eq!(collection_works(&works, "ntpc-road-excavation").len(), 4);
        assert_eq!(
            collection_works(&works, "ntpc-road-excavation-ongoing")[0].id,
            "1"
        );
        assert_eq!(
            collection_works(&works, "ntpc-road-excavation-future")[0].id,
            "2"
        );
        assert_eq!(
            collection_works(&works, "ntpc-road-excavation-ended")[0].id,
            "3"
        );
        assert!(collection_status("nope").is_none());
        let (zh, en) = collection_title("ntpc-road-excavation-future");
        assert!(zh.contains("未開工") && en.contains("not started"));
    }

    #[test]
    fn ogc_geojson_geometry_order_and_null() {
        let f = feature_geojson(&sample_work("1", "ongoing", Some(24.97), Some(121.44)));
        assert_eq!(f["type"], "Feature");
        assert_eq!(f["id"], "1");
        // GeoJSON / CRS84 order is [lng, lat].
        assert_eq!(f["geometry"]["coordinates"][0], 121.44);
        assert_eq!(f["geometry"]["coordinates"][1], 24.97);
        assert_eq!(f["properties"]["status"], "ongoing");
        let f2 = feature_geojson(&sample_work("3", "ended", None, None));
        assert!(f2["geometry"].is_null());
    }

    #[test]
    fn ogc_bbox_parse_and_filter() {
        assert_eq!(
            parse_bbox("121.4,24.9,121.5,25.0"),
            Some((121.4, 24.9, 121.5, 25.0))
        );
        assert!(parse_bbox("121.5,24.9,121.4,25.0").is_none());
        assert!(parse_bbox("a,b,c,d").is_none());
        assert!(parse_bbox("121.4,24.9").is_none());
        let works = vec![
            sample_work("1", "ongoing", Some(24.97), Some(121.44)),
            sample_work("2", "ongoing", Some(25.20), Some(121.60)),
            sample_work("3", "ongoing", None, None),
        ];
        let q = OgcQ {
            bbox: Some("121.4,24.9,121.5,25.0".to_string()),
            ..Default::default()
        };
        let rows = ogc_filter(works.clone(), &q).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "1");
        // No bbox keeps coordinate-less records.
        assert_eq!(ogc_filter(works, &OgcQ::default()).unwrap().len(), 3);
        let bad = OgcQ {
            bbox: Some("x".to_string()),
            ..Default::default()
        };
        assert!(ogc_filter(vec![], &bad).is_err());
    }

    #[test]
    fn ogc_collection_json_counts_and_extent() {
        let works = vec![
            sample_work("1", "ongoing", Some(24.97), Some(121.44)),
            sample_work("2", "ongoing", Some(25.01), Some(121.46)),
        ];
        let c = collection_json("ntpc-road-excavation-ongoing", &works);
        assert_eq!(c["id"], "ntpc-road-excavation-ongoing");
        assert_eq!(c["numberMatched"], 2);
        assert_eq!(c["extent"]["spatial"]["bbox"][0][0], 121.44);
        assert_eq!(c["extent"]["spatial"]["bbox"][0][3], 25.01);
        assert!(c["title"].as_str().unwrap().contains("施工中"));
        // Empty collection falls back to the NTPC extent, never a fake 0-area box.
        let empty = collection_json("ntpc-road-excavation-ended", &[]);
        assert_eq!(empty["numberMatched"], 0);
        assert_eq!(empty["extent"]["spatial"]["bbox"][0][0], NTPC_BBOX.0);
    }

    #[test]
    fn ogc_xml_escape_and_wms_axis_order() {
        assert_eq!(xml_escape("a<&>\"'b"), "a&lt;&amp;&gt;&quot;&apos;b");
        let mut q = std::collections::HashMap::new();
        q.insert("bbox".to_string(), "24.9,121.4,25.0,121.5".to_string());
        q.insert("crs".to_string(), "EPSG:4326".to_string());
        // WMS 1.3.0 EPSG:4326 arrives as lat,lon and is swapped to lon,lat.
        assert_eq!(wms_bbox(&q), Some((121.4, 24.9, 121.5, 25.0)));
        q.insert("bbox".to_string(), "121.4,24.9,121.5,25.0".to_string());
        q.insert("crs".to_string(), "CRS:84".to_string());
        assert_eq!(wms_bbox(&q), Some((121.4, 24.9, 121.5, 25.0)));
        assert_eq!(status_color("ongoing").0, "#16a34a");
        assert_eq!(pct_encode("板橋區"), "%E6%9D%BF%E6%A9%8B%E5%8D%80");
    }
}
