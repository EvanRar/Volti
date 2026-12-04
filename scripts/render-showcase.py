"""Generate high-DPI (2x Retina) bilingual showcase PNGs for Volti · 伏微.

Uses headless Microsoft Edge to render bespoke Obsidian Glass + Cool Steel
showcase boards that mirror Volti's native Windows 11 Direct2D + Acrylic UI
while keeping simulated in-app branding purely as "Volti".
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
  height: 6px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.10);
  overflow: hidden;
}
.bar-fill-purple { background: linear-gradient(90deg, #8B5CF6, #C084FC); height: 100%; border-radius: 999px; }
.bar-fill-steel { background: linear-gradient(90deg, #5B8BC9, #94B4D6); height: 100%; border-radius: 999px; }
.bar-fill-charge { background: linear-gradient(90deg, #2563EB, #60A5FA); height: 100%; border-radius: 999px; }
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


def render_hero(lang: str) -> str:
    zh = lang == "zh"
    title_html = (
        "静默驻留任务栏的<br><span class='grad-text'>无线外设电量中心</span>"
        if zh
        else "Wireless Peripheral Battery,<br><span class='grad-text'>Native to Windows 11.</span>"
    )
    brand_label = "Volti · 伏微" if zh else "Volti"
    ver_pill = "v0.2.1 · GPL-3.0 · Pure Rust + Direct2D"
    sub = (
        "纯 Rust + Direct2D 原生打造，毫秒级冷热启动、零闲置唤醒。支持 2.4GHz 接收器、蓝牙、星闪与无线手柄，无缝融合 Win11 磨砂桌面。"
        if zh
        else "Crafted in pure Rust + Direct2D with instant launch and zero idle wakeups. Monitors 2.4GHz dongles, Bluetooth, NearLink & gamepads natively on Windows 11."
    )
    m1_v, m1_k = ("0%", "空闲 CPU 占用") if zh else ("0%", "Idle CPU")
    m2_v, m2_k = ("0.14 MB", "后台常驻内存") if zh else ("0.14 MB", "Idle Private WS")
    m3_v, m3_k = ("669 KB", "独立单文件") if zh else ("669 KB", "Standalone EXE")
    m4_v, m4_k = ("30 ms", "热启动就绪") if zh else ("30 ms", "Warm Launch")

    seg_min, seg_pro = ("简约", "专业") if zh else ("Min", "Pro")
    dnd_pill = "全屏智能免打扰已就绪 · Win11 Direct2D 原生渲染" if zh else "Smart Fullscreen DND Ready · Win11 Direct2D"

    d1_meta = "2.4GHz · 剩余约 34 小时 · 正常 · RongYuan F7" if zh else "2.4GHz · ~34h left · Normal · RongYuan F7"
    d2_meta = "2.4GHz · 剩余约 5 天 · 正常 · Logitech HID++" if zh else "2.4GHz · ~5d left · Normal · Logitech HID++"
    d3_meta = "蓝牙 · 正在充电 ⚡ · Bluetooth GATT" if zh else "Bluetooth · Charging ⚡ · Bluetooth GATT"

    light_tag = "浅色简约模式 · Light Compact" if zh else "Light Acrylic · Compact"

    return f"""<!doctype html>
<html>
<head><meta charset="utf-8"><style>
{BASE_CSS}
.canvas {{
  position: relative;
  width: 1200px;
  height: 675px;
  background:
    radial-gradient(680px 440px at 74% 32%, rgba(92, 134, 198, 0.22), transparent 68%),
    radial-gradient(520px 380px at 88% 76%, rgba(139, 92, 246, 0.18), transparent 65%),
    radial-gradient(480px 320px at 14% 20%, rgba(148, 180, 214, 0.11), transparent 65%),
    linear-gradient(135deg, #090D14 0%, #0E1522 52%, #0B101A 100%);
  padding: 46px 56px 76px;
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 28px;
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
  position: relative;
  z-index: 2;
  width: 500px;
  display: flex;
  flex-direction: column;
  gap: 19px;
}}
.pill-row {{
  display: inline-flex; align-items: center; gap: 10px;
  width: fit-content;
  padding: 6px 14px;
  border-radius: 999px;
  background: rgba(255,255,255,0.055);
  border: 1px solid rgba(148,180,214,0.22);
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
.brand-name {{ font-size: 25px; font-weight: 700; letter-spacing: -0.3px; color: #F5F7FA; }}
h1 {{ font-size: 40px; line-height: 1.22; font-weight: 700; letter-spacing: -0.8px; color: #F8FAFC; }}
.grad-text {{
  background: linear-gradient(92deg, #E2ECF7 0%, #94B4D6 48%, #B79DFC 100%);
  -webkit-background-clip: text; color: transparent;
}}
.sub {{ font-size: 15px; line-height: 1.65; color: #9AA7B8; max-width: 478px; }}
.metrics {{ display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; margin-top: 2px; }}
.metric-card {{
  padding: 12px 10px; border-radius: 12px;
  background: rgba(255,255,255,0.045);
  border: 1px solid rgba(255,255,255,0.09);
  box-shadow: inset 0 1px 0 rgba(255,255,255,0.05);
}}
.metric-val {{ font-size: 17px; font-weight: 700; color: #EBF2FA; }}
.metric-key {{ font-size: 11px; color: #8B98AA; margin-top: 3px; }}
.proto-strip {{ display: flex; gap: 8px; flex-wrap: wrap; }}
.proto-chip {{
  font-size: 11.5px; color: #9FB1C7; padding: 4px 10px; border-radius: 7px;
  background: rgba(148,180,214,0.08); border: 1px solid rgba(148,180,214,0.15);
}}

/* Right Windows Mockup */
.right {{
  position: relative;
  z-index: 2;
  width: 560px;
  height: 505px;
}}
.flyout-dark {{
  position: absolute; top: 0; right: 0;
  width: 392px;
  border-radius: 16px;
  padding: 15px 16px;
  background: linear-gradient(165deg, rgba(36, 42, 56, 0.90), rgba(22, 26, 36, 0.94));
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 28px 65px rgba(0, 0, 0, 0.65), inset 0 1px 0 rgba(255,255,255,0.14);
}}
.f-hdr {{ display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }}
.f-title {{ display: flex; align-items: center; gap: 8px; font-size: 15px; font-weight: 600; color: #F5F7FA; }}
.f-ctrls {{ display: flex; align-items: center; gap: 6px; }}
.seg {{
  display: inline-flex; padding: 2px; border-radius: 8px;
  background: rgba(255,255,255,0.07); border: 1px solid rgba(255,255,255,0.08);
}}
.seg span {{ font-size: 11.5px; padding: 3px 10px; border-radius: 6px; color: #A6B2C3; }}
.seg span.active {{ background: #A78BFA; color: #111521; font-weight: 600; }}
.icon-btn {{
  width: 26px; height: 26px; border-radius: 7px;
  background: rgba(255,255,255,0.05); border: 1px solid rgba(255,255,255,0.07);
  display: flex; align-items: center; justify-content: center; font-size: 12px; color: #B4C0D0;
}}
.dev-list {{ display: flex; flex-direction: column; gap: 9px; }}
.dev-card {{
  padding: 11px 12px; border-radius: 10px;
  background: rgba(255,255,255,0.055);
  border: 1px solid rgba(255,255,255,0.08);
}}
.dev-top {{ display: flex; align-items: center; justify-content: space-between; }}
.dev-left {{ display: flex; align-items: center; gap: 10px; }}
.dev-ico {{
  width: 28px; height: 28px; border-radius: 8px;
  background: rgba(255,255,255,0.06);
  display: flex; align-items: center; justify-content: center;
}}
.dev-name {{ font-size: 13.5px; font-weight: 600; color: #F2F5FA; }}
.dev-pct {{ font-size: 14px; font-weight: 700; color: #F8FAFC; }}
.dev-meta {{ font-size: 11px; color: #8D99AA; margin: 6px 0 7px; }}
.dnd-footer {{
  margin-top: 10px; padding-top: 9px; border-top: 1px solid rgba(255,255,255,0.08);
  font-size: 11px; color: #94B4D6; display: flex; align-items: center; gap: 6px;
}}

/* Foreground Light Glass Card sits cleanly below the 3 Dark cards */
.flyout-light {{
  position: absolute; left: 0; bottom: 0;
  width: 296px;
  border-radius: 15px;
  padding: 12px 14px;
  background: linear-gradient(155deg, rgba(248, 250, 254, 0.96), rgba(235, 241, 250, 0.94));
  border: 1px solid rgba(255,255,255,0.9);
  box-shadow: 0 24px 52px rgba(0,0,0,0.58);
  color: #161C26;
}}
.light-badge {{
  font-size: 11px; font-weight: 600; color: #4E73A6; margin-bottom: 8px;
  display: flex; align-items: center; justify-content: space-between;
}}
.l-row {{
  display: flex; align-items: center; justify-content: space-between; gap: 8px;
  padding: 8px 10px; border-radius: 9px;
  background: rgba(255,255,255,0.82);
  border: 1px solid rgba(15,23,42,0.07);
  margin-top: 6px;
}}
.l-name {{
  font-size: 12.2px; font-weight: 600; color: #1A2230;
  display: flex; align-items: center; gap: 7px; white-space: nowrap;
}}
.l-bar {{ width: 58px; height: 5px; border-radius: 999px; background: rgba(15,23,42,0.10); overflow: hidden; flex-shrink: 0; }}
.l-pct {{ font-size: 12.2px; font-weight: 700; color: #161C26; white-space: nowrap; }}

/* Bottom Win11 Taskbar */
.taskbar {{
  position: absolute; left: 0; right: 0; bottom: 0; height: 48px;
  background: rgba(17, 22, 32, 0.94);
  border-top: 1px solid rgba(255, 255, 255, 0.10);
  display: flex; align-items: center; justify-content: space-between;
  padding: 0 24px;
}}
.tb-center {{
  position: absolute; left: 50%; transform: translateX(-50%);
  display: flex; align-items: center; gap: 14px;
}}
.tb-win {{ width: 20px; height: 20px; display: grid; grid-template-columns: 1fr 1fr; gap: 2px; }}
.tb-win span {{ background: #60A5FA; border-radius: 1.5px; display: block; }}
.tb-search {{
  width: 118px; height: 28px; border-radius: 14px;
  background: rgba(255,255,255,0.09); border: 1px solid rgba(255,255,255,0.08);
}}
.tb-app {{ width: 22px; height: 22px; border-radius: 5px; background: rgba(255,255,255,0.12); }}
.tb-right {{ margin-left: auto; display: flex; align-items: center; gap: 12px; }}
.tb-volti-bar {{
  display: flex; align-items: center; gap: 12px;
  padding: 5px 12px; border-radius: 8px;
  background: rgba(255,255,255,0.07); border: 1px solid rgba(148,180,214,0.22);
  font-size: 12.5px; font-weight: 600; color: #EAF1FA;
}}
.tb-item {{ display: flex; align-items: center; gap: 5px; }}
.tb-pct-ok {{ color: #6EE7B7; }}
.tb-tray-v {{
  width: 24px; height: 24px; border-radius: 6px;
  background: rgba(148,180,214,0.14);
  display: flex; align-items: center; justify-content: center;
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
      <span class="proto-chip">2.4GHz Wireless</span>
      <span class="proto-chip">Bluetooth / BLE</span>
      <span class="proto-chip">NearLink</span>
      <span class="proto-chip">Xbox GIP / GameSir</span>
      <span class="proto-chip">Direct2D Acrylic</span>
    </div>
  </div>

  <div class="right">
    <div class="flyout-dark">
      <div class="f-hdr">
        <div class="f-title">{SVG_BRAND.format(sz=20, stroke="#F4F7FB", dot="#94B4D6")} <span>Volti</span></div>
        <div class="f-ctrls">
          <div class="seg"><span>{seg_min}</span><span class="active">{seg_pro}</span></div>
          <div class="icon-btn">↻</div>
          <div class="icon-btn">⚙</div>
        </div>
      </div>
      <div class="dev-list">
        <div class="dev-card">
          <div class="dev-top">
            <div class="dev-left"><div class="dev-ico">{SVG_MOUSE.format(sz=16, c="#B8C4D4")}</div><div class="dev-name">ROG Gladius III AimPoint</div></div>
            <div class="dev-pct tnum">95%</div>
          </div>
          <div class="dev-meta">{d1_meta}</div>
          <div class="bar-track"><div class="bar-fill-purple" style="width:95%"></div></div>
        </div>
        <div class="dev-card">
          <div class="dev-top">
            <div class="dev-left"><div class="dev-ico">{SVG_KB.format(sz=16, c="#B8C4D4")}</div><div class="dev-name">Keychron Q1 Pro 2.4G</div></div>
            <div class="dev-pct tnum">78%</div>
          </div>
          <div class="dev-meta">{d2_meta}</div>
          <div class="bar-track"><div class="bar-fill-purple" style="width:78%"></div></div>
        </div>
        <div class="dev-card" style="border-color:rgba(96,165,250,0.35);">
          <div class="dev-top">
            <div class="dev-left"><div class="dev-ico">{SVG_HEADSET.format(sz=16, c="#60A5FA")}</div><div class="dev-name">HyperX Cloud III Wireless</div></div>
            <div class="dev-pct tnum" style="color:#60A5FA;">42% ⚡</div>
          </div>
          <div class="dev-meta" style="color:#7DB4F8;">{d3_meta}</div>
          <div class="bar-track"><div class="bar-fill-charge" style="width:42%"></div></div>
        </div>
      </div>
      <div class="dnd-footer">● {dnd_pill}</div>
    </div>

    <div class="flyout-light">
      <div class="light-badge">
        <span style="display:flex;align-items:center;gap:5px;">{SVG_BRAND.format(sz=14, stroke="#1A2230", dot="#4E73A6")} Volti · {light_tag}</span>
        <span style="padding:2px 7px;border-radius:6px;background:#4E73A6;color:#fff;font-size:10px;">{seg_min}</span>
      </div>
      <div class="l-row">
        <div class="l-name">{SVG_MOUSE.format(sz=14, c="#475569")} 2.4G Wireless Mouse</div>
        <div style="display:flex;align-items:center;gap:7px;">
          <div class="l-bar"><div class="bar-fill-steel" style="width:95%"></div></div>
          <div class="l-pct tnum">95%</div>
        </div>
      </div>
      <div class="l-row">
        <div class="l-name">{SVG_PAD.format(sz=14, c="#475569")} GameSir-G7 Pro</div>
        <div style="display:flex;align-items:center;gap:7px;">
          <div class="l-bar"><div class="bar-fill-steel" style="width:86%"></div></div>
          <div class="l-pct tnum">86%</div>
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
        <div class="tb-item">{SVG_MOUSE.format(sz=14, c="#CBD5E1")} <span class="tb-pct-ok tnum">95%</span></div>
        <div class="tb-item">{SVG_KB.format(sz=14, c="#CBD5E1")} <span class="tb-pct-ok tnum">78%</span></div>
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
        "多种界面主题与桌面组件形态，按心情和壁纸随心切换"
        if zh
        else "Multiple Themes, Backdrops, Tray Icons & Taskbar Bars"
    )
    sub = (
        "支持深色 / 浅色 / 跟随系统，提供 Acrylic 磨砂、Mica 云母与纯色背景；托盘图标与任务栏微组件同样内置多套矢量样式。"
        if zh
        else "Dark, Light, or System theme across Acrylic, Mica, and Solid surfaces — paired with 4 transparent tray glyphs and 5 taskbar bar styles."
    )
    t1_title = "深色 Acrylic 磨砂" if zh else "Dark Acrylic"
    t1_desc = "通透暗夜壁纸融合 · 默认质感" if zh else "Translucent dark frost · Default"
    t2_title = "浅色 Acrylic / Mica" if zh else "Light Acrylic / Mica"
    t2_desc = "日间柔和云母毛玻璃 · 自动跟色" if zh else "Soft daylight frosted glass"
    t3_title = "纯色极简 · 高可读性" if zh else "Solid Minimal & High Contrast"
    t3_desc = "无透明度干扰 · 支持深浅纯色" if zh else "Crisp zero-blur solid surface"

    tray_title = "4 种透明背景矢量托盘图标" if zh else "4 Transparent-BG Vector Tray Icons"
    tray_sub = (
        "深色 / 浅色任务栏均完全透明无底框，支持 100% / 125% / 150% DPI 矢量抗锯齿缩放"
        if zh
        else "Zero-box alpha transparency on both dark & light Win11 taskbars (100% / 125% / 150% scales)"
    )
    tray_names = (
        ["V• 默认标志", "环形电量", "渐变剪影", "极简数字"]
        if zh
        else ["V• Brand", "Ring Glyph", "Silhouette", "Numeric"]
    )
    bar_title = "5 种任务栏内联组件样式" if zh else "5 Taskbar Inline Bar Styles"
    bar_sub = (
        "自动贴靠托盘左侧 · 点击直达主面板 · 全屏游戏/视频自动隐身"
        if zh
        else "Docks beside tray · Click to open flyout · Auto-hides in fullscreen"
    )
    bar_names = (
        ["内联 Inline", "填充 Fill", "环形 Ring", "阵列 Array", "数字 Numeric"]
        if zh
        else ["Inline", "Fill", "Ring", "Array", "Numeric"]
    )

    m_lbl, k_lbl, p_lbl = ("鼠标 Mouse", "键盘 Keyboard", "手柄 Gamepad") if zh else ("2.4G Mouse", "Wireless KB", "Gamepad")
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

    c1 = tray_card(
        tray_names[0],
        SVG_BRAND.format(sz=22, stroke="#FFFFFF", dot="#94B4D6"),
        SVG_BRAND.format(sz=22, stroke="#1A2230", dot="#4E73A6"),
    )
    c2 = tray_card(
        tray_names[1],
        '<svg width="24" height="24" viewBox="0 0 28 28"><circle cx="14" cy="14" r="10" stroke="rgba(255,255,255,0.22)" stroke-width="2.6" fill="none"/><circle cx="14" cy="14" r="10" stroke="#6EE7B7" stroke-width="2.6" stroke-dasharray="54 63" stroke-linecap="round" fill="none" transform="rotate(-90 14 14)"/><path d="M14 9v5" stroke="#fff" stroke-width="2" stroke-linecap="round"/></svg>',
        '<svg width="24" height="24" viewBox="0 0 28 28"><circle cx="14" cy="14" r="10" stroke="rgba(15,23,42,0.18)" stroke-width="2.6" fill="none"/><circle cx="14" cy="14" r="10" stroke="#059669" stroke-width="2.6" stroke-dasharray="54 63" stroke-linecap="round" fill="none" transform="rotate(-90 14 14)"/><path d="M14 9v5" stroke="#1E293B" stroke-width="2" stroke-linecap="round"/></svg>',
    )
    c3 = tray_card(
        tray_names[2],
        '<svg width="22" height="22" viewBox="0 0 24 24"><rect x="7" y="4" width="10" height="16" rx="5" stroke="#E2E8F0" stroke-width="1.6" fill="rgba(148,180,214,0.22)"/><rect x="8.2" y="10" width="7.6" height="9" rx="3.8" fill="#6EE7B7"/></svg>',
        '<svg width="22" height="22" viewBox="0 0 24 24"><rect x="7" y="4" width="10" height="16" rx="5" stroke="#1E293B" stroke-width="1.6" fill="rgba(78,115,166,0.16)"/><rect x="8.2" y="10" width="7.6" height="9" rx="3.8" fill="#10B981"/></svg>',
    )
    c4 = tray_card(
        tray_names[3],
        '<div style="text-align:center;line-height:1;"><div class="tnum" style="font-size:13px;font-weight:800;color:#F8FAFC;">95</div><div style="width:18px;height:3px;border-radius:9px;background:#6EE7B7;margin-top:3px;"></div></div>',
        '<div style="text-align:center;line-height:1;"><div class="tnum" style="font-size:13px;font-weight:800;color:#0F172A;">95</div><div style="width:18px;height:3px;border-radius:9px;background:#059669;margin-top:3px;"></div></div>',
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
  background: radial-gradient(280px 180px at 80% 15%, rgba(139,92,246,0.28), transparent 70%),
              linear-gradient(145deg, #121723, #0D111A);
}}
.stage-light {{
  background: radial-gradient(280px 180px at 25% 15%, rgba(148,180,214,0.55), transparent 70%),
              linear-gradient(145deg, #DDE6F5, #EBF0FA);
  border-color: rgba(255,255,255,0.65);
  color: #161C26;
}}
.stage-solid {{ background: linear-gradient(145deg, #161A22, #101319); }}
.st-top {{ display: flex; align-items: baseline; justify-content: space-between; }}
.st-name {{ font-size: 15px; font-weight: 700; }}
.st-desc {{ font-size: 11.5px; opacity: 0.72; }}
.mini-flyout {{ border-radius: 12px; padding: 11px 12px; display: flex; flex-direction: column; gap: 7px; }}
.mf-dark {{ background: rgba(30, 35, 48, 0.80); border: 1px solid rgba(255,255,255,0.14); }}
.mf-light {{ background: rgba(255, 255, 255, 0.82); border: 1px solid rgba(15,23,42,0.08); }}
.mf-solid {{ background: #1C2029; border: 1px solid #303746; }}
.mf-hdr {{ display: flex; align-items: center; justify-content: space-between; font-size: 12.5px; font-weight: 600; }}
.mf-seg {{ font-size: 10.5px; padding: 2px 8px; border-radius: 5px; }}
.mf-row {{ padding: 8px 10px; border-radius: 8px; display: flex; align-items: center; justify-content: space-between; gap: 8px; font-size: 12px; font-weight: 600; }}
.bot-grid {{ display: grid; grid-template-columns: 0.96fr 1.04fr; gap: 18px; flex: 1; }}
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
  display: inline-flex; align-items: center; gap: 8px;
  padding: 4px 10px; border-radius: 7px;
  background: rgba(255,255,255,0.07); border: 1px solid rgba(148,180,214,0.22);
  font-size: 12px; font-weight: 700; color: #F1F5F9;
}}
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
          <span style="display:flex;align-items:center;gap:6px;">{SVG_BRAND.format(sz=15, stroke="#F8FAFC", dot="#94B4D6")} Volti</span>
          <span class="mf-seg" style="background:#A78BFA;color:#111521;">{pro_tag}</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.06);">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_MOUSE.format(sz=14, c="#CBD5E1")} {m_lbl}</span>
          <span class="tnum" style="color:#C084FC;">95%</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.06);">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_KB.format(sz=14, c="#60A5FA")} {k_lbl}</span>
          <span class="tnum" style="color:#60A5FA;">78% ⚡</span>
        </div>
      </div>
    </div>

    <div class="stage stage-light">
      <div class="st-top"><div class="st-name" style="color:#0F172A;">{t2_title}</div><div class="st-desc" style="color:#475569;">{t2_desc}</div></div>
      <div class="mini-flyout mf-light">
        <div class="mf-hdr" style="color:#0F172A;">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_BRAND.format(sz=15, stroke="#0F172A", dot="#4E73A6")} Volti</span>
          <span class="mf-seg" style="background:#4E73A6;color:#FFFFFF;">{min_tag}</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.88);color:#0F172A;">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_MOUSE.format(sz=14, c="#334155")} {m_lbl}</span>
          <span class="tnum" style="color:#3B5E92;">95%</span>
        </div>
        <div class="mf-row" style="background:rgba(255,255,255,0.88);color:#0F172A;">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_KB.format(sz=14, c="#334155")} {k_lbl}</span>
          <span class="tnum" style="color:#0284C7;">78% ⚡</span>
        </div>
      </div>
    </div>

    <div class="stage stage-solid">
      <div class="st-top"><div class="st-name">{t3_title}</div><div class="st-desc">{t3_desc}</div></div>
      <div class="mini-flyout mf-solid">
        <div class="mf-hdr">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_BRAND.format(sz=15, stroke="#F8FAFC", dot="#94B4D6")} Volti</span>
          <span class="mf-seg" style="background:#2A3242;color:#E2E8F0;">Solid</span>
        </div>
        <div class="mf-row" style="background:#252A36;">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_PAD.format(sz=14, c="#CBD5E1")} {p_lbl}</span>
          <span class="tnum" style="color:#FBBF24;">24%</span>
        </div>
        <div class="mf-row" style="background:#252A36;">
          <span style="display:flex;align-items:center;gap:6px;">{SVG_MOUSE.format(sz=14, c="#CBD5E1")} {m_lbl}</span>
          <span class="tnum" style="color:#6EE7B7;">95%</span>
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
        <div class="bar-chip">
          <span class="bar-chip-name">{bar_names[0]}</span>
          <span class="bar-preview">{SVG_MOUSE.format(sz=13, c="#CBD5E1")} <span class="tnum" style="color:#6EE7B7;">95%</span> {SVG_KB.format(sz=13, c="#CBD5E1")} <span class="tnum" style="color:#60A5FA;">78%</span></span>
        </div>
        <div class="bar-chip">
          <span class="bar-chip-name">{bar_names[1]}</span>
          <span class="bar-preview"><span style="display:inline-flex;width:16px;height:16px;border-radius:4px;background:linear-gradient(180deg,rgba(255,255,255,0.12) 25%,#6EE7B7 25%);align-items:center;justify-content:center;">{SVG_MOUSE.format(sz=11, c="#0F172A")}</span> <span class="tnum">95%</span></span>
        </div>
        <div class="bar-chip">
          <span class="bar-chip-name">{bar_names[2]}</span>
          <span class="bar-preview">
            <svg width="16" height="16" viewBox="0 0 20 20"><circle cx="10" cy="10" r="7.5" stroke="rgba(255,255,255,0.2)" stroke-width="2.2" fill="none"/><circle cx="10" cy="10" r="7.5" stroke="#60A5FA" stroke-width="2.2" stroke-dasharray="36 48" fill="none" transform="rotate(-90 10 10)"/></svg>
            <span class="tnum">78% ⚡</span>
          </span>
        </div>
        <div class="bar-chip">
          <span class="bar-chip-name">{bar_names[3]}</span>
          <span class="bar-preview"><span class="tnum" style="color:#6EE7B7;">95</span> <span style="opacity:.4">|</span> <span class="tnum" style="color:#60A5FA;">78</span> <span style="opacity:.4">|</span> <span class="tnum" style="color:#FBBF24;">24</span></span>
        </div>
        <div class="bar-chip" style="grid-column:span 2;">
          <span class="bar-chip-name">{bar_names[4]}</span>
          <span class="bar-preview">{SVG_MOUSE.format(sz=13, c="#CBD5E1")} <span class="tnum" style="color:#6EE7B7;">95%</span> <span style="opacity:.35">·</span> {SVG_KB.format(sz=13, c="#CBD5E1")} <span class="tnum" style="color:#60A5FA;">78%</span> <span style="opacity:.35">·</span> {SVG_HEADSET.format(sz=13, c="#CBD5E1")} <span class="tnum" style="color:#FBBF24;">24%</span></span>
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
    c1_t, c1_s = ("原位详情配置与输入法重命名", "点击任意外设直达独立配置：7 类同源矢量图标、自适应轮询周期、独立低电报警，无额外弹窗支持原位中文输入法重命名。") if zh else ("Per-Device Detail & Borderless IME Rename", "Customize any peripheral inline: 7 vector icon overrides, Adaptive Polling strategy, custom low-alert thresholds, and seamless inline IME rename.")
    c2_t, c2_s = ("原生三级 Acrylic 右键菜单", "完全抛弃复古灰白 Win32 菜单，手写 Direct2D 高分屏毛玻璃菜单，选项即点即生效。") if zh else ("Native 3-Level Fluent Acrylic Menu", "Custom Direct2D cascading menu with high-DPI glyphs and instant theme/style switching.")
    c3_t, c3_s = ("全屏智能免打扰 + 阶梯低电预警", "全屏游戏/视频期间自动延后普通低电提示；仅当电量 ≤ 4% 触发紧急守卫提醒。") if zh else ("Smart Fullscreen DND + Tiered Alerts", "Defers routine low alerts during fullscreen apps, letting only urgent ≤ 4% warnings break through.")
    c4_t, c4_s = ("自适应轮询 & 息屏零唤醒", "高电量 5 分钟慢采、低电与充电加密采样；显示关闭与闲置期零 CPU 唤醒。") if zh else ("Adaptive Polling & Zero-Wakeup Idle", "Scales from 5m when full to 15s while charging; suspends cleanly on display off.")
    c5_t, c5_s = ("内置 --probe 抓包与 devices.ini 热扩展", "覆盖 2.4GHz / HID++ / 蓝牙 / Xbox GIP / 星闪；新设备无需重新编译即可用 INI 规则适配。") if zh else ("--probe Diagnostics & devices.ini Rules", "Supports 2.4GHz, HID++, Bluetooth/BLE, Xbox GIP & NearLink — plus zero-recompile INI rules.")

    return f"""<!doctype html>
<html>
<head><meta charset="utf-8"><style>
{BASE_CSS}
.canvas {{
  width: 1200px; height: 720px;
  padding: 32px 44px;
  background:
    radial-gradient(640px 360px at 78% 14%, rgba(139,92,246,0.14), transparent 65%),
    radial-gradient(560px 360px at 18% 82%, rgba(148,180,214,0.13), transparent 65%),
    #090D14;
  display: flex; flex-direction: column; gap: 18px;
}}
.hdr h2 {{ font-size: 27px; font-weight: 700; color: #F8FAFC; text-align: center; }}
.grid {{
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  grid-template-rows: 1fr 1fr;
  gap: 16px;
  flex: 1;
}}
.card {{
  border-radius: 16px; padding: 18px 20px;
  background: linear-gradient(160deg, rgba(255,255,255,0.055), rgba(255,255,255,0.025));
  border: 1px solid rgba(255,255,255,0.095);
  box-shadow: inset 0 1px 0 rgba(255,255,255,0.06);
  display: flex; flex-direction: column; justify-content: space-between;
  overflow: hidden;
}}
.wide {{ grid-column: span 2; }}
.ct {{ font-size: 16px; font-weight: 700; color: #F1F5F9; }}
.cs {{ font-size: 12.2px; color: #94A3B8; line-height: 1.55; margin-top: 5px; }}
.detail-mock {{ display: grid; grid-template-columns: 1.08fr 0.92fr; gap: 14px; margin-top: 12px; }}
.box-sub {{
  border-radius: 11px; padding: 12px;
  background: rgba(15, 20, 30, 0.80); border: 1px solid rgba(255,255,255,0.08);
}}
.input-sim {{
  padding: 7px 10px; border-radius: 8px;
  background: rgba(255,255,255,0.06); border: 1.5px solid #A78BFA;
  font-size: 13px; color: #F8FAFC; display: flex; align-items: center; justify-content: space-between;
}}
.caret {{ display: inline-block; width: 1.5px; height: 14px; background: #C084FC; vertical-align: middle; margin-left: 2px; }}
.icon-picker {{ display: grid; grid-template-columns: repeat(7, 1fr); gap: 6px; margin-top: 10px; }}
.ip-btn {{
  height: 30px; border-radius: 7px; background: rgba(255,255,255,0.05);
  border: 1px solid rgba(255,255,255,0.07); display: flex; align-items: center; justify-content: center;
}}
.ip-btn.on {{ border-color: #A78BFA; background: rgba(167,139,250,0.18); }}
.menu-mock {{ margin-top: 12px; display: flex; gap: 8px; align-items: flex-start; }}
.m-col {{
  flex: 1; border-radius: 10px; padding: 6px;
  background: rgba(28,33,44,0.92); border: 1px solid rgba(255,255,255,0.12);
  font-size: 11.5px; color: #D8E1EE;
}}
.m-it {{ padding: 5.5px 8px; border-radius: 6px; display: flex; justify-content: space-between; }}
.m-it.hi {{ background: rgba(148,180,214,0.18); color: #FFFFFF; font-weight: 600; }}
.toast-stack {{ margin-top: 10px; display: flex; flex-direction: column; gap: 8px; }}
.toast-pill {{
  border-radius: 9px; padding: 7px 11px;
  background: rgba(255,255,255,0.05); border: 1px solid rgba(255,255,255,0.08);
  font-size: 11.5px; color: #94B4D6; display: flex; justify-content: space-between; align-items: center;
}}
.toast-card {{
  border-radius: 11px; padding: 11px 12px;
  background: rgba(25,31,44,0.92); border: 1px solid rgba(248,113,113,0.42);
  font-size: 12px;
}}
.sched-list {{ margin-top: 10px; display: flex; flex-direction: column; gap: 7px; }}
.sch-row {{
  display: flex; justify-content: space-between; align-items: center;
  padding: 6.5px 10px; border-radius: 8px;
  background: rgba(255,255,255,0.045); font-size: 11.5px; color: #CBD5E1;
}}
.code-box {{
  margin-top: 10px; padding: 11px 12px; border-radius: 10px;
  background: #0D121B; border: 1px solid rgba(148,180,214,0.18);
  font-size: 11px; line-height: 1.58; color: #93C5FD;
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
          <div style="font-size:11px;color:#8D99AA;margin-bottom:6px;">{"设备名称 · 原位输入法编辑" if zh else "Device Name · Inline IME Rename"}</div>
          <div class="input-sim"><span>{"我的主力无线鼠" if zh else "Primary Mouse"}<span class="caret"></span></span><span style="font-size:11px;color:#A78BFA;">Enter ✓</span></div>
          <div class="icon-picker">
            <div class="ip-btn on">{SVG_MOUSE.format(sz=14, c="#E9D5FF")}</div>
            <div class="ip-btn">{SVG_KB.format(sz=14, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_HEADSET.format(sz=14, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_EARBUDS.format(sz=14, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_PAD.format(sz=14, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_STYLUS.format(sz=14, c="#94A3B8")}</div>
            <div class="ip-btn">{SVG_SPEAKER.format(sz=14, c="#94A3B8")}</div>
          </div>
        </div>
        <div class="box-sub" style="display:flex;flex-direction:column;justify-content:space-between;">
          <div style="display:flex;justify-content:space-between;font-size:12px;">
            <span style="color:#CBD5E1;">{"刷新策略" if zh else "Polling"}</span>
            <span style="color:#C084FC;font-weight:600;">{"自适应 Adaptive" if zh else "Adaptive"}</span>
          </div>
          <div style="display:flex;justify-content:space-between;font-size:12px;">
            <span style="color:#CBD5E1;">{"低电提醒" if zh else "Low Alert"}</span>
            <span style="color:#94B4D6;font-weight:600;">20% / ≤10% / ≤4%</span>
          </div>
          <div style="display:flex;justify-content:space-between;font-size:12px;">
            <span style="color:#CBD5E1;">{"充满时通知" if zh else "Notify Full"}</span>
            <span style="color:#6EE7B7;font-weight:600;">● ON</span>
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
          <div class="m-it"><span>{"打开电量面板" if zh else "Open Flyout"}</span></div>
          <div class="m-it hi"><span>{"外观与显示" if zh else "Appearance"}</span><span>›</span></div>
          <div class="m-it"><span>{"系统设置" if zh else "Settings"}</span></div>
          <div class="m-it"><span>{"检查更新" if zh else "Updates"}</span></div>
        </div>
        <div class="m-col">
          <div class="m-it hi"><span>{"背景材质" if zh else "Backdrop"}</span><span>›</span></div>
          <div class="m-it"><span>Acrylic ✓</span></div>
          <div class="m-it"><span>Mica</span></div>
          <div class="m-it"><span>{"纯色背景" if zh else "Solid"}</span></div>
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
          <span style="color:#6EE7B7;font-size:10.5px;">DND</span>
        </div>
        <div class="toast-card">
          <div style="display:flex;justify-content:space-between;color:#FCA5A5;font-weight:700;">
            <span>{"Volti 紧急低电提醒" if zh else "Volti Urgent Battery"}</span>
            <span class="tnum">4%</span>
          </div>
          <div style="color:#CBD5E1;margin-top:5px;">{"手柄电量仅剩 4%，请尽快连接供电" if zh else "Gamepad at 4% — connect power soon"}</div>
        </div>
      </div>
    </div>

    <div class="card">
      <div>
        <div class="ct">{c4_t}</div>
        <div class="cs">{c4_s}</div>
      </div>
      <div class="sched-list">
        <div class="sch-row"><span>{"充电中 Charging" if zh else "Charging"}</span><span class="tnum" style="color:#60A5FA;">15s</span></div>
        <div class="sch-row"><span>{"低电量 ≤20%" if zh else "Low ≤20%"}</span><span class="tnum" style="color:#FBBF24;">60s</span></div>
        <div class="sch-row"><span>{"高电量 ≥50%" if zh else "Healthy ≥50%"}</span><span class="tnum" style="color:#6EE7B7;">5 min</span></div>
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
