# MCP 包裝說明 / MCP wrapping notes

本 repo 未內建 MCP server；Agent 以 HTTP 呼叫本機服務為準（`http://127.0.0.1:8919`，先打 `/api/health`，連不上先啟動服務或確認 socket activation，不要假造結果）。
No MCP server is bundled; agents call the local HTTP service (health-check first, never fabricate results if it is down).

建議 MCP tools（唯讀；本平台無寫入端點，不代送通報）/ Suggested read-only MCP tools:

| Tool | 對應端點 Endpoint | 輸入 Input | 說明 Description |
|---|---|---|---|
| `public_works_search` | `GET /api/works` | `q?, district?, type?, status?=ongoing\|future\|ended\|all` | 以地址／工程名稱／機關／廠商查詢施工中（預設）公共工程，含座標與推導狀態 Search works by address/name/agency/contractor with coordinates and derived status |
| `public_works_sources` | `GET /api/sources` | - | 資料來源實測目錄（含工程會公共工程概要查詢官方入口，限 100 萬元以上在建、月填報、無公開 API）、全民督工與 22 縣市 1999 專線 Source catalog (incl. PCC public-works summary official entry, NT$1M+ in-construction, monthly reporting, no public API) and hotlines |
| `public_works_export` | `GET /api/export.csv` | 同 search | 去識別 CSV De-identified CSV |
| `public_works_ogc_items` | `GET /ogc/collections/{id}/items` | `id=ntpc-road-excavation[-ongoing\|-future\|-ended], limit?, offset?, bbox?, q?, district?, type?` | OGC API - Features GeoJSON（另有 WFS 2.0 `/wfs`、WMS 1.3.0 `/wms` 供 QGIS）OGC GeoJSON; WFS/WMS for QGIS |

包裝範例（Python，stdio MCP server 內呼叫 HTTP）/ Wrapping sketch:

```python
import json, urllib.parse, urllib.request

BASE = "http://127.0.0.1:8919"

def public_works_search(q="", district="", type="", status="ongoing"):
    params = {k: v for k, v in
              {"q": q, "district": district, "type": type, "status": status}.items() if v}
    url = BASE + "/api/works?" + urllib.parse.urlencode(params)
    with urllib.request.urlopen(url, timeout=30) as r:
        d = json.load(r)
    return {"matched": d["matched"], "works": d["works"][:20],
            "status_note": d["status_note_en"]}
```

注意 / Notes：施工狀態為日期推導、非官方進度；工程名稱與地址為專名（zh-TW 原文）；通報缺失請導向全民督工 0800-009-609／官方通報系統或所在地 1999，由使用者確認送出。Status is date-derived, not official progress; names/addresses are zh-TW proper nouns; defect reports go to the official channels with user confirmation.
