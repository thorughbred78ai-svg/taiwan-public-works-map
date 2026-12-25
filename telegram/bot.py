#!/usr/bin/env python3
"""Telegram query/push example for taiwan-public-works-map.

Standard library only. The bot token is read from the environment and is
never stored in this repository. Only chat IDs listed in
TELEGRAM_ALLOWED_CHAT_IDS may query data or subscribe to pushes.
"""
from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

API_BASE = os.environ.get("WORKS_API_BASE", "http://127.0.0.1:8919").rstrip("/")
STATE_PATH = Path(os.environ.get("TELEGRAM_STATE_PATH", "telegram_subscriptions.json"))
PUSH_INTERVAL_SECS = int(os.environ.get("TELEGRAM_PUSH_INTERVAL_SECS", "21600"))
MAX_MESSAGE = 3900

HELP = """台灣公共工程查詢 / Taiwan public works
/works [關鍵字] - 施工中工程查詢（新北市道路挖掘即時串接）
/district <行政區> - 依行政區查詢施工中工程
/future [關鍵字] - 未開工工程
/sources - 資料來源與全民督工專線
/subscribe [關鍵字] - 訂閱新工程推播
/unsubscribe - 取消訂閱
/subscriptions - 查看訂閱
/id - 顯示 chat id（設定白名單用）
也可直接輸入：工程
非官方平台；施工狀態為核准日期推導、非官方進度，查無不代表無工程。"""
ALIASES = {"工程": "/works"}

PUSH_HEADING = "🔔 新工程"
STATUS = {"ongoing": "施工中", "future": "未開工", "ended": "已結束"}


def format_work(item: dict[str, Any]) -> str:
    lines = [f"🏗️ {item.get('name', '')}｜{STATUS.get(str(item.get('status')), item.get('status', ''))}"]
    place = f"{item.get('county', '')}{item.get('district', '')}{item.get('village', '')}"
    if place or item.get("address"):
        lines.append(f"地點：{place} {item.get('address', '')}".strip())
    if item.get("start") or item.get("end"):
        lines.append(f"核准期間：{item.get('start', '?')} ～ {item.get('end', '?')}")
    if item.get("agency"):
        lines.append(f"機關：{item['agency']}")
    if item.get("contractor"):
        lines.append(f"廠商：{item['contractor']}")
    return "\n".join(lines)


def format_works(data: dict[str, Any], heading: str) -> str:
    works = data.get("works") or []
    if not works:
        return f"{heading}\n查無符合工程。查無不代表無工程（即時串接僅新北市道路挖掘案件）。"
    body = "\n\n".join(format_work(w) for w in works[:5])
    return clip(f"{heading}（符合 {data.get('matched', len(works))} 筆，顯示 {min(5, len(works))} 筆；狀態為日期推導）\n\n{body}")


def format_sources(data: dict[str, Any]) -> str:
    integrated = data.get("integrated") or []
    link_only = data.get("link_only") or []
    lines = [f"🗂️ 資料來源：即時串接 {len(integrated)} 個｜官方連結導向 {len(link_only)} 個"]
    lines.append("全民督工通報專線：0800-009-609")
    lines.append("工程會總機：02-8789-7500｜政府電子採購網客服：0800-080-512")
    lines.append("各縣市陳情：1999（境內撥打）")
    lines.append("本範例不代送通報；請至官方系統或撥專線，由本人確認送出。")
    return clip("\n".join(lines))


def fetch_items(keyword: str = "") -> list[dict[str, Any]]:
    params: dict[str, Any] = {"status": "all"}
    if keyword:
        params["q"] = keyword
    data = api_get("/api/works", params)
    return [{"id": str(w.get("id", "")), "text": format_work(w)}
            for w in data.get("works") or [] if w.get("id")]


def handle_command(command: str, arg: str) -> str | None:
    if command == "/works":
        params: dict[str, Any] = {"status": "ongoing"}
        if arg:
            params["q"] = arg
        return format_works(api_get("/api/works", params), "🏗️ 施工中工程")
    if command == "/district":
        if not arg:
            return "用法：/district 板橋區"
        return format_works(api_get("/api/works", {"status": "ongoing", "district": arg}),
                            f"🏗️ 施工中工程（{arg}）")
    if command == "/future":
        params = {"status": "future"}
        if arg:
            params["q"] = arg
        return format_works(api_get("/api/works", params), "🏗️ 未開工工程")
    if command == "/sources":
        return format_sources(api_get("/api/sources"))
    return None


def format_sample() -> str:
    return format_work({"name": "污水下水道工程", "status": "ongoing", "county": "新北市",
                        "district": "板橋區", "start": "2026-12-01", "end": "2027-01-31"})


def self_test_extra() -> None:
    assert "污水" in format_sample()
    assert "查無" in format_works({"works": []}, "工程")


def dry_run() -> str:
    return format_works(api_get("/api/works", {"status": "ongoing"}), "🏗️ 施工中工程")


def allowed_chat_ids() -> set[str]:
    raw = os.environ.get("TELEGRAM_ALLOWED_CHAT_IDS", "")
    return {part.strip() for part in raw.split(",") if part.strip()}


def is_authorized(chat_id: Any) -> bool:
    return str(chat_id) in allowed_chat_ids()


def api_get(path: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
    url = API_BASE + path
    if params:
        url += "?" + urllib.parse.urlencode(params)
    req = urllib.request.Request(url, headers={"Accept": "application/json"})
    with urllib.request.urlopen(req, timeout=90) as resp:
        return json.loads(resp.read().decode("utf-8"))


def clip(text: str) -> str:
    return text if len(text) <= MAX_MESSAGE else text[: MAX_MESSAGE - 20] + "\n…（已截斷）"


def load_state() -> dict[str, Any]:
    if not STATE_PATH.exists():
        return {"subscriptions": {}}
    try:
        data = json.loads(STATE_PATH.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {"subscriptions": {}}
    if not isinstance(data.get("subscriptions"), dict):
        data["subscriptions"] = {}
    return data


def save_state(state: dict[str, Any]) -> None:
    tmp = STATE_PATH.with_suffix(STATE_PATH.suffix + ".tmp")
    tmp.write_text(json.dumps(state, ensure_ascii=False, indent=2), encoding="utf-8")
    tmp.replace(STATE_PATH)


def subscribe(chat_id: Any, keyword: str, state: dict[str, Any]) -> str:
    items = fetch_items(keyword)
    state["subscriptions"][str(chat_id)] = {
        "keyword": keyword,
        "seen_ids": [str(item["id"]) for item in items if item.get("id")],
    }
    save_state(state)
    return f"已訂閱「{keyword or '全部'}」推播（目前 {len(items)} 筆作為基準，不補推舊資料）。"


def new_push_messages(state: dict[str, Any]) -> list[tuple[str, str]]:
    """Return (chat_id, text) for newly seen matching items; updates state."""
    messages: list[tuple[str, str]] = []
    changed = False
    for chat_id, sub in list(state.get("subscriptions", {}).items()):
        keyword = str(sub.get("keyword") or "")
        items = fetch_items(keyword)
        seen = set(sub.get("seen_ids") or [])
        fresh = [item for item in items if str(item.get("id")) not in seen]
        if fresh:
            body = "\n\n".join(item["text"] for item in fresh[:5])
            messages.append((chat_id, clip(f"{PUSH_HEADING}（{keyword or '全部'}，共 {len(fresh)} 筆）\n\n{body}")))
        sub["seen_ids"] = [str(item["id"]) for item in items if item.get("id")]
        changed = True
    if changed:
        save_state(state)
    return messages


def handle_text(chat_id: Any, text: str, state: dict[str, Any]) -> str:
    text = (text or "").strip()
    if text in {"/id", "id"}:
        return f"chat id: {chat_id}\n請將此值加入 TELEGRAM_ALLOWED_CHAT_IDS 後重新啟動。"
    if not is_authorized(chat_id):
        return "未授權的 chat。請先傳 /id，並由管理者加入白名單。"
    if text in ALIASES:
        text = ALIASES[text]
    parts = text.split(maxsplit=1)
    command = parts[0].split("@", 1)[0].lower() if parts else ""
    arg = parts[1].strip() if len(parts) > 1 else ""
    try:
        if command in {"/start", "/help"}:
            return HELP
        if command == "/subscribe":
            return subscribe(chat_id, arg, state)
        if command == "/unsubscribe":
            existed = state["subscriptions"].pop(str(chat_id), None) is not None
            save_state(state)
            return "已取消訂閱。" if existed else "目前沒有訂閱。"
        if command == "/subscriptions":
            sub = state["subscriptions"].get(str(chat_id))
            return f"目前訂閱：{sub.get('keyword') or '全部'}" if sub else "目前沒有訂閱。"
        result = handle_command(command, arg)
        if result is not None:
            return result
    except Exception as exc:  # keep bot alive; never echo token-bearing URLs
        return f"查詢失敗：{type(exc).__name__}。請確認本機平台已啟動（{API_BASE}）。"
    return HELP


class Telegram:
    def __init__(self, token: str):
        self.base = f"https://api.telegram.org/bot{token}"

    def call(self, method: str, payload: dict[str, Any]) -> dict[str, Any]:
        req = urllib.request.Request(
            f"{self.base}/{method}",
            data=json.dumps(payload).encode("utf-8"),
            headers={"Content-Type": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=40) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def send(self, chat_id: Any, text: str) -> None:
        self.call("sendMessage", {"chat_id": chat_id, "text": clip(text), "disable_web_page_preview": True})


def run_bot() -> int:
    token = os.environ.get("TELEGRAM_BOT_TOKEN", "")
    if not token:
        print("TELEGRAM_BOT_TOKEN is required", file=sys.stderr)
        return 2
    if not allowed_chat_ids():
        print("TELEGRAM_ALLOWED_CHAT_IDS is empty; only /id will answer", file=sys.stderr)
    tg = Telegram(token)
    state = load_state()
    offset = 0
    next_push = time.monotonic() + PUSH_INTERVAL_SECS
    while True:
        try:
            data = tg.call("getUpdates", {"offset": offset, "timeout": 5})
            for update in data.get("result", []):
                offset = max(offset, int(update.get("update_id", 0)) + 1)
                message = update.get("message") or {}
                chat_id = (message.get("chat") or {}).get("id")
                if chat_id is not None and message.get("text"):
                    tg.send(chat_id, handle_text(chat_id, message["text"], state))
            if time.monotonic() >= next_push:
                for chat_id, text in new_push_messages(state):
                    if is_authorized(chat_id):
                        tg.send(chat_id, text)
                next_push = time.monotonic() + PUSH_INTERVAL_SECS
        except KeyboardInterrupt:
            return 0
        except Exception as exc:
            print(f"polling error: {type(exc).__name__}", file=sys.stderr)
            time.sleep(5)


def self_test() -> int:
    os.environ["TELEGRAM_ALLOWED_CHAT_IDS"] = "123"
    state: dict[str, Any] = {"subscriptions": {}}
    assert "未授權" in handle_text(999, "/help", state)
    assert "123" in handle_text(123, "/id", state)
    self_test_extra()
    print("self-test ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true", help="offline logic test")
    parser.add_argument("--dry-run", action="store_true", help="query local API and print, no Telegram")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.dry_run:
        print(dry_run())
        return 0
    return run_bot()


if __name__ == "__main__":
    raise SystemExit(main())
