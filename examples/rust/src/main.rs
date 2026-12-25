// SDK example (Rust + ureq): query the local platform API.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut resp = ureq::get("http://127.0.0.1:8919/api/works?status=ongoing").call()?;
    let body = resp.body_mut().read_to_string()?;
    let v: serde_json::Value = serde_json::from_str(&body)?;
    println!("matched: {} upstream: {}", v["matched"], v["total_upstream"]);
    for w in v["works"].as_array().into_iter().flatten().take(5) {
        println!("{} {} {} ~ {} {}", w["district"], w["name"], w["start"], w["end"], w["status"]);
    }
    Ok(())
}
