use chrono::{Duration, Utc};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::path::Path;

const USER: &str = "1012905";
const START: &str = "<!-- GITHUB:START -->";
const END: &str = "<!-- GITHUB:END -->";
const MARKET_START: &str = "<!-- MARKET:START -->";
const MARKET_END: &str = "<!-- MARKET:END -->";
const SECIDS: [&str; 6] = ["1.000001", "0.399001", "0.399006", "100.NDX", "100.DJIA", "100.SPX"];
const EASTMONEY_HOSTS: [&str; 4] = [
    "https://push2.eastmoney.com",
    "https://push2delay.eastmoney.com",
    "https://82.push2.eastmoney.com",
    "https://28.push2.eastmoney.com",
];
const EASTMONEY_PATH: &str = "/api/qt/ulist.np/get?fltt=2&invt=2&fields=f2,f3,f4,f5,f12,f13,f14,f15,f16,f17,f18&secids=1.000001,0.399001,0.399006,100.NDX,100.DJIA,100.SPX";
const TENCENT_URL: &str = "https://qt.gtimg.cn/q=s_sh000001,s_sz399001,s_sz399006,s_usIXIC,s_usDJI,s_usINX";

#[derive(Clone)]
struct Quote {
    name: String,
    code: String,
    market: i64,
    price: f64,
    pct: f64,
    change: f64,
    high: f64,
    low: f64,
    open: f64,
    prev: f64,
    volume: f64,
    source: String,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn curl_bytes(url: &str, accept: &str, token: Option<&str>) -> Result<Vec<u8>, String> {
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "-sS",
        "--compressed",
        "--max-time",
        "25",
        "-H",
        &format!("Accept: {}", accept),
        "-H",
        "User-Agent: profile-bot/0.1",
    ]);
    if let Some(t) = token {
        cmd.args(["-H", &format!("Authorization: Bearer {}", t)]);
    }
    cmd.arg(url);
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    Ok(out.stdout)
}

fn get(url: &str, token: Option<&str>) -> Result<Value, String> {
    let bytes = curl_bytes(url, "application/vnd.github+json", token)?;
    serde_json::from_slice::<Value>(&bytes).map_err(|e| e.to_string())
}

fn get_text_gbk(url: &str) -> Result<String, String> {
    let bytes = curl_bytes(url, "*/*", None)?;
    Ok(encoding_rs::GBK.decode(&bytes).0.into_owned())
}

fn search_count(kind: &str, token: Option<&str>) -> Option<u64> {
    let url = format!(
        "https://api.github.com/search/{}?q=author:{}+{}&per_page=1",
        kind, USER, if kind == "commits" { "" } else { "type:" }
    );
    let url = if kind == "commits" {
        url
    } else if kind == "issues" {
        format!("https://api.github.com/search/issues?q=author:{}+type:issue&per_page=1", USER)
    } else {
        format!("https://api.github.com/search/issues?q=author:{}+type:pr&per_page=1", USER)
    };
    get(&url, token)
        .ok()
        .and_then(|v| v.get("total_count").and_then(|x| x.as_u64()))
}

fn fmt_num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out.chars().rev().collect()
}

fn stats_svg(rows: &[(String, String, u64)], lang: &str) -> String {
    let zh = lang == "zh";
    let title = if zh { "GitHub 统计" } else { "GitHub Stats" };
    let mut body = String::new();
    for (i, (zh_label, en_label, value)) in rows.iter().enumerate() {
        let y = 78 + i * 30;
        let label = if zh { zh_label } else { en_label };
        body.push_str(&format!(
            r##"<circle cx="28" cy="{}" r="4" fill="#4c71f2"/><text x="42" y="{}" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="12" fill="#333333">{}</text><text x="396" y="{}" text-anchor="end" font-family="system-ui, sans-serif" font-size="13" font-weight="600" fill="#333333">{}</text>"##,
            y - 4,
            y,
            esc(label),
            y,
            fmt_num(*value)
        ));
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="420" height="300" viewBox="0 0 420 300">
  <rect x="1" y="1" width="418" height="298" rx="12" fill="#ffffff" stroke="#e4e2e2" stroke-width="1.5"/>
  <text x="24" y="42" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="18" font-weight="700" fill="#4c71f2">{}</text>
  {}
</svg>
"##,
        title, body
    )
}

fn lang_color(name: &str) -> &'static str {
    match name.to_ascii_lowercase().as_str() {
        "rust" => "#dea584",
        "typescript" => "#3178c6",
        "javascript" => "#f1e05a",
        "vue" => "#41b883",
        "html" => "#e34c26",
        "css" => "#563d7c",
        "python" => "#3572a5",
        "go" => "#00add8",
        "c" => "#555555",
        "c++" => "#f34b7d",
        "java" => "#b07219",
        "shell" => "#89e051",
        _ => "#8c959f",
    }
}

fn langs_svg(langs: &[(String, u64, f64)], lang: &str) -> String {
    let zh = lang == "zh";
    let title = if zh { "常用语言" } else { "Most Used Languages" };
    let mut body = String::new();
    for (i, (name, _bytes, pct)) in langs.iter().enumerate() {
        let y = 82 + i * 34;
        let width = (pct * 300.0).max(2.0);
        body.push_str(&format!(
            r##"<text x="24" y="{}" font-family="system-ui, sans-serif" font-size="12" fill="#333333">{}</text><text x="396" y="{}" text-anchor="end" font-family="system-ui, sans-serif" font-size="11" fill="#57606a">{:.1}%</text><rect x="24" y="{}" width="300" height="7" rx="3.5" fill="#eef0f3"/><rect x="24" y="{}" width="{:.1}" height="7" rx="3.5" fill="{}"/>"##,
            y,
            esc(name),
            y,
            pct * 100.0,
            y + 8,
            y + 8,
            width,
            lang_color(name)
        ));
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="420" height="300" viewBox="0 0 420 300">
  <rect x="1" y="1" width="418" height="298" rx="12" fill="#ffffff" stroke="#e4e2e2" stroke-width="1.5"/>
  <text x="24" y="42" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="18" font-weight="700" fill="#4c71f2">{}</text>
  {}
</svg>
"##,
        title, body
    )
}

fn activity_svg(counts: &[u64], dates: &[String], lang: &str) -> String {
    let zh = lang == "zh";
    let title = if zh { "GitHub 活动" } else { "GitHub Activity" };
    let subtitle = if zh {
        "最近 30 天公开事件".to_string()
    } else {
        "Public events in the last 30 days".to_string()
    };
    let max_count = counts.iter().copied().max().unwrap_or(1).max(1);
    let max_label = if zh {
        format!("最高 {}", max_count)
    } else {
        format!("max {}", max_count)
    };
    let left = 30.0;
    let right = 870.0;
    let top = 78.0;
    let bottom = 150.0;
    let step = (right - left) / counts.len().max(1) as f64;
    let bw = step * 0.62;
    let mut bars = String::new();
    let mut line = String::new();
    for (i, count) in counts.iter().enumerate() {
        let x = left + step * i as f64 + (step - bw) / 2.0;
        let h = (*count as f64 / max_count as f64) * (bottom - top);
        let y = bottom - h;
        bars.push_str(&format!(
            r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="2" fill="#4c71f2" opacity="{:.2}"/>"##,
            x,
            y,
            bw,
            h.max(1.0),
            0.28 + 0.52 * (*count as f64 / max_count as f64)
        ));
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&format!("{:.1},{:.1}", x + bw / 2.0, y));
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="900" height="200" viewBox="0 0 900 200">
  <rect x="1" y="1" width="898" height="198" rx="12" fill="#ffffff" stroke="#e4e2e2" stroke-width="1.5"/>
  <text x="24" y="34" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="18" font-weight="700" fill="#4c71f2">{}</text>
  <text x="24" y="54" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="11" fill="#333333">{}</text>
  <text x="876" y="34" text-anchor="end" font-family="system-ui, sans-serif" font-size="11" fill="#333333">{}</text>
  {}
  <polyline points="{}" fill="none" stroke="#4c71f2" stroke-width="2" stroke-linejoin="round" opacity="0.9"/>
  <text x="30" y="180" font-family="system-ui, sans-serif" font-size="10" fill="#333333">{}</text>
  <text x="870" y="180" text-anchor="end" font-family="system-ui, sans-serif" font-size="10" fill="#333333">{}</text>
</svg>
"##,
        title,
        subtitle,
        max_label,
        bars,
        line,
        dates.first().map(|d| &d[5..]).unwrap_or(""),
        dates.last().map(|d| &d[5..]).unwrap_or("")
    )
}

fn replace_block(path: &Path, block: &str) -> bool {
    let Ok(text) = fs::read_to_string(path) else { return false };
    let Some(a) = text.find(START) else { return false };
    let Some(b) = text.find(END) else { return false };
    let updated = format!("{}{}\n{}\n{}{}", &text[..a], START, block, END, &text[b + END.len()..]);
    if updated == text {
        return false;
    }
    let _ = fs::write(path, updated);
    true
}

fn num(v: &Value, key: &str) -> f64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn parse_eastmoney(v: &Value, source: &str) -> Vec<Quote> {
    let empty = Vec::new();
    let arr = v
        .get("data")
        .and_then(|d| d.get("diff"))
        .and_then(|x| x.as_array())
        .unwrap_or(&empty);
    arr.iter()
        .filter_map(|x| {
            Some(Quote {
                name: x.get("f14")?.as_str()?.to_string(),
                code: x.get("f12")?.as_str()?.to_string(),
                market: x.get("f13")?.as_i64().unwrap_or(0),
                price: num(x, "f2"),
                pct: num(x, "f3"),
                change: num(x, "f4"),
                high: num(x, "f15"),
                low: num(x, "f16"),
                open: num(x, "f17"),
                prev: num(x, "f18"),
                volume: num(x, "f5"),
                source: source.to_string(),
            })
        })
        .collect()
}

fn parse_tencent(text: &str) -> Vec<Quote> {
    let mut out = Vec::new();
    for part in text.split(';') {
        let Some(eq) = part.find('=') else { continue };
        let key = part[..eq].trim().trim_start_matches("v_");
        let body = part[eq + 1..].trim().trim_matches('"');
        let p: Vec<&str> = body.split('~').collect();
        if p.len() < 7 {
            continue;
        }
        let (market, code) = match key {
            "s_sh000001" => (1, "000001"),
            "s_sz399001" => (0, "399001"),
            "s_sz399006" => (0, "399006"),
            "s_usIXIC" => (100, "NDX"),
            "s_usDJI" => (100, "DJIA"),
            "s_usINX" => (100, "SPX"),
            _ => continue,
        };
        let Ok(price) = p[3].parse::<f64>() else { continue };
        let Ok(change) = p[4].parse::<f64>() else { continue };
        let Ok(pct) = p[5].parse::<f64>() else { continue };
        let volume = p[6].parse::<f64>().unwrap_or(0.0);
        let prev = price - change;
        out.push(Quote {
            name: p[1].to_string(),
            code: code.to_string(),
            market,
            price,
            pct,
            change,
            high: price.max(prev),
            low: price.min(prev),
            open: prev,
            prev,
            volume,
            source: "腾讯财经(备用)".to_string(),
        });
    }
    out
}

fn fetch_market() -> Result<(Vec<Quote>, String), String> {
    let mut errors = Vec::new();
    for host in EASTMONEY_HOSTS {
        let url = format!("{}{}", host, EASTMONEY_PATH);
        match curl_bytes(&url, "*/*", None)
            .and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string()))
        {
            Ok(v) => {
                let quotes = parse_eastmoney(&v, "东方财富");
                if !quotes.is_empty() {
                    return Ok((quotes, "东方财富".to_string()));
                }
            }
            Err(e) => errors.push(format!("{}: {}", host, e)),
        }
    }
    match get_text_gbk(TENCENT_URL) {
        Ok(text) => {
            let quotes = parse_tencent(&text);
            if !quotes.is_empty() {
                return Ok((quotes, "腾讯财经(备用)".to_string()));
            }
        }
        Err(e) => errors.push(format!("tencent: {}", e)),
    }
    Err(errors.join(" | "))
}

fn secid(q: &Quote) -> String {
    format!("{}.{}", q.market, q.code)
}

fn slug_of(q: &Quote) -> String {
    match secid(q).as_str() {
        "1.000001" => "sh000001",
        "0.399001" => "sz399001",
        "0.399006" => "sz399006",
        "100.NDX" => "nasdaq",
        "100.DJIA" => "dowjones",
        "100.SPX" => "sp500",
        _ => "index",
    }
    .to_string()
}

fn fmt_volume(value: f64, zh: bool) -> String {
    if zh {
        if value >= 1e8 {
            return format!("{:.2}亿", value / 1e8);
        }
        if value >= 1e4 {
            return format!("{:.2}万", value / 1e4);
        }
        return format!("{:.0}", value);
    }
    if value >= 1e9 {
        format!("{:.2}B", value / 1e9)
    } else if value >= 1e6 {
        format!("{:.2}M", value / 1e6)
    } else if value >= 1e3 {
        format!("{:.1}K", value / 1e3)
    } else {
        format!("{:.0}", value)
    }
}

fn en_name(name: &str) -> &'static str {
    match name {
        "上证指数" => "Shanghai Composite",
        "深证成指" => "Shenzhen Component",
        "创业板指" => "ChiNext",
        "纳斯达克" => "Nasdaq Composite",
        "道琼斯" => "Dow Jones",
        "标普500" => "S&P 500",
        _ => "Index",
    }
}

fn market_svg(q: &Quote, lang: &str) -> String {
    let zh = lang == "zh";
    let name = if zh { q.name.clone() } else { en_name(&q.name).to_string() };
    let slug = slug_of(q);
    let color = if q.pct > 0.0 {
        if zh { "#ff5c5c" } else { "#3fb950" }
    } else if q.pct < 0.0 {
        if zh { "#3fb950" } else { "#ff5c5c" }
    } else {
        "#8b949e"
    };
    let arrow = if q.pct > 0.0 { "▲" } else if q.pct < 0.0 { "▼" } else { "—" };
    let bar_low = q.low.min(q.prev);
    let bar_high = q.high.max(q.prev);
    let span = (bar_high - bar_low).max(0.01);
    let (left, right) = (240.0, 414.0);
    let bar_width = right - left;
    let close_x = left + (q.price - bar_low) / span * (right - left);
    let prev_x = left + (q.prev - bar_low) / span * (right - left);
    let code_label = if zh { "指数" } else { "Index" };
    let note = if zh { "最近收盘 · 红涨绿跌" } else { "Last close" };
    let range_label = if zh { "日内区间" } else { "Day range" };
    let footer = if zh {
        format!("{} · 仅供参考", q.source)
    } else {
        format!("{} · info only", q.source)
    };
    let pct_text = format!("{} {:.2} ({:+.2}%)", arrow, q.change.abs(), q.pct);
    let labels = if zh { ["高", "低", "开", "量"] } else { ["High", "Low", "Open", "Vol"] };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="440" height="220" viewBox="0 0 440 220">
  <defs>
    <linearGradient id="bg-{slug}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#182236"/><stop offset="1" stop-color="#0d1421"/></linearGradient>
    <radialGradient id="glow-{slug}" cx="1" cy="0" r="1"><stop offset="0" stop-color="{color}" stop-opacity="0.20"/><stop offset="1" stop-color="{color}" stop-opacity="0"/></radialGradient>
    <clipPath id="clip-{slug}"><rect x="6" y="6" width="428" height="208" rx="18"/></clipPath>
  </defs>
  <rect x="6" y="6" width="428" height="208" rx="18" fill="url(#bg-{slug})" stroke="#2a3549" stroke-width="1"/>
  <g clip-path="url(#clip-{slug})">
    <rect x="6" y="6" width="428" height="208" fill="url(#glow-{slug})"/>
    <rect x="6" y="6" width="428" height="3" fill="{color}" opacity="0.9"/>
    <circle cx="404" cy="34" r="28" fill="{color}" opacity="0.07"/>
    <circle cx="404" cy="34" r="28" fill="none" stroke="{color}" stroke-opacity="0.18"/>
  </g>
  <text x="26" y="43" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="19" font-weight="700" fill="#f3f7fd">{name}</text>
  <text x="26" y="62" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="10" fill="#8b98ac">{code_label}: {code} · {note}</text>
  <text x="414" y="62" text-anchor="end" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="9" fill="#66738a">{footer}</text>
  <text x="26" y="114" font-family="system-ui, -apple-system, sans-serif" font-size="38" font-weight="700" fill="#ffffff" letter-spacing="-0.5">{price:.2}</text>
  <rect x="26" y="128" width="188" height="28" rx="14" fill="{color}" fill-opacity="0.15" stroke="{color}" stroke-opacity="0.35"/>
  <text x="38" y="147" font-family="system-ui, sans-serif" font-size="12.5" font-weight="700" fill="{color}">{pct_text}</text>
  <text x="240" y="84" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="9" fill="#8b98ac">{range_label}</text>
  <rect x="{left}" y="98" width="{bar_width}" height="6" rx="3" fill="#2b3649"/>
  <line x1="{prev_x:.1}" y1="92" x2="{prev_x:.1}" y2="110" stroke="#8492a6" stroke-width="1.2" stroke-dasharray="3 2"/>
  <circle cx="{close_x:.1}" cy="101" r="5" fill="{color}" stroke="#ffffff" stroke-width="1.8"/>
  <text x="{left}" y="124" font-family="system-ui, sans-serif" font-size="9" fill="#8b98ac">{low:.2}</text>
  <text x="{right}" y="124" text-anchor="end" font-family="system-ui, sans-serif" font-size="9" fill="#8b98ac">{high:.2}</text>
  <line x1="26" y1="168" x2="414" y2="168" stroke="#2b3649" stroke-width="1"/>
  <text x="26" y="185" font-size="9" fill="#7d8ba0">{l0}</text><text x="26" y="202" font-size="12" font-weight="600" fill="#e7eef8">{v0}</text>
  <text x="128" y="185" font-size="9" fill="#7d8ba0">{l1}</text><text x="128" y="202" font-size="12" font-weight="600" fill="#e7eef8">{v1}</text>
  <text x="230" y="185" font-size="9" fill="#7d8ba0">{l2}</text><text x="230" y="202" font-size="12" font-weight="600" fill="#e7eef8">{v2}</text>
  <text x="332" y="185" font-size="9" fill="#7d8ba0">{l3}</text><text x="332" y="202" font-size="12" font-weight="600" fill="#e7eef8">{v3}</text>
</svg>
"##,
        slug = slug,
        name = esc(&name),
        code = q.code,
        code_label = code_label,
        note = note,
        footer = esc(&footer),
        color = color,
        price = q.price,
        pct_text = pct_text,
        range_label = range_label,
        left = left,
        right = right,
        bar_width = bar_width,
        prev_x = prev_x,
        close_x = close_x,
        low = q.low,
        high = q.high,
        l0 = labels[0],
        v0 = format!("{:.2}", q.high),
        l1 = labels[1],
        v1 = format!("{:.2}", q.low),
        l2 = labels[2],
        v2 = format!("{:.2}", q.open),
        l3 = labels[3],
        v3 = fmt_volume(q.volume, zh),
    )
}

fn legend_svg(group: &str, lang: &str) -> String {
    let zh = lang == "zh";
    let (title, big, line1, line2, accent) = if group == "a" {
        if zh {
            ("A 股", "3 大指数", "红涨绿跌", "每个交易日收盘后更新", "#ff5c5c")
        } else {
            ("A-shares", "3 indices", "Red up / green down", "Updated after each close", "#ff5c5c")
        }
    } else if zh {
        ("美股", "3 大指数", "绿涨红跌", "每个交易日收盘后更新", "#3fb950")
    } else {
        ("US markets", "3 indices", "Green up / red down", "Updated after each close", "#3fb950")
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="440" height="220" viewBox="0 0 440 220">
  <defs>
    <linearGradient id="legend-{group}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#182236"/><stop offset="1" stop-color="#0d1421"/></linearGradient>
  </defs>
  <rect x="6" y="6" width="428" height="208" rx="18" fill="url(#legend-{group})" stroke="#2a3549" stroke-width="1"/>
  <rect x="6" y="6" width="5" height="208" rx="2.5" fill="{accent}"/>
  <circle cx="390" cy="100" r="42" fill="{accent}" opacity="0.07"/>
  <circle cx="390" cy="100" r="24" fill="none" stroke="{accent}" stroke-width="2" opacity="0.25"/>
  <text x="26" y="43" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="19" font-weight="700" fill="#f3f7fd">{title}</text>
  <text x="26" y="98" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="34" font-weight="700" fill="{accent}">{big}</text>
  <text x="26" y="132" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="12" fill="#b9c4d4">{line1}</text>
  <text x="26" y="154" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="12" fill="#8b98ac">{line2}</text>
</svg>
"##,
        group = group,
        accent = accent,
        title = esc(title),
        big = esc(big),
        line1 = esc(line1),
        line2 = esc(line2)
    )
}

fn market_block(quotes: &[Quote], lang: &str) -> String {
    let zh = lang == "zh";
    let suffix = if zh { "" } else { "-en" };
    let mut sorted = quotes.to_vec();
    sorted.sort_by_key(|q| {
        SECIDS
            .iter()
            .position(|s| *s == secid(q))
            .unwrap_or(99)
    });
    let mut items: Vec<(String, String)> = sorted
        .iter()
        .map(|q| (slug_of(q), if zh { q.name.clone() } else { en_name(&q.name).to_string() }))
        .collect();
    let cn_items = items.drain(..3.min(items.len())).collect::<Vec<_>>();
    let us_items = items;
    let grid = |part: &[(String, String)]| -> String {
        part.chunks(2)
            .map(|chunk| {
                let imgs = chunk
                    .iter()
                    .map(|(slug, name)| {
                        format!(
                            r#"<img src="assets/cards-v3/{slug}{suffix}.svg" alt="{}" width="48%">"#,
                            esc(name),
                            slug = slug,
                            suffix = suffix
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("<p align=\"center\">{}</p>", imgs)
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    let cn = grid(&cn_items);
    let us = grid(&us_items);
    let (legend_a_name, legend_us_name) = if zh { ("A 股说明", "美股说明") } else { ("A-share legend", "US legend") };
    let legend = format!(
        "<p align=\"center\"><img src=\"assets/cards-v3/legend-a{suffix}.svg\" alt=\"{}\" width=\"48%\"> <img src=\"assets/cards-v3/legend-us{suffix}.svg\" alt=\"{}\" width=\"48%\"></p>",
        esc(legend_a_name),
        esc(legend_us_name)
    );
    let (h1, h2, note) = if zh {
        (
            "### 🇨🇳 A 股",
            "### 🇺🇸 美股",
            "> 数据抓取：周末/休市显示最近收盘 · 仅供参考，不构成投资建议",
        )
    } else {
        (
            "### 🇨🇳 A-shares",
            "### 🇺🇸 US markets",
            "> Snapshot: last close on weekends/holidays · For information only, not investment advice",
        )
    };
    format!("{}\n\n{}\n\n{}\n\n{}\n\n{}\n\n{}", h1, cn, h2, us, legend, note)
}

fn replace_market(path: &Path, block: &str) -> bool {
    let Ok(text) = fs::read_to_string(path) else { return false };
    let Some(a) = text.find(MARKET_START) else { return false };
    let Some(b) = text.find(MARKET_END) else { return false };
    let updated = format!(
        "{}{}\n{}\n{}{}",
        &text[..a],
        MARKET_START,
        block,
        MARKET_END,
        &text[b + MARKET_END.len()..]
    );
    if updated == text {
        return false;
    }
    let _ = fs::write(path, updated);
    true
}

fn main() {
    let token = env::var("GITHUB_TOKEN").ok();
    let root = env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    let dir = root.join("assets/github");
    let _ = fs::create_dir_all(&dir);

    let user = get(&format!("https://api.github.com/users/{}", USER), token.as_deref())
        .unwrap_or(Value::Null);
    let repos = get(
        &format!(
            "https://api.github.com/users/{}/repos?per_page=100&type=owner&sort=updated",
            USER
        ),
        token.as_deref(),
    )
    .unwrap_or(Value::Array(vec![]));

    let mut stars = 0u64;
    let mut repo_items: Vec<(u64, String)> = Vec::new();
    if let Some(arr) = repos.as_array() {
        for r in arr {
            let s = r.get("stargazers_count").and_then(|v| v.as_u64()).unwrap_or(0);
            stars += s;
            if let Some(u) = r.get("languages_url").and_then(|v| v.as_str()) {
                let size = r.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                repo_items.push((size, u.to_string()));
            }
        }
    }
    repo_items.sort_by(|a, b| b.0.cmp(&a.0));
    repo_items.truncate(15);

    let mut lang_bytes: HashMap<String, u64> = HashMap::new();
    for (_, url) in &repo_items {
        if let Ok(v) = get(url, token.as_deref()) {
            if let Some(obj) = v.as_object() {
                for (name, bytes) in obj {
                    if let Some(b) = bytes.as_u64() {
                        *lang_bytes.entry(name.clone()).or_insert(0) += b;
                    }
                }
            }
        }
    }
    let total: u64 = lang_bytes.values().sum::<u64>().max(1);
    let mut langs: Vec<(String, u64, f64)> = lang_bytes
        .into_iter()
        .map(|(n, b)| {
            let pct = b as f64 / total as f64;
            (n, b, pct)
        })
        .collect();
    langs.sort_by(|a, b| b.1.cmp(&a.1));
    langs.truncate(6);

    let followers = user.get("followers").and_then(|v| v.as_u64()).unwrap_or(0);
    let following = user.get("following").and_then(|v| v.as_u64()).unwrap_or(0);
    let public_repos = user.get("public_repos").and_then(|v| v.as_u64()).unwrap_or(0);
    let commits = search_count("commits", token.as_deref());
    let prs = search_count("prs", token.as_deref());
    let issues = search_count("issues", token.as_deref());

    let mut rows: Vec<(String, String, u64)> = vec![
        ("星标总数".into(), "Total Stars".into(), stars),
        ("公开仓库".into(), "Public Repos".into(), public_repos),
        ("关注者".into(), "Followers".into(), followers),
        ("正在关注".into(), "Following".into(), following),
    ];
    if let Some(c) = commits {
        rows.push(("提交数".into(), "Commits".into(), c));
    }
    if let Some(p) = prs {
        rows.push(("PR 数".into(), "Pull Requests".into(), p));
    }
    if let Some(i) = issues {
        rows.push(("Issue 数".into(), "Issues".into(), i));
    }

    let events = (1..=3)
        .filter_map(|page| {
            get(
                &format!(
                    "https://api.github.com/users/{}/events/public?per_page=100&page={}",
                    USER, page
                ),
                token.as_deref(),
            )
            .ok()
        })
        .filter_map(|v| v.as_array().cloned())
        .flatten()
        .collect::<Vec<_>>();

    let today = Utc::now().date_naive();
    let mut dates = Vec::new();
    for i in 0..30 {
        dates.push((today - Duration::days(29 - i)).format("%Y-%m-%d").to_string());
    }
    let mut counter: BTreeMap<String, u64> = BTreeMap::new();
    for e in &events {
        if let Some(created) = e.get("created_at").and_then(|v| v.as_str()) {
            *counter.entry(created[..10].to_string()).or_insert(0) += 1;
        }
    }
    let counts: Vec<u64> = dates.iter().map(|d| *counter.get(d).unwrap_or(&0)).collect();

    let _ = fs::write(dir.join("stats.svg"), stats_svg(&rows, "zh"));
    let _ = fs::write(dir.join("stats-en.svg"), stats_svg(&rows, "en"));
    let _ = fs::write(dir.join("langs.svg"), langs_svg(&langs, "zh"));
    let _ = fs::write(dir.join("langs-en.svg"), langs_svg(&langs, "en"));
    let _ = fs::write(dir.join("activity.svg"), activity_svg(&counts, &dates, "zh"));
    let _ = fs::write(dir.join("activity-en.svg"), activity_svg(&counts, &dates, "en"));

    let block_zh = format!(
        r##"<p align="center"><a href="https://github.com/{USER}"><img src="assets/github/activity.svg" alt="GitHub 活动" width="100%"></a></p>

<p align="center">
  <a href="https://github.com/{USER}"><img src="assets/github/stats.svg" alt="GitHub 统计" width="49%"></a>
  <a href="https://github.com/{USER}"><img src="assets/github/langs.svg" alt="常用语言" width="49%"></a>
</p>"##
    );
    let block_en = format!(
        r##"<p align="center"><a href="https://github.com/{USER}"><img src="assets/github/activity-en.svg" alt="GitHub activity" width="100%"></a></p>

<p align="center">
  <a href="https://github.com/{USER}"><img src="assets/github/stats-en.svg" alt="GitHub stats" width="49%"></a>
  <a href="https://github.com/{USER}"><img src="assets/github/langs-en.svg" alt="Top languages" width="49%"></a>
</p>"##
    );
    replace_block(&root.join("README.md"), &block_zh);
    replace_block(&root.join("README-en.md"), &block_en);

    match fetch_market() {
        Ok((quotes, source)) => {
            let cards = root.join("assets/cards-v3");
            let _ = fs::create_dir_all(&cards);
            for q in &quotes {
                let slug = slug_of(q);
                let _ = fs::write(cards.join(format!("{}.svg", slug)), market_svg(q, "zh"));
                let _ = fs::write(cards.join(format!("{}-en.svg", slug)), market_svg(q, "en"));
            }
            for (slug, group) in [("legend-a", "a"), ("legend-us", "us")] {
                let _ = fs::write(cards.join(format!("{}.svg", slug)), legend_svg(group, "zh"));
                let _ = fs::write(cards.join(format!("{}-en.svg", slug)), legend_svg(group, "en"));
            }
            replace_market(&root.join("README.md"), &market_block(&quotes, "zh"));
            replace_market(&root.join("README-en.md"), &market_block(&quotes, "en"));
            println!("[ok] market cards refreshed via {}", source);
        }
        Err(e) => eprintln!("[warn] market refresh skipped: {}", e),
    }

    println!("[ok] GitHub stats, languages and activity refreshed from {} events", events.len());
}
