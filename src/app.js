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
    "assets/bg/bg2.webp",
    "assets/bg/bg1.webp",
    "assets/bg/bg3.webp",
    "assets/bg/bg4.webp",
  ];

  const state = {
    appVersion: "2.0.0",
    modes: [],
    currentMode: "legacy",
    ramGb: 6,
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
    news: [],
    newsIndex: 0,
    newsOpen: true,
    clientMods: [],
    totalFiles: 98,
    skin: {
      head: "assets/brand/steve-head.png",
      body: "assets/brand/steve-body.png",
      source: "default",
    },
  };

  // Fallback preview mocks (ONLY used when previewing src/index.html outside Tauri)
  async function mockInvoke(cmd, args) {
    if (cmd === "get_bootstrap") {
      return {
        app_version: "2.0.0",
        modes: [
          { key: "legacy", label: "CobbleMMO Legacy", subtitle: "Regiones, PokePad, Ruleta y clasificatorias · 6 GB", recommended_ram_gb: 6, manifest_path: "manifests/legacy.json", enabled: true },
          { key: "glitch", label: "CobbleMMO Glitch", subtitle: "Modo hardcore · Próximamente", recommended_ram_gb: 6, manifest_path: "manifests/glitch.json", enabled: false },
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
      return { head: "assets/brand/steve-head.png", body: "assets/brand/steve-body.png", source: "default" };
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
  function renderServerIp() {
    const pill = $("ipPill");
    const dot = $("ipDot");
    const txt = $("ipText");
    if (state.serverHost) {
      const addr =
        state.serverPort && state.serverPort !== 25565
          ? `${state.serverHost}:${state.serverPort}`
          : state.serverHost;
      txt.textContent = addr;
      dot.classList.add("online");
      pill.disabled = false;
    } else {
      txt.textContent = "IP próximamente";
      dot.classList.remove("online");
      pill.disabled = true;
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
    const badge = $("skinBadge");
    badge.textContent = state.premium ? "PREMIUM" : "OFFLINE";
    badge.classList.toggle("premium", state.premium);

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
    $("headAvatar").src = state.skin.head || "assets/brand/steve-head.png";
    $("bodyAvatar").src = state.skin.body || "assets/brand/steve-body.png";
    $("bodyAvatarLg").src = state.skin.body || "assets/brand/steve-body.png";
    $("skinSource").textContent =
      state.skin.source === "premium"
        ? "Skin de Mojang"
        : state.skin.source === "custom"
        ? "Skin personalizada"
        : "Skin por defecto";
  }

  function renderModes() {
    const active =
      state.modes.find((m) => m.key === state.currentMode) || state.modes[0];
    if (active) {
      $("modeLabel").textContent = active.label;
      $("modeSub").textContent = `Fabric 1.21.1 · ${state.totalFiles} archivos`;
    }
    const menu = $("modeMenu");
    menu.innerHTML = state.modes
      .map(
        (m) => `
      <button class="mode-option ${m.key === state.currentMode ? "selected" : ""}"
              type="button"
              data-mode="${esc(m.key)}"
              ${m.enabled ? "" : "disabled"}>
        <strong>${esc(m.label)} ${m.enabled ? "" : '<span class="auth-badge">PRONTO</span>'}</strong>
        <span>${esc(m.subtitle)}</span>
      </button>`
      )
      .join("");
    menu.querySelectorAll("[data-mode]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const key = btn.getAttribute("data-mode");
        menu.classList.add("hidden");
        $("modeTrigger").setAttribute("aria-expanded", "false");
        try {
          const res = await invoke("select_mode", { modeKey: key });
          state.currentMode = res && res.mode ? res.mode : key;
          renderModes();
          refreshUpdates(false);
        } catch (e) {
          showToast(String(e));
        }
      });
    });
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
        const fallbackImg = BACKGROUNDS[idx % BACKGROUNDS.length];
        const imgUrl = item.image || fallbackImg;
        return `
        <article class="news-card" data-news="${idx}">
          <div class="news-thumb" style="background-image:url('${esc(imgUrl)}')"></div>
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
    const heroUrl = item.image || BACKGROUNDS[state.newsIndex % BACKGROUNDS.length];
    $("lbTag").textContent = item.tag || "NOTICIA";
    $("lbDate").textContent = item.date || "";
    $("lbTitle").textContent = item.title || "";
    $("lbHero").style.backgroundImage = `url('${heroUrl}')`;
    const paragraphs =
      Array.isArray(item.body) && item.body.length
        ? item.body
        : [item.text || item.description || ""];
    $("lbBody").innerHTML = paragraphs
      .map((p) => `<p>${esc(p)}</p>`)
      .join("");
  }

  function renderClientMods(mods) {
    state.clientMods = mods || [];
    const list = $("clientsList");
    if (!state.clientMods.length) {
      list.innerHTML = `
        <div class="client-row">
          <div class="client-info">
            <span class="status-dot"></span>
            <div>
              <div class="client-name mono">cobblemmo-client</div>
              <div class="client-sub">Se sincroniza al pulsar JUGAR</div>
            </div>
          </div>
          <span class="client-badge mono">auto</span>
        </div>
        <div class="client-row">
          <div class="client-info">
            <span class="status-dot"></span>
            <div>
              <div class="client-name mono">cobblemmo-ruleta-client</div>
              <div class="client-sub">Solo jar cliente (nunca servidor)</div>
            </div>
          </div>
          <span class="client-badge mono">auto</span>
        </div>`;
      return;
    }

    list.innerHTML = state.clientMods
      .map((m) => {
        const dotClass = m.up_to_date ? "ok" : m.installed ? "update" : "pending";
        const badgeClass = m.up_to_date ? "ok" : "update";
        const badgeText = m.up_to_date
          ? "Al día"
          : m.installed
          ? "Actualización"
          : "Descargar";
        const metaParts = [m.version ? `v/${m.version}` : ""];
        if (m.updated_at) metaParts.push(m.updated_at.slice(0, 10));
        if (m.size) metaParts.push(fmtBytes(m.size));
        return `
        <div class="client-row">
          <div class="client-info">
            <span class="status-dot ${dotClass}"></span>
            <div style="min-width:0">
              <div class="client-name mono">${esc(m.id)}</div>
              <div class="client-sub mono">${esc(metaParts.filter(Boolean).join(" · "))}</div>
            </div>
          </div>
          <span class="client-badge ${badgeClass}">${badgeText}</span>
        </div>`;
      })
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
    const btn = $("playBtn");
    btn.classList.toggle("cancel", playing);
    if (playing) {
      $("playLabel").textContent = "CANCELAR";
      $("playIcon").outerHTML = `<span id="playIcon" class="play-spinner"></span>`;
    } else {
      $("playLabel").textContent = "JUGAR";
      $("playIcon").outerHTML = `<svg id="playIcon" width="20" height="20" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>`;
    }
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
    btn.classList.add("spinning");
    tag.textContent = "Comprobando…";
    tag.className = "dock-info-status muted";
    try {
      const res = await invoke("check_updates", { forceVerify });
      if (!res) return;
      if (res.server_host) {
        state.serverHost = res.server_host;
        state.serverPort = res.server_port || 25565;
        renderServerIp();
      }
      if (res.total_files) {
        state.totalFiles = res.total_files;
        renderModes();
      }
      if (res.client_mods) {
        renderClientMods(res.client_mods);
      }
      if (!res.ok) {
        tag.textContent = "Sin conexión al repo";
        tag.className = "dock-info-status muted";
        setProgress(0, res.message);
      } else if (res.pending_count === 0) {
        tag.textContent = `Al día · ${res.total_files} archivos`;
        tag.className = "dock-info-status";
        setProgress(100, res.message);
      } else {
        tag.textContent = `${res.pending_count} pendiente(s) · ${fmtBytes(res.pending_bytes)}`;
        tag.className = "dock-info-status warn";
        setProgress(0, res.message);
      }
    } catch (e) {
      tag.textContent = "Error verificando";
      tag.className = "dock-info-status muted";
    } finally {
      btn.classList.remove("spinning");
    }
  }

  // ===== EVENT WIRING =====
  function bindEvents() {
    $("minBtn").addEventListener("click", () => appWindow && appWindow.minimize());
    $("closeBtn").addEventListener("click", () => appWindow && appWindow.close());

    $("ipPill").addEventListener("click", async () => {
      if (!state.serverHost) return;
      const addr =
        state.serverPort && state.serverPort !== 25565
          ? `${state.serverHost}:${state.serverPort}`
          : state.serverHost;
      try {
        await navigator.clipboard.writeText(addr);
        showToast(`IP copiada: ${addr}`);
      } catch (_) {}
    });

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

    $("modeTrigger").addEventListener("click", () => {
      const menu = $("modeMenu");
      const open = menu.classList.toggle("hidden");
      $("modeTrigger").setAttribute("aria-expanded", String(!open));
    });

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

    // Play / Cancel
    $("playBtn").addEventListener("click", async () => {
      if (state.playing) {
        await invoke("cancel_play");
        return;
      }
      if (!state.loggedIn) {
        $("loginOverlay").classList.remove("hidden");
        return;
      }
      try {
        await invoke("play");
      } catch (e) {
        showToast(String(e));
      }
    });

    // Skin modal
    $("editSkinBtn").addEventListener("click", () => {
      if (!state.premium) return;
      $("skinUploadStatus").textContent = "";
      $("skinModal").classList.remove("hidden");
    });
    $("uploadSkinBtn").addEventListener("click", async () => {
      try {
        const msg = await invoke("upload_skin");
        $("skinUploadStatus").textContent = msg || "";
        refreshSkin();
      } catch (e) {
        $("skinUploadStatus").textContent = String(e);
      }
    });

    // Settings
    $("openSettingsBtn").addEventListener("click", () => {
      $("ramSlider").max = String(state.maxRamGb);
      $("ramSlider").value = String(state.ramGb);
      $("ramSetVal").textContent = String(state.ramGb);
      $("ramSystemHint").textContent = `RAM detectada en este PC: ${state.systemRamGb} GB`;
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
        $("modeMenu").classList.add("hidden");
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
    await listen("launcher://clients-updated", (mods) => {
      renderClientMods(mods);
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
    renderServerIp();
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
