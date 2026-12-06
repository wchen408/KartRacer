// KartRider Architectural Steel-Chrome & Motorsport-Gold Campaign UI:
// - Driver License Academy (驾照考试 / Driver License)
// - Story Mode (故事模式 / Story Mode): 80%-Scale Image-First 6-Chapter Gallery,
//   Panoramic Overworld Adventure Map & Visual-Novel Cutscene Theater
// - Bulletproof Singleton Audio Player (zero Lobby/Campaign/Track BGM overlap)
// - Full Global Simplified Chinese (default) & English Localization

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

const CHECKER_SVG = `
  <svg class="cmp-header-checker" viewBox="0 0 212 38" preserveAspectRatio="none" aria-hidden="true">
    <defs>
      <pattern id="cmpChkPat" width="16" height="16" patternUnits="userSpaceOnUse">
        <rect width="8" height="8" fill="#5282b8" fill-opacity="0.55" />
        <rect x="8" width="8" height="8" fill="#e2e8f0" fill-opacity="0.45" />
        <rect y="8" width="8" height="8" fill="#e2e8f0" fill-opacity="0.45" />
        <rect x="8" y="8" width="8" height="8" fill="#5282b8" fill-opacity="0.55" />
      </pattern>
      <linearGradient id="cmpChkFade" x1="0%" y1="0%" x2="100%" y2="0%">
        <stop offset="0%" stop-color="#ffffff" stop-opacity="0" />
        <stop offset="52%" stop-color="#ffffff" stop-opacity="0.65" />
        <stop offset="100%" stop-color="#ffffff" stop-opacity="1" />
      </linearGradient>
      <mask id="cmpChkMask">
        <rect x="0" y="0" width="212" height="38" fill="url(#cmpChkFade)" />
      </mask>
    </defs>
    <rect width="212" height="38" fill="url(#cmpChkPat)" mask="url(#cmpChkMask)" />
  </svg>
`;

const TIER_EN = {
  1: { name: "Rookie", subtitle: "Master core controls, drifting & racing items" },
  2: { name: "Junior", subtitle: "Conquer shortcuts, boost timing & track hazards" },
  3: { name: "L3 Pro", subtitle: "High-speed cornering & competitive duel exams" },
  4: { name: "L2 Expert", subtitle: "Advanced drift chains & tight precision lines" },
  5: { name: "L1 Master", subtitle: "Ultimate Boom Hill elite certification trials" },
};

const SPEAKER_EN_FALLBACK = {
  "皮蛋": "Dao",
  "黑妞": "Dizni",
  "宝宝": "Bazzi",
  "小乖": "Mos",
  "葱头": "Ethi",
  "琪琪": "Marid",
  "小强": "Uni",
  "胖墩": "Kephi",
  "海盗船长": "Captain Lodumani",
  "尼欧": "Neo",
  "奇奇": "Taki",
  "工头": "Brodi",
  "关羽": "Guan Yu",
  "张飞": "Zhang Fei",
  "刘备": "Liu Bei",
};

export function initCampaignUi(bridge) {
  const root = document.getElementById("campaign-root");
  const hudEl = document.getElementById("mission-hud");
  const resEl = document.getElementById("mission-result");
  const buildVer = bridge.buildVersion || "20261206-obf39";

  const ICON = {
    story: `./assets/ui/emblem-story.png?v=${buildVer}`,
    license: `./assets/ui/emblem-license.png?v=${buildVer}`,
    time: `./assets/ui/badge-time.png?v=${buildVer}`,
    duel: `./assets/ui/badge-duel.png?v=${buildVer}`,
    item: `./assets/ui/badge-item.png?v=${buildVer}`,
    trophy: `./assets/ui/badge-trophy.png?v=${buildVer}`,
    coin: `./assets/ui/badge-coin.png?v=${buildVer}`,
  };

  // Singleton HTML5 Audio elements + monotonic sequence token -> ZERO overlap possible!
  const bgmPlayer = new Audio();
  bgmPlayer.loop = true;
  bgmPlayer.preload = "auto";
  const sfxPlayer = new Audio();
  sfxPlayer.preload = "auto";
  let bgmSeq = 0;

  let audioPrefs = bridge.getAudioPrefs?.() || {
    enabled: true,
    muted: false,
    master: 1.0,
    bgm: 0.65,
    sfx: 0.85,
    bgmMuted: false,
    sfxMuted: false,
  };

  const state = {
    mode: null, // null | "license" | "story_chapters" | "story_map" | "cutscene"
    enBundle: null,
    enPromise: null,
    licenseCatalog: null,
    selectedTier: 1,
    selectedExamId: null,
    tipModal: null, // { slides, idx }
    storyCatalog: null,
    selectedChapterName: null,
    selectedStepId: 1,
    synopsisOpen: false,
    episodeDetail: null,
    cutscene: null,
    activeMission: null,
    activeContext: null,
    resultShown: false,
    bgmUrl: null,
    bgmBaseVol: 0.32,
  };

  function isZh() {
    return (bridge.getLang?.() || "zh") !== "en";
  }

  function tr(zh, en) {
    return isZh() ? zh : en;
  }

  function licenseLabel(lvl) {
    if (isZh()) {
      switch (lvl) {
        case 1: return "新手驾照";
        case 2: return "初级驾照";
        case 3: return "L3 驾照";
        case 4: return "L2 驾照";
        case 5: return "L1 驾照";
        case 6: return "L1 大师";
        default: return "无驾照";
      }
    }
    switch (lvl) {
      case 1: return "Rookie License";
      case 2: return "Junior License";
      case 3: return "L3 License";
      case 4: return "L2 License";
      case 5: return "L1 License";
      case 6: return "L1 Master";
      default: return "Unlicensed";
    }
  }

  function formatTrackName(trackId) {
    const raw = String(trackId || "").trim();
    if (!raw) return "";
    const low = raw.toLowerCase();
    const zh = isZh();
    const themesZh = {
      village: "城镇",
      forest: "森林",
      ice: "冰河",
      desert: "沙漠",
      tomb: "墓地",
      mine: "矿山",
      northeu: "太空",
      factory: "工厂",
      pirate: "海盗",
      china: "华夏",
      moonhill: "月光",
      gold: "黄金",
      castle: "城堡",
      fairy: "童话",
      beach: "海滨",
      wkc: "世界赛道",
    };
    const themesEn = {
      village: "Village",
      forest: "Forest",
      ice: "Ice",
      desert: "Desert",
      tomb: "Tomb",
      mine: "Mine",
      northeu: "Northeu",
      factory: "Factory",
      pirate: "Pirate",
      china: "China",
      moonhill: "Moonhill",
      gold: "Golden",
      castle: "Castle",
      fairy: "Fairyland",
      beach: "Beach",
      wkc: "WKC",
    };
    const [prefix, ...restParts] = low.split("_");
    const rest = restParts.join("_").toUpperCase();
    const theme = (zh ? themesZh : themesEn)[prefix];
    if (!theme) return raw.toUpperCase();
    if (!rest) return theme;
    if (rest.startsWith("C")) {
      return zh ? `${theme}驾校场地` : `${theme} Academy`;
    }
    if (rest.startsWith("I")) {
      const n = rest.slice(1).replace(/^0+/, "") || "1";
      return zh ? `${theme}道具赛道 ${n}` : `${theme} Item ${n}`;
    }
    if (rest.startsWith("R")) {
      const n = rest.slice(1).replace(/^0+/, "") || "1";
      return zh ? `${theme}竞速赛道 ${n}` : `${theme} Speed ${n}`;
    }
    return `${theme} ${rest}`;
  }

  function missionKindIcon(kind) {
    switch (String(kind || "").toLowerCase()) {
      case "time_attack":
      case "checkpoint":
        return ICON.time;
      case "rival_duel":
      case "escape":
      case "tracing":
      case "team_race":
        return ICON.duel;
      case "item_duel":
      case "item_skill":
        return ICON.item;
      default:
        return ICON.trophy;
    }
  }

  function missionKindLabel(kind, fallbackCn) {
    const k = String(kind || "").toLowerCase();
    if (isZh()) {
      switch (k) {
        case "drive_practice": return "基础操控";
        case "time_attack": return "限时竞速";
        case "checkpoint": return "检查点赛";
        case "rival_duel": return "竞速对决";
        case "team_race": return "团队竞速";
        case "item_duel": return "道具对决";
        case "item_skill": return "道具技巧";
        case "escape": return "追逐逃脱";
        case "tracing": return "跟踪任务";
        case "delivery": return "运送任务";
        default: return fallbackCn || "驾驶挑战";
      }
    }
    switch (k) {
      case "drive_practice": return "CONTROLS";
      case "time_attack": return "TIME TRIAL";
      case "checkpoint": return "CHECKPOINT";
      case "rival_duel": return "RIVAL DUEL";
      case "team_race": return "TEAM RACE";
      case "item_duel": return "ITEM DUEL";
      case "item_skill": return "ITEM DRILL";
      case "escape": return "ESCAPE";
      case "tracing": return "PURSUIT";
      case "delivery": return "DELIVERY";
      default: return "CHALLENGE";
    }
  }

  function translateRuntimeText(txt) {
    const s = String(txt || "");
    if (!s || isZh()) return s;
    if (s.includes("时间耗尽")) return "Time expired! Try again!";
    if (s.includes("被追击的对手赶上")) return "Caught by the pursuing rival!";
    const traceM = s.match(/被追踪目标甩开超过\s*([0-9.]+)m/);
    if (traceM) return `Target pulled away beyond ${traceM[1]}m!`;
    const collFail = s.match(/碰撞次数超过上限\s*\((\d+\/\d+)\)/);
    if (collFail) return `Too many wall collisions (${collFail[1]})! Delivery failed!`;
    const collWarn = s.match(/小心碰撞！已碰撞\s*(\d+\/\d+)/);
    if (collWarn) return `Watch the walls! Collisions: ${collWarn[1]}`;
    const hitM = s.match(/命中目标\s*(\d+)\s*\/\s*(\d+)/);
    if (hitM) return `Target Hit ${hitM[1]} / ${hitM[2]}!`;
    const chkM = s.match(/检查点\s*(\d+\/\d+).*?\+([0-9.]+)/);
    if (chkM) return `Checkpoint ${chkM[1]}! +${chkM[2]}s`;
    if (s.includes("基础驾驶全部完成")) return "All basic controls mastered! Exam Passed!";
    const ctrlM = s.match(/基础操控\s*(\d+\/4)/);
    if (ctrlM) return `Basic Controls ${ctrlM[1]} · Press all arrow keys (↑ ↓ ← →)`;
    if (s.includes("基础驾驶练习")) return "Driving Practice: Press ↑ ↓ ← → to steer and accelerate!";
    if (s.includes("导弹锁定警告") || s.includes("水苍蝇锁定警告")) return "Incoming WaterFly lock! Press Ctrl to activate Shield!";
    if (s.includes("护盾完美防御") || s.includes("完美防御")) return "Perfect Shield block! Race to the finish!";
    if (s.includes("未及时防御")) return "Shield missed! Steady your kart and finish!";
    if (s.includes("未成功使用护盾防御")) return "Failed to block the WaterFly with Shield! Press Ctrl on warning!";
    if (s.includes("大魔王生效中")) return "Devil active! Left/Right controls reversed!";
    if (s.includes("陷入水泡") || s.includes("水炸弹来袭")) return "Water Bomb incoming! Alternate ← → rapidly to break out!";
    if (s.includes("成功逃脱")) return "Escaped! Full throttle to the finish!";
    if (s.includes("已补充练习道具")) return "Practice items restocked — hold Ctrl to aim!";
    if (s.includes("按住 Ctrl 瞄准前方靶标")) return "Hold Ctrl to aim at the target, release when crosshair turns RED!";
    if (s.includes("按住 Ctrl 瞄准前方铁块")) return "Hold Ctrl to aim at the iron block, release when crosshair turns RED!";
    if (s.includes("先按 Alt/Tab 将磁铁换到")) return "Press Alt/Tab to swap Magnet to Slot 1, then hold Ctrl to lock onto the iron block!";
    if (s.includes("道具已切换")) return "Slots swapped! Hold Ctrl to aim at the iron block until RED, then release!";
    if (s.includes("未锁定目标") || s.includes("导弹未锁定")) return "Misfire! Hold Ctrl until the crosshair turns RED, then release!";
    if (s.includes("已吃到道具箱")) return "Item cube collected! Full throttle to the finish!";
    if (s.includes("未吃到道具箱")) return "No Item Cube collected! Drive through an Item Cube before finishing!";
    if (s.includes("加速启动成功")) return "Booster activated! Full throttle to the finish!";
    if (s.includes("未使用加速器")) return "Booster not used! Press Ctrl to boost before finishing!";
    if (s.includes("漂移加速成功")) return "Drift Nitro activated! Cross the finish line to pass!";
    if (s.includes("未使用漂移获得的加速器")) return "Drift Booster not used! Drift to fill N2O and press Ctrl before finishing!";
    if (s.includes("未切换道具槽")) return "Item slots not swapped! Press Alt/Tab to swap slots first!";
    if (s.includes("未成功使用磁铁")) return "Magnet not locked onto target! Hold Ctrl until RED, then release!";
    if (s.includes("未将旗帜送入得分点")) return "Flag not delivered! Hit Captain Lodumani with a Rocket, grab the flag, and enter the goal beam!";
    if (s.includes("海盗船长掉落旗帜")) return "Captain Lodumani dropped the flag! Drive over it and deliver to the goal zone!";
    if (s.includes("已夺得旗帜")) return "Flag captured! Drive into the glowing goal zone!";
    if (s.includes("成功夺旗得分")) return "Flag delivered! Exam Passed!";
    if (s.includes("蓝队抢先冲过终点")) return "Blue Team crossed the finish first! Team exam failed!";
    const coinFail = s.match(/金币收集不足\s*\((\d+\/\d+)\)/);
    if (coinFail) return `Not enough coins collected (${coinFail[1]})! Collect coins along the loop before finishing!`;
    const coinGoal = s.match(/沿赛道收集至少\s*(\d+)\s*\/\s*(\d+)/);
    if (coinGoal) return `Collect at least ${coinGoal[1]} / ${coinGoal[2]} gold coins on the loop and finish in time!`;
    const coinMet = s.match(/金币已达标\s*\((\d+\/\d+)\)/);
    if (coinMet) return `Coin goal reached (${coinMet[1]})! Keep collecting and cross the finish line!`;
    const targetFail = s.match(/目标命中不足\s*\((\d+\/\d+)\)/);
    if (targetFail) return `Targets hit insufficient (${targetFail[1]})! Hit all required targets before finishing!`;
    if (s.includes("按 Alt/Tab 切换道具顺序")) return "Press Alt/Tab to swap slots, then hold Ctrl for Magnet!";
    if (s.includes("绝佳射程")) return "In range! Press Ctrl now to drop Water Bomb on the target!";
    if (s.includes("驾驶赛车驶过终点线")) return "Drive across the finish line!";
    return s;
  }

  async function ensureEnBundle() {
    if (isZh() || state.enBundle) return state.enBundle;
    if (!state.enPromise) {
      state.enPromise = fetch(`./assets/campaign_en.json?v=${buildVer}`)
        .then((r) => (r.ok ? r.json() : null))
        .then((data) => {
          state.enBundle = data;
          return data;
        })
        .catch(() => null);
    }
    return state.enPromise;
  }

  // Localization accessors (seamless ZH default / EN from validated bundle)
  function locTierName(t) {
    return isZh() ? t.nameCn : (TIER_EN[t.tier]?.name || t.nameCn);
  }

  function locTierSubtitle(t) {
    return isZh() ? t.subtitleCn : (TIER_EN[t.tier]?.subtitle || "");
  }

  function locExam(ex) {
    if (!ex) return null;
    if (isZh()) {
      return {
        title: ex.titleCn,
        desc1: ex.desc1Cn,
        desc2: ex.desc2Cn,
        rewardLabel: ex.rewardLabel,
        passMsg: ex.passMsgCn || "",
      };
    }
    const en = state.enBundle?.license?.exams?.[ex.id] || state.enBundle?.license?.exams?.[ex.code];
    return {
      title: en?.title || ex.titleCn,
      desc1: en?.desc1 || ex.desc1Cn,
      desc2: en?.desc2 || "",
      rewardLabel: en?.rewardLabel || `+${ex.rewardLucci || 0} Lucci`,
      passMsg: en?.passMsg || "",
    };
  }

  function locTipText(tier, slide) {
    if (isZh()) return slide.text || "";
    const key = `${tier}:${slide.origIdx}`;
    return state.enBundle?.license?.tips?.[key] || slide.text || "";
  }

  function locChapter(ch) {
    if (!ch) return null;
    if (isZh()) {
      return { subTitle: ch.subTitle, title: ch.title, desc: ch.desc };
    }
    const en = state.enBundle?.story?.[ch.name];
    return {
      subTitle: en?.subTitle || ch.subTitle,
      title: en?.title || ch.title,
      desc: en?.desc || ch.desc,
    };
  }

  function locStep(ch, step) {
    if (!step) return null;
    if (isZh()) {
      return {
        title: step.title,
        synopsis: step.synopsis,
        howtoClear: step.howtoClear,
        prizeLabel: step.prizeLabel,
      };
    }
    const en = state.enBundle?.story?.[ch?.name]?.steps?.[String(step.stepId)];
    return {
      title: en?.title || step.title,
      synopsis: en?.synopsis || step.synopsis,
      howtoClear: en?.howtoClear || step.howtoClear,
      prizeLabel: en?.prizeLabel || `${step.rewardLucci} Lucci`,
    };
  }

  function locCutsceneFrame(cs, idx, fr) {
    if (isZh()) {
      const cleanZh = String(fr.text || "").replace(/([！？。，：；])\s+/g, "$1");
      return { speaker: fr.speaker || "", text: cleanZh };
    }
    const enFrames = state.enBundle?.story?.[cs.chapter?.name]?.steps?.[String(cs.step?.stepId)]?.cutscene;
    const enFr = Array.isArray(enFrames) ? enFrames[idx] : null;
    if (enFr) {
      return {
        speaker: enFr.speaker ?? (SPEAKER_EN_FALLBACK[fr.speaker] || fr.speaker || ""),
        text: enFr.text ?? (fr.text || ""),
      };
    }
    return {
      speaker: SPEAKER_EN_FALLBACK[fr.speaker] || fr.speaker || "",
      text: fr.text || "",
    };
  }

  async function apiGet(url) {
    const headers = {};
    const tok = bridge.getAuthToken?.();
    if (tok) headers.Authorization = `Bearer ${tok}`;
    const resp = await fetch(url, { headers, cache: "no-store" });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    return resp.json();
  }

  // ==========================================================================
  // BULLETPROOF SINGLETON AUDIO ARBITER
  // ==========================================================================

  function effectiveBgmVolume(base = state.bgmBaseVol) {
    if (!audioPrefs.enabled || audioPrefs.muted || audioPrefs.bgmMuted || bridge.isAudioMuted?.()) {
      return 0;
    }
    const v = base * (audioPrefs.master ?? 1.0) * (audioPrefs.bgm ?? 0.65);
    return Math.max(0, Math.min(1, v));
  }

  function effectiveSfxVolume(base = 0.55) {
    if (!audioPrefs.enabled || audioPrefs.muted || audioPrefs.sfxMuted || bridge.isAudioMuted?.()) {
      return 0;
    }
    const v = base * (audioPrefs.master ?? 1.0) * (audioPrefs.sfx ?? 0.85);
    return Math.max(0, Math.min(1, v));
  }

  function stopCampaignAudio() {
    bgmSeq += 1;
    state.bgmUrl = null;
    try {
      bgmPlayer.pause();
      bgmPlayer.removeAttribute("src");
      bgmPlayer.load();
    } catch (_) {}
    try {
      sfxPlayer.pause();
      sfxPlayer.removeAttribute("src");
    } catch (_) {}
  }

  function playBgm(url, baseVol = 0.34) {
    state.bgmBaseVol = baseVol;
    const vol = effectiveBgmVolume(baseVol);
    if (vol <= 0.001) {
      state.bgmUrl = url;
      bgmSeq += 1;
      try {
        bgmPlayer.pause();
      } catch (_) {}
      return;
    }
    if (state.bgmUrl === url && bgmPlayer.getAttribute("src") === url && (!bgmPlayer.paused || bgmPlayer.readyState < 2)) {
      bgmPlayer.volume = vol;
      return;
    }
    const mySeq = ++bgmSeq;
    state.bgmUrl = url;
    try {
      bgmPlayer.pause();
      bgmPlayer.src = url;
      bgmPlayer.volume = vol;
      bgmPlayer.currentTime = 0;
      const p = bgmPlayer.play();
      if (p && typeof p.then === "function") {
        p.then(() => {
          if (mySeq !== bgmSeq || !state.mode) {
            try {
              bgmPlayer.pause();
            } catch (_) {}
          }
        }).catch(() => {});
      }
    } catch (_) {}
  }

  function playSfx(url, baseVol = 0.52) {
    const vol = effectiveSfxVolume(baseVol);
    if (vol <= 0.001) return;
    try {
      sfxPlayer.pause();
      sfxPlayer.src = url;
      sfxPlayer.volume = vol;
      sfxPlayer.currentTime = 0;
      sfxPlayer.play().catch(() => {});
    } catch (_) {}
  }

  function syncAudioPrefs(nextPrefs) {
    audioPrefs = { ...audioPrefs, ...(nextPrefs || {}) };
    const vol = effectiveBgmVolume(state.bgmBaseVol);
    if (!state.mode || vol <= 0.001) {
      try {
        bgmPlayer.pause();
      } catch (_) {}
    } else if (state.bgmUrl) {
      bgmPlayer.volume = vol;
      if (bgmPlayer.paused && state.mode) {
        if (!bgmPlayer.src) {
          playBgm(state.bgmUrl, state.bgmBaseVol);
        } else {
          bgmPlayer.play().catch(() => {});
        }
      }
    }
  }

  let episodeLoadSeq = 0;

  function showRoot() {
    if (resEl) {
      resEl.classList.add("hidden");
      resEl.innerHTML = "";
    }
    if (hudEl) {
      hudEl.classList.add("hidden");
      hudEl.dataset.builtId = "";
      hudEl.innerHTML = "";
    }
    if (root) {
      root.classList.remove("hidden");
    }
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
    episodeLoadSeq += 1;
    state.mode = null;
    state.tipModal = null;
    state.cutscene = null;
    state.activeMission = null;
    state.activeContext = null;
    state.synopsisOpen = false;
    state.resultShown = false;
    clearTypewriter();
    stopCampaignAudio();
    if (root) {
      root.classList.add("hidden");
      root.innerHTML = "";
    }
    if (hudEl) {
      hudEl.classList.add("hidden");
      hudEl.dataset.builtId = "";
      hudEl.innerHTML = "";
    }
    if (resEl) {
      resEl.classList.add("hidden");
      resEl.innerHTML = "";
    }
    // Order matters: clear campaign overlay flag BEFORE returnToLobby so Lobby BGM resumes once cleanly!
    bridge.setCampaignOpen?.(false);
    bridge.returnToLobby?.();
    document.getElementById("kartrider-canvas")?.focus?.();
  }

  // ==========================================================================
  // 1. DRIVER LICENSE ACADEMY (80%-Scale Image-First Steel-Chrome Layout)
  // ==========================================================================

  async function openLicense(preferredTier = null) {
    const mySeq = ++episodeLoadSeq;
    state.mode = "license";
    state.tipModal = null;
    setOverlayOpen(true);
    showRoot();
    root.innerHTML = `<div class="cmp-header">
      <div class="cmp-header-left">
        <img class="cmp-emblem" src="${ICON.license}" alt="" />
        <div class="cmp-title">${tr("驾照考试中心 · 加载中...", "DRIVER LICENSE · LOADING...")}</div>
      </div>
      ${CHECKER_SVG}
    </div>`;
    try {
      const [cat] = await Promise.all([apiGet("/api/license/catalog"), ensureEnBundle()]);
      if (mySeq !== episodeLoadSeq || state.mode !== "license") return;
      state.licenseCatalog = cat;
      if (preferredTier) {
        state.selectedTier = preferredTier;
      } else {
        state.selectedTier = Math.min(5, Math.max(1, (cat.licenseLevel || 0) + 1));
      }
      const tierExams = cat.exams.filter((e) => e.tier === state.selectedTier);
      const nextExam = tierExams.find((e) => e.unlocked && !e.passed) || tierExams[0];
      state.selectedExamId = nextExam?.id || cat.exams[0]?.id || null;
      playBgm("/api/campaign_asset/bgm_single/1", 0.30);
      renderLicense();
    } catch (err) {
      bridge.showToast?.(tr(`加载驾照数据失败: ${err.message || err}`, `Failed to load license data: ${err.message || err}`));
      closeAllToLobby();
    }
  }

  function renderLicense() {
    const cat = state.licenseCatalog;
    if (!cat || !root) return;
    showRoot();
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
          <span class="lic-tab-name">${esc(locTierName(t))}</span>
          <span class="lic-tab-prog">${t.earned ? `✓ ${tClr}/${tTot}` : `${tClr}/${tTot}`}</span>
        </button>`;
      })
      .join("");

    const listHtml = tierExams
      .map((ex) => {
        const lex = locExam(ex);
        const cls = [
          "lic-card",
          ex.id === selected?.id ? "selected" : "",
          ex.passed ? "passed" : "",
          !ex.unlocked ? "locked" : "",
          ex.isLicenseGrant ? "grant" : "",
        ]
          .filter(Boolean)
          .join(" ");
        const numLabel = ex.passed
          ? "✓"
          : ex.isBonus
            ? tr("奖", "★")
            : String(ex.indexInTier).padStart(2, "0");
        const statusTag = ex.passed
          ? `<span class="cmp-chip cmp-chip-green">${tr("通过", "PASS")}${ex.bestTimeMs ? ` · ${fmtMs(ex.bestTimeMs)}` : ""}</span>`
          : ex.unlocked
            ? `<span class="cmp-chip cmp-chip-steel">${tr("可挑战", "OPEN")}</span>`
            : `<span class="cmp-chip cmp-chip-muted">🔒 ${tr("未解锁", "LOCKED")}</span>`;
        const grantTag = ex.isLicenseGrant
          ? `<span class="cmp-chip cmp-chip-gold">${tr("考核", "EXAM")}</span>`
          : ex.isBonus
            ? `<span class="cmp-chip cmp-chip-gold">${tr("附加", "BONUS")}</span>`
            : "";
        return `<button class="${cls}" data-exam-id="${esc(ex.id)}">
          <div class="lic-card-num">${numLabel}</div>
          <div class="lic-card-info">
            <div class="lic-card-title"><span>${esc(lex.title)}</span>${grantTag ? ` ${grantTag}` : ""}</div>
            <div class="lic-card-meta">
              ${statusTag}
              <span>${ex.timeLimitMs > 0 ? fmtMs(ex.timeLimitMs) : tr("自由", "FREE")}</span>
            </div>
          </div>
        </button>`;
      })
      .join("");

    let detailHtml = "";
    if (selected) {
      const lex = locExam(selected);
      const trackNice = formatTrackName(selected.trackId);
      const minimapUrl = selected.minimapFile
        ? `/api/campaign_asset/challenge_img/${encodeURIComponent(selected.code)}/${encodeURIComponent(selected.minimapFile)}`
        : null;
      const slideUrls = (selected.slideFiles || []).slice(0, 2).map(
        (f) => `/api/campaign_asset/challenge_img/${encodeURIComponent(selected.code)}/${encodeURIComponent(f)}`,
      );

      const indexedTips = (curTierMeta?.tips || []).map((s, origIdx) => ({ ...s, origIdx }));
      const matchingTips = indexedTips.filter((s) => !s.examCode || s.examCode === selected.code);
      const fallbackTips = matchingTips.length > 0 ? matchingTips : indexedTips;
      const tipBtnHtml =
        fallbackTips.length > 0
          ? `<button class="cmp-btn cmp-btn-chrome" id="lic-open-tips">${tr("皮蛋指导", "COACH TIPS")}</button>`
          : "";

      const kartName = isZh()
        ? selected.fixedKartNameCn || "练习车 (板车)"
        : selected.fixedKartNameEn || "Practice Kart";
      const specCardHtml = `
        <div class="lic-spec-card">
          <div class="lic-spec-row">
            <img src="${missionKindIcon(selected.mission?.kind)}" alt="" />
            <span class="lic-spec-lbl">${tr("模式", "MODE")}</span>
            <span class="lic-spec-val">${esc(missionKindLabel(selected.mission?.kind, selected.kindLabel))}</span>
          </div>
          <div class="lic-spec-row lic-spec-kart">
            <img src="${ICON.license}" alt="" />
            <span class="lic-spec-lbl">${tr("指定车", "KART")}</span>
            <span class="lic-spec-val">${esc(kartName)}</span>
          </div>
          <div class="lic-spec-row">
            <img src="${ICON.time}" alt="" />
            <span class="lic-spec-lbl">${tr("限时", "TIME")}</span>
            <span class="lic-spec-val">${selected.timeLimitMs > 0 ? fmtMs(selected.timeLimitMs) : tr("不限时", "NO LIMIT")}</span>
          </div>
          <div class="lic-spec-row lic-spec-gold">
            <img src="${ICON.coin}" alt="" />
            <span class="lic-spec-lbl">${tr("奖励", "REWARD")}</span>
            <span class="lic-spec-val">${esc(lex.rewardLabel)}</span>
          </div>
          ${
            selected.bestTimeMs
              ? `<div class="lic-spec-row">
                  <img src="${ICON.trophy}" alt="" />
                  <span class="lic-spec-lbl">${tr("最佳", "BEST")}</span>
                  <span class="lic-spec-val">${fmtMs(selected.bestTimeMs)}</span>
                </div>`
              : ""
          }
          <div class="lic-spec-obj">
            <div class="lic-spec-obj-hdr">${tr("考核目标", "OBJECTIVE")}</div>
            <div class="lic-spec-obj-txt">${esc(lex.desc1)}${lex.desc2 ? `<br>${esc(lex.desc2)}` : ""}</div>
          </div>
        </div>
      `;

      const showcaseHtml =
        slideUrls.length > 0
          ? `<div class="lic-showcase">
              <div class="lic-left-col">
                ${
                  minimapUrl
                    ? `<div class="lic-img-box lic-minimap-box"><img src="${minimapUrl}" alt="${tr("赛道图", "Minimap")}" loading="lazy" /></div>`
                    : ""
                }
                ${specCardHtml}
              </div>
              <div class="lic-slides-col">${slideUrls
                .map((u) => `<div class="lic-img-box"><img src="${u}" alt="${tr("教学图解", "Exam Guide")}" loading="lazy" /></div>`)
                .join("")}</div>
            </div>`
          : `<div class="lic-showcase lic-showcase-noslides">
              ${
                minimapUrl
                  ? `<div class="lic-img-box lic-minimap-hero"><img src="${minimapUrl}" alt="${tr("赛道图", "Minimap")}" loading="lazy" /></div>`
                  : ""
              }
              ${specCardHtml}
            </div>`;

      detailHtml = `
        <div class="lic-panel-hdr">
          <span class="lic-panel-hdr-title">${esc(lex.title)}</span>
          <span class="lic-panel-hdr-meta">${esc(trackNice)} · ${selected.laps}${tr("圈", "L")}</span>
        </div>
        <div class="lic-detail-main">
          ${showcaseHtml}
        </div>
        <div class="lic-detail-footer">
          <div class="lic-footer-left">${tipBtnHtml}</div>
          <button class="cmp-btn cmp-btn-gold cmp-btn-lg" id="lic-start-exam" ${selected.unlocked ? "" : "disabled"}>
            ${selected.unlocked ? tr("开始考试", "START EXAM") : tr("🔒 需先通过前置科目", "🔒 LOCKED")}
          </button>
        </div>
      `;
    }

    // Optional Dao Coaching Tips Modal (Login Steel-Chrome Style)
    let tipModalHtml = "";
    if (state.tipModal && state.tipModal.slides.length > 0) {
      const { slides, idx, tier } = state.tipModal;
      const sl = slides[idx];
      const img1 = sl.image ? `/api/campaign_asset/tip_img/${encodeURIComponent(sl.image)}` : null;
      const img2 = sl.image2 ? `/api/campaign_asset/tip_img/${encodeURIComponent(sl.image2)}` : null;
      const emo = sl.emotion ? `/api/campaign_asset/tip_img/${encodeURIComponent(sl.emotion)}` : null;
      tipModalHtml = `<div class="tip-modal-backdrop" id="tip-backdrop">
        <div class="tip-modal">
          <div class="cmp-header cmp-header-compact">
            <div class="cmp-header-left">
              <img class="cmp-emblem cmp-emblem-sm" src="${ICON.license}" alt="" />
              <div class="cmp-title">${tr("皮蛋教练指导", "COACH DAO'S GUIDE")} (${idx + 1}/${slides.length})</div>
            </div>
            <div class="cmp-header-right">
              <button class="cmp-btn cmp-btn-steel" id="tip-close">${tr("关闭", "CLOSE")}</button>
            </div>
            ${CHECKER_SVG}
          </div>
          <div class="tip-modal-body">
            ${
              img1 || img2
                ? `<div class="tip-imgs ${img1 && img2 ? "" : "tip-imgs-single"}">
                    ${img1 ? `<img src="${img1}" alt="" />` : ""}
                    ${img2 ? `<img src="${img2}" alt="" />` : ""}
                  </div>`
                : ""
            }
            <div class="tip-coach-row">
              ${emo ? `<img src="${emo}" alt="Dao" />` : ""}
              <div class="tip-coach-text">${esc(locTipText(tier, sl))}</div>
            </div>
            <div class="tip-modal-actions">
              <button class="cmp-btn cmp-btn-chrome" id="tip-prev" ${idx === 0 ? "disabled" : ""}>← ${tr("上一页", "PREV")}</button>
              <button class="cmp-btn cmp-btn-gold" id="tip-next">${idx + 1 < slides.length ? `${tr("下一页", "NEXT")} →` : tr("明白了", "GOT IT")}</button>
            </div>
          </div>
        </div>
      </div>`;
    }

    root.innerHTML = `
      <div class="cmp-header">
        <div class="cmp-header-left">
          <img class="cmp-emblem" src="${ICON.license}" alt="" />
          ${
            licLevel > 0
              ? `<img class="lic-badge-mini" src="/api/campaign_asset/license_badge/${licLevel}?v=2" alt="" />`
              : ""
          }
          <div class="cmp-title-wrap">
            <div class="cmp-title">${tr("驾照考试", "DRIVER LICENSE")} · ${esc(licenseLabel(licLevel))}</div>
            <div class="cmp-subtitle">${esc(locTierSubtitle(curTierMeta))}</div>
          </div>
        </div>
        <div class="cmp-header-right">
          <span class="cmp-stat-chip">
            <img src="${ICON.trophy}" alt="" />
            <span><strong>${cat.clearedCount}</strong>/${cat.totalExams}</span>
          </span>
          ${
            prof
              ? `<span class="cmp-stat-chip"><img src="${ICON.coin}" alt="" /><span><strong>${prof.lucci}</strong></span></span>`
              : ""
          }
          <button class="cmp-btn cmp-btn-steel" id="cmp-switch-story">${tr("故事模式", "STORY")}</button>
          <button class="cmp-btn cmp-btn-chrome" id="cmp-close">${tr("返回大厅", "LOBBY")}</button>
        </div>
        ${CHECKER_SVG}
      </div>
      <div class="lic-tabs">${tabsHtml}</div>
      <div class="lic-body">
        <div class="lic-list-panel">
          <div class="lic-panel-hdr">
            <span>${esc(locTierName(curTierMeta))}</span>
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
        playSfx("/api/campaign_asset/sfx_etc/click", 0.45);
        state.selectedTier = Number(btn.dataset.tier);
        const list = cat.exams.filter((e) => e.tier === state.selectedTier);
        const pick = list.find((e) => e.unlocked && !e.passed) || list[0];
        state.selectedExamId = pick?.id || null;
        renderLicense();
      });
    });

    root.querySelectorAll(".lic-card").forEach((btn) => {
      btn.addEventListener("click", () => {
        playSfx("/api/campaign_asset/sfx_etc/click", 0.4);
        state.selectedExamId = btn.dataset.examId;
        renderLicense();
      });
    });

    root.querySelector("#cmp-close")?.addEventListener("click", closeAllToLobby);
    root.querySelector("#cmp-switch-story")?.addEventListener("click", () => openStory());

    root.querySelector("#lic-open-tips")?.addEventListener("click", () => {
      if (!selected) return;
      const indexedTips = (curTierMeta?.tips || []).map((s, origIdx) => ({ ...s, origIdx }));
      const matching = indexedTips.filter((s) => s.examCode === selected.code);
      state.tipModal = {
        tier: curTierMeta.tier,
        slides: matching.length > 0 ? matching : indexedTips,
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
      playSfx("/api/campaign_asset/sfx_etc/startButton", 0.55);
      const lex = locExam(selected);
      const missionCopy = {
        ...selected.mission,
        title: lex.title,
        subtitle: locTierName(curTierMeta),
        objectiveText: lex.desc1,
        kindLabel: missionKindLabel(selected.mission?.kind, selected.kindLabel),
      };
      launchMission(missionCopy, { type: "license", exam: selected, tierMeta: curTierMeta });
    });
  }

  // ==========================================================================
  // 2. STORY MODE — 80%-SCALE IMAGE-FIRST GALLERY & PANORAMIC OVERWORLD MAP
  // ==========================================================================

  async function openStory(chapterName = null) {
    const mySeq = ++episodeLoadSeq;
    state.mode = chapterName ? "story_map" : "story_chapters";
    state.synopsisOpen = false;
    setOverlayOpen(true);
    showRoot();
    root.innerHTML = `<div class="cmp-header">
      <div class="cmp-header-left">
        <img class="cmp-emblem" src="${ICON.story}" alt="" />
        <div class="cmp-title">${tr("故事模式 · 加载中...", "STORY MODE · LOADING...")}</div>
      </div>
      ${CHECKER_SVG}
    </div>`;
    try {
      const [cat] = await Promise.all([apiGet("/api/story/catalog"), ensureEnBundle()]);
      if (mySeq !== episodeLoadSeq || (state.mode !== "story_chapters" && state.mode !== "story_map")) return;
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
        playBgm("/api/campaign_asset/bgm_single/2", 0.30);
        renderStoryChapters();
      }
    } catch (err) {
      bridge.showToast?.(tr(`加载故事模式失败: ${err.message || err}`, `Failed to load Story Mode: ${err.message || err}`));
      closeAllToLobby();
    }
  }

  function renderStoryChapters() {
    const cat = state.storyCatalog;
    if (!cat || !root) return;
    showRoot();
    const prof = bridge.getProfile?.();

    const cardsHtml = cat.chapters
      .map((ch) => {
        const lch = locChapter(ch);
        const pct = ch.totalSteps > 0 ? Math.round((ch.clearedCount / ch.totalSteps) * 100) : 0;
        const mapUrl = `/api/campaign_asset/story_map/${encodeURIComponent(ch.name)}?v=2`;
        const artUrl = `/api/campaign_asset/story_banner/${encodeURIComponent(ch.selectImage)}?v=2`;
        return `<button class="story-ch-card" data-chapter="${esc(ch.name)}" title="${esc(lch.desc)}">
          <div class="story-ch-visual">
            <img class="story-ch-bg" src="${mapUrl}" alt="" loading="lazy" />
            <div class="story-ch-scrim"></div>
            <img class="story-ch-art" src="${artUrl}" alt="${esc(lch.title)}" loading="lazy" />
            <span class="story-ch-badge">${esc(lch.subTitle)}</span>
            ${
              ch.completed
                ? `<span class="story-ch-stamp cleared">★ ${tr("通关", "CLEAR")}</span>`
                : `<span class="story-ch-stamp">${ch.clearedCount}/${ch.totalSteps}</span>`
            }
          </div>
          <div class="story-ch-footer">
            <div class="story-ch-title-row">
              <span class="story-ch-title">${esc(lch.title)}</span>
              <span class="story-ch-prog-txt">${pct}%</span>
            </div>
            <div class="cmp-prog-track"><div class="cmp-prog-fill" style="width:${Math.max(pct, ch.clearedCount > 0 ? 6 : 0)}%"></div></div>
          </div>
        </button>`;
      })
      .join("");

    root.innerHTML = `
      <div class="cmp-header">
        <div class="cmp-header-left">
          <img class="cmp-emblem" src="${ICON.story}" alt="" />
          <div class="cmp-title-wrap">
            <div class="cmp-title">${tr("故事模式", "STORY MODE")}</div>
            <div class="cmp-subtitle">${tr("6 大经典章节 · 120 话繁荣山丘冒险", "6 Classic Chapters · 120 Boom Hill Episodes")}</div>
          </div>
        </div>
        <div class="cmp-header-right">
          <span class="cmp-stat-chip">
            <img src="${ICON.trophy}" alt="" />
            <span><strong>${cat.clearedEpisodes}</strong>/${cat.totalEpisodes}</span>
          </span>
          ${
            prof
              ? `<span class="cmp-stat-chip"><img src="${ICON.coin}" alt="" /><span><strong>${prof.lucci}</strong></span></span>`
              : ""
          }
          <button class="cmp-btn cmp-btn-gold" id="cmp-switch-lic">${tr("驾照考试", "LICENSE")}</button>
          <button class="cmp-btn cmp-btn-chrome" id="cmp-close">${tr("返回大厅", "LOBBY")}</button>
        </div>
        ${CHECKER_SVG}
      </div>
      <div class="story-chapters-grid">${cardsHtml}</div>
    `;

    root.querySelectorAll(".story-ch-card").forEach((btn) => {
      btn.addEventListener("click", () => {
        playSfx("/api/campaign_asset/sfx_etc/시나리오오픈", 0.50);
        state.selectedChapterName = btn.dataset.chapter;
        state.synopsisOpen = false;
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
    showRoot();
    const lch = locChapter(ch);
    const step = ch.steps.find((s) => s.stepId === state.selectedStepId) || ch.steps[0];
    if (step) state.selectedStepId = step.stepId;
    const lstep = step ? locStep(ch, step) : null;

    playBgm(
      `/api/campaign_asset/bgm_theme/${encodeURIComponent(ch.bgmTheme || "village")}/${encodeURIComponent((ch.bgmTheme || "village") + "_01")}`,
      0.28,
    );

    const mw = ch.mapWidth || 1492;
    const mh = ch.mapHeight || 502;
    const mapUrl = `/api/campaign_asset/story_map/${encodeURIComponent(ch.name)}`;
    const daoUrl = `/api/campaign_asset/story_img/${encodeURIComponent(ch.name)}/dao01`;

    const nodesHtml = ch.steps
      .map((st) => {
        const lst = locStep(ch, st);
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
        return `<button class="${cls}" style="left:${leftPct}%;top:${topPct}%;" data-step="${st.stepId}" title="${isZh() ? `第${st.stepId}话` : `EP.${st.stepId}`} ${esc(lst.title)}">
          <span class="story-node-num">${st.stepId}</span>${badge}
        </button>`;
      })
      .join("");

    const daoLeft = (((step?.mapX || 150) / mw) * 100).toFixed(3);
    const daoTop = ((((step?.mapY || 220) - 24) / mh) * 100).toFixed(3);

    const epTag = isZh() ? `第${step?.stepId}话` : `EP.${String(step?.stepId || 1).padStart(2, "0")}`;
    const synopsisPopover =
      state.synopsisOpen && lstep?.synopsis
        ? `<div class="story-synopsis-pop">
            <div class="story-synopsis-pop-hdr">
              <span>${epTag} · ${esc(lstep.title)}</span>
              <button class="story-pop-close" id="story-pop-close" type="button">✕</button>
            </div>
            <div class="story-synopsis-pop-txt">${esc(lstep.synopsis)}</div>
          </div>`
        : "";

    root.innerHTML = `
      <div class="cmp-header">
        <div class="cmp-header-left">
          <button class="cmp-btn cmp-btn-steel" id="story-back-chapters">← ${tr("章节", "CHAPTERS")}</button>
          <img class="cmp-emblem cmp-emblem-sm" src="${ICON.story}" alt="" />
          <div class="cmp-title-wrap">
            <div class="cmp-title">${esc(lch.subTitle)} · ${esc(lch.title)}</div>
          </div>
        </div>
        <div class="cmp-header-right">
          <span class="cmp-stat-chip">
            <img src="${ICON.trophy}" alt="" />
            <span><strong>${ch.clearedCount}</strong>/${ch.totalSteps}</span>
          </span>
          <button class="cmp-btn cmp-btn-chrome" id="cmp-close">${tr("返回大厅", "LOBBY")}</button>
        </div>
        ${CHECKER_SVG}
      </div>
      <div class="story-map-layout">
        <div class="story-map-viewport" id="story-map-vp">
          <div class="story-map-canvas" style="aspect-ratio:${mw}/${mh};">
            <img class="story-map-img" src="${mapUrl}" alt="${esc(lch.title)}" draggable="false" />
            ${nodesHtml}
            <img class="story-dao-avatar" src="${daoUrl}" style="left:${daoLeft}%;top:${daoTop}%;" alt="Dao" onerror="this.style.display='none'" />
          </div>
          ${synopsisPopover}
        </div>
        ${
          step && lstep
            ? `<div class="story-briefing-dock">
                <div class="story-dock-left">
                  <div class="story-dock-top">
                    <span class="story-ep-num">${epTag}</span>
                    <span class="story-ep-name">${esc(lstep.title)}</span>
                    ${
                      step.cleared
                        ? `<span class="cmp-chip cmp-chip-green">✓ ${tr("已通关", "CLEAR")}${step.bestTimeMs ? ` · ${fmtMs(step.bestTimeMs)}` : ""}</span>`
                        : ""
                    }
                    ${
                      lstep.synopsis
                        ? `<button class="story-info-btn ${state.synopsisOpen ? "active" : ""}" id="story-toggle-info" title="${tr("查看剧情梗概", "Story Synopsis")}">i</button>`
                        : ""
                    }
                  </div>
                  <div class="story-dock-chips">
                    <span class="cmp-icon-chip">
                      <img src="${missionKindIcon(step.kind)}" alt="" />
                      <span>${esc(missionKindLabel(step.kind, step.kindLabel))}</span>
                    </span>
                    <span class="cmp-icon-chip">
                      <span>${esc(formatTrackName(step.trackId))} · ${step.laps}${tr("圈", "L")}</span>
                    </span>
                    ${
                      step.timeLimitMs > 0
                        ? `<span class="cmp-icon-chip"><img src="${ICON.time}" alt="" /><span>${fmtMs(step.timeLimitMs)}</span></span>`
                        : ""
                    }
                    <span class="cmp-icon-chip cmp-icon-chip-gold">
                      <img src="${ICON.coin}" alt="" />
                      <span>+${step.rewardLucci}</span>
                    </span>
                    <span class="story-dock-obj" title="${esc(lstep.howtoClear)}">${esc(lstep.howtoClear)}</span>
                  </div>
                </div>
                <div class="story-dock-actions">
                  ${
                    step.hasCutscene
                      ? `<button class="cmp-btn cmp-btn-chrome" id="story-watch-scene" ${step.unlocked ? "" : "disabled"}>${tr("剧情", "SCENE")}</button>`
                      : ""
                  }
                  <button class="cmp-btn cmp-btn-gold cmp-btn-lg" id="story-play-ep" ${step.unlocked ? "" : "disabled"}>
                    ${
                      step.unlocked
                        ? step.hasCutscene && !step.cleared
                          ? tr("剧情挑战", "PLAY EPISODE")
                          : tr("开始任务", "START")
                        : tr("🔒 未解锁", "🔒 LOCKED")
                    }
                  </button>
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
      let dragging = false;
      let startX = 0;
      let startScroll = 0;
      vp.addEventListener("pointerdown", (e) => {
        if (e.target.closest(".story-node") || e.target.closest(".story-synopsis-pop")) return;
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
        playSfx("/api/campaign_asset/sfx_etc/click", 0.40);
        state.selectedStepId = Number(btn.dataset.step);
        state.synopsisOpen = false;
        renderStoryMap();
      });
    });

    root.querySelector("#story-toggle-info")?.addEventListener("click", () => {
      state.synopsisOpen = !state.synopsisOpen;
      renderStoryMap();
    });
    root.querySelector("#story-pop-close")?.addEventListener("click", () => {
      state.synopsisOpen = false;
      renderStoryMap();
    });

    root.querySelector("#story-back-chapters")?.addEventListener("click", () => {
      state.mode = "story_chapters";
      state.synopsisOpen = false;
      playBgm("/api/campaign_asset/bgm_single/2", 0.30);
      renderStoryChapters();
    });
    root.querySelector("#cmp-close")?.addEventListener("click", closeAllToLobby);

    root.querySelector("#story-play-ep")?.addEventListener("click", () => {
      if (!step || !step.unlocked) return;
      playSfx("/api/campaign_asset/sfx_etc/startButton", 0.55);
      startStoryEpisode(ch, step, { playCutscene: step.hasCutscene && !step.cleared, replayOnly: false });
    });

    root.querySelector("#story-watch-scene")?.addEventListener("click", () => {
      if (!step || !step.unlocked) return;
      startStoryEpisode(ch, step, { playCutscene: true, replayOnly: true });
    });
  }

  // ==========================================================================
  // 3. VISUAL-NOVEL CUTSCENE THEATER (~82% Image Viewport, Compact Steel Deck)
  // ==========================================================================

  async function startStoryEpisode(chapter, step, { playCutscene, replayOnly }) {
    const mySeq = ++episodeLoadSeq;
    state.mode = "loading_episode";
    clearTypewriter();
    // Always suppress WASM BGM & reveal `#campaign-root` immediately so transitions from a
    // finished 3D race (via `#mres-next`) NEVER render invisibly inside a hidden container
    // and NEVER overlap finished-race track BGM with the next episode's cutscene BGM!
    bridge.setCampaignOpen?.(true);
    showRoot();
    if (root) {
      const lch = locChapter(chapter);
      const lstep = locStep(chapter, step);
      root.innerHTML = `<div class="cmp-header">
        <div class="cmp-header-left">
          <img class="cmp-emblem" src="${ICON.story}" alt="" />
          <div class="cmp-title">${esc(lch?.subTitle || "")} · ${isZh() ? `第${step.stepId}话` : `EP.${step.stepId}`} ${esc(lstep?.title || "")}</div>
        </div>
        ${CHECKER_SVG}
      </div>
      <div class="story-loading-stage">
        <div class="story-loading-card">
          <div class="story-loading-title">${tr("正在加载剧情与关卡...", "LOADING EPISODE...")}</div>
          <div class="cmp-prog-track"><div class="cmp-prog-fill" style="width:65%"></div></div>
        </div>
      </div>`;
    }
    try {
      const [detail] = await Promise.all([
        apiGet(`/api/story/episode?chapter=${encodeURIComponent(chapter.name)}&step=${step.stepId}`),
        ensureEnBundle(),
      ]);
      if (mySeq !== episodeLoadSeq) return;
      state.episodeDetail = detail;
      state.selectedChapterName = chapter.name;
      state.selectedStepId = step.stepId;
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
        launchStoryMission(chapter, step, detail);
      }
    } catch (err) {
      if (mySeq !== episodeLoadSeq) return;
      bridge.showToast?.(tr(`加载剧情失败: ${err.message || err}`, `Failed to load cutscene: ${err.message || err}`));
      openStory(chapter?.name || null);
    }
  }

  function launchStoryMission(chapter, step, detail) {
    const lch = locChapter(chapter);
    const lstep = locStep(chapter, step);
    const missionCopy = {
      ...detail.mission,
      title: lstep.title,
      subtitle: `${lch.subTitle} · ${isZh() ? `第${step.stepId}话` : `EP.${step.stepId}`}`,
      objectiveText: lstep.howtoClear,
      kindLabel: missionKindLabel(detail.mission?.kind, step.kindLabel),
    };
    launchMission(missionCopy, { type: "story", chapter, step, detail });
  }

  function renderCutsceneFrame(idx) {
    const cs = state.cutscene;
    if (!cs || !root) return;
    clearTypewriter();
    if (idx >= cs.frames.length) {
      finishCutscene();
      return;
    }
    showRoot();
    cs.idx = idx;
    const fr = cs.frames[idx];
    const lfr = locCutsceneFrame(cs, idx, fr);
    const lch = locChapter(cs.chapter);
    const lstep = locStep(cs.chapter, cs.step);
    cs.fullText = lfr.text || "";
    cs.shownChars = 0;

    if (fr.bgmTheme && fr.bgmFile) {
      playBgm(
        `/api/campaign_asset/bgm_theme/${encodeURIComponent(fr.bgmTheme)}/${encodeURIComponent(fr.bgmFile)}`,
        0.32,
      );
    }
    if (fr.fxSound) {
      playSfx(`/api/campaign_asset/sfx_etc/${encodeURIComponent(fr.fxSound)}`, 0.62);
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
            <span class="vn-chapter-chip">${esc(lch.subTitle)} · ${isZh() ? `第${cs.step.stepId}话` : `EP.${cs.step.stepId}`} ${esc(lstep.title)}</span>
            <div class="vn-top-btns">
              <button class="cmp-btn cmp-btn-steel" id="vn-back">${tr("地图", "MAP")}</button>
              <button class="cmp-btn cmp-btn-gold" id="vn-skip">${cs.replayOnly ? tr("结束", "CLOSE") : tr("跳过 ⏭", "SKIP ⏭")}</button>
            </div>
          </div>
        </div>
        <div class="vn-dialogue-deck">
          ${lfr.speaker ? `<div class="vn-speaker-plate">${esc(lfr.speaker)}</div>` : ""}
          <div class="vn-text" id="vn-text"></div>
          <div class="vn-footer-row">
            <span>${idx + 1} / ${cs.frames.length}</span>
            <span>${tr("点击画面或按 Space / Enter 继续 ▸", "Click or press Space / Enter ▸")}</span>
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
    }, 22);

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
    playSfx("/api/campaign_asset/sfx_etc/click", 0.30);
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
      launchStoryMission(cs.chapter, cs.step, cs.detail);
    }
  }

  // ==========================================================================
  // 4. LAUNCHING 3D RACE & COMPACT IN-RACE MISSION HUD
  // ==========================================================================

  function launchMission(missionCfg, context) {
    episodeLoadSeq += 1;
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
    if (hudEl) {
      hudEl.classList.add("hidden");
      hudEl.dataset.builtId = "";
      hudEl.innerHTML = "";
    }
    // CRITICAL AUDIO GUARANTEE: Do NOT call `setCampaignOpen(false)` before `startMission`!
    // Rust `StartMission` itself clears `campaign_overlay_open` while keeping BGM suppressed
    // during pack fetch/compile until the 3D track BGM starts cleanly!
    const ok = bridge.startMission?.(JSON.stringify(missionCfg));
    if (ok === false) {
      if (context?.type === "license") {
        openLicense(state.selectedTier);
      } else if (context?.type === "story") {
        openStory(context.chapter?.name || null);
      } else {
        closeAllToLobby();
      }
      return;
    }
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

    const buildKey = `${data.sourceKind}:${data.missionId}:${isZh() ? "zh" : "en"}`;
    if (hudEl.dataset.builtId !== buildKey) {
      hudEl.dataset.builtId = buildKey;
      hudEl.innerHTML = `
        <div class="mhud-pill">
          <img class="mhud-icon" src="${missionKindIcon(data.kind)}" alt="" />
          <div class="mhud-title-col">
            <div class="mhud-title" id="mhud-title"></div>
            <div class="mhud-obj" id="mhud-obj"></div>
          </div>
          <div class="mhud-timer" id="mhud-timer">00:00.00</div>
          <div class="mhud-metric hidden" id="mhud-metric"></div>
          <button class="mhud-mini-btn" id="mhud-retry">${tr("重来", "RETRY")}</button>
          <button class="mhud-mini-btn mhud-mini-exit" id="mhud-exit">${tr("退出", "EXIT")}</button>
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
        // CRITICAL AUDIO GUARANTEE: mark campaign open FIRST so ReturnToLobby NEVER blips Lobby BGM!
        if (state.activeContext?.type === "license") {
          bridge.setCampaignOpen?.(true);
          bridge.returnToLobby?.();
          openLicense(state.selectedTier);
        } else if (state.activeContext?.type === "story") {
          bridge.setCampaignOpen?.(true);
          bridge.returnToLobby?.();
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

    if (titleEl) titleEl.textContent = data.title || missionKindLabel(data.kind, data.kindLabel);
    if (objEl) objEl.textContent = translateRuntimeText(data.objectiveText || "");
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
    if (data.coinsTotal > 0) {
      const reqPart = data.coinsRequired > 0 ? ` (${tr("达标", "GOAL")} ${data.coinsRequired})` : "";
      const metMark = data.coinsRequired > 0 && data.coinsCollected >= data.coinsRequired ? " ✓" : "";
      metricTxt = `${tr("金币", "COINS")} ${data.coinsCollected}/${data.coinsTotal}${reqPart}${metMark}`;
      metricWarn = data.coinsRequired > 0 && data.coinsCollected < data.coinsRequired;
    } else if (data.aimActive) {
      if (data.aimLockState === 2) {
        metricTxt = tr("🔥 已锁定！松开 Ctrl 发射", "🔥 LOCKED! RELEASE CTRL");
        metricWarn = true;
      } else if (data.aimLockState === 1) {
        metricTxt = tr("🎯 接近锁定... 继续瞄准", "🎯 IN RANGE... HOLD CTRL");
      } else {
        metricTxt = tr("🎯 瞄准中... 按住 Ctrl", "🎯 AIMING... HOLD CTRL");
      }
    } else if (data.incomingAlert) {
      metricTxt = tr("⚠️ 攻击来袭！快按 Ctrl 防御", "⚠️ INCOMING! PRESS CTRL SHIELD");
      metricWarn = true;
    } else if (data.targetsNeeded > 0) {
      metricTxt = `${data.kind === "drive_practice" ? tr("操控", "KEYS") : tr("目标", "HITS")} ${data.targetHits}/${data.targetsNeeded}`;
    } else if (data.specialDrill === "item_pickup") {
      metricTxt = data.itemsPickedUp > 0 ? tr("道具箱 ✓", "CUBE ✓") : tr("道具箱 0/1", "CUBE 0/1");
    } else if (data.specialDrill === "booster_use") {
      metricTxt = data.itemsUsed > 0 ? tr("加速 ✓", "BOOST ✓") : tr("加速 0/1", "BOOST 0/1");
    } else if (data.specialDrill === "shield_block") {
      metricTxt = data.shieldBlocked ? tr("护盾防御 ✓", "SHIELD ✓") : tr("等待攻击防御", "BLOCK ATTACK");
    } else if (data.specialDrill === "drift_boost_req") {
      metricTxt = data.driftBoostUsed ? tr("漂移加速 ✓", "DRIFT N2O ✓") : tr("漂移集气加速 0/1", "DRIFT N2O 0/1");
    } else if (data.kind === "delivery") {
      metricTxt = `${tr("碰撞", "HITS")} ${data.collisions}/${data.maxCollisions}`;
      metricWarn = data.collisions >= data.maxCollisions;
    } else if (data.kind === "checkpoint" && data.checkpointsTotal > 0) {
      metricTxt = `${tr("检查点", "CP")} ${data.checkpointIdx}/${data.checkpointsTotal}`;
    } else if (data.kind === "escape" && data.rivalGapM !== null) {
      metricTxt = `${tr("领先", "LEAD")} ${data.rivalGapM >= 0 ? "+" : ""}${data.rivalGapM.toFixed(1)}m`;
      metricWarn = Boolean(data.gapWarn);
    } else if (data.kind === "tracing" && data.rivalGapM !== null) {
      metricTxt = `${tr("距离", "GAP")} ${data.rivalGapM.toFixed(1)}m/${data.maxGapM.toFixed(0)}m`;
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
        hintEl.textContent = translateRuntimeText(data.hintBanner);
        hintEl.classList.remove("hidden");
      } else {
        hintEl.classList.add("hidden");
      }
    }

    if ((data.outcome === "passed" || data.outcome === "failed") && !state.resultShown) {
      if (state.activeMission?.missionId && data.missionId && data.missionId !== state.activeMission.missionId) {
        return;
      }
      state.resultShown = true;
      hudEl.classList.add("hidden");
      hudEl.dataset.builtId = "";
      showMissionResult(data);
    }
  }

  // ==========================================================================
  // 5. RESULT & DRIVER LICENSE ISSUANCE CEREMONY MODAL (Steel-Chrome Style)
  // ==========================================================================

  async function showMissionResult(hudData) {
    if (!resEl) return;
    const mySeq = episodeLoadSeq;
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
    if (mySeq !== episodeLoadSeq) return;

    if (serverResp?.licensePromoted || serverResp?.chapterNewlyCleared) {
      playSfx("/api/campaign_asset/sfx_etc/clear", 0.68);
    }

    if (passed && ctx?.type === "license" && state.licenseCatalog) {
      const wasPassed = Boolean(ctx.exam.passed);
      ctx.exam.passed = true;
      if (!wasPassed) {
        state.licenseCatalog.clearedCount = (state.licenseCatalog.clearedCount || 0) + 1;
      }
      if (finishMs > 0 && (!ctx.exam.bestTimeMs || finishMs < ctx.exam.bestTimeMs)) {
        ctx.exam.bestTimeMs = finishMs;
      }
      const idx = state.licenseCatalog.exams.findIndex((e) => e.id === ctx.exam.id);
      if (idx >= 0 && state.licenseCatalog.exams[idx + 1]) {
        state.licenseCatalog.exams[idx + 1].unlocked = true;
      }
    } else if (passed && ctx?.type === "story") {
      const wasCleared = Boolean(ctx.step.cleared);
      ctx.step.cleared = true;
      if (!wasCleared) {
        ctx.chapter.clearedCount = Math.min(
          ctx.chapter.totalSteps || 20,
          (ctx.chapter.clearedCount || 0) + 1,
        );
        if (ctx.chapter.clearedCount >= (ctx.chapter.totalSteps || 20)) {
          ctx.chapter.completed = true;
        }
        if (state.storyCatalog) {
          state.storyCatalog.clearedEpisodes = (state.storyCatalog.clearedEpisodes || 0) + 1;
        }
      }
      if (finishMs > 0 && (!ctx.step.bestTimeMs || finishMs < ctx.step.bestTimeMs)) {
        ctx.step.bestTimeMs = finishMs;
      }
      for (const s of ctx.chapter.steps || []) {
        if ((s.preIds || []).includes(ctx.step.stepId)) {
          s.unlocked = true;
        }
      }
    }

    let nextLabel = null;
    let onNext = null;
    if (passed && ctx?.type === "license" && state.licenseCatalog) {
      const idx = state.licenseCatalog.exams.findIndex((e) => e.id === ctx.exam.id);
      const nextExam = idx >= 0 ? state.licenseCatalog.exams[idx + 1] : null;
      if (nextExam) {
        const lnex = locExam(nextExam);
        const nextTierMeta = state.licenseCatalog.tiers.find((t) => t.tier === nextExam.tier);
        nextLabel = tr(`下一科目：${lnex.title} →`, `NEXT: ${lnex.title} →`);
        onNext = () => {
          state.selectedTier = nextExam.tier;
          state.selectedExamId = nextExam.id;
          const mCopy = {
            ...nextExam.mission,
            title: lnex.title,
            subtitle: nextTierMeta ? locTierName(nextTierMeta) : "",
            objectiveText: lnex.desc1,
            kindLabel: missionKindLabel(nextExam.mission?.kind, nextExam.kindLabel),
          };
          launchMission(mCopy, { type: "license", exam: nextExam, tierMeta: nextTierMeta });
        };
      }
    } else if (passed && ctx?.type === "story") {
      const nextStep =
        ctx.chapter.steps.find((s) => s.stepId === ctx.step.stepId + 1 && s.unlocked) ||
        ctx.chapter.steps.find((s) => s.stepId === ctx.step.stepId + 1) ||
        ctx.chapter.steps.find((s) => s.unlocked && !s.cleared && s.stepId !== ctx.step.stepId);
      if (nextStep) {
        nextStep.unlocked = true;
        const lns = locStep(ctx.chapter, nextStep);
        nextLabel = tr(`下一话：${lns.title} →`, `NEXT EP.${nextStep.stepId}: ${lns.title} →`);
        onNext = () => {
          state.selectedChapterName = ctx.chapter.name;
          state.selectedStepId = nextStep.stepId;
          startStoryEpisode(ctx.chapter, nextStep, {
            playCutscene: nextStep.hasCutscene && !nextStep.cleared,
            replayOnly: false,
          });
        };
      } else if (state.storyCatalog?.chapters) {
        const chIdx = state.storyCatalog.chapters.findIndex((c) => c.name === ctx.chapter.name);
        const nextCh = chIdx >= 0 ? state.storyCatalog.chapters[chIdx + 1] : null;
        if (nextCh) {
          const lnch = locChapter(nextCh);
          nextLabel = tr(`下一章：${lnch.title} →`, `NEXT CHAPTER: ${lnch.title} →`);
          onNext = () => {
            bridge.setCampaignOpen?.(true);
            bridge.returnToLobby?.();
            openStory(nextCh.name);
          };
        }
      }
    }

    const lch = ctx?.type === "story" ? locChapter(ctx.chapter) : null;
    const lstep = ctx?.type === "story" ? locStep(ctx.chapter, ctx.step) : null;
    const lex = ctx?.type === "license" ? locExam(ctx.exam) : null;

    const ceremonyHtml =
      passed && serverResp?.licensePromoted
        ? `<div class="mres-license-ceremony">
            <img src="/api/campaign_asset/license_badge/${Math.min(6, serverResp.newLicenseLevel)}?v=2" alt="" />
            <div>
              <div class="mres-ceremony-title">${tr(`恭喜晋升 · ${licenseLabel(serverResp.newLicenseLevel)}！`, `PROMOTED · ${licenseLabel(serverResp.newLicenseLevel).toUpperCase()}!`)}</div>
              <div class="mres-ceremony-sub">${tr("驾照徽章已同步至个人车手档案", "License badge synced to your rider profile")}</div>
            </div>
          </div>`
        : passed && serverResp?.chapterNewlyCleared
          ? `<div class="mres-license-ceremony">
              <img src="${ICON.trophy}" alt="" />
              <div>
                <div class="mres-ceremony-title">${tr("章节完全通关！+2000 金币 · +300 经验", "CHAPTER CLEARED! +2000 LUCCI · +300 RP")}</div>
                <div class="mres-ceremony-sub">${esc(lch?.title || "")} · 20/20</div>
              </div>
            </div>`
          : "";

    const coinSummary =
      hudData.coinsTotal > 0
        ? tr(
            ` · 本局收集金币 ${hudData.coinsCollected}/${hudData.coinsTotal}`,
            ` · Coins Collected ${hudData.coinsCollected}/${hudData.coinsTotal}`,
          )
        : "";
    const msgText = (passed
      ? ctx?.type === "license"
        ? (isZh() ? serverResp?.passMsg : lex?.passMsg) ||
          tr("表现出色，顺利通过考核！", "Outstanding driving — exam passed!")
        : tr(`成功完成「${lstep?.title || ""}」！`, `Episode "${lstep?.title || ""}" cleared!`)
      : translateRuntimeText(hudData.failReason) ||
        tr("距离成功仅差一步，调整节奏再试一次吧！", "So close! Adjust your line and try again!")) +
      (passed ? coinSummary : "");

    resEl.classList.remove("hidden");
    resEl.innerHTML = `
      <div class="mres-card ${passed ? "pass" : "fail"}">
        <div class="mres-banner">
          <div class="mres-verdict">${
            passed
              ? ctx?.type === "license"
                ? tr("科目通过", "EXAM PASSED")
                : tr("任务完成", "MISSION CLEAR")
              : tr("挑战失败", "TRY AGAIN")
          }</div>
          <div class="mres-sub">${esc(hudData.subtitle)} · ${esc(hudData.title)}</div>
          ${CHECKER_SVG}
        </div>
        <div class="mres-body">
          ${ceremonyHtml}
          <div class="mres-stats-grid">
            <div class="mres-stat-box">
              <div class="mres-stat-lbl">${tr("用时", "TIME")}</div>
              <div class="mres-stat-val">${fmtMs(finishMs)}${serverResp?.isNewBest ? " ✦" : ""}</div>
            </div>
            <div class="mres-stat-box">
              <div class="mres-stat-lbl">${tr("金币", "LUCCI")}</div>
              <div class="mres-stat-val mres-val-gold">+${serverResp?.lucciDelta || 0}</div>
            </div>
            <div class="mres-stat-box">
              <div class="mres-stat-lbl">${tr("经验", "RP")}</div>
              <div class="mres-stat-val mres-val-steel">+${serverResp?.rpDelta || 0}</div>
            </div>
          </div>
          <div class="mres-msg">${esc(msgText)}</div>
          <div class="mres-actions">
            ${nextLabel ? `<button class="cmp-btn cmp-btn-gold cmp-btn-lg" id="mres-next">${esc(nextLabel)}</button>` : ""}
            <button class="cmp-btn ${!nextLabel ? "cmp-btn-gold cmp-btn-lg" : "cmp-btn-steel"}" id="mres-retry">${tr("↻ 重试", "↻ RETRY")}</button>
            <button class="cmp-btn cmp-btn-chrome" id="mres-hub">${ctx?.type === "license" ? tr("驾照中心", "LICENSE") : tr("冒险地图", "STORY MAP")}</button>
            <button class="cmp-btn cmp-btn-chrome" id="mres-lobby">${tr("返回大厅", "LOBBY")}</button>
          </div>
        </div>
      </div>
    `;

    const lockResButtons = () => {
      resEl.querySelectorAll("button").forEach((b) => { b.disabled = true; });
    };

    resEl.querySelector("#mres-next")?.addEventListener("click", () => {
      lockResButtons();
      resEl.classList.add("hidden");
      resEl.innerHTML = "";
      onNext?.();
    });
    resEl.querySelector("#mres-retry")?.addEventListener("click", () => {
      lockResButtons();
      resEl.classList.add("hidden");
      resEl.innerHTML = "";
      if (state.activeMission && state.activeContext) {
        launchMission(state.activeMission, state.activeContext);
      }
    });
    resEl.querySelector("#mres-hub")?.addEventListener("click", () => {
      lockResButtons();
      resEl.classList.add("hidden");
      resEl.innerHTML = "";
      // CRITICAL AUDIO GUARANTEE: suppress Lobby BGM BEFORE returnToLobby!
      bridge.setCampaignOpen?.(true);
      bridge.returnToLobby?.();
      if (ctx?.type === "license") {
        openLicense(state.selectedTier);
      } else {
        openStory(ctx?.chapter?.name || null);
      }
    });
    resEl.querySelector("#mres-lobby")?.addEventListener("click", () => {
      lockResButtons();
      closeAllToLobby();
    });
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
        playBgm("/api/campaign_asset/bgm_single/2", 0.30);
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
    async setLang() {
      await ensureEnBundle();
      if (state.mode === "license") renderLicense();
      else if (state.mode === "story_chapters") renderStoryChapters();
      else if (state.mode === "story_map") renderStoryMap();
      else if (state.mode === "cutscene" && state.cutscene) renderCutsceneFrame(state.cutscene.idx);
    },
    syncAudioPrefs,
    getAudioDiag() {
      return {
        bgmPlaying: Boolean(bgmPlayer.src && !bgmPlayer.paused && !bgmPlayer.ended),
        bgmUrl: state.bgmUrl,
      };
    },
    handleMissionHud,
    closeAllToLobby,
  };
}
