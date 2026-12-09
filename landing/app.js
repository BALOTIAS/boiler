(() => {
  // 1. Two-state color-scheme toggle synced with <meta name="color-scheme">
  const meta = document.querySelector('meta[name="color-scheme"]');
  const themeBtn = document.getElementById('theme-toggle');
  const systemDark = window.matchMedia('(prefers-color-scheme: dark)');

  function getSavedScheme() {
    try {
      const v = localStorage.getItem('color-scheme');
      return v === 'light' || v === 'dark' ? v : null;
    } catch {
      return null;
    }
  }

  function saveScheme(val) {
    try {
      if (val) localStorage.setItem('color-scheme', val);
      else localStorage.removeItem('color-scheme');
    } catch {
      // Ignore storage failures in restricted contexts
    }
  }

  function getEffectiveScheme() {
    const attr = meta?.getAttribute('content');
    if (attr === 'light' || attr === 'dark') return attr;
    return systemDark.matches ? 'dark' : 'light';
  }

  function syncThemeLabel() {
    if (!themeBtn) return;
    const eff = getEffectiveScheme();
    const nextLabel = eff === 'dark' ? 'Switch to light theme' : 'Switch to dark theme';
    themeBtn.setAttribute('aria-label', nextLabel);
    themeBtn.setAttribute('title', nextLabel);
  }

  themeBtn?.addEventListener('click', () => {
    const current = getEffectiveScheme();
    const target = current === 'dark' ? 'light' : 'dark';
    const sys = systemDark.matches ? 'dark' : 'light';
    if (target === sys) {
      meta?.setAttribute('content', 'light dark');
      saveScheme(null);
    } else {
      meta?.setAttribute('content', target);
      saveScheme(target);
    }
    syncThemeLabel();
  });

  systemDark.addEventListener('change', () => {
    syncThemeLabel();
  });

  window.addEventListener('storage', (e) => {
    if (e.key !== 'color-scheme') return;
    const saved = getSavedScheme();
    meta?.setAttribute('content', saved || 'light dark');
    syncThemeLabel();
  });

  syncThemeLabel();

  // 2. Responsive Navbar (Modern Web Guidance popover + ResizeObserver pattern)
  const header = document.querySelector('.site-header');
  const headerInner = document.querySelector('.header-inner');
  const menuBtn = document.getElementById('menu-btn');
  const siteMenu = document.getElementById('site-menu');

  let lastMeasuredHeaderWidth = 0;

  function updateNavLayout(forceMeasure = false) {
    if (!header || !headerInner || !siteMenu) return;
    const currentWidth = headerInner.clientWidth;
    const currentlyWide = header.classList.contains('is-wide');
    if (!forceMeasure && !currentlyWide && currentWidth <= lastMeasuredHeaderWidth) {
      return;
    }

    const wasOpen = siteMenu.matches(':popover-open');
    if (wasOpen) {
      siteMenu.hidePopover();
    }

    header.classList.add('is-measuring');
    header.classList.add('is-wide');
    siteMenu.removeAttribute('popover');

    const fitsInline = headerInner.scrollWidth <= headerInner.clientWidth + 1;
    lastMeasuredHeaderWidth = headerInner.clientWidth;

    if (fitsInline) {
      header.classList.add('is-wide');
      siteMenu.removeAttribute('popover');
    } else {
      header.classList.remove('is-wide');
      siteMenu.setAttribute('popover', 'auto');
      if (wasOpen) {
        siteMenu.showPopover();
      }
    }

    requestAnimationFrame(() => {
      header.classList.remove('is-measuring');
    });
  }

  if (headerInner && siteMenu && 'ResizeObserver' in window) {
    const ro = new ResizeObserver(() => updateNavLayout(false));
    ro.observe(headerInner);
    ro.observe(siteMenu);
  }
  updateNavLayout(true);

  siteMenu?.addEventListener('toggle', (e) => {
    const isOpen = e.newState === 'open';
    menuBtn?.setAttribute('aria-expanded', String(isOpen));
  });

  siteMenu?.querySelectorAll('a').forEach((link) => {
    link.addEventListener('click', () => {
      if (siteMenu.matches(':popover-open')) {
        siteMenu.hidePopover();
      }
    });
  });

  // 3. Hero OS Install Switcher (commands live in HTML data-* attributes)
  const osBtns = Array.from(document.querySelectorAll('.cli-mode-btn[data-os]'));
  const installPrompt = document.getElementById('install-prompt');
  const cmdDisplay = document.getElementById('quickstart-cmd-display');
  const cmdCaption = document.getElementById('quickstart-caption');
  const quickCopyBtn = document.getElementById('quickstart-copy-btn');

  function selectInstallOs(btn) {
    const cmd = btn.dataset.cmd || '';
    const prompt = btn.dataset.prompt || '$';
    const caption = btn.dataset.caption || '';

    osBtns.forEach((b) => {
      b.setAttribute('aria-pressed', String(b === btn));
    });
    if (installPrompt) installPrompt.textContent = prompt;
    if (cmdDisplay) cmdDisplay.textContent = cmd;
    if (cmdCaption) cmdCaption.textContent = caption;
    if (quickCopyBtn) {
      quickCopyBtn.setAttribute('data-copy', cmd);
      quickCopyBtn.setAttribute('aria-label', `Copy ${btn.textContent?.trim() || 'install'} command`);
    }
  }

  osBtns.forEach((btn) => {
    btn.addEventListener('click', () => selectInstallOs(btn));
  });

  if (osBtns.length > 0) {
    const ua = navigator.userAgent || '';
    const detectedOs = /Windows/i.test(ua)
      ? 'windows'
      : /Linux/i.test(ua) && !/Android/i.test(ua)
        ? 'linux'
        : 'macos';
    const initialBtn = osBtns.find((b) => b.dataset.os === detectedOs);
    if (initialBtn) selectInstallOs(initialBtn);
  }

  // 4. Accessible Tabs (selection follows focus, beforematch, IntersectionObserver fade fallback)
  const tablist = document.querySelector('[role="tablist"]');
  const tabs = Array.from(document.querySelectorAll('[role="tab"]'));
  const panels = Array.from(document.querySelectorAll('[role="tabpanel"]'));

  function selectTab(nextTab, { focus = false } = {}) {
    const nextId = nextTab.id;
    tabs.forEach((tab) => {
      const selected = tab === nextTab;
      tab.setAttribute('aria-selected', String(selected));
      tab.toggleAttribute('focusgroupstart', selected);
    });

    panels.forEach((panel) => {
      const match = panel.getAttribute('aria-labelledby') === nextId;
      if (match) {
        panel.removeAttribute('hidden');
        panel.setAttribute('tabindex', '0');
      } else {
        panel.setAttribute('hidden', 'until-found');
        panel.removeAttribute('tabindex');
      }
    });

    nextTab.scrollIntoView({ block: 'nearest', inline: 'nearest', container: 'nearest' });
    if (focus) nextTab.focus();
  }

  tabs.forEach((tab) => {
    tab.addEventListener('click', () => selectTab(tab));
    tab.addEventListener('focus', () => selectTab(tab));
  });

  tablist?.addEventListener('keydown', (e) => {
    if (Object.hasOwn(HTMLElement.prototype, 'focusGroup')) return;
    const idx = tabs.indexOf(document.activeElement);
    if (idx === -1) return;

    let nextIdx = null;
    if (e.key === 'ArrowRight') nextIdx = (idx + 1) % tabs.length;
    else if (e.key === 'ArrowLeft') nextIdx = (idx - 1 + tabs.length) % tabs.length;
    else if (e.key === 'Home') nextIdx = 0;
    else if (e.key === 'End') nextIdx = tabs.length - 1;

    if (nextIdx !== null) {
      e.preventDefault();
      selectTab(tabs[nextIdx], { focus: true });
    }
  });

  panels.forEach((panel) => {
    panel.addEventListener('beforematch', () => {
      const owner = tabs.find((t) => t.id === panel.getAttribute('aria-labelledby'));
      if (owner) selectTab(owner);
    });
  });

  if (tablist && tabs.length > 0 && !CSS.supports('animation-timeline', 'scroll()')) {
    const first = tabs[0];
    const last = tabs[tabs.length - 1];
    const fadeObserver = new IntersectionObserver(
      (entries) => {
        for (const { target, intersectionRatio } of entries) {
          tablist.classList.toggle(
            target === first ? 'more-start' : 'more-end',
            intersectionRatio < 1
          );
        }
      },
      { root: tablist, threshold: 1, rootMargin: '1px' }
    );
    fadeObserver.observe(first);
    fadeObserver.observe(last);
  }

  // 5. Copy buttons across Quickstart, Examples, and Install blocks
  document.querySelectorAll('.copy-btn').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const targetId = btn.getAttribute('data-copy-target');
      const text = targetId
        ? document.getElementById(targetId)?.textContent?.trim() || ''
        : btn.getAttribute('data-copy') || '';
      if (!text) return;

      const labelEl = btn.querySelector('.copy-state') || btn;
      const prev = labelEl.textContent;
      try {
        await navigator.clipboard.writeText(text);
        labelEl.textContent = 'Copied';
      } catch {
        labelEl.textContent = 'Ready';
      }
      window.setTimeout(() => {
        labelEl.textContent = prev || 'Copy';
      }, 1500);
    });
  });

  // 6. Single-pass Rust syntax highlighter (zero dependencies, XSS-safe)
  function escapeHtml(s) {
    return s
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;');
  }

  function highlightRust(src) {
    const tokenRe = /(\/\/[^\n]*|b?"(?:\\.|[^"\\])*"|\b[a-z_][a-z0-9_]*!|\b(?:let|mut|fn|for|in|if|else|match|pub|use|return|async|await|struct|enum|impl|true|false|as|const|ref|move|while|loop)\b|\b[A-Z][A-Za-z0-9_]*\b|\b\d+(?:\.\d+)?(?:usize|u64|i64|i32|f64|u8)?\b|\b[a-z_][a-z0-9_]*(?=\s*\())/g;
    let out = '';
    let last = 0;
    for (const m of src.matchAll(tokenRe)) {
      const idx = m.index ?? 0;
      if (idx > last) {
        out += escapeHtml(src.slice(last, idx));
      }
      const tok = m[0];
      let cls = 'hl-fn';
      if (tok.startsWith('//')) cls = 'hl-com';
      else if (tok.startsWith('"') || tok.startsWith('b"')) cls = 'hl-str';
      else if (tok.endsWith('!')) cls = 'hl-mac';
      else if (/^(let|mut|fn|for|in|if|else|match|pub|use|return|async|await|struct|enum|impl|true|false|as|const|ref|move|while|loop)$/.test(tok)) cls = 'hl-kw';
      else if (/^[A-Z]/.test(tok)) cls = 'hl-ty';
      else if (/^\d/.test(tok)) cls = 'hl-num';
      out += `<span class="${cls}">${escapeHtml(tok)}</span>`;
      last = idx + tok.length;
    }
    if (last < src.length) {
      out += escapeHtml(src.slice(last));
    }
    return out;
  }

  document.querySelectorAll('pre.code-block code').forEach((el) => {
    if (el.hasAttribute('data-no-highlight') || el.children.length > 0) return;
    el.innerHTML = highlightRust(el.textContent || '');
  });

  // 7. Open any <details> that is (or wraps) the target of an in-page link
  function openHashTarget(hash) {
    let target = null;
    try {
      target = hash.length > 1 ? document.getElementById(decodeURIComponent(hash.slice(1))) : null;
    } catch {
      return null;
    }
    let opened = false;
    for (let d = target?.closest('details'); d; d = d.parentElement?.closest('details')) {
      if (!d.open) {
        d.open = true;
        opened = true;
      }
    }
    return opened ? target : null;
  }

  // Runs before the default navigation, so the browser scrolls to the already open target
  document.addEventListener('click', (e) => {
    const link = e.target instanceof Element ? e.target.closest('a[href^="#"]') : null;
    if (link) openHashTarget(link.hash);
  });

  // Direct loads and back/forward: the browser scrolled before we opened, so scroll again
  window.addEventListener('hashchange', () => openHashTarget(location.hash)?.scrollIntoView());
  openHashTarget(location.hash)?.scrollIntoView();

  // 8. Interactive Preheated Core vs. Cold Start Pipeline
  const thermalBox = document.getElementById('boiler-thermal');
  const thermalPills = Array.from(document.querySelectorAll('.thermal-pill'));
  const thermalReplayBtn = document.getElementById('thermal-replay-btn');
  const fastTimeEl = document.getElementById('thermal-fast-time');
  const slowTimeEl = document.getElementById('thermal-slow-time');
  const fastStatusEl = document.getElementById('thermal-fast-status');
  const slowStatusEl = document.getElementById('thermal-slow-status');

  const fastPath = document.getElementById('thermal-path-fast');
  const slowPath = document.getElementById('thermal-path-slow');
  const fastMarker = document.getElementById('thermal-fast-marker');
  const slowMarker = document.getElementById('thermal-slow-marker');

  const originSubEl = document.getElementById('thermal-origin-sub');
  const destSubEl = document.getElementById('thermal-dest-sub');
  const fastCalloutEl = document.getElementById('thermal-fast-callout');
  const stopEls = [
    document.getElementById('thermal-stop-1'),
    document.getElementById('thermal-stop-2'),
    document.getElementById('thermal-stop-3')
  ];
  const stopLabelEls = [
    document.getElementById('thermal-stop-label-1'),
    document.getElementById('thermal-stop-label-2'),
    document.getElementById('thermal-stop-label-3')
  ];

  const rcptSlowTag = document.getElementById('rcpt-slow-tag');
  const rcptFastTag = document.getElementById('rcpt-fast-tag');
  const rcptSlowRows = [
    [document.getElementById('rcpt-slow-k1'), document.getElementById('rcpt-slow-v1')],
    [document.getElementById('rcpt-slow-k2'), document.getElementById('rcpt-slow-v2')],
    [document.getElementById('rcpt-slow-k3'), document.getElementById('rcpt-slow-v3')]
  ];
  const rcptFastRows = [
    [document.getElementById('rcpt-fast-k1'), document.getElementById('rcpt-fast-v1')],
    [document.getElementById('rcpt-fast-k2'), document.getElementById('rcpt-fast-v2')],
    [document.getElementById('rcpt-fast-k3'), document.getElementById('rcpt-fast-v3')]
  ];
  const thermalTakeawayEl = document.getElementById('thermal-takeaway');

  const THERMAL_SCENARIOS = {
    audit: {
      originSub: '5 task session',
      destSub: '36/36 verified',
      fastCallout: 'HOT 100°C: Direct SQL & compact logs',
      slowStops: ['1. Install packages', '2. Write fragile scripts', '3. Reread huge logs'],
      slowTotal: 285.7,
      fastTotal: 120.9,
      unit: 's',
      decimals: 1,
      slowTag: 'COLD 20°C',
      fastTag: '84.5% lower bill',
      slowRows: [
        ['Model required', 'Flagship (Fable)'],
        ['Time to finish', '285.7 s'],
        ['Session bill', '$3.30']
      ],
      fastRows: [
        ['Model needed', 'Fast tier (Sonnet)'],
        ['Time to finish', '120.9 s (2.4x faster)'],
        ['Session bill', '$0.51']
      ],
      takeaway: 'Preheated queries and compact output let a lighter model finish the exact same 5 task workflow in under half the time for 84.5% less.'
    },
    docs: {
      originSub: '50k row sheet',
      destSub: 'Grouped totals',
      fastCallout: 'HOT 100°C: Stays warm in RAM SQLite',
      slowStops: ['1. Boot Python', '2. Reopen & parse file', '3. Loop every row'],
      slowTotal: 49.60,
      fastTotal: 9.55,
      unit: 'ms',
      decimals: 2,
      slowTag: 'COLD 20°C',
      fastTag: '5.2x faster',
      slowRows: [
        ['Across turns', 'Reparses file each turn'],
        ['Query latency', '49.60 ms'],
        ['Extra libraries', 'pandas or csv script']
      ],
      fastRows: [
        ['Across turns', 'Loaded once in RAM'],
        ['Query latency', '9.55 ms (5.2x faster)'],
        ['Extra libraries', 'None (built in)']
      ],
      takeaway: 'Spreadsheets, CSVs, and PDFs stay preheated inside resident SQLite so every follow up question answers directly in milliseconds.'
    },
    logs: {
      originSub: '500k log rows',
      destSub: 'Top counts ready',
      fastCallout: 'HOT 100°C: All CPU cores, native speed',
      slowStops: ['1. Start interpreter', '2. Parse line by line', '3. Hash on 1 core'],
      slowTotal: 2625.4,
      fastTotal: 179.6,
      unit: 'ms',
      decimals: 1,
      slowTag: 'COLD 20°C',
      fastTag: '14.6x faster',
      slowRows: [
        ['Execution', 'Single CPU thread'],
        ['Runtime (500k rows)', '2,625.4 ms'],
        ['Startup cost', 'Interpreter every run']
      ],
      fastRows: [
        ['Execution', 'Parallel across all cores'],
        ['Runtime (500k rows)', '179.6 ms (14.6x faster)'],
        ['Startup cost', 'Zero (preheated core)']
      ],
      takeaway: 'Heavy log and record files split automatically across every CPU core without writing boilerplate or waiting on Python loops.'
    },
    tests: {
      originSub: '120 test checks',
      destSub: 'Exact failure only',
      fastCallout: 'HOT 100°C: Compacts chatter in 10.8 ms',
      slowStops: ['1. 120 passing lines', '2. 60 repeat warnings', '3. Full log rebilled'],
      slowTotal: 7803,
      fastTotal: 256,
      unit: 'B',
      decimals: 0,
      slowTag: 'COLD 20°C',
      fastTag: '96.7% less noise',
      slowRows: [
        ['Output sent to AI', '7,803 bytes'],
        ['Noise included', '120 passes + 60 warnings'],
        ['Extra context cost', '~1,886 wasted tokens']
      ],
      fastRows: [
        ['Output sent to AI', '256 bytes'],
        ['Failure preserved', 'Exact failing trace kept'],
        ['Noise trimmed', '96.7% cut (rtk friendly)']
      ],
      takeaway: 'Repetitive build and test chatter shrinks automatically before entering chat history while keeping full logs safely on disk.'
    }
  };

  let activeScenarioKey = 'audit';
  let thermalRafId = 0;

  function formatThermalMeasure(val, spec) {
    if (spec.decimals === 0) {
      return `${Math.round(val).toLocaleString('en-US')} ${spec.unit}`;
    }
    return `${val.toFixed(spec.decimals)} ${spec.unit}`;
  }

  // Exact vertex fractions on M 88 138 L 254 196 L 420 196 L 586 196 L 752 138
  function mapColdRouteFraction(raw) {
    if (raw <= 0.175) return (raw / 0.175) * 0.2572;
    if (raw <= 0.275) return 0.2572;
    if (raw <= 0.45) return 0.2572 + ((raw - 0.275) / 0.175) * 0.2428;
    if (raw <= 0.55) return 0.5000;
    if (raw <= 0.725) return 0.5000 + ((raw - 0.55) / 0.175) * 0.2428;
    if (raw <= 0.825) return 0.7428;
    return 0.7428 + ((raw - 0.825) / 0.175) * 0.2572;
  }

  function placeProbe(pathEl, markerEl, len, frac, rotateWithTangent) {
    if (!pathEl || !markerEl || !len) return;
    const clamped = Math.max(0, Math.min(1, frac));
    const dist = clamped * len;
    const p = pathEl.getPointAtLength(dist);
    if (rotateWithTangent) {
      const ahead = pathEl.getPointAtLength(Math.min(len, dist + 2));
      const behind = pathEl.getPointAtLength(Math.max(0, dist - 2));
      const deg = (Math.atan2(ahead.y - behind.y, ahead.x - behind.x) * 180) / Math.PI;
      markerEl.setAttribute('transform', `translate(${p.x.toFixed(1)} ${p.y.toFixed(1)}) rotate(${deg.toFixed(1)})`);
    } else {
      markerEl.setAttribute('transform', `translate(${p.x.toFixed(1)} ${p.y.toFixed(1)})`);
    }
  }

  function applyScenarioCopy(spec) {
    if (originSubEl) originSubEl.textContent = spec.originSub;
    if (destSubEl) destSubEl.textContent = spec.destSub;
    if (fastCalloutEl) fastCalloutEl.textContent = spec.fastCallout;
    stopLabelEls.forEach((el, idx) => {
      if (el && spec.slowStops[idx]) el.textContent = spec.slowStops[idx];
    });
    if (rcptSlowTag) rcptSlowTag.textContent = spec.slowTag;
    if (rcptFastTag) rcptFastTag.textContent = spec.fastTag;
    spec.slowRows.forEach(([k, v], i) => {
      if (rcptSlowRows[i]?.[0]) rcptSlowRows[i][0].textContent = k;
      if (rcptSlowRows[i]?.[1]) rcptSlowRows[i][1].textContent = v;
    });
    spec.fastRows.forEach(([k, v], i) => {
      if (rcptFastRows[i]?.[0]) rcptFastRows[i][0].textContent = k;
      if (rcptFastRows[i]?.[1]) rcptFastRows[i][1].textContent = v;
    });
    if (thermalTakeawayEl) thermalTakeawayEl.textContent = spec.takeaway;
  }

  function setChamberStates(slowFrac) {
    const thresholds = [0.252, 0.495, 0.738];
    stopEls.forEach((el, i) => {
      el?.classList.toggle('is-hit', slowFrac >= thresholds[i]);
    });
  }

  function runThermalCycle(key, instant = false) {
    if (!thermalBox || !fastPath || !slowPath) return;
    activeScenarioKey = THERMAL_SCENARIOS[key] ? key : 'audit';
    const spec = THERMAL_SCENARIOS[activeScenarioKey];
    if (thermalRafId) cancelAnimationFrame(thermalRafId);

    thermalPills.forEach((pill) => {
      pill.setAttribute('aria-pressed', String(pill.dataset.scenario === activeScenarioKey));
    });
    applyScenarioCopy(spec);

    const fastLen = fastPath.getTotalLength();
    const slowLen = slowPath.getTotalLength();
    fastPath.style.strokeDasharray = `${fastLen}`;
    slowPath.style.strokeDasharray = `${slowLen}`;

    const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (instant || reducedMotion) {
      thermalBox.classList.remove('is-heating-fast');
      fastPath.style.strokeDashoffset = '0';
      slowPath.style.strokeDashoffset = '0';
      placeProbe(fastPath, fastMarker, fastLen, 1, true);
      placeProbe(slowPath, slowMarker, slowLen, 1, false);
      setChamberStates(1);
      if (fastTimeEl) fastTimeEl.textContent = formatThermalMeasure(spec.fastTotal, spec);
      if (slowTimeEl) slowTimeEl.textContent = formatThermalMeasure(spec.slowTotal, spec);
      if (fastStatusEl) {
        fastStatusEl.textContent = 'Ready';
        fastStatusEl.classList.add('is-win');
      }
      if (slowStatusEl) slowStatusEl.textContent = 'Finished';
      return;
    }

    const SLOW_MS = 2800;
    const fastRatio = Math.max(0.18, Math.min(0.48, spec.fastTotal / spec.slowTotal));
    const FAST_MS = Math.round(SLOW_MS * fastRatio);
    const t0 = performance.now();

    thermalBox.classList.add('is-heating-fast');
    setChamberStates(0);
    if (fastStatusEl) {
      fastStatusEl.textContent = 'Hot path';
      fastStatusEl.classList.remove('is-win');
    }
    if (slowStatusEl) slowStatusEl.textContent = 'Cold start';

    const tick = (now) => {
      const elapsed = now - t0;
      const fProg = Math.min(1, elapsed / FAST_MS);
      const sRaw = Math.min(1, elapsed / SLOW_MS);
      const sFrac = mapColdRouteFraction(sRaw);

      fastPath.style.strokeDashoffset = `${(fastLen * (1 - fProg)).toFixed(1)}`;
      slowPath.style.strokeDashoffset = `${(slowLen * (1 - sFrac)).toFixed(1)}`;
      placeProbe(fastPath, fastMarker, fastLen, fProg, true);
      placeProbe(slowPath, slowMarker, slowLen, sFrac, false);
      setChamberStates(sFrac);

      if (fastTimeEl) fastTimeEl.textContent = formatThermalMeasure(spec.fastTotal * fProg, spec);
      if (slowTimeEl) slowTimeEl.textContent = formatThermalMeasure(spec.slowTotal * sRaw, spec);

      if (fProg >= 1) {
        thermalBox.classList.remove('is-heating-fast');
        if (fastStatusEl) {
          fastStatusEl.textContent = 'Ready';
          fastStatusEl.classList.add('is-win');
        }
      }

      if (sRaw < 1) {
        if (slowStatusEl) {
          if (sFrac >= 0.738) slowStatusEl.textContent = 'Wrapping up';
          else if (sFrac >= 0.495) slowStatusEl.textContent = 'Stall 3';
          else if (sFrac >= 0.252) slowStatusEl.textContent = 'Stall 2';
          else slowStatusEl.textContent = 'Stall 1';
        }
        thermalRafId = requestAnimationFrame(tick);
      } else {
        if (slowStatusEl) slowStatusEl.textContent = 'Finished';
      }
    };

    fastPath.style.strokeDashoffset = `${fastLen}`;
    slowPath.style.strokeDashoffset = `${slowLen}`;
    placeProbe(fastPath, fastMarker, fastLen, 0, true);
    placeProbe(slowPath, slowMarker, slowLen, 0, false);
    thermalRafId = requestAnimationFrame(tick);
  }

  if (thermalBox && fastPath && slowPath) {
    thermalPills.forEach((pill) => {
      pill.addEventListener('click', () => runThermalCycle(pill.dataset.scenario || 'audit', false));
    });
    thermalReplayBtn?.addEventListener('click', () => runThermalCycle(activeScenarioKey, false));

    let playedThermalOnScroll = false;
    if ('IntersectionObserver' in window) {
      const io = new IntersectionObserver(
        (entries) => {
          if (entries.some((e) => e.isIntersecting) && !playedThermalOnScroll) {
            playedThermalOnScroll = true;
            runThermalCycle(activeScenarioKey, false);
            io.disconnect();
          }
        },
        { threshold: 0.3 }
      );
      io.observe(thermalBox);
    } else {
      runThermalCycle(activeScenarioKey, true);
    }
  }
})();
