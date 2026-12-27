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
// This is an unofficial platform, not affiliated with the Public Construction
// Commission or any local government. Results are for reference and must not
// be the sole basis for administrative decisions. To report a defect, use
// the official citizen-oversight channel (0800-009-609) or local 1999.

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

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
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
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
        Some((la, ln)) => (Some((la * 1e6).round() / 1e6), Some((ln * 1e6).round() / 1e6)),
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
            .header("User-Agent", "taiwan-public-works-map/1.1 (open data client)")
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
    let status = query.status.clone().unwrap_or_else(|| "ongoing".to_string());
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
    format!("\"{}\"", t.replace('"', "\"\""))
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

/// County directory: 1999 citizen hotline exists in all 22 counties/cities
/// (NCC short code; dialled inside the county it reaches that county).
/// Out-of-county numbers are only listed where verified from an official
/// page on 2026-12-25; otherwise the official homepage is given.
fn counties() -> Value {
    // (zh, en, homepage, out_of_county_number_or_empty)
    let rows: &[(&str, &str, &str, &str)] = &[
        ("臺北市", "Taipei City", "https://www.gov.taipei", "02-27208889"),
        ("新北市", "New Taipei City", "https://www.ntpc.gov.tw", "02-29603456"),
        ("桃園市", "Taoyuan City", "https://www.tycg.gov.tw", "03-2189000"),
        ("臺中市", "Taichung City", "https://www.taichung.gov.tw", ""),
        ("臺南市", "Tainan City", "https://www.tainan.gov.tw", ""),
        ("高雄市", "Kaohsiung City", "https://www.kcg.gov.tw", ""),
        ("基隆市", "Keelung City", "https://www.klcg.gov.tw", ""),
        ("新竹市", "Hsinchu City", "https://www.hccg.gov.tw", ""),
        ("嘉義市", "Chiayi City", "https://www.chiayi.gov.tw", ""),
        ("新竹縣", "Hsinchu County", "https://www.hsinchu.gov.tw", ""),
        ("苗栗縣", "Miaoli County", "https://www.miaoli.gov.tw", ""),
        ("彰化縣", "Changhua County", "https://www.chcg.gov.tw", "04-7531999"),
        ("南投縣", "Nantou County", "https://www.nantou.gov.tw", ""),
        ("雲林縣", "Yunlin County", "https://www.yunlin.gov.tw", ""),
        ("嘉義縣", "Chiayi County", "https://www.cyhg.gov.tw", ""),
        ("屏東縣", "Pingtung County", "https://www.pthg.gov.tw", ""),
        ("宜蘭縣", "Yilan County", "https://www.e-land.gov.tw", ""),
        ("花蓮縣", "Hualien County", "https://www.hl.gov.tw", ""),
        ("臺東縣", "Taitung County", "https://www.taitung.gov.tw", ""),
        ("澎湖縣", "Penghu County", "https://www.penghu.gov.tw", ""),
        ("金門縣", "Kinmen County", "https://www.kinmen.gov.tw", ""),
        ("連江縣", "Lienchiang County", "https://www.matsu.gov.tw", ""),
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
    Json(json!({"status": "ok", "service": "taiwan-public-works-map", "version": env!("CARGO_PKG_VERSION")}))
}

async fn sources_handler() -> impl IntoResponse {
    touch_activity();
    Json(sources())
}

async fn index() -> impl IntoResponse {
    touch_activity();
    Html(INDEX)
}

// systemd socket activation + idle auto-exit (no extra dependencies).
static LAST_ACTIVITY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn touch_activity() {
    LAST_ACTIVITY.store(now_secs(), std::sync::atomic::Ordering::Relaxed);
}

fn spawn_idle_exit() {
    touch_activity();
    let timeout: u64 = std::env::var("IDLE_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(600);
    if timeout == 0 {
        return;
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(10));
        let last = LAST_ACTIVITY.load(std::sync::atomic::Ordering::Relaxed);
        if now_secs().saturating_sub(last) >= timeout {
            println!("idle timeout ({timeout}s) reached, exiting");
            std::process::exit(0);
        }
    });
}

async fn make_listener(addr: &str) -> std::io::Result<tokio::net::TcpListener> {
    let listen_fds: i32 = std::env::var("LISTEN_FDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if listen_fds >= 1 {
        use std::os::unix::io::FromRawFd;
        let std_listener = unsafe { std::net::TcpListener::from_raw_fd(3) };
        std_listener.set_nonblocking(true)?;
        tokio::net::TcpListener::from_std(std_listener)
    } else {
        tokio::net::TcpListener::bind(&addr).await
    }
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8919);
    let app = Router::new()
        .route("/", get(index))
        .route("/api/health", get(health))
        .route("/api/sources", get(sources_handler))
        .route("/api/works", get(works_handler))
        .route("/api/export.csv", get(export_csv))
        .with_state(AppState::default());
    spawn_idle_exit();
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| format!("127.0.0.1:{port}"));
    let listener = match make_listener(&addr).await {
        Ok(v) => v,
        Err(e) => { eprintln!("error: cannot bind {addr}: {e} (address already in use or invalid; set PORT or BIND_ADDR to a free address)"); std::process::exit(1); }
    };
    println!("taiwan-public-works-map listening on http://{addr}");
    if let Err(e) = axum::serve(listener, app).await { eprintln!("error: server failed: {e}"); std::process::exit(1); }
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
            derive_status(Some(days_from_civil(2026, 1, 1)), Some(days_from_civil(2027, 1, 1)), today),
            "ongoing"
        );
        assert_eq!(
            derive_status(Some(days_from_civil(2027, 2, 1)), Some(days_from_civil(2027, 3, 1)), today),
            "future"
        );
        assert_eq!(
            derive_status(Some(days_from_civil(2025, 1, 1)), Some(days_from_civil(2025, 6, 1)), today),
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
        assert!(c.as_array().unwrap().iter().all(|r| r["hotline_in_county"] == "1999"));
    }

    #[test]
    fn sources_mark_link_only_honestly() {
        let src = sources();
        assert_eq!(src["integrated"].as_array().unwrap().len(), 1);
        assert!(src["link_only"].as_array().unwrap().len() >= 6);
        assert_eq!(src["hotlines"]["citizen_oversight"]["phone"], "0800-009-609");
        let summary = src["link_only"].as_array().unwrap().iter()
            .find(|x| x["key"] == "pcc-public-works-summary").unwrap();
        assert_eq!(summary["url"], "https://pcic.pcc.gov.tw/pwc-web/service/bidCaa001");
        assert_eq!(summary["api_available"], false);
    }
}
