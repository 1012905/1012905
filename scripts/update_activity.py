#!/usr/bin/env python3
"""Generate a local GitHub activity chart from public events.

Replaces the third-party activity-graph service that can go offline.
Data: GitHub REST API /users/<username>/events/public.
"""
from __future__ import annotations

import json
import os
import re
import sys
import urllib.request
from collections import Counter
from datetime import datetime, timedelta, timezone
from pathlib import Path

USERNAME = "1012905"
DAYS = 30
API = f"https://api.github.com/users/{USERNAME}/events/public?per_page=100&page={{page}}"


def fetch_events() -> list[dict]:
    token = os.environ.get("GITHUB_TOKEN", "")
    events: list[dict] = []
    for page in (1, 2, 3):
        request = urllib.request.Request(
            API.format(page=page),
            headers={
                "User-Agent": "profile-activity-bot/1.0",
                "Accept": "application/vnd.github+json",
                **({"Authorization": f"Bearer {token}"} if token else {}),
            },
        )
        try:
            with urllib.request.urlopen(request, timeout=20) as response:
                batch = json.load(response)
        except Exception as exc:  # noqa: BLE001 - keep partial data
            print(f"[warn] events page {page}: {exc}", file=sys.stderr)
            break
        if not isinstance(batch, list) or not batch:
            break
        events.extend(batch)
        if len(batch) < 100:
            break
    return events


def activity_svg(counts: list[int], dates: list[str], lang: str) -> str:
    zh = lang == "zh"
    title = "GitHub 活动" if zh else "GitHub Activity"
    subtitle = f"最近 {DAYS} 天公开事件" if zh else f"Public events in the last {DAYS} days"
    max_count = max(counts) or 1
    left, right, top, bottom = 26, 594, 74, 144
    step = (right - left) / DAYS
    bw = step * 0.62
    bars = []
    points = []
    for i, count in enumerate(counts):
        x = left + step * i + (step - bw) / 2
        h = count / max_count * (bottom - top)
        y = bottom - h
        bars.append(
            f'<rect x="{x:.1f}" y="{y:.1f}" width="{bw:.1f}" height="{max(h, 1):.1f}" '
            f'rx="2" fill="#4c71f2" opacity="{0.28 + 0.52 * count / max_count:.2f}"/>'
        )
        points.append((x + bw / 2, y))
    line = " ".join(f"{x:.1f},{y:.1f}" for x, y in points)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="620" height="180" viewBox="0 0 620 180">
  <rect x="1" y="1" width="618" height="178" rx="12" fill="#ffffff" stroke="#e4e2e2" stroke-width="1.5"/>
  <text x="24" y="34" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="18" font-weight="700" fill="#4c71f2">{title}</text>
  <text x="24" y="54" font-family="system-ui, 'Microsoft YaHei', sans-serif" font-size="11" fill="#333333">{subtitle}</text>
  <text x="596" y="34" text-anchor="end" font-family="system-ui, sans-serif" font-size="11" fill="#333333">max {max_count}</text>
  {''.join(bars)}
  <polyline points="{line}" fill="none" stroke="#4c71f2" stroke-width="2" stroke-linejoin="round" opacity="0.9"/>
  {''.join(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="2.6" fill="#4c71f2" stroke="#ffffff" stroke-width="1"/>' for x, y in points if True)}
  <text x="{left}" y="166" font-family="system-ui, sans-serif" font-size="10" fill="#333333">{dates[0][5:]}</text>
  <text x="{right}" y="166" text-anchor="end" font-family="system-ui, sans-serif" font-size="10" fill="#333333">{dates[-1][5:]}</text>
</svg>
'''


def replace_activity_image(path: Path, src: str) -> bool:
    text = path.read_text(encoding="utf-8")
    pattern = re.compile(
        r"\[!\[([^\]]*)\]\((?:https://github-readme-activity-graph\.vercel\.app/graph\?[^\)]*|assets/activity(?:-en)?(?:-v2)?\.svg)\)\]\(https://github\.com/1012905\)"
    )
    updated, n = pattern.subn(lambda m: f"[![{m.group(1)}]({src})](https://github.com/1012905)", text)
    if n == 0 or updated == text:
        return False
    path.write_text(updated, encoding="utf-8", newline="\n")
    return True


def main() -> int:
    events = fetch_events()
    today = datetime.now(timezone.utc).date()
    dates = [(today - timedelta(days=DAYS - 1 - i)).isoformat() for i in range(DAYS)]
    counter: Counter[str] = Counter()
    for event in events:
        created = event.get("created_at")
        if created:
            counter[created[:10]] += 1
    counts = [counter[d] for d in dates]

    root = Path(__file__).resolve().parent.parent
    assets = root / "assets"
    assets.mkdir(exist_ok=True)
    (assets / "activity-v2.svg").write_text(
        activity_svg(counts, dates, "zh"), encoding="utf-8", newline="\n"
    )
    (assets / "activity-en-v2.svg").write_text(
        activity_svg(counts, dates, "en"), encoding="utf-8", newline="\n"
    )

    changed = False
    changed |= replace_activity_image(root / "README.md", "assets/activity-v2.svg")
    changed |= replace_activity_image(root / "README-en.md", "assets/activity-en-v2.svg")
    print(f"[ok] activity chart from {len(events)} events" if changed else "[ok] no changes")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:  # noqa: BLE001
        print(f"[error] {exc}", file=sys.stderr)
        raise SystemExit(1)
