"""Generate high-DPI (2x Retina) bilingual showcase PNGs for Volti · 伏微.

Every simulated window, card footer, tray icon, taskbar bar, 3-level context menu,
and inline rename control mirrors the actual Rust + Direct2D implementation in
`volt-ui` and `volt-app`, keeping pure "Volti" inside all simulated UI surfaces.
"""

from __future__ import annotations

import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"

EDGE_CANDIDATES = [
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
]


def find_browser() -> str:
    for p in EDGE_CANDIDATES:
        if os.path.exists(p):
            return p
    raise RuntimeError("No Chromium/Edge executable found for headless showcase rendering.")


BASE_CSS = r"""
* { box-sizing: border-box; margin: 0; padding: 0; }
html, body {
  width: 100%;
  height: 100%;
  overflow: hidden;
  font-family: "Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI", sans-serif;
  -webkit-font-smoothing: antialiased;
  color: #F3F6FA;
  background: #090D14;
}
.mono {
  font-family: "Cascadia Mono", "Consolas", monospace;
  font-variant-numeric: tabular-nums;
}
.tnum { font-variant-numeric: tabular-nums; }

.bar-track {
  height: 4px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.12);
  overflow: hidden;
}
.bar-fill-accent { background: #A78BFA; height: 100%; border-radius: 999px; }
.bar-fill-steel { background: #4E73A6; height: 100%; border-radius: 999px; }
.bar-fill-chg { background: #6DD59C; height: 100%; border-radius: 999px; }
"""

SVG_BRAND = """<svg width="{sz}" height="{sz}" viewBox="0 0 64 64" fill="none" xmlns="http://www.w3.org/2000/svg">
  <path d="M16 17L30.5 48.5C31.3 50.2 33.7 50.2 34.5 48.5L43 29.8" stroke="{stroke}" stroke-width="5.2" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="48.5" cy="17.5" r="5.2" fill="{dot}"/>
</svg>"""

SVG_MOUSE = """<svg width="{sz}" height="{sz}" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"><rect x="6.5" y="3.5" width="11" height="17" rx="5.5"/><path d="M12 7v3.5"/></svg>"""
SVG_KB = """<svg width="{sz}" height="{sz}" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="6" width="18" height="12" rx="2.5"/><path d="M7 10h.01M10.5 10h.01M14 10h.01M17 10h.01M7 14h10"/></svg>"""
SVG_HEADSET = """<svg width="{sz}" height="{sz}" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 14v-2a7.5 7.5 0 0 1 15 0v2"/><rect x="3.5" y="13" width="3.5" height="6.5" rx="1.6"/><rect x="17" y="13" width="3.5" height="6.5" rx="1.6"/></svg>"""
SVG_EARBUDS = """<svg width="{sz}" height="{sz}" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8.5" r="3"/><path d="M9.5 11.2v6.8"/><circle cx="16" cy="8.5" r="3"/><path d="M14.5 11.2v6.8"/></svg>"""
SVG_PAD = """<svg width="{sz}" height="{sz}" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="7" width="17" height="10" rx="5"/><path d="M8.5 10.5v3M7 12h3M15.2 11.2h.01M17.2 13h.01"/></svg>"""
SVG_STYLUS = """<svg width="{sz}" height="{sz}" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"><path d="M16.5 4.5l3 3L8.5 18.5 4 20l1.5-4.5z"/><path d="M14 7l3 3"/></svg>"""
SVG_SPEAKER = """<svg width="{sz}" height="{sz}" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round"><rect x="5.5" y="3.5" width="13" height="17" rx="3"/><circle cx="12" cy="8.2" r="1.4"/><circle cx="12" cy="14.5" r="3"/></svg>"""

SVG_REFRESH = """<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#B8C4D4" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>"""
SVG_GEAR = """<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#B8C4D4" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.79 1 1.44 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>"""
SVG_PIN = """<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#B8C4D4" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16h14v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V6a1 1 0 0 1 1-1V3H8v2a1 1 0 0 1 1 1z"/></svg>"""


def render_hero(lang: str) -> str:
    zh = lang == "zh"
    title_html = (
        "静默驻留任务栏的<br><span class='grad-text'>无线外设电量中心</span>"
        if zh
        else "Wireless Peripheral Battery,<br><span class='grad-text'>Native to Windows 11.</span>"
    )
    brand_label = "Volti · 伏微" if zh else "Volti"
    ver_pill = "v0.2.6 · GPL-3.0 · Pure Rust + Direct2D"
    sub = (
        "纯 Rust + Direct2D 原生打造，面向鼠标、键盘、耳机、手柄、音箱等无线外设；全面兼容 2.4GHz、蓝牙、星闪、Xbox 协议与自定义 INI 规则。"
        if zh
        else "Built in pure Rust + Direct2D for wireless mice, keyboards, headsets, gamepads & speakers across 2.4GHz HID, Bluetooth BLE, NearLink, Xbox & custom INI rules."
    )
    m1_v, m1_k = ("~0.01%", "空闲 CPU 占用") if zh else ("~0.01%", "Idle CPU")
    m2_v, m2_k = ("0.26 MB", "回收后私有内存") if zh else ("0.26 MB", "Trimmed RAM")
    m3_v, m3_k = ("696.5 KB", "独立单文件") if zh else ("696.5 KB", "Standalone EXE")
    m4_v, m4_k = ("2.13 ms", "单帧绘制") if zh else ("2.13 ms", "Frame Paint")

    dev_chips = (
        ["鼠标 · 键盘 · 耳机 · 手柄 · 音箱", "2.4GHz · 蓝牙 · 星闪 · Xbox GIP"]
        if zh
        else ["Mice · Keyboards · Headsets · Gamepads", "2.4GHz · Bluetooth BLE · NearLink · Xbox"]
    )

    seg_min, seg_pro = ("简约", "专业") if zh else ("Min", "Pro")
    d1_sub = "2.4GHz · 剩余约 34 小时 · 正常" if zh else "2.4GHz · ~34h left · Normal"
    d1_foot_r = "刷新 自适应 · 低电 20%" if zh else "Poll Adaptive · Low 20%"
    d2_sub = "2.4GHz · 剩余约 5 天 · 正常" if zh else "2.4GHz · ~5d left · Normal"
    d2_foot_r = "刷新 自适应 · 低电 20%" if zh else "Poll Adaptive · Low 20%"
    d3_sub = "蓝牙 · 充电中" if zh else "Bluetooth · Charging"
    d3_chip = "⚡ 充电中" if zh else "⚡ Chg"
    d3_foot_r = "刷新 自适应 · 低电 15%" if zh else "Poll Adaptive · Low 15%"
    light_tag = "浅色 Acrylic · 简约视图" if zh else "Light Acrylic · Compact"

    return f"""<!doctype html>
<html>
<head><meta charset="utf-8"><style>
{BASE_CSS}
.canvas {{
  position: relative;
  width: 1200px; height: 675px;
  background:
    radial-gradient(680px 440px at 74% 32%, rgba(92, 134, 198, 0.22), transparent 68%),
    radial-gradient(520px 380px at 88% 76%, rgba(139, 92, 246, 0.18), transparent 65%),
    radial-gradient(480px 320px at 14% 20%, rgba(148, 180, 214, 0.11), transparent 65%),
    linear-gradient(135deg, #090D14 0%, #0E1522 52%, #0B101A 100%);
  padding: 44px 54px 76px;
  display: flex; justify-content: space-between; align-items: center; gap: 26px;
}}
.grid-overlay {{
  position: absolute; inset: 0; pointer-events: none;
  background-image:
    linear-gradient(rgba(255,255,255,0.025) 1px, transparent 1px),
    linear-gradient(90deg, rgba(255,255,255,0.025) 1px, transparent 1px);
  background-size: 40px 40px;
  mask-image: radial-gradient(ellipse at 65% 45%, black 30%, transparent 85%);
}}
.left {{
  position: relative; z-index: 2; width: 492px;
  display: flex; flex-direction: column; gap: 18px;
}}
.pill-row {{
  display: inline-flex; align-items: center; width: fit-content;
  padding: 6px 14px; border-radius: 999px;
  background: rgba(255,255,255,0.055); border: 1px solid rgba(148,180,214,0.22);
  font-size: 12.5px; color: #C7D6EA;
}}
.brand-row {{ display: flex; align-items: center; gap: 14px; }}
.brand-tile {{
  width: 48px; height: 48px; border-radius: 14px;
  background: linear-gradient(155deg, #1E2839 0%, #101723 100%);
  border: 1px solid rgba(148,180,214,0.28);
  box-shadow: 0 12px 30px rgba(0,0,0,0.45), inset 0 1px 0 rgba(255,255,255,0.12);
  display: flex; align-items: center; justify-content: center;
}}
.brand-name {{ font-size: 25px; font-weight: 700; color: #F5F7FA; }}
h1 {{ font-size: 40px; line-height: 1.22; font-weight: 700; letter-spacing: -0.8px; color: #F8FAFC; }}
.grad-text {{
  background: linear-gradient(92deg, #E2ECF7 0%, #94B4D6 48%, #B79DFC 100%);
  -webkit-background-clip: text; color: transparent;
}}
.sub {{ font-size: 14.5px; line-height: 1.65; color: #9AA7B8; max-width: 480px; }}
.metrics {{ display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; }}
.metric-card {{
  padding: 12px 10px; border-radius: 12px;
  background: rgba(255,255,255,0.045); border: 1px solid rgba(255,255,255,0.09);
}}
.metric-val {{ font-size: 17px; font-weight: 700; color: #EBF2FA; }}
.metric-key {{ font-size: 11px; color: #8B98AA; margin-top: 3px; }}
.proto-strip {{ display: flex; gap: 8px; flex-wrap: wrap; }}
.proto-chip {{
  font-size: 11.5px; color: #A6B8CE; padding: 5px 11px; border-radius: 8px;
  background: rgba(148,180,214,0.08); border: 1px solid rgba(148,180,214,0.16);
}}

/* Right Authentic Win11 Volti Mockup */
.right {{ position: relative; z-index: 2; width: 580px; height: 525px; }}
.flyout-dark {{
  position: absolute; top: 0; right: 0;
  width: 406px; border-radius: 15px; padding: 13px 15px 14px;
  background: linear-gradient(165deg, rgba(32, 36, 46, 0.90), rgba(22, 25, 32, 0.94));
  border: 1px solid rgba(255, 255, 255, 0.12);
  box-shadow: 0 28px 65px rgba(0, 0, 0, 0.65), inset 0 1px 0 rgba(255,255,255,0.12);
}}
.f-hdr {{ display: flex; align-items: center; justify-content: space-between; margin-bottom: 11px; }}
.f-title {{ display: flex; align-items: center; gap: 7px; font-size: 14.5px; font-weight: 600; color: #F3F4F6; }}
.f-ctrls {{ display: flex; align-items: center; gap: 5px; }}
.seg {{
  display: inline-flex; padding: 2px; border-radius: 7px;
  background: rgba(0,0,0,0.28); border: 1px solid rgba(255,255,255,0.09);
}}
.seg span {{ font-size: 11px; padding: 3px 10px; border-radius: 5px; color: #9A9EA8; }}
.seg span.active {{ background: #A78BFA; color: #141414; font-weight: 600; }}
.icon-btn {{
  width: 26px; height: 26px; border-radius: 6px;
  background: rgba(255,255,255,0.06); border: 1px solid rgba(255,255,255,0.08);
  display: flex; align-items: center; justify-content: center;
}}
.dev-list {{ display: flex; flex-direction: column; gap: 8px; }}
.pro-card {{
  padding: 9px 11px 7px; border-radius: 8px;
  background: rgba(255,255,255,0.065); border: 1px solid rgba(255,255,255,0.10);
}}
.pro-top {{ display: flex; align-items: center; justify-content: space-between; gap: 8px; }}
.pro-left {{ display: flex; align-items: center; gap: 10px; min-width: 0; }}
.pro-name {{ font-size: 13px; font-weight: 600; color: #F3F4F6; white-space: nowrap; }}
.pro-sub {{ font-size: 11px; color: #9A9EA8; margin-top: 2px; white-space: nowrap; }}
.pro-right {{ display: flex; align-items: center; gap: 7px; flex-shrink: 0; }}
.pro-rcol {{ width: 98px; display: flex; flex-direction: column; align-items: flex-end; gap: 6px; }}
.pro-pct-row {{ display: flex; align-items: center; gap: 6px; }}
.chg-pill {{
  font-size: 10px; font-weight: 600; color: #6DD59C;
  padding: 1.5px 6px; border-radius: 99px;
  background: rgba(109, 213, 156, 0.16);
}}
.pro-pct {{ font-size: 13.5px; font-weight: 700; color: #F3F4F6; }}
.chev {{ font-size: 13px; color: #6C707A; }}
.pro-foot {{
  margin-top: 8px; padding-top: 6px; border-top: 1px solid rgba(255,255,255,0.08);
  display: flex; justify-content: space-between; font-size: 10.5px; color: #7C828E;
}}

/* Foreground Light Compact Card matching controls.rs compact mode */
.flyout-light {{
  position: absolute; left: 0; bottom: 0;
  width: 298px; border-radius: 14px; padding: 11px 13px;
  background: linear-gradient(155deg, rgba(252, 252, 254, 0.94), rgba(242, 244, 249, 0.92));
  border: 1px solid rgba(255,255,255,0.9);
  box-shadow: 0 24px 52px rgba(0,0,0,0.58);
  color: #1B1C1F;
}}
.light-badge {{
  font-size: 11px; font-weight: 600; color: #4E73A6; margin-bottom: 7px;
  display: flex; align-items: center; justify-content: space-between;
}}
.c-row {{
  display: flex; align-items: center; justify-content: space-between; gap: 8px;
  padding: 9px 10px; border-radius: 7px;
  background: rgba(255,255,255,0.82); border: 1px solid rgba(0,0,0,0.075);
  margin-top: 6px;
}}
.c-name {{ font-size: 12.2px; font-weight: 600; color: #1B1C1F; display: flex; align-items: center; gap: 7px; white-space: nowrap; }}
.c-bar {{ width: 58px; height: 3.5px; border-radius: 999px; background: rgba(0,0,0,0.10); overflow: hidden; flex-shrink: 0; }}
.c-pct {{ font-size: 12.2px; font-weight: 700; color: #1B1C1F; white-space: nowrap; }}

/* Bottom Win11 Taskbar */
.taskbar {{
  position: absolute; left: 0; right: 0; bottom: 0; height: 48px;
  background: rgba(17, 22, 32, 0.94); border-top: 1px solid rgba(255, 255, 255, 0.10);
  display: flex; align-items: center; justify-content: space-between; padding: 0 24px;
}}
.tb-center {{ position: absolute; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 14px; }}
.tb-win {{ width: 20px; height: 20px; display: grid; grid-template-columns: 1fr 1fr; gap: 2px; }}
.tb-win span {{ background: #60A5FA; border-radius: 1.5px; display: block; }}
.tb-search {{ width: 118px; height: 28px; border-radius: 14px; background: rgba(255,255,255,0.09); border: 1px solid rgba(255,255,255,0.08); }}
.tb-app {{ width: 22px; height: 22px; border-radius: 5px; background: rgba(255,255,255,0.12); }}
.tb-right {{ margin-left: auto; display: flex; align-items: center; gap: 12px; }}
.tb-volti-bar {{
  display: flex; align-items: center; gap: 11px; padding: 5px 12px; border-radius: 8px;
  background: rgba(255,255,255,0.07); border: 1px solid rgba(148,180,214,0.22);
  font-size: 12.5px; font-weight: 600; color: #F3F4F6;
}}
.tb-item {{ display: flex; align-items: center; gap: 5px; }}
.tb-tray-v {{
  width: 24px; height: 24px; border-radius: 6px;
  background: rgba(148,180,214,0.14); display: flex; align-items: center; justify-content: center;
}}
.tb-clock {{ font-size: 11.5px; color: #C9D2DF; text-align: right; line-height: 1.2; }}
</style></head>
<body>
<div class="canvas">
  <div class="grid-overlay"></div>
  <div class="left">
    <div class="pill-row">{ver_pill}</div>
    <div class="brand-row">
      <div class="brand-tile">{SVG_BRAND.format(sz=30, stroke="#F8FAFC", dot="#94B4D6")}</div>
      <div class="brand-name">{brand_label}</div>
    </div>
    <h1>{title_html}</h1>
    <div class="sub">{sub}</div>
    <div class="metrics">
      <div class="metric-card"><div class="metric-val tnum">{m1_v}</div><div class="metric-key">{m1_k}</div></div>
      <div class="metric-card"><div class="metric-val tnum">{m2_v}</div><div class="metric-key">{m2_k}</div></div>
      <div class="metric-card"><div class="metric-val tnum">{m3_v}</div><div class="metric-key">{m3_k}</div></div>
      <div class="metric-card"><div class="metric-val tnum">{m4_v}</div><div class="metric-key">{m4_k}</div></div>
    </div>
    <div class="proto-strip">
      <span class="proto-chip">{dev_chips[0]}</span>
      <span class="proto-chip">{dev_chips[1]}</span>
    </div>
  </div>

  <div class="right">
    <div class="flyout-dark">
      <div class="f-hdr">
        <div class="f-title">{SVG_BRAND.format(sz=19, stroke="#F3F4F6", dot="#94B4D6")} <span>Volti</span></div>
        <div class="f-ctrls">
          <div class="seg"><span>{seg_min}</span><span class="active">{seg_pro}</span></div>
          <div class="icon-btn">{SVG_REFRESH}</div>
          <div class="icon-btn">{SVG_GEAR}</div>
          <div class="icon-btn">{SVG_PIN}</div>
        </div>
      </div>
      <div class="dev-list">
        <div class="pro-card">
          <div class="pro-top">
            <div class="pro-left">
              {SVG_MOUSE.format(sz=19, c="#9A9EA8")}
              <div>
                <div class="pro-name">ROG Gladius III AimPoint</div>
                <div class="pro-sub">{d1_sub}</div>
              </div>
            </div>
            <div class="pro-right">
              <div class="pro-rcol">
                <div class="pro-pct-row"><span class="pro-pct tnum">95%</span></div>
                <div class="bar-track" style="width:98px;"><div class="bar-fill-accent" style="width:95%"></div></div>
              </div>
              <span class="chev">›</span>
            </div>
          </div>
          <div class="pro-foot"><span>RongYuan F7 · 3151:5045</span><span>{d1_foot_r}</span></div>
        </div>

        <div class="pro-card">
          <div class="pro-top">
            <div class="pro-left">
              {SVG_KB.format(sz=19, c="#9A9EA8")}
              <div>
                <div class="pro-name">Keychron Q1 Pro 2.4G</div>
                <div class="pro-sub">{d2_sub}</div>
              </div>
            </div>
            <div class="pro-right">
              <div class="pro-rcol">
                <div class="pro-pct-row"><span class="pro-pct tnum">78%</span></div>
                <div class="bar-track" style="width:98px;"><div class="bar-fill-accent" style="width:78%"></div></div>
              </div>
              <span class="chev">›</span>
            </div>
          </div>
          <div class="pro-foot"><span>Logitech HID++ · 046D:C548</span><span>{d2_foot_r}</span></div>
        </div>

        <div class="pro-card">
          <div class="pro-top">
            <div class="pro-left">
              {SVG_HEADSET.format(sz=19, c="#9A9EA8")}
              <div>
                <div class="pro-name">HyperX Cloud III Wireless</div>
                <div class="pro-sub">{d3_sub}</div>
              </div>
            </div>
            <div class="pro-right">
              <div class="pro-rcol">
                <div class="pro-pct-row">
                  <span class="chg-pill">{d3_chip}</span>
                  <span class="pro-pct tnum" style="color:#6DD59C;">42%</span>
                </div>
                <div class="bar-track" style="width:98px;"><div class="bar-fill-chg" style="width:42%"></div></div>
              </div>
              <span class="chev">›</span>
            </div>
          </div>
          <div class="pro-foot"><span>Bluetooth GATT · 03F0:098D</span><span>{d3_foot_r}</span></div>
        </div>
      </div>
    </div>

    <div class="flyout-light">
      <div class="light-badge">
        <span style="display:flex;align-items:center;gap:5px;">{SVG_BRAND.format(sz=14, stroke="#1B1C1F", dot="#4E73A6")} Volti · {light_tag}</span>
        <span style="padding:2px 7px;border-radius:5px;background:#4E73A6;color:#fff;font-size:10px;">{seg_min}</span>
      </div>
      <div class="c-row">
        <div class="c-name">{SVG_MOUSE.format(sz=14, c="#5C6068")} 2.4G Wireless Mouse</div>
        <div style="display:flex;align-items:center;gap:6px;">
          <div class="c-bar"><div class="bar-fill-steel" style="width:95%"></div></div>
          <div class="c-pct tnum">95%</div>
          <span style="color:#8A8F99;font-size:12px;">›</span>
        </div>
      </div>
      <div class="c-row">
        <div class="c-name">{SVG_PAD.format(sz=14, c="#5C6068")} GameSir-G7 Pro</div>
        <div style="display:flex;align-items:center;gap:6px;">
          <div class="c-bar"><div class="bar-fill-steel" style="width:86%"></div></div>
          <div class="c-pct tnum">86%</div>
          <span style="color:#8A8F99;font-size:12px;">›</span>
        </div>
      </div>
    </div>
  </div>

  <div class="taskbar">
    <div style="font-size:11.5px;color:#8290A4;">Windows 11 Desktop</div>
    <div class="tb-center">
      <div class="tb-win"><span></span><span></span><span></span><span></span></div>
      <div class="tb-search"></div>
      <div class="tb-app"></div>
      <div class="tb-app" style="background:rgba(148,180,214,0.22);"></div>
    </div>
    <div class="tb-right">
      <div class="tb-volti-bar">
        <div class="tb-item">{SVG_MOUSE.format(sz=14, c="#F3F4F6")} <span class="tnum" style="color:#2ECC71;">95%</span></div>
        <div class="tb-item">{SVG_KB.format(sz=14, c="#F3F4F6")} <span class="tnum" style="color:#2ECC71;">78%</span></div>
      </div>
      <div class="tb-tray-v">{SVG_BRAND.format(sz=15, stroke="#F8FAFC", dot="#94B4D6")}</div>
      <div class="tb-clock tnum">13:45<br>2026/12/4</div>
    </div>
  </div>
</div>
</body>
</html>"""


def render_themes(lang: str) -> str:
    zh = lang == "zh"
    heading = (
        "多种界面主题与桌面组件形态，随系统与心情切换"
        if zh
        else "Multiple Themes, Backdrops, Tray Glyphs & Taskbar Bars"
    )
    sub = (
        "支持跟随系统 / 深色 / 浅色与高对比度，提供 Acrylic 磨砂、Mica 云母与纯色背景；托盘图标与任务栏内联条同样内置多套矢量样式。"
        if zh
        else "System, Dark, Light & High Contrast across Acrylic, Mica & Solid surfaces — with 4 transparent tray styles and 5 taskbar bar layouts."
    )
    t1_title = "深色 Acrylic 磨砂" if zh else "Dark Acrylic"
    t1_desc = "通透暗夜桌面融合 · 默认" if zh else "Translucent dark frost · Default"
    t2_title = "浅色 Acrylic / Mica" if zh else "Light Acrylic / Mica"
    t2_desc = "日间柔和云母质感 · 跟色" if zh else "Soft daylight frosted glass"
    t3_title = "纯色极简 · 高对比友好" if zh else "Solid Minimal & High Contrast"
    t3_desc = "无透明度干扰 · 清晰利落" if zh else "Crisp zero-blur solid surface"

    tray_title = "4 种透明背景矢量托盘图标" if zh else "4 Transparent-BG Vector Tray Icons"
    tray_sub = (
        "深浅色任务栏均完全透明无底框，支持 100% / 125% / 150% DPI 矢量缩放"
        if zh
        else "Zero-box transparency on dark & light Win11 taskbars (100% / 125% / 150%)"
    )
    tray_names = (
        ["默认标志", "环形图标", "渐变剪影", "极简数字"]
        if zh
        else ["Brand", "Ring Glyph", "Silhouette", "Numeric"]
    )
    bar_title = "5 种任务栏内联组件样式" if zh else "5 Taskbar Inline Bar Styles"
    bar_sub = (
        "自动贴靠托盘左侧 · 点击呼出主面板 · 全屏游戏/视频自动隐身"
        if zh
        else "Docks beside tray · Click to toggle flyout · Auto-hides in fullscreen"
    )
    bar_names = (
        ["内联行 Inline", "填充图标 Fill", "环形进度 Ring", "阵列状态 Array", "纯数字 Numeric"]
        if zh
        else ["Inline", "Fill", "Ring", "Array", "Numeric"]
    )

    m_lbl, k_lbl, p_lbl = ("2.4G 无线鼠标", "无线机械键盘", "无线手柄") if zh else ("2.4G Mouse", "Wireless KB", "Gamepad")
    min_tag, pro_tag = ("简约", "专业") if zh else ("Min", "Pro")

    def tray_card(label: str, dark_svg: str, light_svg: str) -> str:
        return f"""
        <div class="tray-card">
          <div class="tray-dual">
            <div class="tray-box-d">{dark_svg}</div>
            <div class="tray-box-l">{light_svg}</div>
          </div>
          <div class="tray-lbl">{label}</div>
        </div>"""

    # RingGlyph: device icon inside the battery arc
    ring_dark = (
        '<svg width="24" height="24" viewBox="0 0 28 28">'
        '<circle cx="14" cy="14" r="11" stroke="rgba(243,244,246,0.22)" stroke-width="2.6" fill="none"/>'
        '<circle cx="14" cy="14" r="11" stroke="#2ECC71" stroke-width="2.6" stroke-dasharray="60 70" stroke-linecap="round" fill="none" transform="rotate(-90 14 14)"/>'
        '<rect x="10.2" y="8" width="7.6" height="12" rx="3.8" stroke="#F3F4F6" stroke-width="1.35" fill="none"/>'
        '<path d="M14 10.2v2.4" stroke="#F3F4F6" stroke-width="1.35" stroke-linecap="round"/>'
        '</svg>'
    )
    ring_light = (
        '<svg width="24" height="24" viewBox="0 0 28 28">'
        '<circle cx="14" cy="14" r="11" stroke="rgba(27,28,31,0.20)" stroke-width="2.6" fill="none"/>'
        '<circle cx="14" cy="14" r="11" stroke="#169C54" stroke-width="2.6" stroke-dasharray="60 70" stroke-linecap="round" fill="none" transform="rotate(-90 14 14)"/>'
        '<rect x="10.2" y="8" width="7.6" height="12" rx="3.8" stroke="#1B1C1F" stroke-width="1.35" fill="none"/>'
        '<path d="M14 10.2v2.4" stroke="#1B1C1F" stroke-width="1.35" stroke-linecap="round"/>'
        '</svg>'
    )

    c1 = tray_card(
        tray_names[0],
        SVG_BRAND.format(sz=22, stroke="#F3F4F6", dot="#8CA3BE"),
        SVG_BRAND.format(sz=22, stroke="#181B22", dot="#4F729E"),
    )
    c2 = tray_card(tray_names[1], ring_dark, ring_light)
    c3 = tray_card(
        tray_names[2],
        '<svg width="22" height="22" viewBox="0 0 24 24"><rect x="7" y="4" width="10" height="16" rx="5" fill="rgba(255,255,255,0.22)"/><rect x="7" y="9" width="10" height="11" rx="5" fill="#2ECC71"/><path d="M12 7v3.2" stroke="rgba(255,255,255,0.75)" stroke-width="1.3" stroke-linecap="round"/></svg>',
        '<svg width="22" height="22" viewBox="0 0 24 24"><rect x="7" y="4" width="10" height="16" rx="5" fill="rgba(154,165,180,0.50)"/><rect x="7" y="9" width="10" height="11" rx="5" fill="#169C54"/><path d="M12 7v3.2" stroke="rgba(255,255,255,0.9)" stroke-width="1.3" stroke-linecap="round"/></svg>',
    )
    c4 = tray_card(
        tray_names[3],
        '<div style="text-align:center;line-height:1;"><div class="tnum" style="font-size:13px;font-weight:800;color:#F3F4F6;">95</div><div style="width:18px;height:3px;border-radius:9px;background:#2ECC71;margin-top:3px;"></div></div>',
        '<div style="text-align:center;line-height:1;"><div class="tnum" style="font-size:13px;font-weight:800;color:#1B1C1F;">95</div><div style="width:18px;height:3px;border-radius:9px;background:#169C54;margin-top:3px;"></div></div>',
    )

    return f"""<!doctype html>
<html>
<head><meta charset="utf-8"><style>
{BASE_CSS}
.canvas {{
  width: 1200px; height: 640px;
  padding: 32px 44px;
  background:
    radial-gradient(620px 360px at 20% 18%, rgba(148,180,214,0.14), transparent 65%),
    radial-gradient(620px 360px at 85% 82%, rgba(139,92,246,0.13), transparent 65%),
    #0A0E16;
  display: flex; flex-direction: column; gap: 20px;
}}
.hdr {{ text-align: center; }}
.hdr h2 {{ font-size: 27px; font-weight: 700; color: #F8FAFC; letter-spacing: -0.4px; }}
.hdr p {{ font-size: 13.5px; color: #94A3B8; margin-top: 6px; }}
.top-grid {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 18px; }}
.stage {{
  border-radius: 16px; padding: 18px;
  border: 1px solid rgba(255,255,255,0.10);
  display: flex; flex-direction: column; gap: 12px;
}}
.stage-dark {{
  background: radial-gradient(280px 180px at 80% 15%, rgba(139,92,246,0.26), transparent 70%),
              linear-gradient(145deg, #121723, #0D111A);
}}
.stage-light {{
  background: radial-gradient(280px 180px at 25% 15%, rgba(148,180,214,0.55), transparent 70%),
              linear-gradient(145deg, #DDE6F5, #EBF0FA);
  border-color: rgba(255,255,255,0.65); color: #161C26;
}}
.stage-solid {{ background: linear-gradient(145deg, #161A22, #101319); }}
.st-top {{ display: flex; align-items: baseline; justify-content: space-between; }}
.st-name {{ font-size: 15px; font-weight: 700; }}
.st-desc {{ font-size: 11.5px; opacity: 0.72; }}
.mini-flyout {{ border-radius: 12px; padding: 11px 12px; display: flex; flex-direction: column; gap: 7px; }}
.mf-dark {{ background: rgba(30, 34, 44, 0.84); border: 1px solid rgba(255,255,255,0.12); }}
.mf-light {{ background: rgba(252, 252, 254, 0.84); border: 1px solid rgba(0,0,0,0.075); }}
.mf-solid {{ background: #1C1D20; border: 1px solid rgba(255,255,255,0.12); }}
.mf-hdr {{ display: flex; align-items: center; justify-content: space-between; font-size: 12.5px; font-weight: 600; }}
.mf-seg {{ font-size: 10.5px; padding: 2px 8px; border-radius: 5px; }}
.mf-row {{ padding: 8px 10px; border-radius: 8px; display: flex; align-items: center; justify-content: space-between; gap: 8px; font-size: 12px; font-weight: 600; }}
.bot-grid {{ display: grid; grid-template-columns: 0.94fr 1.06fr; gap: 18px; flex: 1; }}
.panel {{
  border-radius: 16px; padding: 16px 18px;
  background: rgba(255,255,255,0.04); border: 1px solid rgba(255,255,255,0.09);
  display: flex; flex-direction: column; justify-content: space-between;
}}
.panel-title {{ font-size: 14.5px; font-weight: 700; color: #F1F5F9; }}
.panel-sub {{ font-size: 11.8px; color: #8B98AA; margin-top: 4px; }}
.tray-cards {{ display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; margin-top: 12px; }}
.tray-card {{
  border-radius: 12px; padding: 14px 8px 11px;
  background: rgba(15,20,30,0.82); border: 1px solid rgba(255,255,255,0.09);
  display: flex; flex-direction: column; align-items: center; gap: 10px;
}}
.tray-dual {{ display: flex; gap: 6px; }}
.tray-box-d {{
  width: 38px; height: 38px; border-radius: 9px;
  background: #171D2B; border: 1px solid rgba(255,255,255,0.09);
  display: flex; align-items: center; justify-content: center;
}}
.tray-box-l {{
  width: 38px; height: 38px; border-radius: 9px;
  background: #E8EEF7; border: 1px solid rgba(15,23,42,0.10);
  display: flex; align-items: center; justify-content: center;
}}
.tray-lbl {{ font-size: 11.2px; color: #BAC6D6; text-align: center; font-weight: 600; }}
.bar-rows {{ display: grid; grid-template-columns: repeat(2, 1fr); gap: 9px; margin-top: 12px; }}
.bar-chip {{
  padding: 9px 12px; border-radius: 10px;
  background: rgba(17,22,32,0.88); border: 1px solid rgba(255,255,255,0.09);
  display: flex; align-items: center; justify-content: space-between; gap: 8px;
}}
.bar-chip-name {{ font-size: 11.2px; color: #94A3B8; }}
.bar-preview {{
  display: inline-flex; align-items: center; gap: 9px;
  padding: 4px 10px; border-radius: 7px;
  background: rgba(255,255,255,0.07); border: 1px solid rgba(148,180,214,0.20);
  font-size: 12px; font-weight: 700; color: #F3F4F6;
}}
.arr-div {{ width: 1px; height: 12px; background: rgba(255,255,255,0.14); }}
</style></head>
<body>
<div class="canvas">
  <div class="hdr">
    <h2>{heading}</h2>
    <p>{sub}</p>
  </div>

  <div class="top-grid">
    <div class="stage stage-dark">
      <div class="st-top"><div class="st-name">{t1_title}</div><div class="st-desc">{t1_desc}</div></div>
      <div class="mini-flyout mf-dark">
        <div class="mf-hdr">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_BRAND.format(sz=15, stroke="#F3F4F6", dot="#94B4D6")} Volti</span>
          <span class="mf-seg" style="background:#A78BFA;color:#141414;">{pro_tag}</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.065);">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_MOUSE.format(sz=14, c="#9A9EA8")} {m_lbl}</span>
          <span class="tnum" style="color:#F3F4F6;">95%</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.065);">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_KB.format(sz=14, c="#9A9EA8")} {k_lbl}</span>
          <span class="tnum" style="color:#6DD59C;">78% ⚡</span>
        </div>
      </div>
    </div>

    <div class="stage stage-light">
      <div class="st-top"><div class="st-name" style="color:#0F172A;">{t2_title}</div><div class="st-desc" style="color:#475569;">{t2_desc}</div></div>
      <div class="mini-flyout mf-light">
        <div class="mf-hdr" style="color:#1B1C1F;">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_BRAND.format(sz=15, stroke="#1B1C1F", dot="#4E73A6")} Volti</span>
          <span class="mf-seg" style="background:#4E73A6;color:#FFFFFF;">{min_tag}</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.88);color:#1B1C1F;">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_MOUSE.format(sz=14, c="#5C6068")} {m_lbl}</span>
          <span class="tnum" style="color:#1B1C1F;">95%</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.88);color:#1B1C1F;">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_KB.format(sz=14, c="#5C6068")} {k_lbl}</span>
          <span class="tnum" style="color:#1E824C;">78% ⚡</span>
        </div>
      </div>
    </div>

    <div class="stage stage-solid">
      <div class="st-top"><div class="st-name">{t3_title}</div><div class="st-desc">{t3_desc}</div></div>
      <div class="mini-flyout mf-solid">
        <div class="mf-hdr">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_BRAND.format(sz=15, stroke="#F3F4F6", dot="#94B4D6")} Volti</span>
          <span class="mf-seg" style="background:#2A3242;color:#E2E8F0;">Solid</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.065);">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_PAD.format(sz=14, c="#9A9EA8")} {p_lbl}</span>
          <span class="tnum" style="color:#E5B567;">18%</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.065);">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_MOUSE.format(sz=14, c="#9A9EA8")} {m_lbl}</span>
          <span class="tnum" style="color:#F3F4F6;">95%</span>
        </div>
      </div>
    </div>
  </div>

  <div class="bot-grid">
    <div class="panel">
      <div>
        <div class="panel-title">{tray_title}</div>
        <div class="panel-sub">{tray_sub}</div>
      </div>
      <div class="tray-cards">{c1}{c2}{c3}{c4}</div>
    </div>

    <div class="panel">
      <div>
        <div class="panel-title">{bar_title}</div>
        <div class="panel-sub">{bar_sub}</div>
      </div>
      <div class="bar-rows">
        <!-- Inline: [icon pct  icon pct] -->
        <div class="bar-chip">
          <span class="bar-chip-name">{bar_names[0]}</span>
          <span class="bar-preview">{SVG_MOUSE.format(sz=13, c="#F3F4F6")} <span class="tnum" style="color:#2ECC71;">95%</span> {SVG_KB.format(sz=13, c="#F3F4F6")} <span class="tnum" style="color:#38BDF8;">78%</span></span>
        </div>
        <!-- Fill: vertical fill silhouettes (matches widgets.rs:211) -->
        <div class="bar-chip">
          <span class="bar-chip-name">{bar_names[1]}</span>
          <span class="bar-preview">
            <svg width="15" height="15" viewBox="0 0 24 24"><rect x="6.5" y="3.5" width="11" height="17" rx="5.5" fill="rgba(255,255,255,0.22)"/><rect x="6.5" y="7" width="11" height="13.5" rx="5" fill="#2ECC71"/></svg>
            <svg width="16" height="15" viewBox="0 0 24 24"><rect x="3" y="6" width="18" height="12" rx="2.5" fill="rgba(255,255,255,0.22)"/><rect x="3" y="9" width="18" height="9" rx="2" fill="#38BDF8"/></svg>
          </span>
        </div>
        <!-- Ring: device icon inside circular ring (matches widgets.rs:170) -->
        <div class="bar-chip">
          <span class="bar-chip-name">{bar_names[2]}</span>
          <span class="bar-preview">
            <svg width="18" height="18" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9.5" stroke="rgba(255,255,255,0.18)" stroke-width="2.2" fill="none"/><circle cx="12" cy="12" r="9.5" stroke="#2ECC71" stroke-width="2.2" stroke-dasharray="52 62" stroke-linecap="round" fill="none" transform="rotate(-90 12 12)"/><rect x="9" y="7" width="6" height="10" rx="3" stroke="#F3F4F6" stroke-width="1.2" fill="none"/></svg>
            <svg width="18" height="18" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9.5" stroke="rgba(255,255,255,0.18)" stroke-width="2.2" fill="none"/><circle cx="12" cy="12" r="9.5" stroke="#38BDF8" stroke-width="2.2" stroke-dasharray="44 62" stroke-linecap="round" fill="none" transform="rotate(-90 12 12)"/><rect x="7" y="8.5" width="10" height="7" rx="1.5" stroke="#F3F4F6" stroke-width="1.2" fill="none"/></svg>
          </span>
        </div>
        <!-- Array: rounded glass pill with top mini icon + bottom colored digit + 1px dividers (matches widgets.rs) -->
        <div class="bar-chip">
          <span class="bar-chip-name">{bar_names[3]}</span>
          <span class="bar-preview" style="background:rgba(255,255,255,0.08);border:1px solid rgba(255,255,255,0.12);border-radius:7px;padding:3px 7px;gap:6px;">
            <span style="display:inline-flex;flex-direction:column;align-items:center;line-height:1.0;gap:1px;">
              <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="rgba(255,255,255,0.88)" stroke-width="1.6"><rect x="6.5" y="3" width="11" height="18" rx="5.5"/><path d="M12 6.5v3" stroke-linecap="round"/></svg>
              <span class="tnum" style="color:#2ECC71;font-size:11px;font-weight:700;">95</span>
            </span>
            <span class="arr-div" style="height:18px;"></span>
            <span style="display:inline-flex;flex-direction:column;align-items:center;line-height:1.0;gap:1px;">
              <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="rgba(255,255,255,0.88)" stroke-width="1.6"><rect x="3" y="6.5" width="18" height="11" rx="2.5"/></svg>
              <span class="tnum" style="color:#38BDF8;font-size:11px;font-weight:700;">78⚡</span>
            </span>
            <span class="arr-div" style="height:18px;"></span>
            <span style="display:inline-flex;flex-direction:column;align-items:center;line-height:1.0;gap:1px;">
              <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="rgba(255,255,255,0.88)" stroke-width="1.6"><path d="M4.5 13v-2a7.5 7.5 0 0 1 15 0v2"/><rect x="3.5" y="12" width="3" height="6" rx="1.4"/><rect x="17.5" y="12" width="3" height="6" rx="1.4"/></svg>
              <span class="tnum" style="color:#F59E0B;font-size:11px;font-weight:700;">24</span>
            </span>
          </span>
        </div>
        <!-- Numeric: pure percentage row -->
        <div class="bar-chip" style="grid-column:span 2;">
          <span class="bar-chip-name">{bar_names[4]}</span>
          <span class="bar-preview"><span class="tnum" style="color:#2ECC71;">95%</span><span style="opacity:.35;"> </span><span class="tnum" style="color:#38BDF8;">78%⚡</span><span style="opacity:.35;"> </span><span class="tnum" style="color:#F59E0B;">24%</span></span>
        </div>
      </div>
    </div>
  </div>
</div>
</body>
</html>"""


def render_bento(lang: str) -> str:
    zh = lang == "zh"
    heading = "把轻量原生做进每一个细节" if zh else "Native Craft in Every Detail"
    c1_t, c1_s = (
        ("原位详情配置与输入法重命名", "点击任意外设进入设备详情：支持 7 类矢量图标、刷新策略、低电提醒阈值、充满通知，以及无弹窗原位中文输入法重命名。")
        if zh
        else ("Per-Device Detail & Borderless IME Rename", "Configure each peripheral inline: 7 vector icons, polling policy, low alert threshold, full notification, and borderless inline IME rename.")
    )
    c2_t, c2_s = (
        ("原生三级 Acrylic 右键菜单", "手写 Direct2D 高分屏三级联动菜单：外观与显示、组件与托盘、背景材质即点即切。")
        if zh
        else ("Native 3-Level Fluent Acrylic Menu", "Custom Direct2D cascading menu with high-DPI glyphs and instant theme/style switching.")
    )
    c3_t, c3_s = (
        ("全屏智能免打扰 + 阶梯低电预警", "全屏游戏/视频期间自动延后普通低电提示；仅当电量 ≤ 4% 时触发紧急守卫提醒。")
        if zh
        else ("Smart Fullscreen DND + Tiered Alerts", "Defers routine low alerts during fullscreen apps, letting only urgent ≤ 4% warnings through.")
    )
    c4_t, c4_s = (
        ("自适应轮询 & 息屏零唤醒", "高电量 5 分钟慢采、低电与充电加密采样；息屏与空闲期零 CPU 唤醒。")
        if zh
        else ("Adaptive Polling & Zero-Wakeup Idle", "Scales from 5m when healthy to 15s while charging; suspends cleanly on display off.")
    )
    c5_t, c5_s = (
        ("内置 --probe 抓包与 devices.ini 扩展", "支持 2.4GHz / HID++ / 蓝牙 / Xbox / 星闪协议；小众外设无需重编译即可通过 INI 规则适配。")
        if zh
        else ("--probe Diagnostics & devices.ini Rules", "Covers 2.4GHz, HID++, Bluetooth, Xbox & NearLink — plus zero-recompile INI rules.")
    )

    return f"""<!doctype html>
<html>
<head><meta charset="utf-8"><style>
{BASE_CSS}
.canvas {{
  width: 1200px; height: 720px; padding: 32px 44px;
  background:
    radial-gradient(640px 360px at 78% 14%, rgba(139,92,246,0.14), transparent 65%),
    radial-gradient(560px 360px at 18% 82%, rgba(148,180,214,0.13), transparent 65%),
    #090D14;
  display: flex; flex-direction: column; gap: 18px;
}}
.hdr h2 {{ font-size: 27px; font-weight: 700; color: #F8FAFC; text-align: center; }}
.grid {{ display: grid; grid-template-columns: repeat(3, 1fr); grid-template-rows: 1fr 1fr; gap: 16px; flex: 1; }}
.card {{
  border-radius: 16px; padding: 18px 20px;
  background: linear-gradient(160deg, rgba(255,255,255,0.055), rgba(255,255,255,0.025));
  border: 1px solid rgba(255,255,255,0.095);
  box-shadow: inset 0 1px 0 rgba(255,255,255,0.06);
  display: flex; flex-direction: column; justify-content: space-between; overflow: hidden;
}}
.wide {{ grid-column: span 2; }}
.ct {{ font-size: 16px; font-weight: 700; color: #F1F5F9; }}
.cs {{ font-size: 12.2px; color: #94A3B8; line-height: 1.52; margin-top: 5px; }}
.detail-mock {{ display: grid; grid-template-columns: 1.06fr 0.94fr; gap: 14px; margin-top: 10px; }}
.box-sub {{
  border-radius: 11px; padding: 11px 12px;
  background: rgba(15, 20, 30, 0.80); border: 1px solid rgba(255,255,255,0.08);
}}
.input-sim {{
  padding: 6px 10px; border-radius: 6px;
  background: rgba(0,0,0,0.28); border: 1.5px solid #A78BFA;
  font-size: 12.5px; color: #F8FAFC; display: flex; align-items: center;
}}
.caret {{ display: inline-block; width: 1.5px; height: 13px; background: #C084FC; margin-left: 2px; }}
.edit-btns {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; margin-top: 7px; }}
.eb {{
  text-align: center; padding: 4px 0; border-radius: 6px; font-size: 11px; font-weight: 600;
  background: rgba(255,255,255,0.075); border: 1px solid rgba(255,255,255,0.09); color: #CBD5E1;
}}
.eb.pri {{ border-color: rgba(167,139,250,0.6); color: #D8B4FE; background: rgba(167,139,250,0.12); }}
.icon-picker {{ display: grid; grid-template-columns: repeat(7, 1fr); gap: 5px; margin-top: 8px; }}
.ip-btn {{
  height: 28px; border-radius: 6px; background: rgba(255,255,255,0.05);
  border: 1px solid rgba(255,255,255,0.07); display: flex; align-items: center; justify-content: center;
}}
.ip-btn.on {{ border-color: #A78BFA; background: rgba(167,139,250,0.18); }}
.menu-mock {{ margin-top: 10px; display: flex; gap: 6px; align-items: flex-start; }}
.m-col {{
  flex: 1; border-radius: 9px; padding: 5px;
  background: rgba(28,33,44,0.92); border: 1px solid rgba(255,255,255,0.12);
  font-size: 10.5px; color: #D8E1EE;
}}
.m-it {{ padding: 4.5px 6px; border-radius: 5px; display: flex; justify-content: space-between; white-space: nowrap; }}
.m-it.hi {{ background: rgba(148,180,214,0.20); color: #FFFFFF; font-weight: 600; }}
.toast-stack {{ margin-top: 10px; display: flex; flex-direction: column; gap: 8px; }}
.toast-pill {{
  border-radius: 9px; padding: 7px 11px;
  background: rgba(255,255,255,0.05); border: 1px solid rgba(255,255,255,0.08);
  font-size: 11.5px; color: #94B4D6; display: flex; justify-content: space-between; align-items: center;
}}
.toast-card {{
  border-radius: 11px; padding: 10px 12px;
  background: rgba(25,31,44,0.92); border: 1px solid rgba(229,107,111,0.45);
  font-size: 12px;
}}
.sched-list {{ margin-top: 10px; display: flex; flex-direction: column; gap: 6.5px; }}
.sch-row {{
  display: flex; justify-content: space-between; align-items: center;
  padding: 6px 10px; border-radius: 8px;
  background: rgba(255,255,255,0.045); font-size: 11.5px; color: #CBD5E1;
}}
.code-box {{
  margin-top: 10px; padding: 11px 12px; border-radius: 10px;
  background: #0D121B; border: 1px solid rgba(148,180,214,0.18);
  font-size: 11px; line-height: 1.56; color: #93C5FD;
}}
</style></head>
<body>
<div class="canvas">
  <div class="hdr"><h2>{heading}</h2></div>
  <div class="grid">
    <div class="card wide">
      <div>
        <div class="ct">{c1_t}</div>
        <div class="cs">{c1_s}</div>
      </div>
      <div class="detail-mock">
        <div class="box-sub">
          <div style="font-size:10.5px;color:#8D99AA;margin-bottom:5px;display:flex;justify-content:space-between;">
            <span>{"设备名称" if zh else "Device Name"}</span><span>RongYuan F7 · 3151:5045</span>
          </div>
          <div class="input-sim"><span>{"我的主力无线鼠" if zh else "Primary Mouse"}<span class="caret"></span></span></div>
          <div class="edit-btns">
            <span class="eb pri">{"保存" if zh else "Save"}</span>
            <span class="eb">{"恢复默认" if zh else "Default"}</span>
            <span class="eb">{"取消" if zh else "Cancel"}</span>
          </div>
          <div class="icon-picker">
            <div class="ip-btn on">{SVG_MOUSE.format(sz=13, c="#E9D5FF")}</div>
            <div class="ip-btn">{SVG_KB.format(sz=13, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_HEADSET.format(sz=13, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_EARBUDS.format(sz=13, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_PAD.format(sz=13, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_STYLUS.format(sz=13, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_SPEAKER.format(sz=13, c="#94A3B8")}</div>
          </div>
        </div>
        <div class="box-sub" style="display:flex;flex-direction:column;justify-content:space-between;">
          <div style="display:flex;justify-content:space-between;font-size:11.5px;">
            <span style="color:#CBD5E1;">{"刷新策略" if zh else "Polling"}</span>
            <span style="color:#C084FC;font-weight:600;">{"自适应 | 30秒 | 2分 | 5分" if zh else "Adaptive | 30s | 2m | 5m"}</span>
          </div>
          <div style="display:flex;justify-content:space-between;font-size:11.5px;">
            <span style="color:#CBD5E1;">{"低电提醒" if zh else "Low Alert"}</span>
            <span style="color:#94B4D6;font-weight:600;">{"关闭 | 15% | 20% | 30%" if zh else "Off | 15% | 20% | 30%"}</span>
          </div>
          <div style="display:flex;justify-content:space-between;font-size:11.5px;">
            <span style="color:#CBD5E1;">{"充满时通知" if zh else "Notify Full"}</span>
            <span style="color:#6DD59C;font-weight:600;">● ON</span>
          </div>
          <div style="display:flex;justify-content:space-between;font-size:11.5px;">
            <span style="color:#CBD5E1;">{"显示在任务栏组件" if zh else "Taskbar Bar"}</span>
            <span style="color:#6DD59C;font-weight:600;">● ON</span>
          </div>
        </div>
      </div>
    </div>

    <div class="card">
      <div>
        <div class="ct">{c2_t}</div>
        <div class="cs">{c2_s}</div>
      </div>
      <div class="menu-mock">
        <div class="m-col">
          <div class="m-it"><span>{"打开面板" if zh else "Flyout"}</span></div>
          <div class="m-it hi"><span>{"外观显示" if zh else "Look"}</span><span>›</span></div>
          <div class="m-it"><span>{"组件托盘" if zh else "Tray"}</span><span>›</span></div>
          <div class="m-it"><span>{"系统设置" if zh else "Settings"}</span></div>
        </div>
        <div class="m-col">
          <div class="m-it"><span>{"任务栏" if zh else "Bar"}</span><span>›</span></div>
          <div class="m-it"><span>{"托盘图标" if zh else "Icon"}</span><span>›</span></div>
          <div class="m-it hi"><span>{"背景材质" if zh else "Backdrop"}</span><span>›</span></div>
          <div class="m-it"><span>{"面板视图" if zh else "Mode"}</span><span>›</span></div>
        </div>
        <div class="m-col">
          <div class="m-it hi"><span>Acrylic ✓</span></div>
          <div class="m-it"><span>Mica</span></div>
          <div class="m-it"><span>{"纯色" if zh else "Solid"}</span></div>
        </div>
      </div>
    </div>

    <div class="card">
      <div>
        <div class="ct">{c3_t}</div>
        <div class="cs">{c3_s}</div>
      </div>
      <div class="toast-stack">
        <div class="toast-pill">
          <span>{"● 全屏游戏期间已延后 20% 提醒" if zh else "● Fullscreen DND deferred 20% alert"}</span>
          <span style="color:#6DD59C;font-size:10.5px;">DND</span>
        </div>
        <div class="toast-card">
          <div style="display:flex;justify-content:space-between;color:#FCA5A5;font-weight:700;">
            <span>{"Volti 紧急低电提醒" if zh else "Volti Urgent Battery"}</span>
            <span class="tnum">4%</span>
          </div>
          <div style="color:#CBD5E1;margin-top:5px;">{"手柄电量仅剩 4%，请尽快充电" if zh else "Gamepad is at 4% — charge immediately"}</div>
        </div>
      </div>
    </div>

    <div class="card">
      <div>
        <div class="ct">{c4_t}</div>
        <div class="cs">{c4_s}</div>
      </div>
      <div class="sched-list">
        <div class="sch-row"><span>{"充电中 Charging" if zh else "Charging"}</span><span class="tnum" style="color:#6DD59C;">15s</span></div>
        <div class="sch-row"><span>{"低电量 ≤20%" if zh else "Low ≤20%"}</span><span class="tnum" style="color:#E5B567;">60s</span></div>
        <div class="sch-row"><span>{"高电量 ≥50%" if zh else "Healthy ≥50%"}</span><span class="tnum" style="color:#6DD59C;">5 min</span></div>
        <div class="sch-row"><span>{"息屏 / 空闲等待" if zh else "Display Off / Idle"}</span><span style="color:#94A3B8;">0% CPU</span></div>
      </div>
    </div>

    <div class="card">
      <div>
        <div class="ct">{c5_t}</div>
        <div class="cs">{c5_s}</div>
      </div>
      <div class="code-box mono">
        $ volti.exe --probe<br>
        [CustomRule: MyMouse]<br>
        vid=3151 pid=5045 up=FFFF<br>
        batt_offset=3 batt_mode=pct
      </div>
    </div>
  </div>
</div>
</body>
</html>"""


SCENES = [
    ("showcase-hero-zh.png", 1200, 675, lambda: render_hero("zh")),
    ("showcase-hero-en.png", 1200, 675, lambda: render_hero("en")),
    ("showcase-themes-zh.png", 1200, 640, lambda: render_themes("zh")),
    ("showcase-themes-en.png", 1200, 640, lambda: render_themes("en")),
    ("showcase-bento-zh.png", 1200, 720, lambda: render_bento("zh")),
    ("showcase-bento-en.png", 1200, 720, lambda: render_bento("en")),
]


def main() -> int:
    browser = find_browser()
    ASSETS.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="volti_showcase_") as tmp:
        tmp_path = pathlib.Path(tmp)
        for idx, (filename, width, height, builder) in enumerate(SCENES):
            html_path = tmp_path / f"scene_{idx}.html"
            out_png = ASSETS / filename
            html_path.write_text(builder(), encoding="utf-8")
            url = html_path.as_uri()
            cmd = [
                browser,
                "--headless=new",
                "--disable-gpu",
                "--hide-scrollbars",
                "--force-device-scale-factor=2",
                f"--window-size={width},{height}",
                f"--screenshot={out_png}",
                url,
            ]
            subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            print(f"[Volti Showcase] Rendered {out_png.name} ({out_png.stat().st_size:,} B)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
