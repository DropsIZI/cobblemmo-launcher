(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);

  // Detect Tauri 2 runtime vs standalone browser preview
  const isTauri = Boolean(
    window.__TAURI__ &&
      window.__TAURI__.core &&
      typeof window.__TAURI__.core.invoke === "function"
  );

  const invoke = (cmd, args = {}) => {
    if (isTauri) {
      return window.__TAURI__.core.invoke(cmd, args);
    }
    return mockInvoke(cmd, args);
  };

  const listen = (event, handler) => {
    if (isTauri && window.__TAURI__.event && window.__TAURI__.event.listen) {
      return window.__TAURI__.event.listen(event, (e) => handler(e.payload));
    }
    return Promise.resolve(() => {});
  };

  const appWindow = isTauri && window.__TAURI__.window ? window.__TAURI__.window.getCurrentWindow() : null;

  const BACKGROUNDS = [
    "assets/bg/bg-gyarados.webp",
    "assets/bg/bg-bosque.webp",
  ];

  const state = {
    appVersion: "2.0.0",
    modes: [],
    currentMode: "legacy",
    ramGb: 6,
    ramAuto: true,
    recommendedRamGb: 6,
    maxRamGb: 16,
    systemRamGb: 16,
    javaPath: "",
    jvmExtraArgs: "",
    closeOnLaunch: false,
    serverHost: "",
    serverPort: 25565,
    msEnabled: false,
    loggedIn: false,
    premium: false,
    username: "",
    playing: false,
    updating: false,
    needsUpdate: false,
    pendingCount: 0,
    news: [],
    newsIndex: 0,
    newsOpen: true,
    totalFiles: 98,
    skin: {
      head: "assets/brand/steve-head.png",
      body: "assets/brand/steve-body.png",
      raw_skin: "assets/brand/steve.png",
      cape: null,
      model: "default",
      source: "default",
      cape_source: "none",
    },
    activeTab: "home",
    viewer3d: {
      instance: null,
      observer: null,
      autoRotate: true,
      anim: "idle",
      showCape: true,
      backEquipment: "cape",
    },
  };

  // Fallback preview mocks (ONLY used when previewing src/index.html outside Tauri)
  async function mockInvoke(cmd, args) {
    if (cmd === "get_bootstrap") {
      return {
        app_version: "2.0.0",
        modes: [
          { key: "legacy", label: "CobbleMMO Network", subtitle: "Fabric 1.21.1 · Cliente oficial", recommended_ram_gb: 6, manifest_path: "manifests/legacy.json", enabled: true },
        ],
        current_mode: "legacy",
        ram_gb: 6,
        max_ram_gb: 14,
        system_ram_gb: 16,
        java_path: "",
        install_dir: "C:\\Users\\Jugador\\AppData\\Roaming\\CobbleMMO\\instances\\legacy",
        log_path: "C:\\Users\\Jugador\\AppData\\Roaming\\CobbleMMO\\logs\\launcher.log",
        jvm_extra_args: "",
        close_on_launch: false,
        server_host: "",
        server_port: 25565,
        ms_enabled: false,
        logged_in: true,
        premium: true,
        username: "Entrenador",
        news: [
          {
            tag: "LANZAMIENTO",
            date: "Dic 2026",
            title: "Nuevo launcher oficial en Rust",
            text: "Más rápido, más ligero y con actualización automática de cobblemmo-client y cobblemmo-ruleta-client.",
            body: [
              "Construido con Rust + Tauri 2 para arrancar al instante y descargar los mods en paralelo directo desde Modrinth CDN.",
              "Cada vez que se compila un nuevo jar cliente en GitHub Actions, el launcher lo detecta y reemplaza automáticamente el anterior."
            ],
          },
          {
            tag: "EVENTO",
            date: "LEGACY",
            title: "La Ruleta de eventos está lista",
            text: "139 efectos activos, animaciones propias y recompensas conectadas al servidor.",
            body: [
              "Tu launcher descarga exclusivamente cobblemmo-ruleta-client.jar (nunca el jar del servidor) y lo mantiene al día."
            ],
          },
        ],
      };
    }
    if (cmd === "check_updates") {
      return {
        ok: true,
        offline_fallback: false,
        message: "Todo al día · 98 archivos verificados",
        modpack_version: "1.1.1",
        minecraft_version: "1.21.1",
        fabric_loader: "0.19.3",
        server_host: "",
        server_port: 25565,
        total_files: 98,
        pending_count: 0,
        pending_bytes: 0,
        client_mods: [
          { id: "cobblemmo-client", filename: "cobblemmo-client-1.0.0.jar", version: "7eec05e", updated_at: "2026-12-19", size: 66637154, installed: true, up_to_date: true },
          { id: "cobblemmo-ruleta-client", filename: "cobblemmo-ruleta-client-1.0.0.jar", version: "d5b737b", updated_at: "2026-12-18", size: 10733390, installed: true, up_to_date: true },
        ],
      };
    }
    if (cmd === "login_offline") {
      return { loggedIn: true, premium: false, username: args.username || "Jugador" };
    }
    if (cmd === "get_skin") {
      return {
        head: "assets/brand/steve-head.png",
        body: "assets/brand/steve-body.png",
        raw_skin: "assets/brand/steve.png",
        cape: null,
        model: "default",
        source: "default",
        cape_source: "none",
      };
    }
    return null;
  }

  function esc(str) {
    return String(str == null ? "" : str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function fmtBytes(bytes) {
    if (!bytes || bytes <= 0) return "0 B";
    const units = ["B", "KB", "MB", "GB"];
    let val = bytes;
    let i = 0;
    while (val >= 1024 && i < units.length - 1) {
      val /= 1024;
      i++;
    }
    return `${val.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
  }

  let toastTimer = null;
  function showToast(msg) {
    const el = $("toast");
    el.textContent = msg;
    el.classList.add("show");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => el.classList.remove("show"), 2600);
  }

  // ===== BACKGROUNDS =====
  function startBackgrounds() {
    const a = $("bgA");
    const b = $("bgB");
    let idx = 0;
    let showA = true;
    a.style.backgroundImage = `url('${BACKGROUNDS[0]}')`;
    a.classList.add("active");

    setInterval(() => {
      const nextIdx = (idx + 1) % BACKGROUNDS.length;
      const incoming = showA ? b : a;
      const outgoing = showA ? a : b;
      const img = new Image();
      img.onload = () => {
        incoming.style.backgroundImage = `url('${BACKGROUNDS[nextIdx]}')`;
        incoming.classList.add("active");
        outgoing.classList.remove("active");
        showA = !showA;
        idx = nextIdx;
      };
      img.src = BACKGROUNDS[nextIdx];
    }, 9500);
  }

  // ===== UI RENDERERS =====
  function renderPrimaryCta() {
    const btn = $("playBtn");
    const label = $("playLabel");
    const icon = $("playIcon");
    if (!btn || !label || !icon) return;

    btn.classList.remove("cancel", "update");
    if (state.playing || state.updating) {
      btn.classList.add("cancel");
      label.textContent = "CANCELAR";
      icon.outerHTML = `<span id="playIcon" class="play-spinner"></span>`;
    } else if (state.needsUpdate) {
      btn.classList.add("update");
      label.textContent = "ACTUALIZAR";
      icon.outerHTML = `<svg id="playIcon" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>`;
    } else {
      label.textContent = "JUGAR";
      icon.outerHTML = `<svg id="playIcon" width="20" height="20" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>`;
    }
  }

  function renderAuth() {
    $("userChip").classList.toggle("hidden", !state.loggedIn);
    $("noSession").classList.toggle("hidden", state.loggedIn);
    $("playBtn").classList.toggle("hidden", !state.loggedIn);
    $("loginCta").classList.toggle("hidden", state.loggedIn);
    $("loginOverlay").classList.toggle("hidden", state.loggedIn);

    $("topUsername").textContent = state.username || "";
    const conn = $("topConn");
    conn.textContent = state.premium ? "Premium" : "Offline";
    conn.classList.toggle("offline", !state.premium);

    $("skinUsername").textContent = state.username || "Jugador";
    $("skinTabName").textContent = state.username || "Jugador";
    const badge = $("skinBadge");
    badge.textContent = state.premium ? "PREMIUM" : "OFFLINE";
    badge.classList.toggle("premium", state.premium);
    const tabBadge = $("skinTabBadge");
    tabBadge.textContent = state.premium ? "PREMIUM" : "OFFLINE";
    tabBadge.classList.toggle("premium", state.premium);

    $("editSkinBtn").classList.toggle("hidden", !state.premium);
    $("lockedSkinBtn").classList.toggle("hidden", state.premium);

    const msBtn = $("msLoginBtn");
    const msStatus = $("msStatus");
    if (!state.msEnabled && !isTauri) {
      msStatus.textContent = "Configura AZURE_CLIENT_ID para habilitar Microsoft.";
      msStatus.classList.remove("err");
    } else if (!state.msEnabled) {
      msBtn.disabled = true;
      msStatus.textContent = "Login Microsoft aún no configurado. Usa Offline.";
      msStatus.classList.remove("err");
    } else {
      msBtn.disabled = false;
    }
  }

  function renderSkin() {
    const headSrc = state.skin.head || "assets/brand/steve-head.png";
    const bodySrc = state.skin.body || "assets/brand/steve-body.png";
    $("headAvatar").src = headSrc;
    $("bodyAvatar").src = bodySrc;
    $("bodyAvatarLg").src = bodySrc;
    $("skinTabHead").src = headSrc;
    $("skinFallbackImg").src = bodySrc;

    const srcLabel =
      state.skin.source === "premium"
        ? "Skin de Mojang"
        : state.skin.source === "custom"
        ? "Skin personalizada"
        : "Skin por defecto";
    $("skinSource").textContent = srcLabel;
    $("skinTabSource").textContent = srcLabel;

    // Model buttons
    const model = state.skin.model === "slim" ? "slim" : "default";
    $("modelDefaultBtn").classList.toggle("active", model === "default");
    $("modelSlimBtn").classList.toggle("active", model === "slim");

    // Cape status & controls
    const hasCape = Boolean(state.skin.cape);
    const capeText =
      state.skin.cape_source === "mojang"
        ? "Capa oficial Mojang"
        : state.skin.cape_source === "custom"
        ? "Capa personalizada"
        : "Sin capa";
    $("capeStatusText").textContent = capeText;
    const capeTag = $("skinCapeTag");
    capeTag.textContent = hasCape
      ? state.skin.cape_source === "mojang"
        ? "CAPA MOJANG"
        : "CAPA PROPIA"
      : "SIN CAPA";
    capeTag.classList.toggle("premium", hasCape);

    $("backCapeBtn").disabled = !hasCape;
    $("backElytraBtn").disabled = !hasCape;
    $("showCapeToggle").disabled = !hasCape;
    $("resetCapeBtn").disabled = state.skin.cape_source !== "custom";

    syncViewer3D();
  }

  function switchTab(tab) {
    state.activeTab = tab === "skins" ? "skins" : "home";
    $("viewHome").classList.toggle("hidden", state.activeTab !== "home");
    $("viewSkins").classList.toggle("hidden", state.activeTab !== "skins");
    $("tabHomeBtn").classList.toggle("active", state.activeTab === "home");
    $("tabSkinsBtn").classList.toggle("active", state.activeTab === "skins");

    if (state.activeTab === "skins") {
      requestAnimationFrame(() => {
        ensureViewer3D();
        resizeViewer3D();
        syncViewer3D();
      });
    }
  }

  function applyViewerAnimation() {
    const v = state.viewer3d.instance;
    if (!v || !window.skinview3d) return;
    if (state.viewer3d.anim === "walk") {
      v.animation = new window.skinview3d.WalkingAnimation();
      v.animation.speed = 0.7;
    } else if (state.viewer3d.anim === "run") {
      v.animation = new window.skinview3d.RunningAnimation();
      v.animation.speed = 0.75;
    } else {
      v.animation = new window.skinview3d.IdleAnimation();
    }
  }

  function resizeViewer3D() {
    const v = state.viewer3d.instance;
    const wrap = $("skinCanvasWrap");
    if (!v || !wrap) return;
    const rect = wrap.getBoundingClientRect();
    if (rect.width > 10 && rect.height > 10) {
      v.setSize(Math.floor(rect.width), Math.floor(rect.height));
    }
  }

  function ensureViewer3D() {
    if (state.viewer3d.instance) return state.viewer3d.instance;
    if (!window.skinview3d) {
      $("skin3dFallback").classList.remove("hidden");
      return null;
    }
    const wrap = $("skinCanvasWrap");
    const canvas = $("skinCanvas");
    if (!wrap || !canvas) return null;
    try {
      const rect = wrap.getBoundingClientRect();
      const w = Math.max(320, Math.floor(rect.width || 560));
      const h = Math.max(300, Math.floor(rect.height || 380));
      const viewer = new window.skinview3d.SkinViewer({
        canvas,
        width: w,
        height: h,
        skin: state.skin.raw_skin || "assets/brand/steve.png",
        enableControls: true,
        zoom: 0.85,
      });
      viewer.autoRotate = state.viewer3d.autoRotate;
      viewer.autoRotateSpeed = 0.55;
      viewer.controls.enablePan = false;
      viewer.controls.minDistance = 18;
      viewer.controls.maxDistance = 80;
      viewer.cameraLight.intensity = 1.5;
      viewer.globalLight.intensity = 2.6;
      state.viewer3d.instance = viewer;
      applyViewerAnimation();

      if (typeof ResizeObserver !== "undefined") {
        const obs = new ResizeObserver(() => resizeViewer3D());
        obs.observe(wrap);
        state.viewer3d.observer = obs;
      }
      $("skin3dFallback").classList.add("hidden");
      return viewer;
    } catch (_) {
      $("skin3dFallback").classList.remove("hidden");
      return null;
    }
  }

  function syncViewer3D() {
    const v = state.viewer3d.instance;
    if (!v) return;
    const raw = state.skin.raw_skin || "assets/brand/steve.png";
    const model = state.skin.model === "slim" ? "slim" : "default";
    Promise.resolve(v.loadSkin(raw, { model })).catch(() => {});

    if (state.skin.cape && state.viewer3d.showCape) {
      Promise.resolve(
        v.loadCape(state.skin.cape, {
          backEquipment: state.viewer3d.backEquipment === "elytra" ? "elytra" : "cape",
        })
      ).catch(() => {});
    } else {
      Promise.resolve(v.loadCape(null)).catch(() => {});
    }
    v.autoRotate = state.viewer3d.autoRotate;
  }

  function renderModes() {
    const label = $("modeLabel");
    const sub = $("modeSub");
    if (label) label.textContent = "CobbleMMO Network";
    if (sub) sub.textContent = `Fabric 1.21.1 · Cliente oficial`;
  }

  function renderNews() {
    const track = $("newsTrack");
    const dots = $("newsDots");
    if (!state.news.length) {
      track.innerHTML = `<div style="flex:0 0 100%;padding:24px;text-align:center;color:var(--ink-muted)">No hay noticias por ahora.</div>`;
      dots.innerHTML = "";
      return;
    }
    track.innerHTML = state.news
      .map((item, idx) => {
        const hasImg = Boolean(item.image);
        const thumbAttr = hasImg
          ? `style="background-image:url('${esc(item.image)}')"`
          : "";
        return `
        <article class="news-card" data-news="${idx}">
          <div class="news-thumb ${hasImg ? "" : "news-thumb-empty"}" ${thumbAttr}>
            ${hasImg ? "" : `<span class="news-thumb-mark">${esc(item.tag || "COBBLEMMO")}</span>`}
          </div>
          <div class="news-copy">
            <div class="news-meta">
              <span class="tag">${esc(item.tag || "NOTICIA")}</span>
              <span class="news-date">${esc(item.date || "")}</span>
            </div>
            <h3>${esc(item.title || "")}</h3>
            <p>${esc(item.text || item.description || "")}</p>
          </div>
        </article>`;
      })
      .join("");

    track.style.transform = `translateX(-${state.newsIndex * 100}%)`;
    track.querySelectorAll("[data-news]").forEach((el) => {
      el.addEventListener("click", () => {
        openLightbox(Number(el.getAttribute("data-news")));
      });
    });

    dots.innerHTML = state.news
      .map(
        (_, i) =>
          `<button class="dot-btn ${i === state.newsIndex ? "active" : ""}" type="button" data-dot="${i}" aria-label="Noticia ${i + 1}"></button>`
      )
      .join("");
    dots.querySelectorAll("[data-dot]").forEach((el) => {
      el.addEventListener("click", () => {
        state.newsIndex = Number(el.getAttribute("data-dot"));
        renderNews();
      });
    });
  }

  function openLightbox(idx) {
    state.newsIndex = idx;
    renderNews();
    $("newsModal").classList.remove("hidden");
    refreshLightbox();
  }

  function refreshLightbox() {
    if ($("newsModal").classList.contains("hidden")) return;
    const item = state.news[state.newsIndex] || {};
    $("lbTag").textContent = item.tag || "NOTICIA";
    $("lbDate").textContent = item.date || "";
    $("lbTitle").textContent = item.title || "";
    if (item.image) {
      $("lbHero").style.backgroundImage = `url('${item.image}')`;
      $("lbHero").classList.remove("lb-hero-compact");
    } else {
      $("lbHero").style.backgroundImage = "";
      $("lbHero").classList.add("lb-hero-compact");
    }
    const paragraphs =
      Array.isArray(item.body) && item.body.length
        ? item.body
        : [item.text || item.description || ""];
    $("lbBody").innerHTML = paragraphs
      .map((p) => `<p>${esc(p)}</p>`)
      .join("");
  }

  function setProgress(pct, label, detail = "", speedBps = 0) {
    const clamped = Math.max(0, Math.min(100, pct || 0));
    $("progressBar").style.width = `${clamped}%`;
    $("progressPct").textContent = `${Math.round(clamped)}%`;
    if (label != null) $("progressLabel").textContent = label;
    $("progressDetail").textContent = detail || "";
    $("progressSpeed").textContent =
      speedBps && speedBps > 0 ? `${fmtBytes(speedBps)}/s` : "";
  }

  function setPlaying(playing) {
    state.playing = playing;
    renderPrimaryCta();
  }

  async function refreshSkin() {
    try {
      const s = await invoke("get_skin");
      if (s && s.head) {
        state.skin = s;
        renderSkin();
      }
    } catch (_) {}
  }

  async function refreshUpdates(forceVerify = false) {
    const btn = $("checkUpdatesBtn");
    const tag = $("syncTag");
    if (btn) btn.classList.add("spinning");
    tag.textContent = "Buscando actualizaciones…";
    tag.className = "dock-info-status muted";
    try {
      const res = await invoke("check_updates", { forceVerify });
      if (!res) return;
      if (res.total_files) {
        state.totalFiles = res.total_files;
        renderModes();
      }
      if (!res.ok) {
        state.needsUpdate = false;
        state.pendingCount = 0;
        tag.textContent = "Sin conexión";
        tag.className = "dock-info-status muted";
        setProgress(0, res.message || "No se pudo comprobar actualizaciones");
      } else if (res.pending_count === 0) {
        state.needsUpdate = false;
        state.pendingCount = 0;
        tag.textContent = "Al día";
        tag.className = "dock-info-status";
        setProgress(100, "Todo listo para jugar");
      } else {
        state.needsUpdate = true;
        state.pendingCount = res.pending_count;
        tag.textContent = `Actualización · ${fmtBytes(res.pending_bytes)}`;
        tag.className = "dock-info-status warn";
        setProgress(0, `Actualización disponible (${res.pending_count} archivo(s))`);
      }
      renderPrimaryCta();
    } catch (e) {
      state.needsUpdate = false;
      tag.textContent = "Sin conexión";
      tag.className = "dock-info-status muted";
      renderPrimaryCta();
    } finally {
      if (btn) btn.classList.remove("spinning");
    }
  }

  // ===== EVENT WIRING =====
  function bindEvents() {
    $("minBtn").addEventListener("click", () => appWindow && appWindow.minimize());
    $("closeBtn").addEventListener("click", () => appWindow && appWindow.close());

    $("newsToggleBtn").addEventListener("click", () => {
      state.newsOpen = !state.newsOpen;
      $("newsBody").classList.toggle("hidden", !state.newsOpen);
      $("newsToggleBtn").classList.toggle("collapsed", !state.newsOpen);
    });
    $("newsPrev").addEventListener("click", () => {
      if (!state.news.length) return;
      state.newsIndex = (state.newsIndex - 1 + state.news.length) % state.news.length;
      renderNews();
      refreshLightbox();
    });
    $("newsNext").addEventListener("click", () => {
      if (!state.news.length) return;
      state.newsIndex = (state.newsIndex + 1) % state.news.length;
      renderNews();
      refreshLightbox();
    });
    $("lbPrev").addEventListener("click", () => $("newsPrev").click());
    $("lbNext").addEventListener("click", () => $("newsNext").click());

    $("checkUpdatesBtn").addEventListener("click", () => refreshUpdates(false));

    // Close modals & dropdown cleanly
    document.querySelectorAll("[data-close]").forEach((btn) => {
      btn.addEventListener("click", () => {
        $(btn.getAttribute("data-close")).classList.add("hidden");
      });
    });
    document.querySelectorAll(".overlay").forEach((ov) => {
      if (ov.id === "loginOverlay") return;
      ov.addEventListener("click", (e) => {
        if (e.target === ov) ov.classList.add("hidden");
      });
    });

    // Auth
    $("loginCta").addEventListener("click", () => $("loginOverlay").classList.remove("hidden"));
    $("msLoginBtn").addEventListener("click", async () => {
      $("msLoginBtn").disabled = true;
      $("msStatus").classList.remove("err");
      $("msStatus").textContent = "Abriendo navegador para iniciar sesión…";
      try {
        await invoke("login_premium");
      } catch (e) {
        $("msStatus").classList.add("err");
        $("msStatus").textContent = String(e);
        $("msLoginBtn").disabled = false;
      }
    });
    $("offlineBtn").addEventListener("click", async () => {
      const name = ($("offlineInput").value || "").trim();
      if (!name) {
        $("offlineInput").focus();
        return;
      }
      try {
        const res = await invoke("login_offline", { username: name });
        state.loggedIn = true;
        state.premium = false;
        state.username = (res && res.username) || name;
        renderAuth();
        refreshSkin();
      } catch (e) {
        showToast(String(e));
      }
    });
    $("offlineInput").addEventListener("keydown", (e) => {
      if (e.key === "Enter") $("offlineBtn").click();
    });
    $("logoutBtn").addEventListener("click", async () => {
      await invoke("logout");
      state.loggedIn = false;
      state.premium = false;
      state.username = "";
      renderAuth();
    });

    // Primary CTA: Cancel / Update / Play
    $("playBtn").addEventListener("click", async () => {
      if (state.playing || state.updating) {
        await invoke("cancel_play");
        return;
      }
      if (!state.loggedIn) {
        $("loginOverlay").classList.remove("hidden");
        return;
      }
      if (state.needsUpdate) {
        try {
          await invoke("update_modpack");
        } catch (e) {
          showToast(String(e));
        }
        return;
      }
      try {
        await invoke("play");
      } catch (e) {
        showToast(String(e));
      }
    });

    // Tabs navigation
    document.querySelectorAll("[data-tab]").forEach((btn) => {
      btn.addEventListener("click", () => switchTab(btn.getAttribute("data-tab")));
    });

    // Skin card button opens dedicated 3D Skins tab
    $("editSkinBtn").addEventListener("click", () => switchTab("skins"));

    // Legacy modal upload button (kept safe)
    $("uploadSkinBtn").addEventListener("click", async () => {
      try {
        const msg = await invoke("upload_skin");
        $("skinUploadStatus").textContent = msg || "";
        refreshSkin();
      } catch (e) {
        $("skinUploadStatus").textContent = String(e);
      }
    });

    // 3D Skins Studio controls
    document.querySelectorAll("[data-anim]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const anim = btn.getAttribute("data-anim");
        state.viewer3d.anim = anim;
        document.querySelectorAll("[data-anim]").forEach((b) =>
          b.classList.toggle("active", b === btn)
        );
        applyViewerAnimation();
      });
    });

    $("toggleAutoRotateBtn").addEventListener("click", () => {
      state.viewer3d.autoRotate = !state.viewer3d.autoRotate;
      $("toggleAutoRotateBtn").classList.toggle("active", state.viewer3d.autoRotate);
      if (state.viewer3d.instance) {
        state.viewer3d.instance.autoRotate = state.viewer3d.autoRotate;
      }
    });

    $("flipBackBtn").addEventListener("click", () => {
      const v = state.viewer3d.instance;
      if (!v) return;
      state.viewer3d.autoRotate = false;
      $("toggleAutoRotateBtn").classList.remove("active");
      v.autoRotate = false;
      // Position camera behind the player to inspect the cape
      v.camera.position.set(0, 6, -42);
      v.controls.update();
    });

    $("resetCamBtn").addEventListener("click", () => {
      const v = state.viewer3d.instance;
      if (!v) return;
      v.resetCameraPose();
      v.controls.update();
    });

    document.querySelectorAll("[data-model]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.skin.model = btn.getAttribute("data-model");
        renderSkin();
      });
    });

    document.querySelectorAll("[data-back]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.viewer3d.backEquipment = btn.getAttribute("data-back");
        document.querySelectorAll("[data-back]").forEach((b) =>
          b.classList.toggle("active", b === btn)
        );
        syncViewer3D();
      });
    });

    $("showCapeToggle").addEventListener("change", (e) => {
      state.viewer3d.showCape = Boolean(e.target.checked);
      syncViewer3D();
    });

    $("uploadSkinTabBtn").addEventListener("click", async () => {
      try {
        const msg = await invoke("upload_skin");
        $("skinTabMsg").textContent = msg || "";
        await refreshSkin();
      } catch (e) {
        $("skinTabMsg").textContent = String(e);
      }
    });

    $("resetSkinTabBtn").addEventListener("click", async () => {
      try {
        const msg = await invoke("reset_skin");
        $("skinTabMsg").textContent = msg || "";
        await refreshSkin();
      } catch (e) {
        $("skinTabMsg").textContent = String(e);
      }
    });

    $("uploadCapeBtn").addEventListener("click", async () => {
      try {
        const msg = await invoke("upload_cape");
        $("skinTabMsg").textContent = msg || "";
        state.viewer3d.showCape = true;
        $("showCapeToggle").checked = true;
        await refreshSkin();
      } catch (e) {
        $("skinTabMsg").textContent = String(e);
      }
    });

    $("resetCapeBtn").addEventListener("click", async () => {
      try {
        const msg = await invoke("reset_cape");
        $("skinTabMsg").textContent = msg || "";
        await refreshSkin();
      } catch (e) {
        $("skinTabMsg").textContent = String(e);
      }
    });

    // Settings
    $("openSettingsBtn").addEventListener("click", () => {
      $("ramSlider").max = String(state.maxRamGb);
      $("ramSlider").value = String(state.ramGb);
      $("ramSetVal").textContent = String(state.ramGb);
      $("ramSystemHint").textContent =
        `RAM detectada: ${state.systemRamGb} GB · Recomendada: ${state.recommendedRamGb} GB` +
        (state.ramAuto ? " (auto)" : " (manual)");
      $("javaInput").value = state.javaPath || "";
      $("jvmInput").value = state.jvmExtraArgs || "";
      $("closeOnLaunch").checked = Boolean(state.closeOnLaunch);
      $("settingsModal").classList.remove("hidden");
    });
    $("ramSlider").addEventListener("input", () => {
      $("ramSetVal").textContent = $("ramSlider").value;
    });
    $("browseJavaBtn").addEventListener("click", async () => {
      const p = await invoke("browse_java");
      if (p) $("javaInput").value = p;
    });
    $("saveSettingsBtn").addEventListener("click", async () => {
      const ramGb = Number($("ramSlider").value);
      const javaPath = $("javaInput").value.trim();
      const jvmExtraArgs = $("jvmInput").value.trim();
      const closeOnLaunch = $("closeOnLaunch").checked;
      try {
        await invoke("save_settings", {
          ramGb,
          javaPath,
          jvmExtraArgs,
          closeOnLaunch,
        });
        state.ramGb = ramGb;
        state.ramAuto = false;
        state.javaPath = javaPath;
        state.jvmExtraArgs = jvmExtraArgs;
        state.closeOnLaunch = closeOnLaunch;
        $("ramVal").textContent = String(ramGb);
        $("settingsModal").classList.add("hidden");
        showToast("Ajustes guardados");
      } catch (e) {
        showToast(String(e));
      }
    });
    document.querySelectorAll("[data-folder]").forEach((btn) => {
      btn.addEventListener("click", () => {
        invoke("open_folder", { kind: btn.getAttribute("data-folder") });
      });
    });
    $("forceVerifyBtn").addEventListener("click", () => {
      $("settingsModal").classList.add("hidden");
      refreshUpdates(true);
    });
    $("repairConfigsBtn").addEventListener("click", async () => {
      $("settingsModal").classList.add("hidden");
      try {
        await invoke("repair_configs");
        showToast("Configs restaurados");
      } catch (e) {
        showToast(String(e));
      }
    });

    // External links
    document.querySelectorAll("[data-url]").forEach((btn) => {
      btn.addEventListener("click", () => {
        invoke("open_external_url", { kind: btn.getAttribute("data-url") });
      });
    });

    // Keyboard escape closes open modals
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        $("settingsModal").classList.add("hidden");
        $("newsModal").classList.add("hidden");
        $("skinModal").classList.add("hidden");
      }
    });
  }

  // ===== TAURI LIVE EVENTS =====
  async function subscribeBackend() {
    await listen("launcher://progress", (p) => {
      setProgress(p.pct, p.label, p.detail || "", p.speed_bps || 0);
    });
    await listen("launcher://playing", (isPlaying) => {
      setPlaying(Boolean(isPlaying));
    });
    await listen("launcher://updating", (isUpdating) => {
      state.updating = Boolean(isUpdating);
      renderPrimaryCta();
    });
    await listen("launcher://update-complete", (res) => {
      state.updating = false;
      if (res && res.ok) {
        state.needsUpdate = false;
        state.pendingCount = 0;
        if (res.totalFiles) state.totalFiles = res.totalFiles;
        $("syncTag").textContent = "Al día";
        $("syncTag").className = "dock-info-status";
        renderModes();
        showToast("Actualización completada");
      }
      renderPrimaryCta();
    });
    await listen("launcher://login", (data) => {
      state.loggedIn = Boolean(data.loggedIn);
      state.premium = Boolean(data.premium);
      state.username = data.username || "";
      $("msStatus").textContent = "";
      renderAuth();
      refreshSkin();
    });
    await listen("launcher://ms-status", (data) => {
      const el = $("msStatus");
      el.textContent = data.message || "";
      el.classList.toggle("err", !data.ok);
      if (!data.ok) $("msLoginBtn").disabled = false;
    });
    await listen("launcher://news", (list) => {
      if (Array.isArray(list) && list.length) {
        state.news = list;
        state.newsIndex = 0;
        renderNews();
      }
    });
    await listen("launcher://require-login", () => {
      $("loginOverlay").classList.remove("hidden");
    });
  }

  // ===== BOOT =====
  async function boot() {
    startBackgrounds();
    bindEvents();
    await subscribeBackend();

    try {
      const data = await invoke("get_bootstrap");
      if (data) {
        state.appVersion = data.app_version || "2.0.0";
        state.modes = data.modes || [];
        state.currentMode = data.current_mode || "legacy";
        state.ramGb = data.ram_gb || 6;
        state.ramAuto = data.ram_auto !== false;
        state.recommendedRamGb = data.recommended_ram_gb || state.ramGb;
        state.maxRamGb = data.max_ram_gb || 16;
        state.systemRamGb = data.system_ram_gb || 16;
        state.javaPath = data.java_path || "";
        state.jvmExtraArgs = data.jvm_extra_args || "";
        state.closeOnLaunch = Boolean(data.close_on_launch);
        state.serverHost = data.server_host || "";
        state.serverPort = data.server_port || 25565;
        state.msEnabled = Boolean(data.ms_enabled);
        state.loggedIn = Boolean(data.logged_in);
        state.premium = Boolean(data.premium);
        state.username = data.username || "";
        state.news = data.news || [];
      }
    } catch (e) {
      showToast("Error cargando configuración inicial");
    }

    $("footVersion").textContent = `v${state.appVersion} · Rust`;
    $("ramVal").textContent = String(state.ramGb);
    renderPrimaryCta();
    renderModes();
    renderNews();
    renderAuth();

    if (state.loggedIn) refreshSkin();
    if (isTauri) invoke("start_background_tasks");

    // Hide splash smoothly
    const sp = $("splash");
    sp.style.opacity = "0";
    setTimeout(() => sp.classList.add("hidden"), 380);

    // Check updates automatically on launch
    refreshUpdates(false);
  }

  boot();
})();
