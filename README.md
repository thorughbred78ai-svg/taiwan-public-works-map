# Taiwan Public Works Map — What is being built near you?

> **Pain point:** Residents cannot track nearby construction status. This MapLibre GL JS GIS maps public works with derived status and citizen-oversight hotlines.

[English](#english) | [繁體中文](#zh-tw)

**One-line install:** `git clone https://github.com/thorughbred78ai-svg/taiwan-public-works-map && cd taiwan-public-works-map && cargo run --release → http://127.0.0.1:8919`

![screenshot](docs/screenshot.png)

**Ecosystem:** [Taiwan GIS AI](https://github.com/thorughbred78ai-svg/taiwan-gis-ai) · [Gov Data MCP](https://github.com/thorughbred78ai-svg/taiwan-gov-data-mcp) · [Showcase](https://thorughbred78ai-svg.github.io/)

---

<a id="zh-tw"></a>

# 台灣公共工程分布與施工狀態查詢平台（taiwan-public-works-map）

[繁體中文](#繁體中文) | [English](#english)

## 繁體中文

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE) [![Release](https://img.shields.io/github/v/release/thorughbred78ai-svg/taiwan-public-works-map)](https://github.com/thorughbred78ai-svg/taiwan-public-works-map/releases) [![Rust](https://img.shields.io/badge/Rust-axum-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)

![主畫面截圖 Screenshot](docs/screenshot.png)

**一行啟動 / Quick start：** `git clone https://github.com/thorughbred78ai-svg/taiwan-public-works-map.git && cd taiwan-public-works-map && cargo run --release`，然後開啟 <http://127.0.0.1:8919>。預編譯 binary（Linux x86_64）見 [Releases](https://github.com/thorughbred78ai-svg/taiwan-public-works-map/releases)。

創作者：HHHuang。授權：MIT（見 LICENSE）。**非官方平台，與行政院公共工程委員會及各地方政府無隸屬關係；查詢結果應經專業判斷後使用，不得作為行政處分或歸責認定之唯一依據。**

Rust axum 單一服務（綁 `127.0.0.1:8919`，前端內嵌 binary；地圖 MapLibre GL JS CDN + OpenStreetMap／國土測繪中心 NLSC 圖磚，需網路），資料來源為行政院公共工程委員會與台灣各地方政府公開資訊平台，逐一實測後決定串接或連結導向：

- **地址／工程名稱快速查詢**：關鍵字查工程名稱、施工地點（地址）、申請／主辦單位、施工廠商、行政區；行政區、案件類別（一般／民生／新建房屋／緊急／計畫）、施工狀態篩選；統計卡與清單（上限 300 筆並標明）、去識別 CSV 下載
- **公共工程分布 GIS 圖台**：MapLibre GL JS，底圖 OSM／NLSC EMAP 切換，點位依狀態著色（施工中綠、未開工藍、已結束灰），popup 含工程名稱、地點、機關、廠商、核准期間、狀態
- **施工狀態**：依核准起訖日期與今日（Asia/Taipei）推導施工中／未開工／已結束，介面與 API 明示為推導值、非官方進度百分比
- **OGC 標準介面（v1.3.0）**：新北市道路挖掘以 OGC API - Features（`/ogc`）、WFS 2.0（`/wfs`）、WMS 1.3.0（`/wms`）發布四個 collections／圖層——全部 `ntpc-road-excavation`、施工中 `ntpc-road-excavation-ongoing`、未開工 `ntpc-road-excavation-future`、已結束 `ntpc-road-excavation-ended`；GeoJSON/GML、bbox 篩選、分頁，QGIS 可直接串接。查無資料不代表無工程，上游失敗回 502 不回空圖層
- **工程會公共工程概要查詢入口**：連結至行政院公共工程委員會「公共工程雲端服務網」公共工程概要查詢（<https://pcic.pcc.gov.tw/pwc-web/service/bidCaa001>），可依標案名稱／執行機關查詢工程概要、施工地點與進度；僅限 100 萬元以上在建工程、由執行機關按月填報，無公開 API，本平台僅官方連結導向，不串接、不代查、不儲存查詢結果
- **全民督工及各縣市陳情專線彙整**：全民督工通報專線 0800-009-609＋官方通報系統連結、工程會總機 02-8789-7500、政府電子採購網客服 0800-080-512、閒置公共設施通報 0800-085-854、22 縣市 1999（境內撥打；外縣市號碼僅列已查證者：臺北 02-27208889、新北 02-29603456、桃園 03-2189000、彰化 04-7531999，其餘導向縣市政府官網）
- **雙語介面**：繁體中文／English 即時切換（類別、狀態、行政區英譯對照；工程名稱、地址、機關、廠商為專名，英文模式標示原文 zh-TW）
- **個資處理**：來源聯絡人姓名、電話、手機欄位於解析時即捨棄，不儲存、不回傳、不進 CSV；僅保留機關與廠商公司名稱
- **無寫入端點**：本平台不代送陳情或通報；通報請至全民督工官方系統或撥 1999，由使用者本人確認送出
- **SDK 範例**：Python（stdlib）／JavaScript（fetch）／Rust（ureq），見 `examples/`；API 見 [docs/API.md](docs/API.md)，Agent 技能見 [SKILL.md](SKILL.md)，MCP 包裝見 [mcp/README.md](mcp/README.md)

`systemd/` 內含 user socket（127.0.0.1:8919）+ service（閒置 600 秒自動停止、mimalloc 環境變數 `MIMALLOC_ARENA_EAGER_COMMIT=0`、`MIMALLOC_PURGE_DELAY=0`）。mimalloc 為 Cargo feature default，`cargo build --release --no-default-features` 可停用。直接執行 binary 亦可（`PORT` 環境變數改埠、`IDLE_TIMEOUT_SECS=0` 停用閒置停止）。

## 資料來源實測（2026-12-25 建置時）

| 來源 | 實測結果 | 處理 |
|---|---|---|
| 新北市政府道路挖掘資訊（data.ntpc.gov.tw，工務局） | JSON API 200，1,867 筆一次取得；工程名稱、施工地點、行政區、案件類別、核准起訖（民國年）、申請單位、施工廠商、TWD97 座標、案件狀態（全為已核發許可證）；推導施工中 409、未開工 94、已結束 1,364 | **即時串接**（快取 30 分鐘，OGDL-1.0，免金鑰） |
| 工程會 公共工程概要查詢（pcic.pcc.gov.tw/pwc-web/service/bidCaa001） | 入口實測 200；可依標案名稱／執行機關查工程概要、施工地點與進度；限 100 萬元以上在建工程、機關月填報、無公開 API | 官方連結導向（不串接、不代查） |
| 工程會 全民督工通報（pcic.pcc.gov.tw） | 通報網頁 200；專線 0800-009-609 經工程會服務專線頁確認 | 專線彙整＋官方連結（不代送） |
| 政府電子採購網（web.pcc.gov.tw/pis） | 首頁 200；標案查詢為網頁表單、無座標，未找到穩定免金鑰 API | 官方連結導向 |
| 臺北市今日施工資訊／明日道路施工預約（data.taipei） | 資料集頁 200、詮釋資料 API 可查；resourceAquire 回空陣列 `[]` | 官方連結導向 |
| 臺中市道路挖掘當日施工／交通維持計畫（opendata.taichung.gov.tw） | 資料集頁 200（含是否開工、經緯度欄位）；CKAN API 回 `NO_AUTH` | 官方連結導向 |
| 桃園市道路挖掘資訊（opendata.tycg.gov.tw） | 資料集頁 200；CKAN API 路徑 404 | 官方連結導向 |
| 高雄市道路挖掘資訊（data.gov.tw 收錄） | 欄位含施工地點、核准起訖、案件狀態、WGS84 經緯度；未實測到穩定免金鑰下載端點 | 官方連結導向 |
| 22 縣市政府官網 | 21 個實測 200；嘉義縣官網自建置環境連線逾時（專線 1999 仍列，連結保留） | 1999 目錄 |

## 限制（不假造）

- 即時串接僅新北市道路挖掘核准案件，非全國各級公共工程列管進度；其他縣市與工程會資料為官方連結，查無結果不代表無工程。
- 工程會公共工程概要查詢僅涵蓋 100 萬元以上在建工程且為機關月填報，未達門檻、已完工或尚未填報者可能查無結果，不代表無工程；進度以官方系統為準。
- 施工狀態為核准日期推導：已核准未進場、展延未即時更新等無法由開放資料得知；現場狀態以主管機關公告與工程告示牌為準。
- 座標由 TWD97 TM2 轉換 WGS84，屬點位概略位置，非施工範圍界線。
- OGC/WFS/WMS 僅發布新北市道路挖掘四個狀態 collections（狀態為日期推導）；「全部」含無法推導狀態（unknown）者，狀態 collections 不含。WMS GetMap 僅 SVG/BMP 點位渲染（依狀態著色），無 PNG；座標系僅 CRS84／EPSG:4326。
- 1999 於縣市交界以手機撥打可能接通鄰近縣市，請改撥已查證外縣市號碼或至官網查詢；緊急報案 110、救災救護 119。

## Telegram 查詢與推播範例

[`telegram/`](telegram/) 提供標準函式庫 Python Bot 範例：`/works`、`/district`、`/future`、`/sources` 指令查詢與新工程訂閱推播。token 只走環境變數、chat id 白名單，詳見 [telegram/README.md](telegram/README.md)。

## English

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE) [![Release](https://img.shields.io/github/v/release/thorughbred78ai-svg/taiwan-public-works-map)](https://github.com/thorughbred78ai-svg/taiwan-public-works-map/releases) [![Rust](https://img.shields.io/badge/Rust-axum-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)

**Quick start:** `git clone https://github.com/thorughbred78ai-svg/taiwan-public-works-map.git && cd taiwan-public-works-map && cargo run --release`, then open <http://127.0.0.1:8919>. Prebuilt Linux x86_64 binary: [Releases](https://github.com/thorughbred78ai-svg/taiwan-public-works-map/releases).

Creator: HHHuang. License: MIT (see LICENSE). **Unofficial platform, not affiliated with the Public Construction Commission or any local government; results require professional judgement and must not be the sole basis for administrative action or liability findings.**

A single Rust axum service (binds `127.0.0.1:8919`, front end embedded; MapLibre GL JS CDN map with OpenStreetMap / NLSC tiles, network required) over Public Construction Commission and local-government public information, each source live-tested before integration:

- **Address / project search**: keyword over project name, site address, agency, contractor and district; district, case-type and status filters; statistics, list (capped at 300 rows, labelled) and de-identified CSV download
- **GIS distribution map**: MapLibre GL JS with OSM / NLSC basemap switch; points coloured by status (ongoing green, not started blue, ended grey) with detail popups
- **Construction status**: derived from approved start/end dates versus today (Asia/Taipei), explicitly labelled as derived, not an official progress percentage
- **OGC standard interfaces (v1.3.0)**: New Taipei City road excavation works published via OGC API - Features (`/ogc`), WFS 2.0 (`/wfs`) and WMS 1.3.0 (`/wms`) as four collections/layers — all `ntpc-road-excavation`, ongoing `ntpc-road-excavation-ongoing`, not started `ntpc-road-excavation-future`, ended `ntpc-road-excavation-ended`; GeoJSON/GML, bbox filtering and paging, ready for QGIS. No feature never means no works exist; upstream failure returns 502, never a faked empty layer
- **PCC public-works summary entry**: links to the Public Construction Commission cloud-service summary search (<https://pcic.pcc.gov.tw/pwc-web/service/bidCaa001>); search by tender name or executing agency for the project summary, construction site and progress. In-construction projects of NT$1 million or more only, reported monthly by agencies; no public API, so this platform only links to the official entry and does not integrate, query on your behalf, or store results
- **Citizen oversight & complaint hotlines**: PCC citizen-oversight 0800-009-609 with official reporting link, PCC switchboard, e-procurement support, idle-facilities hotline, and 1999 for all 22 counties/cities (out-of-county numbers only where verified; otherwise the official homepage)
- **Bilingual UI**: zh-TW / English switch (types, statuses and districts translated; project names, addresses, agencies and contractors are proper nouns shown in original zh-TW)
- **Privacy**: contact names and phone/mobile fields are discarded at parse time, never stored, returned or exported; only agency and company names are kept
- **No write endpoints**: the platform never submits petitions or reports; use the official citizen-oversight system or 1999 and confirm submission yourself
- **SDK examples**: Python (stdlib) / JavaScript (fetch) / Rust (ureq) in `examples/`; API in [docs/API.md](docs/API.md), agent skill in [SKILL.md](SKILL.md), MCP notes in [mcp/README.md](mcp/README.md)

`systemd/` contains a user socket (127.0.0.1:8919) and service (600 s idle stop, mimalloc tuning env). mimalloc is a default Cargo feature; `--no-default-features` disables it. The binary also runs directly (`PORT`, `IDLE_TIMEOUT_SECS=0` to disable idle exit).

## Source live tests (2026-12-25)

| Source | Test result | Handling |
|---|---|---|
| New Taipei City road excavation (data.ntpc.gov.tw) | JSON API 200, 1,867 records in one page; name, site, district, type, approved ROC dates, agency, contractor, TWD97 coordinates, permit status; derived 409 ongoing / 94 future / 1,364 ended | **Live integrated** (30-min cache, OGDL-1.0, no key) |
| PCC public-works summary search (pcic.pcc.gov.tw/pwc-web/service/bidCaa001) | Entry tested 200; search by tender name / executing agency for summary, site and progress; NT$1 million+ in-construction projects only, monthly agency reporting, no public API | Official link only (no integration, no proxy query) |
| PCC citizen oversight (pcic.pcc.gov.tw) | Reporting page 200; 0800-009-609 confirmed on PCC service page | Hotline directory + official link (no submission) |
| Government e-Procurement (web.pcc.gov.tw/pis) | Homepage 200; tender search is a web form without coordinates; no stable no-key API found | Official link only |
| Taipei today construction / tomorrow reservations (data.taipei) | Dataset page 200, metadata API responds; resourceAquire returned `[]` | Official link only |
| Taichung road excavation / traffic maintenance | Dataset page 200; CKAN API returned `NO_AUTH` | Official link only |
| Taoyuan road excavation | Dataset page 200; CKAN API path 404 | Official link only |
| Kaohsiung road excavation (data.gov.tw) | Fields include site, dates, status, WGS84 lat/lng; no stable no-key download verified | Official link only |
| 22 county/city homepages | 21 tested 200; Chiayi County timed out from the build environment (1999 still listed, link kept) | 1999 directory |

## Limitations (no fabrication)

- Live integration covers New Taipei City approved road-excavation cases only, not nationwide supervised-project progress; other sources are official links, and no result does not mean no works.
- The PCC summary search covers only in-construction projects of NT$1 million or more with monthly agency reporting; below-threshold, completed or not-yet-reported works may return no result, which does not mean no works exist. Progress follows the official system.
- Status is date-derived; approved-but-not-started or unrecorded extensions cannot be known from open data. On-site status follows the competent authority and site notice board.
- Coordinates are converted from TWD97 TM2 to WGS84 and are approximate points, not work-area boundaries.
- OGC/WFS/WMS publish only the four NTPC road-excavation status collections (status date-derived); "all" also holds any underivable-status (unknown) records, which appear in no status collection. WMS GetMap renders points as SVG/BMP only (coloured by status), no PNG; CRS84 / EPSG:4326 only.
- Mobile 1999 calls near county borders may reach a neighbouring county; use a verified out-of-county number or the homepage. Emergency: 110 police, 119 fire/ambulance.

## Telegram query & push example

[`telegram/`](telegram/) contains a standard-library Python bot example: `/works`, `/district`, `/future`, `/sources` queries plus new-works subscription pushes. Token via environment only, chat-ID allow-list; see [telegram/README.md](telegram/README.md).

## 地圖引擎 / Map engine

- 繁體中文：互動地圖使用 MapLibre GL JS 4.7.1 與 OpenFreeMap 向量圖磚（OpenStreetMap 資料）；NLSC 臺灣通用電子地圖與 WMS 疊圖仍可切換。縮放、拖曳、popup 與搜尋行為維持不變；無資料或無法判讀時不標示安全。
- English: Interactive maps use MapLibre GL JS 4.7.1 with OpenFreeMap vector tiles (OpenStreetMap data); NLSC e-Map raster and WMS overlays remain switchable. Zoom, pan, popups and search are preserved; missing or cannot-judge data is never shown as safe.

## Bind address / 綁定位址

By default the server binds `127.0.0.1` on its default port. Set `PORT` to change the port, or `BIND_ADDR=host:port` to override the full bind address (e.g. `BIND_ADDR=127.0.0.1:9000`). If the address is already in use, the program prints an error and exits non-zero. Binding a non-loopback address exposes the service to your network — do so only intentionally.

預設綁定 `127.0.0.1` 與預設埠。可用 `PORT` 改埠，或以 `BIND_ADDR=host:port` 覆寫完整綁定位址（例如 `BIND_ADDR=127.0.0.1:9000`）。位址已被占用時，程式會印出錯誤並以非零狀態退出。綁定非 loopback 位址會將服務暴露於網路，請僅在有意為之時使用。

---

## Offline behaviour / 離線行為

- 繁體中文：本機服務可離線啟動，但前端 CDN 資源與地圖圖磚需連網，離線時地圖可能空白、部分前端功能不可用；上游即時資料亦需連線至官方來源，斷網或來源失敗時資料無法更新、可能缺漏或過期，不得視為即時狀態或安全結論（無法判讀不等於安全）。本套未提供 service worker 離線快取。
- English: The local service starts offline, but CDN assets and map tiles need connectivity, so offline the map may be blank and some front-end features unavailable; upstream realtime data also requires reaching the official sources, and when the network or a source fails the data cannot update and may be missing or stale — never treat it as live state or a safety conclusion (cannot-judge is not safe). No service-worker offline cache is provided.

## Batch C flagship parity / 旗艦比照改版 (2026-12-31, unreleased / 未發布)

- 日夜主題：Primer 色票 + Linear 字體/圓角/陰影，右下角切換鈕（附加 CSS/JS，
  不改原版面結構與操作），localStorage `hhhuang-theme`，預設跟隨系統。
  Day/night Primer+Linear theme via additive CSS/JS; original layout/operations unchanged.
- 六語 UI（部分翻譯）：繁體中文/English/日本語/한국어/Français/Deutsch，
  僅 AI 狀態卡與主要文案；未譯內容維持繁中/英文並如實標示。README 另有
  ja/ko/fr/de 摘要存根（非全文）。Six-language UI is partial, labelled honestly.
- 本機 AI 狀態卡：`GET /api/ai/status`、`POST /api/ai/start|stop`（僅切換本服務
  AI 閘門，不啟停共用 Ollama）；負載/溫度自動降載（≥85°C 小模型、≥90°C 延後
  推論且不升級雲端）；讀不到負載/溫度 = `cannot_judge`，不代表閒置/安全。
  AI 輸出需專家最終判斷，不取代專業判斷。
- 證據/PMTiles 標示：`GET /api/evidence` 公布證據類別（observed/satellite/
  model/registry/statistics/cannot_judge）；PMTiles 單檔圖磚見 /api/pmtiles 與 /pmtiles/{collection}.pmtiles；無幾何/超上限回 cannot_judge，不假造空檔。
- 離線行為：本機服務（127.0.0.1:8919）可離線啟動；CDN/圖磚/上游即時資料
  需連網，斷網時可能空白、缺漏或過期，不得視為即時或安全結論
  （cannot_judge ≠ 安全）。未提供 service worker（除非本套另有說明）。
  Offline: local service starts offline; CDN/tiles/upstream data need connectivity.
- 截圖：docs/screenshot.png 為改版前擷取（headless 重拍地圖空白已還原原圖，見 FLAGSHIP-PARITY）。
- 授權/作者：MIT · HHHuang。無密鑰、無個資；金鑰一律由使用者本機填入。
