const I18N = {
  zh: {
    brandNav: "Volti · 伏微",
    navThemes: "多主题展示",
    navFeatures: "细节设计",
    navProtocols: "外设支持",
    navDownload: "下载安装",
    btnThemeDark: "浅色网页",
    btnThemeLight: "深色网页",
    btnRelease: "获取 v0.2.1",
    eyebrow: "v0.2.1 · Pure Rust + Direct2D · GPL-3.0",
    heroTitle: '静默驻留任务栏的<br><span class="accent">无线外设电量中心</span>',
    heroSub: "伏微（Volti）专为 Windows 11 原生打造。无 Chromium、无 WebView2、无常驻后端服务——开机冷启仅 85 ms，静默常驻仅 0.05–0.14 MB 私有工作集、0.0000% CPU，随时一眼掌握所有无线外设剩余电量。",
    ctaDownload: "立即下载 Windows 版",
    mCpu: "空闲 CPU 占用",
    mRam: "常驻私有工作集",
    mSize: "独立单文件体积",
    mBoot: "热启动就绪时间",
    sDarkAcrylic: "深色 Acrylic",
    sLightAcrylic: "浅色 Acrylic",
    sLightMica: "浅色 Mica",
    sSolid: "纯色",
    tBrand: "V• 默认",
    tRing: "环形",
    tFill: "剪影",
    tNum: "数字",
    modeMin: "简约",
    modePro: "专业",
    simHint: "点击上方设备卡片可进入详情 · 体验真实交互",
    themesTitle: "多种界面主题 · 透明矢量托盘 · 五套任务栏组件",
    themesSub: "无论偏好深色沉稳或浅色通透，Volti 都能原生融于你的 Windows 11 桌面与壁纸风格。",
    bentoTitle: "轻巧之外，把高频交互做到顺手",
    bentoSub: "无弹窗原位中文输入法重命名、三级毛玻璃右键菜单、游戏全屏智能免打扰与硬件抓包扩展。",
    protoTitle: "免驱动直连的无线外设生态",
    protoSub: "内建多套原生硬件协议解码与系统标准接口，也支持零重新编译自定义扩充。",
    p1t: "2.4GHz 无线接收器 & 星闪 NearLink",
    p1d: "覆盖主流游戏鼠键与接收器私有 HID 协议，原生支持 Logitech HID++、Razer、ROG Omni、RongYuan F7 等协议解析。",
    p2t: "蓝牙 BLE / Classic & AirPods 广播",
    p2d: "通过 PnP / GATT 实时追踪蓝牙键鼠与耳机电量，仅当 Apple 音频设备在线时按需开启低功耗邻近广播。",
    p3t: "无线手柄 & --probe 自定义扩展",
    p3d: "支持 Xbox One GIP、Xbox 360 XInput 及多款第三方无线手柄；小众外设可通过 --probe 导出报告写入 devices.ini 即刻生效。",
    dlTitle: "下载 Volti · 伏微 v0.2.1",
    dlSub: "无任何捆绑与后台广告进程，静态链接 libvcruntime（不依赖额外 VC++ 运行库）。",
    dl1t: "标准安装程序（推荐）",
    dl1d: "Inno Setup Per-User 安装包，自动配置快捷方式与可选开机自启，无需管理员 UAC 权限。",
    dl2t: "便携版单文件 EXE",
    dl2d: "零依赖单个可执行文件，解压即运行，搭配内置 WinHTTP 更新器与 SHA-256 校验。",
    dl3t: "SHA-256 校验与开源源码",
    dl3d: "所有构件由 GitHub Actions 自动编译附带校验文件，可在设置页直接点击检查并升级。",
    dlBtn: "前往 Release 下载",
    dlBtn2: "获取单文件 / ZIP",
    dlBtn3: "查看源码与校验",
    footerText: 'Volti（伏微）· GPL-3.0-or-later 开源软件 · <a href="https://github.com/EvanRar/Volti" target="_blank" rel="noopener">EvanRar/Volti</a>'
  },
  en: {
    brandNav: "Volti",
    navThemes: "Themes",
    navFeatures: "Details",
    navProtocols: "Protocols",
    navDownload: "Download",
    btnThemeDark: "Light Page",
    btnThemeLight: "Dark Page",
    btnRelease: "Get v0.2.1",
    eyebrow: "v0.2.1 · Pure Rust + Direct2D · GPL-3.0",
    heroTitle: 'Wireless Peripheral Battery,<br><span class="accent">Native to Windows 11.</span>',
    heroSub: "Volti is crafted in pure Rust + Direct2D with zero Chromium, WebView2, or background service bloat. Launches in 30–85 ms, idles at 0.05–0.14 MB Private WS with 0.0000% CPU, and keeps every wireless device visible at a glance.",
    ctaDownload: "Download for Windows",
    mCpu: "Idle CPU Usage",
    mRam: "Idle Private WS",
    mSize: "Standalone EXE",
    mBoot: "Warm Launch",
    sDarkAcrylic: "Dark Acrylic",
    sLightAcrylic: "Light Acrylic",
    sLightMica: "Light Mica",
    sSolid: "Solid",
    tBrand: "V• Brand",
    tRing: "Ring",
    tFill: "Fill",
    tNum: "Numeric",
    modeMin: "Min",
    modePro: "Pro",
    simHint: "Click any device row above to inspect Detail view",
    themesTitle: "Multi-Theme Surfaces, Vector Tray & 5 Taskbar Bars",
    themesSub: "Whether dark glass, light mica, or crisp solid surface, Volti blends right into your Windows 11 desktop.",
    bentoTitle: "Tiny Footprint, Refined Daily Workflow",
    bentoSub: "Borderless inline IME rename, 3-level Acrylic menu, Smart Fullscreen DND, and --probe diagnostics.",
    protoTitle: "Driver-Free Wireless Hardware Coverage",
    protoSub: "Direct HID & OS telemetry without heavy vendor suites, extensible via plain INI rules.",
    p1t: "2.4GHz Wireless Dongles & NearLink",
    p1d: "Built-in protocol decoding for Logitech HID++, Razer, ROG Omni, RongYuan F7, and multi-vendor wireless mice/keyboards.",
    p2t: "Bluetooth BLE / Classic & AirPods Proximity",
    p2d: "Live PnP and GATT battery telemetry with on-demand BLE advertisement watching only when Apple audio devices are active.",
    p3t: "Gamepads & --probe + devices.ini Rules",
    p3d: "Supports Xbox One GIP, Xbox 360 XInput, and third-party controllers — plus zero-recompile INI rules generated from --probe.",
    dlTitle: "Download Volti v0.2.1",
    dlSub: "Zero telemetry or bundled bloat; static libvcruntime with zero VC++ redistributable needed.",
    dl1t: "Windows Installer (Recommended)",
    dl1d: "Per-user Inno Setup installer with optional silent autostart and no UAC administrator prompt.",
    dl2t: "Portable Standalone EXE",
    dl2d: "Single 669 KB executable with built-in WinHTTP self-updater and strict SHA-256 verification.",
    dl3t: "SHA-256 Sums & Source Code",
    dl3d: "Reproducible CI builds with SHA256SUMS.txt so every update or manual download is verifiable.",
    dlBtn: "Download from Releases",
    dlBtn2: "Get EXE / Portable ZIP",
    dlBtn3: "View Source & Checksums",
    footerText: 'Volti · Open Source under GPL-3.0-or-later · <a href="https://github.com/EvanRar/Volti" target="_blank" rel="noopener">EvanRar/Volti</a>'
  }
};

const DEVICES = [
  { id: "mouse", name: "ROG Gladius III AimPoint", pct: 95, charging: false, connZh: "2.4GHz · 剩余约 34 小时 · RongYuan F7", connEn: "2.4GHz · ~34h left · RongYuan F7", color: "#A78BFA" },
  { id: "kb", name: "Keychron Q1 Pro 2.4G", pct: 78, charging: false, connZh: "2.4GHz · 剩余约 5 天 · Logitech HID++", connEn: "2.4GHz · ~5d left · Logitech HID++", color: "#A78BFA" },
  { id: "headset", name: "HyperX Cloud III Wireless", pct: 42, charging: true, connZh: "蓝牙 · 正在充电 ⚡ · Bluetooth GATT", connEn: "Bluetooth · Charging ⚡ · Bluetooth GATT", color: "#60A5FA" },
  { id: "pad", name: "GameSir-G7 Pro", pct: 86, charging: false, connZh: "Xbox One · 正在估算 · GameSir GIP", connEn: "Xbox One · Estimating · GameSir GIP", color: "#A78BFA" }
];

let lang = "zh";
let siteTheme = "dark";
let simSurface = "dark-acrylic";
let simMode = "pro";
let simTray = "brand";
let detailId = null;

function applyI18n() {
  const dict = I18N[lang];
  document.documentElement.lang = lang === "zh" ? "zh-CN" : "en";
  document.querySelectorAll("[data-i18n]").forEach((el) => {
    const k = el.getAttribute("data-i18n");
    if (dict[k]) el.textContent = dict[k];
  });
  document.querySelectorAll("[data-i18n-html]").forEach((el) => {
    const k = el.getAttribute("data-i18n-html");
    if (dict[k]) el.innerHTML = dict[k];
  });
  document.getElementById("btnLang").textContent = lang === "zh" ? "EN" : "中文";
  document.getElementById("btnSiteTheme").textContent =
    siteTheme === "dark" ? dict.btnThemeDark : dict.btnThemeLight;

  const suffix = lang === "zh" ? "zh" : "en";
  document.getElementById("imgThemes").src = `assets/showcase-themes-${suffix}.png`;
  document.getElementById("imgBento").src = `assets/showcase-bento-${suffix}.png`;
  renderFlyout();
  renderTrayPreview();
}

function renderTrayPreview() {
  const host = document.getElementById("simTrayPreview");
  const isLight = simSurface.startsWith("light");
  const fg = isLight ? "#131924" : "#F8FAFC";
  const dot = isLight ? "#4E73A6" : "#94B4D6";
  const green = isLight ? "#059669" : "#6EE7B7";
  if (simTray === "brand") {
    host.innerHTML = `<svg width="16" height="16" viewBox="0 0 64 64" fill="none"><path d="M16 17L30.5 48.5C31.3 50.2 33.7 50.2 34.5 48.5L43 29.8" stroke="${fg}" stroke-width="5.2" stroke-linecap="round"/><circle cx="48.5" cy="17.5" r="5.2" fill="${dot}"/></svg>`;
  } else if (simTray === "ring") {
    host.innerHTML = `<svg width="16" height="16" viewBox="0 0 28 28"><circle cx="14" cy="14" r="10" stroke="rgba(128,142,165,0.3)" stroke-width="3" fill="none"/><circle cx="14" cy="14" r="10" stroke="${green}" stroke-width="3" stroke-dasharray="54 63" stroke-linecap="round" fill="none" transform="rotate(-90 14 14)"/></svg>`;
  } else if (simTray === "fill") {
    host.innerHTML = `<svg width="16" height="16" viewBox="0 0 24 24"><rect x="7" y="4" width="10" height="16" rx="5" stroke="${fg}" stroke-width="1.8" fill="none"/><rect x="8.5" y="10" width="7" height="8.5" rx="3.5" fill="${green}"/></svg>`;
  } else {
    host.innerHTML = `<span class="tnum" style="font-weight:800;color:${green};">95</span>`;
  }
}

function renderFlyout() {
  const flyout = document.getElementById("winFlyout");
  const body = document.getElementById("wfBody");
  const modeSeg = document.getElementById("modeSeg");
  const titleText = document.getElementById("wfTitleText");
  flyout.setAttribute("data-surface", simSurface);
  document.getElementById("simWrap").setAttribute("data-sim-surface", simSurface);

  if (detailId) {
    const dev = DEVICES.find((d) => d.id === detailId) || DEVICES[0];
    titleText.textContent = lang === "zh" ? "← 设备详情" : "← Device Detail";
    titleText.style.cursor = "pointer";
    modeSeg.style.display = "none";
    body.innerHTML = `
      <div class="wf-row" style="cursor:default;">
        <div class="wf-row-top">
          <div class="wf-row-name">${dev.name}</div>
          <div class="tnum" style="font-weight:700;color:${dev.color};">${dev.pct}%${dev.charging ? " ⚡" : ""}</div>
        </div>
        <div class="wf-row-sub">${lang === "zh" ? dev.connZh : dev.connEn}</div>
      </div>
      <div class="wf-row" style="cursor:default;">
        <div class="wf-row-top">
          <span style="font-size:12.5px;opacity:0.85;">${lang === "zh" ? "刷新策略" : "Polling Policy"}</span>
          <span style="font-size:12px;font-weight:600;color:${dev.color};">${lang === "zh" ? "自适应 · 30秒 · 2分 · 5分" : "Adaptive · 30s · 2m · 5m"}</span>
        </div>
      </div>
      <div class="wf-row" id="btnBackOverview" style="text-align:center;font-weight:600;font-size:12.5px;">
        ${lang === "zh" ? "返回设备列表" : "Back to Overview"}
      </div>`;
    document.getElementById("btnBackOverview").onclick = () => {
      detailId = null;
      renderFlyout();
    };
    return;
  }

  titleText.textContent = "Volti";
  titleText.style.cursor = "default";
  modeSeg.style.display = "inline-flex";

  body.innerHTML = DEVICES.map((d) => {
    const fillBg = d.charging
      ? "linear-gradient(90deg, #2563EB, #60A5FA)"
      : simSurface.startsWith("light")
        ? "linear-gradient(90deg, #4E73A6, #7CA1D4)"
        : "linear-gradient(90deg, #8B5CF6, #C084FC)";
    if (simMode === "compact") {
      return `
        <div class="wf-row" data-dev="${d.id}">
          <div class="wf-compact-row">
            <div class="wf-row-name">${d.name}</div>
            <div style="display:flex;align-items:center;gap:10px;">
              <div class="wf-track wf-compact-bar"><div class="wf-fill" style="width:${d.pct}%;background:${fillBg};"></div></div>
              <div class="tnum" style="font-weight:700;font-size:13px;min-width:44px;text-align:right;">${d.pct}%${d.charging ? "⚡" : ""}</div>
            </div>
          </div>
        </div>`;
    }
    return `
      <div class="wf-row" data-dev="${d.id}">
        <div class="wf-row-top">
          <div class="wf-row-name">${d.name}</div>
          <div class="tnum" style="font-weight:700;font-size:13.5px;">${d.pct}%${d.charging ? " ⚡" : ""}</div>
        </div>
        <div class="wf-row-sub">${lang === "zh" ? d.connZh : d.connEn}</div>
        <div class="wf-track"><div class="wf-fill" style="width:${d.pct}%;background:${fillBg};"></div></div>
      </div>`;
  }).join("");

  body.querySelectorAll("[data-dev]").forEach((el) => {
    el.addEventListener("click", () => {
      detailId = el.getAttribute("data-dev");
      renderFlyout();
    });
  });
}

document.getElementById("wfHeaderLeft").addEventListener("click", () => {
  if (detailId) {
    detailId = null;
    renderFlyout();
  }
});

document.getElementById("modeSeg").querySelectorAll("button").forEach((btn) => {
  btn.addEventListener("click", () => {
    simMode = btn.getAttribute("data-mode");
    document.getElementById("modeSeg").querySelectorAll("button").forEach((b) => {
      b.classList.toggle("active", b === btn);
    });
    renderFlyout();
  });
});

document.getElementById("surfacePicker").querySelectorAll("button").forEach((btn) => {
  btn.addEventListener("click", () => {
    simSurface = btn.getAttribute("data-surface");
    document.getElementById("surfacePicker").querySelectorAll("button").forEach((b) => {
      b.classList.toggle("active", b === btn);
    });
    renderFlyout();
    renderTrayPreview();
  });
});

document.getElementById("trayPicker").querySelectorAll("button").forEach((btn) => {
  btn.addEventListener("click", () => {
    simTray = btn.getAttribute("data-tray");
    document.getElementById("trayPicker").querySelectorAll("button").forEach((b) => {
      b.classList.toggle("active", b === btn);
    });
    renderTrayPreview();
  });
});

document.getElementById("btnLang").addEventListener("click", () => {
  lang = lang === "zh" ? "en" : "zh";
  applyI18n();
});

document.getElementById("btnSiteTheme").addEventListener("click", () => {
  siteTheme = siteTheme === "dark" ? "light" : "dark";
  document.documentElement.setAttribute("data-site-theme", siteTheme);
  applyI18n();
});

applyI18n();
