(() => {
  // 1. Responsive Popover Navbar (Modern Web Guidance pattern)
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

  // 2. OS Install Switcher (commands live in HTML data-* attributes)
  const osBtns = Array.from(document.querySelectorAll('.os-btn[data-os]'));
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

  // 3. Multi-Group Accessible Tabs (Modern Web Guidance pattern)
  document.querySelectorAll('[role="tablist"]').forEach((tablist) => {
    const frame = tablist.closest('.tabs-frame') || document;
    const tabs = Array.from(tablist.querySelectorAll('[role="tab"]'));
    const panels = Array.from(frame.querySelectorAll('[role="tabpanel"]'));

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

    tablist.addEventListener('keydown', (e) => {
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

    if (tabs.length > 0 && !CSS.supports('animation-timeline', 'scroll()')) {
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
  });

  // 4. Copy buttons across Hero, Examples, and Install Card
  async function writeClipboard(text) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.setAttribute('readonly', '');
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      let ok = false;
      try {
        ok = document.execCommand('copy');
      } catch {
        ok = false;
      }
      ta.remove();
      return ok;
    }
  }

  document.querySelectorAll('[data-copy], [data-copy-target]').forEach((btn) => {
    const labelEl = btn.querySelector('.copy-state') || (btn.classList.contains('copy-btn') ? btn : null);
    const defaultLabel = labelEl ? (labelEl.textContent || 'Copy') : '';
    let resetTimer = null;

    btn.addEventListener('click', async () => {
      const targetId = btn.getAttribute('data-copy-target');
      const text = targetId
        ? document.getElementById(targetId)?.textContent?.trim() || ''
        : btn.getAttribute('data-copy') || '';
      if (!text) return;

      const copied = await writeClipboard(text);
      window.clearTimeout(resetTimer);

      if (btn.classList.contains('hero-copy-btn')) {
        const liveEl = btn.querySelector('.copy-live');
        if (copied) {
          btn.classList.add('is-copied');
          if (liveEl) liveEl.textContent = 'Install command copied';
          resetTimer = window.setTimeout(() => {
            btn.classList.remove('is-copied');
            if (liveEl) liveEl.textContent = '';
          }, 2000);
        }
        return;
      }

      if (labelEl) {
        labelEl.textContent = copied ? 'Copied' : 'Ready';
        resetTimer = window.setTimeout(() => {
          labelEl.textContent = defaultLabel;
        }, 1500);
      }
    });
  });

  // 5. Syntax colors for Rust (default) and shell (data-lang="sh")
  function escapeHtml(s) {
    return s
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;');
  }

  // Each rule: [class, pattern]. The first rule that matches at a position wins.
  const rustRules = [
    ['com', /\/\/[^\n]*/],
    ['str', /b?"(?:\\[\s\S]|[^"\\])*"|'(?:\\.|[^'\\])'/],
    ['mac', /\b[a-z_]\w*!(?!=)/],
    ['num', /\b\d[\d_]*(?:\.\d+)?(?:usize|[iu](?:8|16|32|64)|f(?:32|64))?\b/],
    ['kw', /\b(?:let|mut|fn|for|in|if|else|match|pub|use|return|async|await|struct|enum|impl|true|false|as|const|ref|move|while|loop)\b/],
    ['ty', /\b(?:[A-Z]\w*|usize|isize|[iu](?:8|16|32|64)|f32|f64|bool|str|char)\b/],
    ['fn', /\b[a-z_]\w*(?=\()/],
  ];
  const shellRules = [
    ['com', /(?<=^|\s)#[^\n]*/],
    ['str', /'[^']*'|"(?:\\[\s\S]|[^"\\])*"/],
    ['mac', /<[^<>\n]+>/],
    ['ty', /(?<=^|[\s[(|])--?(?:[A-Za-z][\w-]*)?(?=[\s=\]|)]|$)/],
    ['num', /(?<=\s)\d+[a-z]?(?=\s|$)/],
    ['fn', /^[\w.-]+/],
  ];

  function highlight(src, rules) {
    const re = new RegExp(rules.map(([, r]) => `(${r.source})`).join('|'), 'gm');
    let out = '';
    let last = 0;
    for (const m of src.matchAll(re)) {
      const cls = rules[m.slice(1).findIndex((g) => g !== undefined)][0];
      let html = escapeHtml(m[0]);
      // Format placeholders such as {log} or {} inside Rust strings.
      if (cls === 'str' && rules === rustRules) {
        html = html.replace(/\{\w*(?::[\w.#?]*)?\}/g, '<span class="hl-esc">$&</span>');
      }
      out += `${escapeHtml(src.slice(last, m.index))}<span class="hl-${cls}">${html}</span>`;
      last = m.index + m[0].length;
    }
    return out + escapeHtml(src.slice(last));
  }

  document.querySelectorAll('pre.code-block code').forEach((el) => {
    el.innerHTML = highlight(el.textContent || '', el.dataset.lang === 'sh' ? shellRules : rustRules);
  });

  // 6. Open any <details> that is (or wraps) the target of an in-page link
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

  document.addEventListener('click', (e) => {
    const link = e.target instanceof Element ? e.target.closest('a[href^="#"]') : null;
    if (link) openHashTarget(link.hash);
  });

  window.addEventListener('hashchange', () => openHashTarget(location.hash)?.scrollIntoView());
  openHashTarget(location.hash)?.scrollIntoView();
})();
