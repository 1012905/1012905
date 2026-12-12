use chrono::{Duration, Utc};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::path::Path;

const USER: &str = "1012905";
const START: &str = "<!-- GITHUB:START -->";
const END: &str = "<!-- GITHUB:END -->";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn get(url: &str, token: Option<&str>) -> Result<Value, String> {
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time",
        "25",
        "-H",
        "Accept: application/vnd.github+json",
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
    serde_json::from_slice::<Value>(&out.stdout).map_err(|e| e.to_string())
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
        let width = (pct / 100.0 * 300.0).max(2.0);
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
    println!("[ok] GitHub stats, languages and activity refreshed from {} events", events.len());
}
