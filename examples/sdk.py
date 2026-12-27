#!/usr/bin/env python3
"""SDK example (stdlib only): query the local platform API."""
import json
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8919"

def get(path, **params):
    url = BASE + path + ("?" + urllib.parse.urlencode(params) if params else "")
    with urllib.request.urlopen(url, timeout=30) as r:
        return json.load(r)

if __name__ == "__main__":
    print(get("/api/health"))
    data = get("/api/works", status="ongoing", q="污水")
    print("matched:", data["matched"], "upstream:", data["total_upstream"])
    for w in data["works"][:5]:
        print(w["district"], w["name"], w["start"], "~", w["end"], w["status"])
    cols = get("/ogc/collections")
    print("ogc collections:", [(c["id"], c["numberMatched"]) for c in cols["collections"]])
    items = get("/ogc/collections/ntpc-road-excavation-ongoing/items", limit=5)
    print("ogc ongoing matched:", items["numberMatched"])
    src = get("/api/sources")
    print("citizen oversight:", src["hotlines"]["citizen_oversight"]["phone"])
    print("counties:", len(src["hotlines"]["counties"]))
