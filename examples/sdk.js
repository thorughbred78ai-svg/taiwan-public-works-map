// SDK example (fetch, Node 18+ / browser): query the local platform API.
const BASE = "http://127.0.0.1:8919";
async function get(path, params = {}) {
  const url = BASE + path + "?" + new URLSearchParams(params);
  const r = await fetch(url);
  if (!r.ok) throw new Error(await r.text());
  return r.json();
}
const data = await get("/api/works", { status: "ongoing", q: "污水" });
console.log("matched:", data.matched, "upstream:", data.total_upstream);
for (const w of data.works.slice(0, 5))
  console.log(w.district, w.name, w.start, "~", w.end, w.status);
const cols = await get("/ogc/collections");
console.log("ogc collections:", cols.collections.map(c => [c.id, c.numberMatched]));
const src = await get("/api/sources");
console.log("citizen oversight:", src.hotlines.citizen_oversight.phone);
