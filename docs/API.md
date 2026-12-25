# API 文件 / API Reference

服務僅綁 `127.0.0.1:8919`、無登入、無需 Authorization header、**無任何寫入端點**（不代送陳情／通報；通報請至全民督工官方系統或撥 1999，由使用者本人確認送出）。
The service binds localhost only, needs no auth, and has **no write endpoints** (it never submits petitions/reports; use the official citizen-oversight system or 1999 and confirm submission yourself).

## GET /api/health

```json
{"status":"ok","service":"taiwan-public-works-map","version":"1.1.0"}
```

## GET /api/works

即時串接新北市政府道路挖掘資訊（免金鑰、快取 30 分鐘）。Live New Taipei City road excavation works (no key, 30-minute cache).

| 參數 Param | 說明 Description |
|---|---|
| `q` | 關鍵字：工程名稱／施工地點（地址）／申請單位／施工廠商／行政區 Keyword over name, site address, agency, contractor, district |
| `district` | 行政區（如 `板橋區`）District |
| `type` | 案件類別：`一般`／`民生`／`新建房屋`／`緊急`／`計畫` Case type |
| `status` | 推導施工狀態：`ongoing`（預設）／`future`／`ended`／`all` Derived status (default ongoing) |
| `refresh=1` | 強制重新抓取上游 Force upstream refresh |

回傳 Response：`{source, source_label_zh/en, source_url, fetched_at_unix, today_taipei, total_upstream, matched, map_points, map_truncated, status_note_zh/en, stats_all, stats_matched, works[≤300], points[≤3000]}`

`works[]` 欄位 Fields：`id, name, county, district, village, address, case_type, agency, contractor, exam_unit, start, end, work_period, permit_status, status, lat, lng, source`。
日期已由民國年轉西元 `YYYY-MM-DD`；座標由 TWD97 TM2 轉 WGS84。Dates converted from ROC years; coordinates converted from TWD97 TM2 to WGS84.
**個資**：來源聯絡人姓名、電話、手機欄位於解析時捨棄，不回傳。Contact names/phones are discarded at parse time.
**狀態推導**：`status` 依核准起訖與今日（Asia/Taipei）比較：起≤今日≤訖＝`ongoing`、起>今日＝`future`、訖<今日＝`ended`，非官方進度百分比。Status is derived, not an official progress percentage.
上游失敗回 `502 {error, hint_zh, hint_en}`，不假造資料。Upstream failure returns 502; no fabricated data.

```bash
curl http://127.0.0.1:8919/api/health
curl "http://127.0.0.1:8919/api/works?status=ongoing&q=污水"
curl "http://127.0.0.1:8919/api/works?district=板橋區&status=all"
```

## GET /api/export.csv

同 `/api/works` 篩選參數，下載去識別 CSV（欄位同上）。Same filters as `/api/works`; de-identified CSV download.

```bash
curl "http://127.0.0.1:8919/api/export.csv?status=ongoing" -o public-works.csv
```

## GET /api/sources

資料來源目錄與 2026-12-25 實測結果：`integrated[]`（即時串接）、`link_only[]`（無法穩定免金鑰串接，誠實標示原因＋官方連結：工程會公共工程概要查詢（`https://pcic.pcc.gov.tw/pwc-web/service/bidCaa001`，可依標案名稱／執行機關查工程概要、施工地點與進度；限 100 萬元以上在建工程、機關月填報、無公開 API，條目含 `api_available:false` 與 `scope_zh/en`）、全民督工／政府電子採購網、臺北今日施工、臺中道路挖掘／交通維持、桃園道路挖掘、高雄道路挖掘）、`hotlines`（全民督工 0800-009-609、工程會總機、採購網客服、閒置通報、22 縣市 1999 與已查證外縣市號碼＋官網）、個資與寫入端點說明。
Source catalog with 2026-12-25 live-test results: integrated vs link-only sources (with honest reasons and official links; including the PCC public-works summary search at `https://pcic.pcc.gov.tw/pwc-web/service/bidCaa001` — tender-name / executing-agency search for summary, site and progress, NT$1 million+ in-construction projects only, monthly agency reporting, no public API, `api_available:false` with `scope_zh/en`), hotlines including citizen oversight 0800-009-609 and all 22 county/city 1999 entries, privacy and write-endpoint notes.

```bash
curl http://127.0.0.1:8919/api/sources
```
