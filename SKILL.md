---
name: taiwan-public-works-map
description: "台灣公共工程分布與施工狀態查詢：地址/工程名稱快速查詢、MapLibre GL JS GIS分布圖（OSM/NLSC）、推導施工狀態（施工中/未開工/已結束）、OGC API Features+WFS 2.0+WMS 1.3.0 四個狀態collections、工程會公共工程概要查詢入口、全民督工0800-009-609與22縣市1999陳情專線彙整；即時串接新北市道路挖掘開放資料，工程會與其他縣市來源實測後誠實標示官方連結。Taiwan public works map and construction status: address/project search, MapLibre GL JS GIS map, derived status, OGC API Features + WFS 2.0 + WMS 1.3.0 status collections, PCC public-works summary entry, citizen-oversight and county 1999 hotlines; live NTPC road-excavation open data, other sources honestly link-only after live tests. 使用者要查某地址或工程名稱附近/名稱的公共工程施工狀態、公共工程分布、或全民督工/縣市陳情專線時。Use for public-works status near an address, project search, distribution map, or oversight/complaint hotlines."
---

# 台灣公共工程分布與施工狀態查詢平台（taiwan-public-works-map）

**Taiwan Public Works Map & Construction Status** · Creator: HHHuang · License: MIT · Repo: https://github.com/thorughbred78ai-svg/taiwan-public-works-map

## 用途與觸發時機 / Purpose & when to use

地址或工程名稱快速查詢、各級公共工程分布 GIS 圖台、施工狀態、工程會公共工程概要查詢入口、全民督工及各縣市陳情專線彙整。公共工程概要查詢（https://pcic.pcc.gov.tw/pwc-web/service/bidCaa001）可依標案名稱／執行機關查工程概要、施工地點與進度，限 100 萬元以上在建工程、機關月填報、無公開 API，僅官方連結導向（`/api/sources` 的 `pcc-public-works-summary` 條目），不代查。即時串接新北市政府道路挖掘資訊（免金鑰）；行政院公共工程委員會（全民督工、政府電子採購網）與臺北／臺中／桃園／高雄施工資料經 2026-12-25 實測無法穩定免金鑰串接，誠實標示原因並導向官方連結，不假造。

觸發：使用者要查公共工程施工狀態、某地址／工程名稱的工程、工程分布地圖，或全民督工／1999 陳情專線時。Use for public-works status, address/project search, distribution, or hotlines.

## 安裝與啟動 / Install & run

```bash
git clone https://github.com/thorughbred78ai-svg/taiwan-public-works-map.git
cd taiwan-public-works-map
cargo run --release   # http://127.0.0.1:8919（binary 名稱 taiwan-public-works-map）
# 或下載 GitHub Releases 的 Linux x86_64 binary 直接執行
curl http://127.0.0.1:8919/api/health   # 先確認服務已啟動
```

環境變數 / Environment：`PORT`（預設 8919）、`IDLE_TIMEOUT_SECS`（預設 600，0 停用）。另有 `systemd/` socket activation 單位（127.0.0.1:8919、閒置 600 秒自動停、mimalloc 環境變數）。

服務僅綁 `127.0.0.1:8919`、無登入、無寫入端點。Agent 呼叫前先打健康檢查；連不上時先啟動服務（或確認 socket activation），不要假造結果。Localhost only, no auth, no write endpoints; health-check first and never fabricate.

## API 端點 / API endpoints

完整說明見 [docs/API.md](docs/API.md)；MCP 包裝見 [mcp/README.md](mcp/README.md)（未內建 MCP server，以 HTTP 為準）。

| 方法 Method | 路徑 Path | 說明 Description | 輸入 Input | 輸出 Output |
|---|---|---|---|---|
| GET | `/` | 網頁介面（雙語、MapLibre GL JS 地圖）Web UI | - | HTML |
| GET | `/api/health` | 健康檢查 | - | JSON {status,service,version} |
| GET | `/api/works` | 工程查詢（名稱/地址/機關/廠商、行政區、類別、推導狀態） | query q?,district?,type?,status?=ongoing\|future\|ended\|all,refresh?=1 | JSON {matched,total_upstream,stats,works,points} |
| GET | `/api/export.csv` | 去識別 CSV 下載 | query 同 /api/works | CSV |
| GET | `/api/sources` | 資料來源實測目錄＋全民督工/22 縣市 1999 專線 | - | JSON {integrated,link_only,hotlines} |
| GET | `/ogc` `/ogc/conformance` `/ogc/collections` `/ogc/collections/{id}` | OGC API - Features landing/conformance/collections（全部/施工中/未開工/已結束） | - | JSON |
| GET | `/ogc/collections/{id}/items` `/ogc/collections/{id}/items/{fid}` | GeoJSON features | query limit?=100(≤1000),offset?,bbox?=minLon,minLat,maxLon,maxLat,q?,district?,type? | GeoJSON FeatureCollection {numberMatched,numberReturned,links} |
| GET | `/wfs` | WFS 2.0 GetCapabilities/DescribeFeatureType/GetFeature | service=WFS,request,typeNames?=publicworks:{id},count?,startIndex?,bbox?,outputFormat? | XML/GML 或 GeoJSON |
| GET | `/wms` | WMS 1.3.0 GetCapabilities/GetMap/GetFeatureInfo（SVG/BMP 點位、依狀態著色） | service=WMS,request,layers?,bbox,width?,height?,format?,crs?=CRS:84\|EPSG:4326,i?/j? | XML/SVG/BMP/GeoJSON |

## curl 範例 / Examples

```bash
curl http://127.0.0.1:8919/api/health
curl "http://127.0.0.1:8919/api/works?status=ongoing&q=污水"
curl "http://127.0.0.1:8919/api/works?district=板橋區&status=all"
curl http://127.0.0.1:8919/api/sources
curl "http://127.0.0.1:8919/api/export.csv?status=ongoing" -o public-works.csv
curl http://127.0.0.1:8919/ogc/collections
curl "http://127.0.0.1:8919/ogc/collections/ntpc-road-excavation-ongoing/items?limit=5&bbox=121.40,24.94,121.48,25.00"
curl "http://127.0.0.1:8919/wfs?service=WFS&version=2.0.0&request=GetFeature&typeNames=publicworks:ntpc-road-excavation-ongoing&count=5&outputFormat=application/geo+json"
curl "http://127.0.0.1:8919/wms?service=WMS&version=1.3.0&request=GetCapabilities"
```

## 輸入輸出 / Input & output notes

`status` 預設 `ongoing`，依核准起訖日期與今日（Asia/Taipei）推導，非官方進度百分比，回傳含 `status_note_zh/en` 必須轉述。日期已轉西元、座標已轉 WGS84。來源聯絡人姓名與電話於解析時捨棄，不回傳。上游失敗回 502 JSON {error}，不得以舊資料或推測填補。examples/ 另有 sdk.py、sdk.js 與 Rust 範例。

## 限制 / Limitations

- 工程會公共工程概要查詢限 100 萬元以上在建工程、機關月填報、無公開 API；查無結果不代表無工程，進度以官方系統為準。
- 即時串接僅新北市道路挖掘案件（核准施工案件，非全部公共工程列管進度）；其他縣市與工程會標案／列管資料為官方連結導向，查無結果不代表無工程。
- OGC/WFS/WMS 僅四個新北狀態 collections（`ntpc-road-excavation` 全部含 unknown、-ongoing 施工中、-future 未開工、-ended 已結束）；上游失敗回 502 不回空圖層。WMS GetMap 僅 SVG/BMP、CRS84/EPSG:4326（1.3.0 EPSG:4326 bbox 為 lat,lon 軸序）。
- 施工狀態為日期推導；已核准但未實際進場、展延未更新等情形無法由開放資料得知，現場狀態以主管機關公告為準。
- 本平台無寫入端點，不代送通報／陳情；全民督工（0800-009-609、官方通報系統）或所在地 1999 由使用者本人確認送出。
- 非官方平台；結果應經專業判斷，不得作為行政處分或歸責認定之唯一依據。
