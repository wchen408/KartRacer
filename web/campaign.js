// KartRider Sapphire-Mist Campaign UI:
// - Driver License Academy (`驾照考试`)
// - Story Mode (`故事模式`): 6-Chapter Gallery, Panoramic Overworld Adventure Map & Visual-Novel Cutscene Theater
// - In-Race Floating Mission HUD Pill & Pass/Fail License Issuance Ceremony

function esc(s) {
  return String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function fmtMs(ms) {
  if (!Number.isFinite(ms) || ms <= 0) return "--:--.--";
  const m = Math.floor(ms / 60000);
  const s = Math.floor((ms % 60000) / 1000);
  const cs = Math.floor((ms % 1000) / 10);
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}.${String(cs).padStart(2, "0")}`;
}

function licenseLabel(lvl) {
  switch (lvl) {
    case 1: return "新手驾照";
    case 2: return "初级驾照";
    case 3: return "L3 驾照";
    case 4: return "L2 驾照";
    case 5: return "L1 驾照";
    case 6: return "L1 大师驾照";
    default: return "无驾照";
  }
}

export function initCampaignUi(bridge) {
  const root = document.getElementById("campaign-root");
  const hudEl = document.getElementById("mission-hud");
  const resEl = document.getElementById("mission-result");

  const state = {
    mode: null, // null | "license" | "story_chapters" | "story_map" | "cutscene"
    licenseCatalog: null,
    selectedTier: 1,
    selectedExamId: null,
    tipModal: null, // { slides, idx }
    storyCatalog: null,
    selectedChapterName: null,
    selectedStepId: 1,
    episodeDetail: null,
    cutscene: null, // { frames, idx, shownChars, fullText, timer, replayOnly }
    activeMission: null, // MissionConfig currently running in 3D race
    activeContext: null, // { type: "license", exam } | { type: "story", chapter, step }
    resultShown: false,
    bgmAudio: null,
    bgmUrl: null,
    sfxAudio: null,
  };

  async function apiGet(url) {
    const headers = {};
    const tok = bridge.getAuthToken?.();
    if (tok) headers.Authorization = `Bearer ${tok}`;
    const resp = await fetch(url, { headers, cache: "no-store" });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    return resp.json();
  }

  function stopCampaignAudio() {
    if (state.bgmAudio) {
      try {
        state.bgmAudio.pause();
        state.bgmAudio.currentTime = 0;
      } catch (_) {}
      state.bgmAudio = null;
      state.bgmUrl = null;
    }
    if (state.sfxAudio) {
      try {
        state.sfxAudio.pause();
      } catch (_) {}
      state.sfxAudio = null;
    }
  }

  function playBgm(url, vol = 0.36) {
    if (bridge.isAudioMuted?.()) return;
    if (state.bgmUrl === url && state.bgmAudio && !state.bgmAudio.paused) return;
    if (state.bgmAudio) {
      try { state.bgmAudio.pause(); } catch (_) {}
    }
    try {
      const a = new Audio(url);
      a.loop = true;
      a.volume = vol;
      a.play().catch(() => {});
      state.bgmAudio = a;
      state.bgmUrl = url;
    } catch (_) {}
  }

  function playSfx(url, vol = 0.65) {
    if (bridge.isAudioMuted?.()) return;
    try {
      const a = new Audio(url);
      a.volume = vol;
      a.play().catch(() => {});
      state.sfxAudio = a;
    } catch (_) {}
  }

  function setOverlayOpen(open) {
    bridge.setCampaignOpen?.(open);
    if (!open && root) {
      root.classList.add("hidden");
      root.innerHTML = "";
      stopCampaignAudio();
      clearTypewriter();
    }
  }

  function clearTypewriter() {
    if (state.cutscene?.timer) {
      clearInterval(state.cutscene.timer);
      state.cutscene.timer = null;
    }
  }

  function closeAllToLobby() {
    state.mode = null;
    state.tipModal = null;
    state.cutscene = null;
    state.activeMission = null;
    state.activeContext = null;
    state.resultShown = false;
    clearTypewriter();
    stopCampaignAudio();
    if (root) {
      root.classList.add("hidden");
      root.innerHTML = "";
    }
    if (hudEl) {
      hudEl.classList.add("hidden");
      hudEl.innerHTML = "";
    }
    if (resEl) {
      resEl.classList.add("hidden");
      resEl.innerHTML = "";
    }
    bridge.returnToLobby?.();
    bridge.setCampaignOpen?.(false);
    document.getElementById("kartrider-canvas")?.focus?.();
  }

  // ==========================================================================
  // 1. DRIVER LICENSE ACADEMY
  // ==========================================================================

  async function openLicense(preferredTier = null) {
    state.mode = "license";
    state.tipModal = null;
    setOverlayOpen(true);
    root.classList.remove("hidden");
    root.innerHTML = `<div class="cmp-header"><div class="cmp-title">驾照考试中心 · 加载中...</div></div>`;
    try {
      const cat = await apiGet("/api/license/catalog");
      state.licenseCatalog = cat;
      if (preferredTier) {
        state.selectedTier = preferredTier;
      } else {
        // Default to player's next working tier (`licenseLevel + 1`, clamped 1..5).
        state.selectedTier = Math.min(5, Math.max(1, (cat.licenseLevel || 0) + 1));
      }
      const tierExams = cat.exams.filter((e) => e.tier === state.selectedTier);
      const nextExam = tierExams.find((e) => e.unlocked && !e.passed) || tierExams[0];
      state.selectedExamId = nextExam?.id || cat.exams[0]?.id || null;
      playBgm("/api/campaign_asset/bgm_single/1", 0.28);
      renderLicense();
    } catch (err) {
      bridge.showToast?.(`加载驾照数据失败: ${err.message || err}`);
      closeAllToLobby();
    }
  }

  function renderLicense() {
    const cat = state.licenseCatalog;
    if (!cat || !root) return;
    const tierExams = cat.exams.filter((e) => e.tier === state.selectedTier);
    const selected =
      tierExams.find((e) => e.id === state.selectedExamId) || tierExams[0] || cat.exams[0];
    if (selected) state.selectedExamId = selected.id;
    const curTierMeta = cat.tiers.find((t) => t.tier === state.selectedTier) || cat.tiers[0];
    const licLevel = Math.min(6, Math.max(0, cat.licenseLevel || 0));
    const prof = bridge.getProfile?.();

    const tabsHtml = cat.tiers
      .map((t) => {
        const cls = [
          "lic-tab",
          t.tier === state.selectedTier ? "active" : "",
          t.earned ? "earned" : "",
        ]
          .filter(Boolean)
          .join(" ");
        const tClr = t.tierCleared ?? t.coreCleared;
        const tTot = t.tierTotal ?? t.coreTotal;
        return `<button class="${cls}" data-tier="${t.tier}">
          <span class="lic-tab-name">${esc(t.nameCn)}</span>
          <span class="lic-tab-prog">${t.earned ? `✓ ${tClr}/${tTot}` : `${tClr}/${tTot}`}</span>
        </button>`;
      })
      .join("");

    const listHtml = tierExams
      .map((ex) => {
        const cls = [
          "lic-card",
          ex.id === selected?.id ? "selected" : "",
          ex.passed ? "passed" : "",
          !ex.unlocked ? "locked" : "",
          ex.isLicenseGrant ? "grant" : "",
        ]
          .filter(Boolean)
          .join(" ");
        const numLabel = ex.passed ? "✓" : ex.isBonus ? "奖" : String(ex.indexInTier).padStart(2, "0");
        const statusTag = ex.passed
          ? `<span class="lic-tag lic-tag-green">已通过${ex.bestTimeMs ? ` · ${fmtMs(ex.bestTimeMs)}` : ""}</span>`
          : ex.unlocked
            ? `<span class="lic-tag lic-tag-blue">可挑战</span>`
            : `<span class="lic-tag lic-tag-slate">🔒 未解锁</span>`;
        const grantTag = ex.isLicenseGrant
          ? `<span class="lic-tag lic-tag-gold">驾照考核</span>`
          : ex.isBonus
            ? `<span class="lic-tag lic-tag-gold">附加奖励</span>`
            : "";
        return `<button class="${cls}" data-exam-id="${esc(ex.id)}">
          <div class="lic-card-num">${numLabel}</div>
          <div class="lic-card-info">
            <div class="lic-card-title">${esc(ex.titleCn)} ${grantTag}</div>
            <div class="lic-card-meta">
              ${statusTag}
              <span>${ex.timeLimitMs > 0 ? `限时 ${fmtMs(ex.timeLimitMs)}` : "自由练习"}</span>
            </div>
          </div>
        </button>`;
      })
      .join("");

    let detailHtml = "";
    if (selected) {
      const minimapUrl = selected.minimapFile
        ? `/api/campaign_asset/challenge_img/${encodeURIComponent(selected.code)}/${encodeURIComponent(selected.minimapFile)}`
        : null;
      const slideUrls = (selected.slideFiles || []).slice(0, 2).map(
        (f) => `/api/campaign_asset/challenge_img/${encodeURIComponent(selected.code)}/${encodeURIComponent(f)}`
      );
      const hasGallery = Boolean(minimapUrl || slideUrls.length > 0);
      const galleryHtml = hasGallery
        ? `<div class="lic-gallery ${!minimapUrl ? "lic-gallery-single" : ""}">
            ${
              minimapUrl
                ? `<div class="lic-img-box"><img src="${minimapUrl}" alt="赛道小地图" loading="lazy" /></div>`
                : ""
            }
            ${
              slideUrls.length > 0
                ? `<div class="lic-slides-col">${slideUrls
                    .map((u) => `<div class="lic-img-box"><img src="${u}" alt="考试图解" loading="lazy" /></div>`)
                    .join("")}</div>`
                : ""
            }
          </div>`
        : "";

      const examTips = (curTierMeta?.tips || []).filter(
        (s) => !s.examCode || s.examCode === selected.code
      );
      const fallbackTips = examTips.length > 0 ? examTips : curTierMeta?.tips || [];
      const tipBtnHtml =
        fallbackTips.length > 0
          ? `<button class="cmp-btn" id="lic-open-tips">📖 皮蛋教练指导</button>`
          : "";

      detailHtml = `
        <div class="lic-list-hdr">
          <span>科目详情 · ${esc(curTierMeta?.nameCn || "")}</span>
          <span>赛道：${esc(selected.trackId.toUpperCase())} · ${selected.laps} 圈</span>
        </div>
        <div class="lic-detail-scroll">
          <div class="lic-detail-head">
            <div>
              <h2 class="lic-detail-title">${esc(selected.titleCn)}</h2>
              <div class="lic-detail-chips">
                <span class="lic-tag lic-tag-blue">${esc(selected.kindLabel)}</span>
                <span class="lic-tag lic-tag-gold">${selected.timeLimitMs > 0 ? `目标时间 ${fmtMs(selected.timeLimitMs)}` : "无时间限制"}</span>
                <span class="lic-tag lic-tag-green">奖励 ${esc(selected.rewardLabel)}</span>
                ${selected.bestTimeMs ? `<span class="lic-tag lic-tag-slate">个人最佳 ${fmtMs(selected.bestTimeMs)}</span>` : ""}
              </div>
            </div>
          </div>
          ${galleryHtml}
          <div class="lic-desc-box">
            <p>${esc(selected.desc1Cn)}</p>
            ${selected.desc2Cn ? `<p>${esc(selected.desc2Cn)}</p>` : ""}
          </div>
        </div>
        <div class="lic-detail-footer">
          <div style="display:flex;gap:8px;align-items:center;">
            ${tipBtnHtml}
          </div>
          <button class="cmp-btn cmp-btn-gold cmp-btn-lg" id="lic-start-exam" ${selected.unlocked ? "" : "disabled"}>
            ${selected.unlocked ? "🏁 开始考试" : "🔒 请先通过前置科目"}
          </button>
        </div>
      `;
    }

    // Optional Dao Coaching Tips Modal
    let tipModalHtml = "";
    if (state.tipModal && state.tipModal.slides.length > 0) {
      const { slides, idx } = state.tipModal;
      const sl = slides[idx];
      const img1 = sl.image ? `/api/campaign_asset/tip_img/${encodeURIComponent(sl.image)}` : null;
      const img2 = sl.image2 ? `/api/campaign_asset/tip_img/${encodeURIComponent(sl.image2)}` : null;
      const emo = sl.emotion ? `/api/campaign_asset/tip_img/${encodeURIComponent(sl.emotion)}` : null;
      tipModalHtml = `<div class="tip-modal-backdrop" id="tip-backdrop">
        <div class="tip-modal">
          <div class="cmp-header">
            <div class="cmp-title" style="font-size:15px;">🎓 ${esc(sl.title || "皮蛋教练指导")} (${idx + 1}/${slides.length})</div>
            <button class="cmp-btn cmp-btn-ghost" id="tip-close">关闭</button>
          </div>
          <div class="tip-modal-body">
            ${
              img1 || img2
                ? `<div class="tip-imgs">
                    ${img1 ? `<img src="${img1}" alt="教学图1" />` : ""}
                    ${img2 ? `<img src="${img2}" alt="教学图2" />` : ""}
                  </div>`
                : ""
            }
            <div class="tip-coach-row">
              ${emo ? `<img src="${emo}" alt="皮蛋" />` : ""}
              <div class="tip-coach-text">${esc(sl.text)}</div>
            </div>
            <div style="display:flex;justify-content:space-between;align-items:center;">
              <button class="cmp-btn" id="tip-prev" ${idx === 0 ? "disabled" : ""}>← 上一页</button>
              <button class="cmp-btn cmp-btn-gold" id="tip-next">${idx + 1 < slides.length ? "下一页 →" : "我明白了！"}</button>
            </div>
          </div>
        </div>
      </div>`;
    }

    root.innerHTML = `
      <div class="cmp-header">
        <div class="cmp-header-left">
          <img class="lic-badge-mini ${licLevel === 0 ? "unlicensed" : ""}" src="/api/campaign_asset/license_badge/${licLevel}?v=2" alt="驾照等级" />
          <div class="cmp-title-wrap">
            <div class="cmp-title">驾照考试中心 · ${esc(cat.licenseLabel)}</div>
            <div class="cmp-subtitle">${esc(curTierMeta?.subtitleCn || "考取各级驾照，解锁高阶赛道与车手荣誉")}</div>
          </div>
        </div>
        <div class="cmp-header-right">
          <span class="cmp-stat-pill">已通过 <strong>${cat.clearedCount}</strong> / ${cat.totalExams}</span>
          ${prof ? `<span class="cmp-stat-pill">金币 <strong>${prof.lucci}</strong></span>` : ""}
          <button class="cmp-btn cmp-btn-emerald" id="cmp-switch-story">📖 故事模式</button>
          <button class="cmp-btn cmp-btn-ghost" id="cmp-close">返回大厅</button>
        </div>
      </div>
      <div class="lic-tabs">${tabsHtml}</div>
      <div class="lic-body">
        <div class="lic-list-panel">
          <div class="lic-list-hdr">
            <span>${esc(curTierMeta?.nameCn || "")} 考试科目</span>
            <span>${tierExams.filter((e) => e.passed).length}/${tierExams.length}</span>
          </div>
          <div class="lic-list-scroll">${listHtml}</div>
        </div>
        <div class="lic-detail-panel">${detailHtml}</div>
      </div>
      ${tipModalHtml}
    `;

    root.querySelectorAll(".lic-tab").forEach((btn) => {
      btn.addEventListener("click", () => {
        playSfx("/api/campaign_asset/sfx_etc/click", 0.5);
        state.selectedTier = Number(btn.dataset.tier);
        const list = cat.exams.filter((e) => e.tier === state.selectedTier);
        const pick = list.find((e) => e.unlocked && !e.passed) || list[0];
        state.selectedExamId = pick?.id || null;
        renderLicense();
      });
    });

    root.querySelectorAll(".lic-card").forEach((btn) => {
      btn.addEventListener("click", () => {
        playSfx("/api/campaign_asset/sfx_etc/click", 0.45);
        state.selectedExamId = btn.dataset.examId;
        renderLicense();
      });
    });

    root.querySelector("#cmp-close")?.addEventListener("click", closeAllToLobby);
    root.querySelector("#cmp-switch-story")?.addEventListener("click", () => openStory());

    root.querySelector("#lic-open-tips")?.addEventListener("click", () => {
      if (!selected) return;
      const tierTips = curTierMeta?.tips || [];
      const matching = tierTips.filter((s) => s.examCode === selected.code);
      state.tipModal = {
        slides: matching.length > 0 ? matching : tierTips,
        idx: 0,
      };
      renderLicense();
    });

    root.querySelector("#tip-close")?.addEventListener("click", () => {
      state.tipModal = null;
      renderLicense();
    });
    root.querySelector("#tip-prev")?.addEventListener("click", () => {
      if (state.tipModal && state.tipModal.idx > 0) {
        state.tipModal.idx--;
        renderLicense();
      }
    });
    root.querySelector("#tip-next")?.addEventListener("click", () => {
      if (!state.tipModal) return;
      if (state.tipModal.idx + 1 < state.tipModal.slides.length) {
        state.tipModal.idx++;
      } else {
        state.tipModal = null;
      }
      renderLicense();
    });

    root.querySelector("#lic-start-exam")?.addEventListener("click", () => {
      if (!selected || !selected.unlocked) return;
      playSfx("/api/campaign_asset/sfx_etc/startButton", 0.6);
      launchMission(selected.mission, { type: "license", exam: selected });
    });
  }

  // ==========================================================================
  // 2. STORY MODE — CHAPTER GALLERY & PANORAMIC OVERWORLD MAP
  // ==========================================================================

  async function openStory(chapterName = null) {
    state.mode = chapterName ? "story_map" : "story_chapters";
    setOverlayOpen(true);
    root.classList.remove("hidden");
    root.innerHTML = `<div class="cmp-header"><div class="cmp-title">故事模式 · 加载章节数据...</div></div>`;
    try {
      const cat = await apiGet("/api/story/catalog");
      state.storyCatalog = cat;
      if (chapterName) {
        state.selectedChapterName = chapterName;
        const ch = cat.chapters.find((c) => c.name === chapterName) || cat.chapters[0];
        if (ch) {
          const next = ch.steps.find((s) => s.unlocked && !s.cleared) || ch.steps[0];
          state.selectedStepId = next?.stepId || 1;
        }
        state.mode = "story_map";
        renderStoryMap();
      } else {
        state.mode = "story_chapters";
        playBgm("/api/campaign_asset/bgm_single/2", 0.28);
        renderStoryChapters();
      }
    } catch (err) {
      bridge.showToast?.(`加载故事模式失败: ${err.message || err}`);
      closeAllToLobby();
    }
  }

  function renderStoryChapters() {
    const cat = state.storyCatalog;
    if (!cat || !root) return;
    const prof = bridge.getProfile?.();

    const cardsHtml = cat.chapters
      .map((ch) => {
        const pct = ch.totalSteps > 0 ? Math.round((ch.clearedCount / ch.totalSteps) * 100) : 0;
        const mapUrl = `/api/campaign_asset/story_map/${encodeURIComponent(ch.name)}?v=2`;
        const artUrl = `/api/campaign_asset/story_banner/${encodeURIComponent(ch.selectImage)}?v=2`;
        return `<button class="story-ch-card" data-chapter="${esc(ch.name)}">
          <div class="story-ch-banner">
            <img class="story-ch-bg" src="${mapUrl}" alt="" loading="lazy" />
            <div class="story-ch-scrim"></div>
            <img class="story-ch-art" src="${artUrl}" alt="${esc(ch.title)}" loading="lazy" />
            <span class="story-ch-badge">${esc(ch.subTitle)}</span>
            ${ch.completed ? `<span class="story-ch-clear-stamp">★ 章节通关</span>` : ""}
          </div>
          <div class="story-ch-body">
            <div class="story-ch-title">${esc(ch.title)}</div>
            <div class="story-ch-desc">${esc(ch.desc)}</div>
            <div class="story-ch-prog-row">
              <div class="story-prog-bar"><div class="story-prog-fill" style="width:${pct}%"></div></div>
              <span class="story-ch-prog-txt">${ch.clearedCount}/${ch.totalSteps} 话</span>
            </div>
          </div>
        </button>`;
      })
      .join("");

    root.innerHTML = `
      <div class="cmp-header">
        <div class="cmp-header-left">
          <div class="cmp-title-wrap">
            <div class="cmp-title">📖 故事模式 · 繁荣山丘大冒险</div>
            <div class="cmp-subtitle">体验全部 6 大经典章节与 120 话原创中文剧情关卡</div>
          </div>
        </div>
        <div class="cmp-header-right">
          <span class="cmp-stat-pill">总进度 <strong>${cat.clearedEpisodes}</strong> / ${cat.totalEpisodes}</span>
          ${prof ? `<span class="cmp-stat-pill">金币 <strong>${prof.lucci}</strong></span>` : ""}
          <button class="cmp-btn cmp-btn-gold" id="cmp-switch-lic">🎓 驾照考试</button>
          <button class="cmp-btn cmp-btn-ghost" id="cmp-close">返回大厅</button>
        </div>
      </div>
      <div class="story-chapters-grid">${cardsHtml}</div>
    `;

    root.querySelectorAll(".story-ch-card").forEach((btn) => {
      btn.addEventListener("click", () => {
        playSfx("/api/campaign_asset/sfx_etc/시나리오오픈", 0.55);
        state.selectedChapterName = btn.dataset.chapter;
        const ch = cat.chapters.find((c) => c.name === state.selectedChapterName);
        if (ch) {
          const next = ch.steps.find((s) => s.unlocked && !s.cleared) || ch.steps[0];
          state.selectedStepId = next?.stepId || 1;
        }
        state.mode = "story_map";
        renderStoryMap();
      });
    });

    root.querySelector("#cmp-close")?.addEventListener("click", closeAllToLobby);
    root.querySelector("#cmp-switch-lic")?.addEventListener("click", () => openLicense());
  }

  function renderStoryMap() {
    const cat = state.storyCatalog;
    const ch = cat?.chapters?.find((c) => c.name === state.selectedChapterName);
    if (!ch || !root) {
      renderStoryChapters();
      return;
    }
    const step = ch.steps.find((s) => s.stepId === state.selectedStepId) || ch.steps[0];
    if (step) state.selectedStepId = step.stepId;

    playBgm(`/api/campaign_asset/bgm_theme/${encodeURIComponent(ch.bgmTheme || "village")}/${encodeURIComponent((ch.bgmTheme || "village") + "_01")}`, 0.25);

    const mw = ch.mapWidth || 1492;
    const mh = ch.mapHeight || 502;
    const mapUrl = `/api/campaign_asset/story_map/${encodeURIComponent(ch.name)}`;
    const daoUrl = `/api/campaign_asset/story_img/${encodeURIComponent(ch.name)}/dao01`;

    const nodesHtml = ch.steps
      .map((st) => {
        const leftPct = ((st.mapX / mw) * 100).toFixed(3);
        const topPct = ((st.mapY / mh) * 100).toFixed(3);
        const cls = [
          "story-node",
          st.cleared ? "cleared" : "",
          st.unlocked ? "unlocked" : "locked",
          st.stepId === step?.stepId ? "selected" : "",
        ]
          .filter(Boolean)
          .join(" ");
        const badge = st.cleared
          ? `<span class="story-node-badge cleared">★</span>`
          : !st.unlocked
            ? `<span class="story-node-badge locked">🔒</span>`
            : st.stepId === 20
              ? `<span class="story-node-badge boss">👑</span>`
              : "";
        return `<button class="${cls}" style="left:${leftPct}%;top:${topPct}%;" data-step="${st.stepId}" title="第${st.stepId}话 ${esc(st.title)}">
          <span class="story-node-num">${st.stepId}</span>${badge}
        </button>`;
      })
      .join("");

    const daoLeft = (((step?.mapX || 150) / mw) * 100).toFixed(3);
    const daoTop = ((((step?.mapY || 220) - 24) / mh) * 100).toFixed(3);

    root.innerHTML = `
      <div class="cmp-header">
        <div class="cmp-header-left">
          <button class="cmp-btn cmp-btn-ghost" id="story-back-chapters">← 全部章节</button>
          <div class="cmp-title-wrap">
            <div class="cmp-title">${esc(ch.subTitle)} · ${esc(ch.title)}</div>
            <div class="cmp-subtitle">拖动地图探索分支路线，点击关卡编号查看剧情与任务</div>
          </div>
        </div>
        <div class="cmp-header-right">
          <span class="cmp-stat-pill">本章进度 <strong>${ch.clearedCount}</strong> / ${ch.totalSteps}</span>
          <button class="cmp-btn cmp-btn-ghost" id="cmp-close">返回大厅</button>
        </div>
      </div>
      <div class="story-map-layout">
        <div class="story-map-viewport" id="story-map-vp">
          <div class="story-map-canvas" style="aspect-ratio:${mw}/${mh};">
            <img class="story-map-img" src="${mapUrl}" alt="${esc(ch.title)}" draggable="false" />
            ${nodesHtml}
            <img class="story-dao-avatar" src="${daoUrl}" style="left:${daoLeft}%;top:${daoTop}%;" alt="皮蛋" onerror="this.style.display='none'" />
          </div>
        </div>
        ${
          step
            ? `<div class="story-briefing-dock">
                <div>
                  <div class="story-ep-title">
                    <span>第 ${step.stepId} 话 · ${esc(step.title)}</span>
                    <span class="lic-tag lic-tag-blue">${esc(step.kindLabel)}</span>
                    ${step.cleared ? `<span class="lic-tag lic-tag-green">✓ 已通关${step.bestTimeMs ? ` · ${fmtMs(step.bestTimeMs)}` : ""}</span>` : ""}
                  </div>
                  <div class="story-ep-synopsis">${esc(step.synopsis)}</div>
                  <div class="story-ep-meta">
                    <span class="lic-tag lic-tag-slate">赛道 ${esc(step.trackId.toUpperCase())} · ${step.laps}圈</span>
                    ${step.timeLimitMs > 0 ? `<span class="lic-tag lic-tag-gold">限时 ${fmtMs(step.timeLimitMs)}</span>` : ""}
                    <span class="lic-tag lic-tag-green">目标：${esc(step.howtoClear)}</span>
                    <span class="lic-tag lic-tag-gold">奖励 +${step.rewardLucci}金币 · +${step.rewardRp}经验</span>
                  </div>
                </div>
                <div class="story-ep-actions">
                  <button class="cmp-btn cmp-btn-gold cmp-btn-lg" id="story-play-ep" ${step.unlocked ? "" : "disabled"}>
                    ${step.unlocked ? (step.hasCutscene && !step.cleared ? "🎬 剧情并挑战" : "🏁 开始任务") : "🔒 需先通关前置关卡"}
                  </button>
                  ${
                    step.hasCutscene
                      ? `<button class="cmp-btn" id="story-watch-scene" ${step.unlocked ? "" : "disabled"}>💬 ${step.cleared ? "回看剧情动画" : "仅观看剧情"}</button>`
                      : ""
                  }
                </div>
              </div>`
            : ""
        }
      </div>
    `;

    // Smooth auto-scroll map viewport to center the selected episode node!
    const vp = root.querySelector("#story-map-vp");
    if (vp && step) {
      requestAnimationFrame(() => {
        const canvas = vp.querySelector(".story-map-canvas");
        if (canvas) {
          const targetX = (step.mapX / mw) * canvas.clientWidth - vp.clientWidth * 0.5;
          vp.scrollLeft = Math.max(0, targetX);
        }
      });
      // Click-and-drag horizontal map panning
      let dragging = false;
      let startX = 0;
      let startScroll = 0;
      vp.addEventListener("pointerdown", (e) => {
        if (e.target.closest(".story-node")) return;
        dragging = true;
        startX = e.clientX;
        startScroll = vp.scrollLeft;
        vp.setPointerCapture?.(e.pointerId);
      });
      vp.addEventListener("pointermove", (e) => {
        if (!dragging) return;
        vp.scrollLeft = startScroll - (e.clientX - startX);
      });
      vp.addEventListener("pointerup", () => { dragging = false; });
      vp.addEventListener("pointercancel", () => { dragging = false; });
    }

    root.querySelectorAll(".story-node").forEach((btn) => {
      btn.addEventListener("click", () => {
        playSfx("/api/campaign_asset/sfx_etc/click", 0.45);
        state.selectedStepId = Number(btn.dataset.step);
        renderStoryMap();
      });
    });

    root.querySelector("#story-back-chapters")?.addEventListener("click", () => {
      state.mode = "story_chapters";
      renderStoryChapters();
    });
    root.querySelector("#cmp-close")?.addEventListener("click", closeAllToLobby);

    root.querySelector("#story-play-ep")?.addEventListener("click", () => {
      if (!step || !step.unlocked) return;
      playSfx("/api/campaign_asset/sfx_etc/startButton", 0.58);
      startStoryEpisode(ch, step, { playCutscene: step.hasCutscene && !step.cleared, replayOnly: false });
    });

    root.querySelector("#story-watch-scene")?.addEventListener("click", () => {
      if (!step || !step.unlocked) return;
      startStoryEpisode(ch, step, { playCutscene: true, replayOnly: true });
    });
  }

  // ==========================================================================
  // 3. VISUAL-NOVEL CUTSCENE THEATER
  // ==========================================================================

  async function startStoryEpisode(chapter, step, { playCutscene, replayOnly }) {
    try {
      const detail = await apiGet(
        `/api/story/episode?chapter=${encodeURIComponent(chapter.name)}&step=${step.stepId}`
      );
      state.episodeDetail = detail;
      if (playCutscene && detail.cutscene && detail.cutscene.length > 0) {
        state.mode = "cutscene";
        state.cutscene = {
          chapter,
          step,
          detail,
          frames: detail.cutscene,
          idx: 0,
          shownChars: 0,
          fullText: "",
          timer: null,
          replayOnly,
        };
        renderCutsceneFrame(0);
      } else {
        launchMission(detail.mission, { type: "story", chapter, step, detail });
      }
    } catch (err) {
      bridge.showToast?.(`加载剧情失败: ${err.message || err}`);
    }
  }

  function renderCutsceneFrame(idx) {
    const cs = state.cutscene;
    if (!cs || !root) return;
    clearTypewriter();
    if (idx >= cs.frames.length) {
      finishCutscene();
      return;
    }
    cs.idx = idx;
    const fr = cs.frames[idx];
    cs.fullText = fr.text || "";
    cs.shownChars = 0;

    if (fr.bgmTheme && fr.bgmFile) {
      playBgm(
        `/api/campaign_asset/bgm_theme/${encodeURIComponent(fr.bgmTheme)}/${encodeURIComponent(fr.bgmFile)}`,
        0.34
      );
    }
    if (fr.fxSound) {
      playSfx(`/api/campaign_asset/sfx_etc/${encodeURIComponent(fr.fxSound)}`, 0.7);
    }

    const bgUrl = fr.bg ? `/api/campaign_asset/scene_bg/${encodeURIComponent(fr.bg)}` : null;
    const charsHtml = (fr.chars || [])
      .filter((c) => c.portrait)
      .map((c) => {
        const leftPct = Math.max(12, Math.min(88, (c.posX / 15) * 100));
        const url = `/api/campaign_asset/scene_char/${encodeURIComponent(c.portrait)}`;
        return `<img class="vn-char" src="${url}" style="left:${leftPct.toFixed(1)}%;" alt="${esc(c.id)}" />`;
      })
      .join("");

    root.innerHTML = `
      <div class="vn-stage ${fr.shakeMs > 0 ? "shaking" : ""}" id="vn-stage">
        <div class="vn-backdrop-wrap">
          ${bgUrl ? `<img class="vn-bg-img" src="${bgUrl}" alt="" />` : ""}
          <div class="vn-chars-layer">${charsHtml}</div>
          <div class="vn-vignette"></div>
          <div class="vn-top-controls">
            <span class="vn-chapter-chip">${esc(cs.chapter.subTitle)} · 第 ${cs.step.stepId} 话：${esc(cs.step.title)}</span>
            <div style="display:flex;gap:8px;">
              <button class="cmp-btn cmp-btn-ghost" id="vn-back">返回地图</button>
              <button class="cmp-btn cmp-btn-gold" id="vn-skip">${cs.replayOnly ? "结束回看" : "跳过剧情 ⏭"}</button>
            </div>
          </div>
        </div>
        <div class="vn-dialogue-deck">
          ${fr.speaker ? `<div class="vn-speaker-plate">${esc(fr.speaker)}</div>` : ""}
          <div class="vn-text" id="vn-text"></div>
          <div class="vn-footer-row">
            <span>剧情进度 ${idx + 1} / ${cs.frames.length}</span>
            <span>点击画面或按 Space / Enter 继续 ▸</span>
          </div>
        </div>
      </div>
    `;

    const textEl = root.querySelector("#vn-text");
    const chars = Array.from(cs.fullText);
    cs.timer = setInterval(() => {
      cs.shownChars = Math.min(chars.length, cs.shownChars + 2);
      if (textEl) textEl.textContent = chars.slice(0, cs.shownChars).join("");
      if (cs.shownChars >= chars.length) {
        clearTypewriter();
      }
    }, 24);

    root.querySelector("#vn-back")?.addEventListener("click", (e) => {
      e.stopPropagation();
      clearTypewriter();
      state.cutscene = null;
      state.mode = "story_map";
      renderStoryMap();
    });

    root.querySelector("#vn-skip")?.addEventListener("click", (e) => {
      e.stopPropagation();
      finishCutscene();
    });

    root.querySelector("#vn-stage")?.addEventListener("click", advanceCutscene);
  }

  function advanceCutscene() {
    const cs = state.cutscene;
    if (!cs) return;
    const chars = Array.from(cs.fullText);
    if (cs.shownChars < chars.length) {
      clearTypewriter();
      cs.shownChars = chars.length;
      const textEl = root?.querySelector("#vn-text");
      if (textEl) textEl.textContent = cs.fullText;
      return;
    }
    playSfx("/api/campaign_asset/sfx_etc/click", 0.32);
    renderCutsceneFrame(cs.idx + 1);
  }

  function finishCutscene() {
    const cs = state.cutscene;
    clearTypewriter();
    state.cutscene = null;
    if (!cs) return;
    if (cs.replayOnly) {
      state.mode = "story_map";
      renderStoryMap();
    } else {
      launchMission(cs.detail.mission, {
        type: "story",
        chapter: cs.chapter,
        step: cs.step,
        detail: cs.detail,
      });
    }
  }

  // ==========================================================================
  // 4. LAUNCHING 3D RACE & FLOATING IN-RACE MISSION HUD
  // ==========================================================================

  function launchMission(missionCfg, context) {
    clearTypewriter();
    stopCampaignAudio();
    state.activeMission = missionCfg;
    state.activeContext = context;
    state.resultShown = false;
    state.mode = null;

    if (root) {
      root.classList.add("hidden");
      root.innerHTML = "";
    }
    if (resEl) {
      resEl.classList.add("hidden");
      resEl.innerHTML = "";
    }
    bridge.setCampaignOpen?.(false);
    bridge.startMission?.(JSON.stringify(missionCfg));
    document.getElementById("kartrider-canvas")?.focus?.();
  }

  function handleMissionHud(rawJson) {
    if (!hudEl) return;
    let data;
    try {
      data = JSON.parse(rawJson);
    } catch (_) {
      return;
    }
    if (!data || !data.active) {
      hudEl.classList.add("hidden");
      hudEl.dataset.builtId = "";
      hudEl.innerHTML = "";
      return;
    }

    // Build DOM skeleton ONCE per mission run so 20 Hz timer updates NEVER swallow clicks
    // on the Retry (`重来`) or Exit (`退出`) buttons!
    const buildKey = `${data.sourceKind}:${data.missionId}`;
    if (hudEl.dataset.builtId !== buildKey) {
      hudEl.dataset.builtId = buildKey;
      hudEl.innerHTML = `
        <div class="mhud-pill">
          <div class="mhud-title-col">
            <div class="mhud-title" id="mhud-title"></div>
            <div class="mhud-obj" id="mhud-obj"></div>
          </div>
          <div class="mhud-timer" id="mhud-timer">00:00.00</div>
          <div class="mhud-metric hidden" id="mhud-metric"></div>
          <button class="mhud-mini-btn" id="mhud-retry" title="立即重来">重来</button>
          <button class="mhud-mini-btn" id="mhud-exit" title="返回选择界面">退出</button>
        </div>
        <div class="mhud-hint hidden" id="mhud-hint"></div>
      `;
      hudEl.querySelector("#mhud-retry")?.addEventListener("click", () => {
        if (state.activeMission && state.activeContext) {
          launchMission(state.activeMission, state.activeContext);
        }
      });
      hudEl.querySelector("#mhud-exit")?.addEventListener("click", () => {
        hudEl.classList.add("hidden");
        hudEl.dataset.builtId = "";
        hudEl.innerHTML = "";
        bridge.returnToLobby?.();
        if (state.activeContext?.type === "license") {
          openLicense(state.selectedTier);
        } else if (state.activeContext?.type === "story") {
          openStory(state.activeContext.chapter?.name || null);
        } else {
          closeAllToLobby();
        }
      });
    }

    hudEl.classList.remove("hidden");
    const titleEl = hudEl.querySelector("#mhud-title");
    const objEl = hudEl.querySelector("#mhud-obj");
    const timerEl = hudEl.querySelector("#mhud-timer");
    const metricEl = hudEl.querySelector("#mhud-metric");
    const hintEl = hudEl.querySelector("#mhud-hint");

    if (titleEl) titleEl.textContent = data.title || data.kindLabel || "";
    if (objEl) objEl.textContent = data.objectiveText || "";
    if (timerEl) {
      if (data.timeRemainingMs !== null && data.timeRemainingMs !== undefined) {
        timerEl.classList.remove("hidden");
        timerEl.textContent = fmtMs(data.timeRemainingMs);
        timerEl.classList.toggle("low", Boolean(data.lowTimeWarn));
      } else {
        timerEl.classList.add("hidden");
      }
    }

    let metricTxt = "";
    let metricWarn = false;
    if (data.targetsNeeded > 0) {
      metricTxt = `${data.kind === "drive_practice" ? "操控" : "目标"} ${data.targetHits}/${data.targetsNeeded}`;
    } else if (data.kind === "delivery") {
      metricTxt = `碰撞 ${data.collisions}/${data.maxCollisions}`;
      metricWarn = data.collisions >= data.maxCollisions;
    } else if (data.kind === "checkpoint" && data.checkpointsTotal > 0) {
      metricTxt = `检查点 ${data.checkpointIdx}/${data.checkpointsTotal}`;
    } else if (data.kind === "escape" && data.rivalGapM !== null) {
      metricTxt = `领先 ${data.rivalGapM >= 0 ? "+" : ""}${data.rivalGapM.toFixed(1)}m`;
      metricWarn = Boolean(data.gapWarn);
    } else if (data.kind === "tracing" && data.rivalGapM !== null) {
      metricTxt = `距离 ${data.rivalGapM.toFixed(1)}m / ${data.maxGapM.toFixed(0)}m`;
      metricWarn = Boolean(data.gapWarn);
    }
    if (metricEl) {
      if (metricTxt) {
        metricEl.textContent = metricTxt;
        metricEl.classList.remove("hidden");
        metricEl.classList.toggle("warn", metricWarn);
      } else {
        metricEl.classList.add("hidden");
      }
    }
    if (hintEl) {
      if (data.hintBanner) {
        hintEl.textContent = data.hintBanner;
        hintEl.classList.remove("hidden");
      } else {
        hintEl.classList.add("hidden");
      }
    }

    if ((data.outcome === "passed" || data.outcome === "failed") && !state.resultShown) {
      state.resultShown = true;
      hudEl.classList.add("hidden");
      hudEl.dataset.builtId = "";
      showMissionResult(data);
    }
  }

  // ==========================================================================
  // 5. RESULT & DRIVER LICENSE ISSUANCE CEREMONY MODAL
  // ==========================================================================

  async function showMissionResult(hudData) {
    if (!resEl) return;
    const passed = hudData.outcome === "passed";
    const ctx = state.activeContext;
    const finishMs = hudData.finishTimeMs || hudData.elapsedMs || 0;

    let serverResp = null;
    try {
      if (ctx?.type === "license") {
        const res = await bridge.apiPostJson("/api/license/complete", {
          examId: ctx.exam.id,
          passed,
          timeMs: finishMs,
        });
        serverResp = res.parsed;
      } else if (ctx?.type === "story") {
        const res = await bridge.apiPostJson("/api/story/complete", {
          chapterId: ctx.chapter.id,
          chapterName: ctx.chapter.name,
          stepId: ctx.step.stepId,
          cleared: passed,
          timeMs: finishMs,
        });
        serverResp = res.parsed;
      }
      if (serverResp?.profile) {
        bridge.applyProfile?.(serverResp.profile);
      }
    } catch (err) {
      console.warn("campaign complete submit failed:", err);
    }

    if (serverResp?.licensePromoted || serverResp?.chapterNewlyCleared) {
      playSfx("/api/campaign_asset/sfx_etc/clear", 0.72);
    }

    // Sync in-memory catalog unlock state immediately so chained Next Exam / Next Episode works cleanly!
    if (passed && ctx?.type === "license" && state.licenseCatalog) {
      ctx.exam.passed = true;
      if (finishMs > 0 && (!ctx.exam.bestTimeMs || finishMs < ctx.exam.bestTimeMs)) {
        ctx.exam.bestTimeMs = finishMs;
      }
      const idx = state.licenseCatalog.exams.findIndex((e) => e.id === ctx.exam.id);
      if (idx >= 0 && state.licenseCatalog.exams[idx + 1]) {
        state.licenseCatalog.exams[idx + 1].unlocked = true;
      }
    } else if (passed && ctx?.type === "story") {
      ctx.step.cleared = true;
      if (finishMs > 0 && (!ctx.step.bestTimeMs || finishMs < ctx.step.bestTimeMs)) {
        ctx.step.bestTimeMs = finishMs;
      }
      for (const s of ctx.chapter.steps || []) {
        if ((s.preIds || []).includes(ctx.step.stepId)) {
          s.unlocked = true;
        }
      }
    }

    // Determine next exam or next story episode for seamless 1-click progression!
    let nextLabel = null;
    let onNext = null;
    if (passed && ctx?.type === "license" && state.licenseCatalog) {
      const idx = state.licenseCatalog.exams.findIndex((e) => e.id === ctx.exam.id);
      const nextExam = idx >= 0 ? state.licenseCatalog.exams[idx + 1] : null;
      if (nextExam) {
        nextLabel = `下一科目：${nextExam.titleCn} →`;
        onNext = () => {
          state.selectedTier = nextExam.tier;
          state.selectedExamId = nextExam.id;
          launchMission(nextExam.mission, { type: "license", exam: nextExam });
        };
      }
    } else if (passed && ctx?.type === "story") {
      const nextStep = ctx.chapter.steps.find((s) => s.stepId === ctx.step.stepId + 1);
      if (nextStep) {
        nextLabel = `下一话：第 ${nextStep.stepId} 话 · ${nextStep.title} →`;
        onNext = () => {
          state.selectedStepId = nextStep.stepId;
          startStoryEpisode(ctx.chapter, nextStep, {
            playCutscene: nextStep.hasCutscene && !nextStep.cleared,
            replayOnly: false,
          });
        };
      }
    }

    const ceremonyHtml =
      passed && serverResp?.licensePromoted
        ? `<div class="mres-license-ceremony">
            <img src="/api/campaign_asset/license_badge/${Math.min(6, serverResp.newLicenseLevel)}?v=2" alt="新驾照" />
            <div>
              <div style="font-size:16px;font-weight:900;color:#fde047;">🏆 恭喜晋升 · ${esc(licenseLabel(serverResp.newLicenseLevel))}！</div>
              <div style="font-size:12px;color:#e0f2fe;margin-top:3px;">您的驾照徽章已同步至个人名片与大厅车手档案</div>
            </div>
          </div>`
        : passed && serverResp?.chapterNewlyCleared
          ? `<div class="mres-license-ceremony">
              <div style="font-size:34px;">🏆</div>
              <div>
                <div style="font-size:16px;font-weight:900;color:#fde047;">章节完全通关！额外奖励 +2000 金币 · +300 经验！</div>
                <div style="font-size:12px;color:#e0f2fe;margin-top:3px;">${esc(ctx?.chapter?.title || "")} 全 20 话达成！</div>
              </div>
            </div>`
          : "";

    const msgText = passed
      ? serverResp?.passMsg || (ctx?.type === "story" ? `成功完成「${ctx.step.title}」！故事继续展开！` : "表现出色，顺利通过考核！")
      : hudData.failReason || "距离成功仅差一步，调整节奏再试一次吧！";

    resEl.classList.remove("hidden");
    resEl.innerHTML = `
      <div class="mres-card ${passed ? "pass" : "fail"}">
        <div class="mres-banner">
          <div class="mres-verdict">${passed ? (ctx?.type === "license" ? "🎓 科目通过！" : "🏆 任务完成！") : "💥 挑战失败"}</div>
          <div class="mres-sub">${esc(hudData.subtitle)} · ${esc(hudData.title)}</div>
        </div>
        <div class="mres-body">
          ${ceremonyHtml}
          <div class="mres-stats-grid">
            <div class="mres-stat-box">
              <div class="mres-stat-lbl">完成用时</div>
              <div class="mres-stat-val">${fmtMs(finishMs)}${serverResp?.isNewBest ? " ✦" : ""}</div>
            </div>
            <div class="mres-stat-box">
              <div class="mres-stat-lbl">获得金币</div>
              <div class="mres-stat-val" style="color:#d97706;">+${serverResp?.lucciDelta || 0}</div>
            </div>
            <div class="mres-stat-box">
              <div class="mres-stat-lbl">获得经验</div>
              <div class="mres-stat-val" style="color:#1d4ed8;">+${serverResp?.rpDelta || 0}</div>
            </div>
          </div>
          <div class="mres-msg">${esc(msgText)}</div>
          <div class="mres-actions">
            ${nextLabel ? `<button class="cmp-btn cmp-btn-gold cmp-btn-lg" id="mres-next">${esc(nextLabel)}</button>` : ""}
            <button class="cmp-btn ${!nextLabel ? "cmp-btn-gold cmp-btn-lg" : ""}" id="mres-retry">↻ 重新挑战</button>
            <button class="cmp-btn" id="mres-hub">${ctx?.type === "license" ? "返回驾照中心" : "返回冒险地图"}</button>
            <button class="cmp-btn cmp-btn-ghost" id="mres-lobby">返回大厅</button>
          </div>
        </div>
      </div>
    `;

    resEl.querySelector("#mres-next")?.addEventListener("click", () => {
      resEl.classList.add("hidden");
      onNext?.();
    });
    resEl.querySelector("#mres-retry")?.addEventListener("click", () => {
      resEl.classList.add("hidden");
      if (state.activeMission && state.activeContext) {
        launchMission(state.activeMission, state.activeContext);
      }
    });
    resEl.querySelector("#mres-hub")?.addEventListener("click", () => {
      resEl.classList.add("hidden");
      bridge.returnToLobby?.();
      if (ctx?.type === "license") {
        openLicense(state.selectedTier);
      } else {
        openStory(ctx?.chapter?.name || null);
      }
    });
    resEl.querySelector("#mres-lobby")?.addEventListener("click", closeAllToLobby);
  }

  // Global keyboard shortcuts when Campaign / Cutscene overlay is open
  window.addEventListener("keydown", (e) => {
    if (!state.mode && resEl?.classList.contains("hidden")) return;
    if (state.mode === "cutscene") {
      if (e.code === "Space" || e.code === "Enter") {
        e.preventDefault();
        advanceCutscene();
      } else if (e.code === "Escape") {
        e.preventDefault();
        clearTypewriter();
        state.cutscene = null;
        state.mode = "story_map";
        renderStoryMap();
      }
      return;
    }
    if (e.code === "Escape") {
      e.preventDefault();
      if (state.tipModal) {
        state.tipModal = null;
        renderLicense();
      } else if (state.mode === "story_map") {
        state.mode = "story_chapters";
        renderStoryChapters();
      } else {
        closeAllToLobby();
      }
    }
  });

  return {
    open(kind) {
      if (kind === "license") {
        openLicense();
      } else {
        openStory();
      }
    },
    handleMissionHud,
    closeAllToLobby,
  };
}
