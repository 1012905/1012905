#!/usr/bin/env python3
"""Refresh card-style market blocks in both profile READMEs.

Primary source: Eastmoney quote API (alternate hosts + retries).
Backup source: Tencent Finance quote API.
Chinese convention: red = up, green = down.
Each index is rendered as a standalone SVG card (no tables).
"""
from __future__ import annotations

import html
import json
import re
import sys
import urllib.request
from datetime import datetime, timedelta, timezone
from pathlib import Path

SECIDS = ["1.000001", "0.399001", "0.399006", "100.NDX", "100.DJIA", "100.SPX"]
EASTMONEY_PATH = (
    "/api/qt/ulist.np/get?fltt=2&invt=2"
    "&fields=f2,f3,f4,f5,f12,f13,f14,f15,f16,f17,f18"
    "&secids=" + ",".join(SECIDS)
)
EASTMONEY_HOSTS = [
    "https://push2.eastmoney.com",
    "https://push2delay.eastmoney.com",
    "https://82.push2.eastmoney.com",
    "https://28.push2.eastmoney.com",
]
TENCENT_URL = "https://qt.gtimg.cn/q=s_sh000001,s_sz399001,s_sz399006,s_usIXIC,s_usDJI,s_usINX"
TENCENT_KEYS = {
    "s_sh000001": ("1", "000001"),
    "s_sz399001": ("0", "399001"),
    "s_sz399006": ("0", "399006"),
    "s_usIXIC": ("100", "NDX"),
    "s_usDJI": ("100", "DJIA"),
    "s_usINX": ("100", "SPX"),
}
START = "<!-- MARKET:START -->"
END = "<!-- MARKET:END -->"

EN_NAMES = {
    "上证指数": "Shanghai Composite",
    "深证成指": "Shenzhen Component",
    "创业板指": "ChiNext",
    "纳斯达克": "Nasdaq Composite",
    "道琼斯": "Dow Jones",
    "标普500": "S&P 500",
}
SLUGS = {
    "1.000001": "sh000001",
    "0.399001": "sz399001",
    "0.399006": "sz399006",
    "100.NDX": "nasdaq",
    "100.DJIA": "dowjones",
    "100.SPX": "sp500",
}


def fetch_text(url: str, encoding: str = "utf-8") -> str:
    request = urllib.request.Request(
        url, headers={"User-Agent": "Mozilla/5.0 (compatible; profile-market-bot/1.0)"}
    )
    last_error: Exception | None = None
    for _ in range(2):
        try:
            with urllib.request.urlopen(request, timeout=20) as response:
                return response.read().decode(encoding, errors="replace")
        except Exception as exc:  # noqa: BLE001 - retry on transient failures
            last_error = exc
    raise last_error if last_error else RuntimeError("request failed")


def parse_eastmoney(text: str, source: str) -> list[dict]:
    payload = json.loads(text)
    if payload.get("rc") != 0 or not payload.get("data"):
        raise RuntimeError("Eastmoney returned no data")
    items = payload["data"]["diff"]
    for item in items:
        item["_source"] = source
    return items


def parse_tencent(text: str) -> list[dict]:
    items = []
    for match in re.finditer(r'v_(\w+)="([^"]*)"', text):
        key, body = match.group(1), match.group(2)
        if key not in TENCENT_KEYS:
            continue
        p = body.split("~")
        if len(p) < 7:
            continue
        try:
            price = float(p[3])
            change = float(p[4])
            pct = float(p[5])
            volume = float(p[6] or 0)
        except ValueError:
            continue
        prev = price - change
        market, code = TENCENT_KEYS[key]
        items.append(
            {
                "f2": price,
                "f3": pct,
                "f4": change,
                "f5": volume,
                "f12": code,
                "f13": int(market),
                "f14": p[1],
                "f15": max(price, prev),
                "f16": min(price, prev),
                "f17": prev,
                "f18": prev,
                "_source": "腾讯财经(备用)",
            }
        )
    if not items:
        raise RuntimeError("Tencent returned no usable quotes")
    return items


def fetch_quotes() -> tuple[list[dict], str]:
    errors: list[str] = []
    for host in EASTMONEY_HOSTS:
        try:
            items = parse_eastmoney(fetch_text(host + EASTMONEY_PATH), "东方财富")
            if items:
                return items, "东方财富"
        except Exception as exc:  # noqa: BLE001 - try next host / source
            errors.append(f"{host}: {exc}")
    try:
        items = parse_tencent(fetch_text(TENCENT_URL, encoding="gbk"))
        if items:
            return items, "腾讯财经(备用)"
    except Exception as exc:  # noqa: BLE001 - report combined failure
        errors.append(f"tencent: {exc}")
    raise RuntimeError("all quote sources failed: " + " | ".join(errors))


def secid_of(item: dict) -> str:
    return f"{item['f13']}.{item['f12']}"


def fmt_price(value: float) -> str:
    return f"{float(value):,.2f}"


def fmt_volume(value) -> str:
    try:
        v = float(value)
    except (TypeError, ValueError):
        return "—"
    if v >= 1e8:
        return f"{v / 1e8:,.2f}亿"
    if v >= 1e4:
        return f"{v / 1e4:,.2f}万"
    return f"{v:,.0f}"


def trend(pct: float) -> tuple[str, str]:
    if pct > 0:
        return "#e74c3c", "▲"
    if pct < 0:
        return "#2ea44f", "▼"
    return "#8b949e", "—"


def svg_card(item: dict, lang: str) -> str:
    zh = lang == "zh"
    name = item["f14"] if zh else EN_NAMES.get(item["f14"], item["f14"])
    safe_name = html.escape(str(name))
    code = str(item["f12"])
    price = float(item["f2"])
    pct = float(item["f3"])
    change = float(item["f4"])
    if zh:
        color = "#e74c3c" if pct > 0 else "#2ea44f" if pct < 0 else "#8b949e"
    else:
        color = "#2ea44f" if pct > 0 else "#e74c3c" if pct < 0 else "#8b949e"
    arrow = "▲" if pct > 0 else "▼" if pct < 0 else "—"
    high = float(item["f15"])
    low = float(item["f16"])
    prev_close = float(item["f18"])
    source = html.escape(str(item.get("_source", "")))

    tint = "#fff4f3" if pct > 0 else "#f2fbf6" if pct < 0 else "#f7f8fa"
    bar_low = min(low, prev_close)
    bar_high = max(high, prev_close)
    span = max(bar_high - bar_low, 0.01)
    left, right = 312, 592
    close_x = left + (price - bar_low) / span * (right - left)
    prev_x = left + (prev_close - bar_low) / span * (right - left)
    bar_y = 100

    code_label = "指数" if zh else "Index"
    note = "最近收盘 · 红涨绿跌" if zh else "Last close · red up / green down"
    range_label = "日内区间" if zh else "Day range"
    footer = f"数据：{source} · 仅供参考" if zh else f"Data: {source} · info only"
    pct_text = f"{arrow} {fmt_price(abs(change))} ({pct:+.2f}%)"
    slug = SLUGS.get(secid_of(item), "index")

    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="620" height="180" viewBox="0 0 620 180">
  <defs>
    <linearGradient id="bg-{slug}" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff"/>
      <stop offset="1" stop-color="{tint}"/>
    </linearGradient>
    <linearGradient id="shine-{slug}" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0" stop-color="{color}" stop-opacity="0"/>
      <stop offset="0.5" stop-color="{color}" stop-opacity="0.14"/>
      <stop offset="1" stop-color="{color}" stop-opacity="0"/>
    </linearGradient>
    <filter id="shadow-{slug}" x="-10%" y="-10%" width="120%" height="130%">
      <feDropShadow dx="0" dy="2" stdDeviation="3" flood-color="#1f2328" flood-opacity="0.07"/>
    </filter>
  </defs>
  <style>
    .accent {{ animation: glow 3.2s ease-in-out infinite; }}
    .shine {{ animation: sweep 7s linear infinite; }}
    @keyframes glow {{ 0%,100% {{ opacity:.35 }} 50% {{ opacity:.85 }} }}
    @keyframes sweep {{ 0% {{ transform:translateX(-130px) }} 100% {{ transform:translateX(640px) }} }}
  </style>
  <rect x="6" y="6" width="608" height="168" rx="16" fill="url(#bg-{slug})" stroke="#e6e9ee" stroke-width="1.5" filter="url(#shadow-{slug})"/>
  <rect class="shine" x="0" y="6" width="100" height="168" fill="url(#shine-{slug})" opacity="0.45"/>
  <rect class="accent" x="6" y="6" width="5" height="168" rx="2.5" fill="{color}"/>
  <text x="28" y="38" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="20" font-weight="700" fill="#1f2328">{safe_name}</text>
  <text x="28" y="57" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="10" fill="#6e7781">{code_label}: {code}　·　{note}</text>
  <text x="28" y="100" font-family="system-ui, sans-serif" font-size="36" font-weight="700" fill="#1f2328">{fmt_price(price)}</text>
  <rect x="28" y="110" width="176" height="26" rx="13" fill="{tint}" stroke="{color}" stroke-opacity="0.28"/>
  <text x="40" y="128" font-family="system-ui, sans-serif" font-size="14" font-weight="600" fill="{color}">{pct_text}</text>
  <text x="312" y="82" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="10" fill="#6e7781">{range_label}</text>
  <rect x="{left}" y="{bar_y}" width="{right - left}" height="8" rx="4" fill="#e9edf2"/>
  <line x1="{prev_x:.1f}" y1="{bar_y - 7}" x2="{prev_x:.1f}" y2="{bar_y + 15}" stroke="#9aa4af" stroke-width="1.5" stroke-dasharray="3 2"/>
  <circle cx="{close_x:.1f}" cy="{bar_y + 4}" r="6" fill="{color}" stroke="#ffffff" stroke-width="2"/>
  <text x="{left}" y="{bar_y + 30}" font-family="system-ui, sans-serif" font-size="10" fill="#6e7781">{fmt_price(low)}</text>
  <text x="{right}" y="{bar_y + 30}" text-anchor="end" font-family="system-ui, sans-serif" font-size="10" fill="#6e7781">{fmt_price(high)}</text>
  <text x="592" y="160" text-anchor="end" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="9" fill="#8c959f">{footer}</text>
</svg>
'''


def build_block(slugs: list[str], names: list[str], stamp: str, lang: str) -> str:
    suffix = "-en" if lang == "en" else ""

    def row(items: list[tuple[str, str]]) -> str:
        return "\n\n".join(
            f'<p align="center">'
            f'<img src="assets/cards/{slug}{suffix}.svg" alt="{html.escape(str(name))}" width="80%">'
            f'</p>'
            for slug, name in items
        )

    cn_rows = row(list(zip(slugs[:3], names[:3])))
    us_rows = row(list(zip(slugs[3:6], names[3:6])))
    parts: list[str] = []
    if lang == "zh":
        parts += ["#### 🇨🇳 A 股", cn_rows]
        parts += ["#### 🇺🇸 美股", us_rows]
        parts.append(
            f"> 数据抓取：{stamp}（UTC+8）· 周末/休市显示最近收盘 · 仅供参考，不构成投资建议"
        )
    else:
        parts += ["#### 🇨🇳 A-shares", cn_rows]
        parts += ["#### 🇺🇸 US markets", us_rows]
        parts.append(
            f"> Snapshot: {stamp} (UTC+8) · Last close on weekends/holidays · "
            "For information only, not investment advice"
        )
    return "\n\n".join(parts)


def replace_block(path: Path, block: str) -> bool:
    text = path.read_text(encoding="utf-8")
    if START not in text or END not in text:
        print(f"[skip] {path.name}: market markers not found", file=sys.stderr)
        return False
    before, rest = text.split(START, 1)
    _, after = rest.split(END, 1)
    updated = f"{before}{START}\n{block}\n{END}{after}"
    if updated == text:
        return False
    path.write_text(updated, encoding="utf-8", newline="\n")
    return True


def main() -> int:
    quotes, source = fetch_quotes()
    if not quotes:
        raise RuntimeError("empty quote list")
    quotes.sort(key=lambda q: SECIDS.index(secid_of(q)))
    stamp = (datetime.now(timezone.utc) + timedelta(hours=8)).strftime("%Y-%m-%d %H:%M")
    root = Path(__file__).resolve().parent.parent
    assets = root / "assets" / "cards"
    assets.mkdir(parents=True, exist_ok=True)

    slugs: list[str] = []
    names: list[str] = []
    for item in quotes:
        slug = SLUGS.get(secid_of(item), "index")
        (assets / f"{slug}.svg").write_text(svg_card(item, "zh"), encoding="utf-8", newline="\n")
        (assets / f"{slug}-en.svg").write_text(svg_card(item, "en"), encoding="utf-8", newline="\n")
        slugs.append(slug)
        names.append(item["f14"])

    changed = False
    changed |= replace_block(root / "README.md", build_block(slugs, names, stamp, "zh"))
    changed |= replace_block(
        root / "README-en.md",
        build_block(slugs, [EN_NAMES.get(n, n) for n in names], stamp, "en"),
    )
    print(f"[ok] market cards refreshed via {source}" if changed else "[ok] no changes")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:  # noqa: BLE001 - workflow should see a clear failure
        print(f"[error] {exc}", file=sys.stderr)
        raise SystemExit(1)
