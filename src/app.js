'use strict';
/* trace — front end. No bundler, no framework.
   Runs inside Tauri (real recording) or in a plain browser (demo backend, for design work). */
(() => {
  const TAU = Math.PI * 2;
  const $ = (s, r = document) => r.querySelector(s);
  const T = window.__TAURI__;
  const IS_APP = !!(T && T.core);
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
  const lerp = (a, b, k) => a + (b - a) * k;
  const store = {
    get(k, d) { try { const v = localStorage.getItem(k); return v == null ? d : JSON.parse(v); } catch { return d; } },
    set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* storage can be unavailable */ } },
  };

  /* ------------------------------------------------------------------ i18n */
  const I18N = {
    en: {
      ready: 'Ready', countdown: 'Get ready', recording: 'Recording', playing: 'Replaying',
      libTitle: 'Traces', speed: 'Speed', repeat: 'Repeat', delay: 'Delay', sec: 's',
      replay: 'Replay', stop: 'Stop', kRec: 'Record / stop', kPlay: 'Replay', kStop: 'Stop all',
      emptyLib: 'Nothing here yet.\nPress F8, move your mouse,\nthen press F8 again.',
      hintIdle: 'Your path will grow here', hintPick: 'Pick a trace to see its path',
      clicks: n => `${n} click${n === 1 ? '' : 's'}`, none: 'No trace selected',
      saved: 'Trace saved', empty: 'Nothing was captured', sure: 'Sure?', del: 'Delete', rename: 'Rename',
      playOne: 'Replay this trace', count: n => `${n}`,
    },
    ar: {
      ready: 'جاهز', countdown: 'استعد', recording: 'جارٍ التسجيل', playing: 'جارٍ التشغيل',
      libTitle: 'التسجيلات', speed: 'السرعة', repeat: 'التكرار', delay: 'العدّ التنازلي', sec: 'ث',
      replay: 'إعادة', stop: 'إيقاف', kRec: 'تسجيل / إيقاف', kPlay: 'إعادة التنفيذ', kStop: 'إيقاف الكل',
      emptyLib: 'مفيش تسجيلات لسه.\nاضغط F8 وحرّك الماوس،\nوبعدين F8 تاني.',
      hintIdle: 'مسار الماوس هيتكوّن هنا', hintPick: 'اختار تسجيل عشان تشوف مساره',
      clicks: n => `${n.toLocaleString('ar-EG')} نقرة`, none: 'مفيش تسجيل مختار',
      saved: 'اتحفظ التسجيل', empty: 'مفيش حاجة اتسجلت', sure: 'متأكد؟', del: 'حذف', rename: 'تغيير الاسم',
      playOne: 'شغّل التسجيل ده', count: n => n.toLocaleString('ar-EG'),
    },
  };
  let lang = store.get('trace.lang', 'ar');
  const t = k => I18N[lang][k];

  /* ------------------------------------------------------------------ backend (Tauri or demo) */
  const SCR = { w: Math.round(screen.width * (devicePixelRatio || 1)), h: Math.round(screen.height * (devicePixelRatio || 1)) };

  function demoBackend() {
    const subs = {};
    const emit = (n, p) => (subs[n] || []).forEach(f => f(p));
    let mode = 'idle', cancel = false, sel = null, opts = { speed: 1, repeat: 1, delayS: 3 }, cap = null;

    const sleep = ms => new Promise(r => setTimeout(r, ms));
    const setMode = m => { mode = m; emit('trace:state', m); };

    function demo(name, seed, ago) {
      const ev = []; const W = SCR.w, H = SCR.h;
      const dur = 3600 + seed * 900; let t = 0;
      const f = u => ({
        x: W * (.5 + .36 * Math.sin(u * TAU * (1 + seed * .4) + seed) * (1 - .25 * u) + .08 * Math.sin(u * TAU * 5)),
        y: H * (.5 + .32 * Math.sin(u * TAU * (1.5 + seed * .3) + seed * 2) * Math.cos(u * 2 + seed)),
      });
      for (; t <= dur; t += 16) { const p = f(t / dur); ev.push({ t, k: 'move', x: p.x, y: p.y }); }
      [.28, .55, .83].forEach((u, i) => {
        const tt = Math.round(u * dur); ev.push({ t: tt + 1, k: 'down', b: i === 1 ? 'right' : 'left' }, { t: tt + 70, k: 'up', b: i === 1 ? 'right' : 'left' });
      });
      ev.sort((a, b) => a.t - b.t);
      return { version: 1, id: 'demo' + seed, name, created_ms: Date.now() - ago, duration_ms: ev[ev.length - 1].t, events: ev };
    }
    const recs = [demo('Morning sweep', 1, 3600e3), demo('Form fill', 2, 7200e3), demo('Drag & drop', 3, 86400e3)];

    function summarize(r) {
      const pts = []; const clicks = []; let x = 0, y = 0, dist = 0, mv = 0, ck = 0;
      for (const e of r.events) {
        if (e.k === 'move') { if (mv) dist += Math.hypot(e.x - x, e.y - y); x = e.x; y = e.y; mv++; pts.push([x, y]); }
        else if (e.k === 'down') { ck++; clicks.push([x, y]); }
      }
      const xs = pts.concat(clicks).map(p => p[0]), ys = pts.concat(clicks).map(p => p[1]);
      const x0 = Math.min(...xs), y0 = Math.min(...ys), bw = Math.max(1, Math.max(...xs) - x0), bh = Math.max(1, Math.max(...ys) - y0);
      const k = Math.min(88 / bw, 48 / bh), ox = (100 - bw * k) / 2, oy = (60 - bh * k) / 2;
      const m = p => [(p[0] - x0) * k + ox, (p[1] - y0) * k + oy];
      const step = Math.max(1, Math.floor(pts.length / 72));
      return { id: r.id, name: r.name, created_ms: r.created_ms, duration_ms: r.duration_ms,
        stats: { moves: mv, clicks: ck, wheels: 0, distance_px: dist },
        thumb: pts.filter((_, i) => i % step === 0).map(m), clicks: clicks.map(m) };
    }

    async function countdown(n) {
      for (let i = n; i >= 1 && !cancel; i--) { emit('trace:countdown', i); await sleep(1000); }
      emit('trace:countdown', 0);
      return !cancel;
    }

    async function startRec(delayS) {
      if (mode !== 'idle') throw 'busy';
      cancel = false; setMode('countdown');
      if (!(await countdown(delayS))) return setMode('idle');
      cap = { t0: performance.now(), ev: [], last: 0, x: 0, y: 0 };
      setMode('recording');
    }
    function stopRec() {
      const c = cap; cap = null; setMode('idle');
      if (!c || c.ev.length < 3) return emit('trace:empty');
      const base = c.ev[0].t; c.ev.forEach(e => { e.t -= base; });
      const r = { version: 1, id: 'm' + Date.now().toString(36), name: `Trace ${recs.length + 1}`, created_ms: Date.now(), duration_ms: c.ev[c.ev.length - 1].t, events: c.ev };
      recs.unshift(r); emit('trace:saved', summarize(r));
    }
    addEventListener('pointermove', e => {
      if (mode !== 'recording' || !cap) return;
      const x = e.clientX / innerWidth * SCR.w, y = e.clientY / innerHeight * SCR.h, now = performance.now();
      cap.ev.push({ t: Math.round(now - cap.t0), k: 'move', x, y }); cap.x = x; cap.y = y;
      if (now - cap.last > 33) { cap.last = now; emit('trace:tick', { phase: 'rec', t: Math.round(now - cap.t0), x, y, act: 'move', run: 0 }); }
    });
    addEventListener('pointerdown', e => {
      if (mode !== 'recording' || !cap) return;
      const b = ['left', 'middle', 'right'][e.button] || 'left', now = performance.now();
      cap.ev.push({ t: Math.round(now - cap.t0), k: 'down', b });
      emit('trace:tick', { phase: 'rec', t: Math.round(now - cap.t0), x: cap.x, y: cap.y, act: 'down', b, run: 0 });
    });

    async function startPlay(id, o) {
      const r = recs.find(x => x.id === id); if (!r) throw 'missing';
      if (mode !== 'idle') throw 'busy';
      cancel = false; setMode('countdown');
      if (!(await countdown(o.delayS))) return setMode('idle');
      setMode('playing');
      let run = 0;
      outer: while (true) {
        run++; const t0 = performance.now(); let i = 0, x = 0, y = 0, last = 0;
        while (i < r.events.length) {
          if (cancel) break outer;
          const el = (performance.now() - t0) * o.speed;
          while (i < r.events.length && r.events[i].t <= el) {
            const e = r.events[i++]; if (e.k === 'move') { x = e.x; y = e.y; }
            const now = performance.now();
            if (e.k !== 'move' || now - last > 33) { last = now; emit('trace:tick', { phase: 'play', t: e.t, x, y, act: e.k, b: e.b, run }); }
          }
          await new Promise(requestAnimationFrame);
        }
        if (o.repeat !== 0 && run >= o.repeat) break;
        await sleep(400);
      }
      setMode('idle'); emit('trace:done');
    }

    addEventListener('keydown', e => {
      const map = { F8: () => (mode === 'idle' ? startRec(opts.delayS) : mode === 'recording' ? stopRec() : (cancel = true)),
        F9: () => mode === 'idle' && sel && startPlay(sel, opts), F10: () => (mode === 'recording' ? stopRec() : (cancel = true)) };
      if (map[e.key] && !e.repeat) { e.preventDefault(); map[e.key](); }
    });

    const cmds = {
      get_mode: () => mode,
      list_recordings: () => recs.map(summarize),
      get_recording: ({ id }) => recs.find(r => r.id === id),
      rename_recording: ({ id, name }) => { recs.find(r => r.id === id).name = name; },
      delete_recording: ({ id }) => { recs.splice(recs.findIndex(r => r.id === id), 1); },
      set_selection: ({ id, opts: o }) => { sel = id; opts = o; },
      start_recording: ({ delayS }) => startRec(delayS),
      start_playback: ({ id, opts: o }) => startPlay(id, o),
      stop: () => (mode === 'recording' ? stopRec() : (cancel = true)),
    };
    return {
      demo: true,
      invoke: async (c, a = {}) => cmds[c](a),
      on: (n, cb) => { (subs[n] = subs[n] || []).push(cb); },
      win: { minimize() {}, close() {} },
    };
  }

  const api = IS_APP ? {
    demo: false,
    invoke: (c, a) => T.core.invoke(c, a),
    on: (n, cb) => T.event.listen(n, e => cb(e.payload)),
    win: T.window.getCurrentWindow(),
  } : demoBackend();

  /* ------------------------------------------------------------------ state */
  const S = {
    mode: 'idle', recs: [], sel: null, view: null,
    cfg: Object.assign({ speed: 1, repeat: 1, delay: 3 }, store.get('trace.cfg', {})),
    growStart: 0, preDirty: true, energy: 0,
  };
  const opts = () => ({ speed: S.cfg.speed, repeat: S.cfg.repeat, delayS: S.cfg.delay, gapMs: 400 });
  const syncSel = () => api.invoke('set_selection', { id: S.sel, opts: opts() }).catch(() => {});

  /* ------------------------------------------------------------------ DOM refs */
  const els = {
    body: document.body, status: $('#statusText'), name: $('#curName'), meta: $('#curMeta'), timer: $('#timer'),
    hint: $('#fieldHint'), count: $('#countdown'), list: $('#list'), lib: $('.library'), libCount: $('#libCount'),
    pulse: $('#pulse'), play: $('#play'), playText: $('#playText'), toast: $('#toast'), prog: $('#prog'), rings: $('#rings'),
  };

  /* ------------------------------------------------------------------ language */
  function applyLang() {
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr';
    $('#lang').textContent = lang === 'ar' ? 'EN' : 'ع';
    $('#libTitle').textContent = t('libTitle');
    $('#lblSpeed').textContent = t('speed'); $('#lblRepeat').textContent = t('repeat'); $('#lblDelay').textContent = t('delay');
    $('#kRec').textContent = t('kRec'); $('#kPlay').textContent = t('kPlay'); $('#kStop').textContent = t('kStop');
    $('#libEmpty').innerHTML = t('emptyLib').split('\n').map(s => `<span>${s}</span>`).join('<br>');
    renderStatus(); renderHead(); renderPlayBtn();
    segs.forEach(s => s.build());
    if (S.recs.length) renderList(false);
    els.libCount.textContent = t('count')(S.recs.length);
  }

  function renderStatus() {
    els.status.textContent = t({ idle: 'ready', countdown: 'countdown', recording: 'recording', playing: 'playing' }[S.mode]);
  }
  function renderPlayBtn() {
    els.play.disabled = S.mode === 'idle' ? !S.sel : true;
    els.playText.textContent = S.mode === 'idle' ? t('replay') : t('stop');
    els.pulse.setAttribute('aria-label', S.mode === 'idle' ? 'Record' : 'Stop');
  }
  function fmtDur(ms) { const s = Math.round(ms / 1000); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; }
  function fmtTimer(ms) {
    const s = Math.max(0, ms) / 1000;
    return `${String(Math.floor(s / 60)).padStart(2, '0')}:${String(Math.floor(s % 60)).padStart(2, '0')}.${Math.floor((s * 10) % 10)}`;
  }
  function setMeta(el, parts) {
    el.textContent = '';
    parts.forEach(([txt, ltr]) => { const sp = document.createElement('span'); sp.textContent = txt; el.append(sp); });
  }
  function renderHead() {
    const r = S.recs.find(x => x.id === S.sel);
    els.name.textContent = r ? r.name : t('none');
    setMeta(els.meta, r ? [[fmtDur(r.duration_ms), true], [t('clicks')(r.stats.clicks)], [`${Math.round(r.stats.distance_px).toLocaleString('en')} px`, true]] : []);
    const live = S.mode === 'recording' || S.mode === 'playing';
    els.hint.textContent = r ? t('hintIdle') : t('hintPick');
    els.hint.classList.toggle('off', !!r || live);
    if (!live) els.timer.textContent = fmtTimer(r ? r.duration_ms : 0);
  }

  /* ------------------------------------------------------------------ segmented controls (liquid thumb) */
  function makeSeg(root, choices, key, label) {
    const api2 = {
      build() {
        root.textContent = '';
        const thumb = document.createElement('i'); thumb.className = 'thumb'; root.append(thumb);
        choices.forEach(v => {
          const b = document.createElement('button'); b.type = 'button'; b.textContent = label(v); b.dataset.v = v;
          b.addEventListener('click', () => { S.cfg[key] = v; store.set('trace.cfg', S.cfg); api2.place(true); syncSel(); });
          root.append(b);
        });
        requestAnimationFrame(() => api2.place(false));
      },
      place(animate) {
        const btns = [...root.querySelectorAll('button')]; const thumb = $('.thumb', root);
        btns.forEach(b => b.setAttribute('aria-pressed', String(Number(b.dataset.v) === S.cfg[key])));
        const on = btns.find(b => b.getAttribute('aria-pressed') === 'true') || btns[0];
        thumb.style.left = on.offsetLeft + 'px'; thumb.style.width = on.offsetWidth + 'px';
        if (animate && !reduce) thumb.animate([{ transform: 'scale(1,1)' }, { transform: 'scale(1.22,.8)', offset: .4 }, { transform: 'scale(.97,1.06)', offset: .75 }, { transform: 'scale(1,1)' }],
          { duration: 520, easing: 'cubic-bezier(.2,.8,.2,1)' });
      },
    };
    return api2;
  }
  const segs = [
    makeSeg($('#segSpeed'), [0.5, 1, 2, 4], 'speed', v => `${v}×`),
    makeSeg($('#segRepeat'), [1, 3, 10, 0], 'repeat', v => (v === 0 ? '∞' : String(v))),
    makeSeg($('#segDelay'), [0, 3, 5], 'delay', v => `${v}${t('sec')}`),
  ];

  /* ------------------------------------------------------------------ library */
  const svgNS = 'http://www.w3.org/2000/svg';
  function thumbSvg(r, i, fresh) {
    const num = n => (Number.isFinite(+n) ? (+n).toFixed(1) : '0');
    const pts = (r.thumb || []).map(p => `${num(p[0])},${num(p[1])}`).join(' ');
    const dots = (r.clicks || []).map(p => `<circle cx="${num(p[0])}" cy="${num(p[1])}" r="2.4"/>`).join('');
    const svg = document.createElementNS(svgNS, 'svg');
    svg.setAttribute('viewBox', '0 0 100 60'); svg.setAttribute('class', 'thumb-svg');
    svg.innerHTML = `<polyline pathLength="1" class="${fresh ? 'in' : ''}" points="${pts}"/>${dots}`;
    return svg;
  }

  const icon = {
    play: '<svg viewBox="0 0 16 16"><path d="M4.5 2.8v10.4c0 .5.5.8.9.5l8-5.2c.4-.3.4-.8 0-1l-8-5.2c-.4-.3-.9 0-.9.5z"/></svg>',
    del: '<svg viewBox="0 0 16 16"><path d="M3.5 4.5h9M6.5 4.5V3h3v1.5M4.8 4.5l.5 8h5.4l.5-8"/></svg>',
  };

  function renderList(fresh = true) {
    els.list.textContent = '';
    els.lib.classList.toggle('is-empty', S.recs.length === 0);
    els.libCount.textContent = t('count')(S.recs.length);
    S.recs.forEach((r, i) => els.list.append(recItem(r, i, fresh)));
  }

  function recItem(r, i, fresh) {
    const li = document.createElement('li');
    li.className = 'rec'; li.dataset.id = r.id; li.style.setProperty('--i', String(Math.min(i, 8)));
    li.setAttribute('aria-selected', String(r.id === S.sel));
    li.tabIndex = 0;

    const meta = document.createElement('div'); meta.className = 'meta';
    const input = document.createElement('input'); input.value = r.name; input.readOnly = true; input.maxLength = 80; input.spellcheck = false;
    const sub = document.createElement('div'); sub.className = 'sub';
    setMeta(sub, [[fmtDur(r.duration_ms), true], [t('clicks')(r.stats.clicks)]]);
    meta.append(input, sub);

    const acts = document.createElement('div'); acts.className = 'acts';
    const play = document.createElement('button'); play.className = 'act'; play.innerHTML = icon.play; play.title = t('playOne');
    const del = document.createElement('button'); del.className = 'act del'; del.innerHTML = icon.del; del.title = t('del');
    acts.append(play, del);
    li.append(thumbSvg(r, i, fresh), meta, acts);

    li.addEventListener('click', () => select(r.id));
    li.addEventListener('keydown', e => { if (e.key === 'Enter' && e.target === li) select(r.id); });
    play.addEventListener('click', async e => { e.stopPropagation(); await select(r.id); startPlay(); });

    let timer = 0;
    del.addEventListener('click', async e => {
      e.stopPropagation();
      if (!del.classList.contains('sure')) {
        del.classList.add('sure'); del.textContent = t('sure');
        timer = setTimeout(() => { del.classList.remove('sure'); del.innerHTML = icon.del; }, 2500);
        return;
      }
      clearTimeout(timer);
      try { await api.invoke('delete_recording', { id: r.id }); } catch (err) { return toast(String(err), true); }
      li.classList.add('leaving');
      setTimeout(async () => {
        S.recs = S.recs.filter(x => x.id !== r.id);
        if (S.sel === r.id) { S.sel = null; S.view = null; S.preDirty = true; if (S.recs[0]) await select(S.recs[0].id); else { renderHead(); renderPlayBtn(); syncSel(); } }
        renderList(false);
      }, 420);
    });

    // rename: double-click the name, Enter saves, Esc cancels
    input.addEventListener('dblclick', e => { e.stopPropagation(); input.readOnly = false; input.focus(); input.select(); });
    const done = async save => {
      if (input.readOnly) return; input.readOnly = true;
      const name = input.value.trim();
      if (save && name && name !== r.name) {
        try { await api.invoke('rename_recording', { id: r.id, name }); r.name = name; renderHead(); } catch (err) { toast(String(err), true); input.value = r.name; }
      } else input.value = r.name;
    };
    input.addEventListener('keydown', e => { e.stopPropagation(); if (e.key === 'Enter') { done(true); input.blur(); } if (e.key === 'Escape') done(false); });
    input.addEventListener('blur', () => done(true));
    return li;
  }

  async function refreshList() { S.recs = await api.invoke('list_recordings'); renderList(true); }

  async function select(id) {
    S.sel = id;
    [...els.list.children].forEach(li => li.setAttribute('aria-selected', String(li.dataset.id === id)));
    try { buildView(await api.invoke('get_recording', { id })); } catch (err) { toast(String(err), true); }
    S.growStart = performance.now(); S.preDirty = true;
    renderHead(); renderPlayBtn(); syncSel();
  }

  /* ------------------------------------------------------------------ actions */
  async function toggleRecord() {
    try {
      if (S.mode === 'idle') { resetLive(); await api.invoke('start_recording', { delayS: S.cfg.delay }); } else await api.invoke('stop');
    } catch (e) { toast(String(e), true); }
  }
  async function startPlay() {
    if (S.mode !== 'idle') return api.invoke('stop');
    if (!S.sel) return;
    resetLive();
    try { await api.invoke('start_playback', { id: S.sel, opts: opts() }); } catch (e) { toast(String(e), true); }
  }

  let toastTimer = 0;
  function toast(msg, bad) {
    els.toast.textContent = msg; els.toast.classList.toggle('bad', !!bad); els.toast.classList.add('show');
    clearTimeout(toastTimer); toastTimer = setTimeout(() => els.toast.classList.remove('show'), 2400);
  }

  /* ------------------------------------------------------------------ canvas: world, ink, blooms, ghost */
  const cv = $('#ink'), ctx = cv.getContext('2d');
  const pre = document.createElement('canvas'), pctx = pre.getContext('2d');
  let W = 0, H = 0, DPR = 1, K = 1, OX = 0, OY = 0;
  const world = { x0: 0, y0: 0, x1: SCR.w, y1: SCR.h };
  const RGB = { idle: [201, 226, 101], countdown: [242, 193, 78], recording: [240, 106, 77], playing: [127, 209, 192] };
  const BONE = [236, 229, 211];
  const col = { c: RGB.idle.slice() };
  const rgba = (c, a) => `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${a})`;
  const mix = (a, b, k) => [lerp(a[0], b[0], k), lerp(a[1], b[1], k), lerp(a[2], b[2], k)];

  function layout() {
    const r = cv.getBoundingClientRect();
    DPR = Math.min(2, devicePixelRatio || 1);
    W = Math.max(1, r.width); H = Math.max(1, r.height);
    cv.width = Math.round(W * DPR); cv.height = Math.round(H * DPR);
    pre.width = cv.width; pre.height = cv.height;
    const pad = 26, ww = world.x1 - world.x0, wh = world.y1 - world.y0;
    K = Math.min((W - pad * 2) / ww, (H - pad * 2) / wh);
    OX = (W - ww * K) / 2 - world.x0 * K; OY = (H - wh * K) / 2 - world.y0 * K;
    S.preDirty = true;
  }
  const mx = x => OX + x * K, my = y => OY + y * K;
  function expandWorld(x, y) {
    let ch = false;
    if (x < world.x0) { world.x0 = x - 40; ch = true; } if (x > world.x1) { world.x1 = x + 40; ch = true; }
    if (y < world.y0) { world.y0 = y - 40; ch = true; } if (y > world.y1) { world.y1 = y + 40; ch = true; }
    if (ch) layout();
  }
  function resetWorld() { Object.assign(world, { x0: 0, y0: 0, x1: SCR.w, y1: SCR.h }); }

  function buildView(rec) {
    resetWorld();
    let x = 0, y = 0, have = false; const all = [], clicks = [];
    for (const e of rec.events) {
      if (e.k === 'move') { x = e.x; y = e.y; have = true; all.push({ x, y, t: e.t }); }
      else if (e.k === 'down' && have) clicks.push({ x, y, t: e.t, b: e.b });
    }
    const MAX = 1600; let pts = all;
    if (all.length > MAX) { pts = []; const st = all.length / MAX; for (let f = 0; f < all.length; f += st) pts.push(all[Math.floor(f)]); pts.push(all[all.length - 1]); }
    let w = 3;
    pts.forEach((p, i) => {
      if (i) { const q = pts[i - 1]; const v = Math.hypot(p.x - q.x, p.y - q.y) / Math.max(1, p.t - q.t) * 1000; w = lerp(w, 4.4 - 3.1 * Math.min(1, v / 2200), .3); }
      p.w = w; expandWorld(p.x, p.y);
    });
    S.view = { pts, clicks, dur: rec.duration_ms };
    layout();
  }

  const ease = {
    outExpo: u => (u >= 1 ? 1 : 1 - Math.pow(2, -10 * u)),
    outBack: u => { const c = 1.9; return 1 + (c + 1) * Math.pow(u - 1, 3) + c * Math.pow(u - 1, 2); },
  };

  function strokePath(c, v, upto, alpha, tint) {
    const n = Math.min(upto, v.pts.length);
    c.lineCap = 'round'; c.lineJoin = 'round';
    for (let i = 1; i < n; i++) {
      const a = v.pts[i - 1], b = v.pts[i], u = i / v.pts.length;
      c.strokeStyle = rgba(mix(BONE, tint, Math.pow(u, 1.4)), alpha * (.3 + .7 * Math.pow(u, .8)));
      c.lineWidth = Math.max(.9, b.w * clamp(K * 1.35, .7, 1.5));
      c.beginPath(); c.moveTo(mx(a.x), my(a.y)); c.lineTo(mx(b.x), my(b.y)); c.stroke();
    }
  }
  function markClicks(c, v, tUpTo, tint, a) {
    for (const k of v.clicks) {
      if (k.t > tUpTo) continue;
      c.strokeStyle = rgba(tint, .55 * a); c.lineWidth = 1.4; c.beginPath(); c.arc(mx(k.x), my(k.y), 7, 0, TAU); c.stroke();
      c.fillStyle = rgba(tint, .9 * a); c.beginPath(); c.arc(mx(k.x), my(k.y), 2.4, 0, TAU); c.fill();
    }
  }

  // live follower (spring) + fading ink trail + blooms
  const fol = { on: false, x: 0, y: 0, vx: 0, vy: 0, tx: 0, ty: 0, speed: 0 };
  const trail = [], blooms = [];
  const TRAIL_MS = 5200;
  function resetLive() { fol.on = false; trail.length = 0; blooms.length = 0; S.energy = 0; }

  function onTick(p) {
    if (p.act === 'move' || p.act === 'down' || p.act === 'up' || p.act === 'wheel') {
      expandWorld(p.x, p.y); fol.tx = p.x; fol.ty = p.y;
      if (!fol.on) { fol.on = true; fol.x = p.x; fol.y = p.y; fol.vx = fol.vy = 0; }
    }
    if (p.act === 'down') { blooms.push({ x: p.x, y: p.y, t0: performance.now(), n: p.b === 'right' ? 6 : p.b === 'middle' ? 4 : 5, rot: Math.random() * TAU }); ripple(); }
    els.timer.textContent = fmtTimer(p.phase === 'play' ? p.t / S.cfg.speed : p.t);
    if (p.phase === 'play' && S.view && S.view.dur) {
      const pr = clamp(p.t / S.view.dur, 0, 1) * 100;
      els.prog.style.strokeDasharray = `${pr.toFixed(2)} 100`;
    }
  }

  function stepFollower(dt, now) {
    if (!fol.on) { fol.speed = lerp(fol.speed, 0, .15); return; }
    const steps = Math.max(1, Math.round(dt / 8)), h = dt / steps / 16.7;
    const px = fol.x, py = fol.y;
    for (let i = 0; i < steps; i++) {
      if (reduce) { fol.x = fol.tx; fol.y = fol.ty; break; }
      fol.vx += (fol.tx - fol.x) * .16 * h; fol.vy += (fol.ty - fol.y) * .16 * h;
      const d = Math.pow(.78, h); fol.vx *= d; fol.vy *= d;
      fol.x += fol.vx * h; fol.y += fol.vy * h;
    }
    const dist = Math.hypot(fol.x - px, fol.y - py);
    fol.speed = lerp(fol.speed, dist / Math.max(1, dt) * 1000, .25);
    if (dist > .4 && (S.mode === 'recording' || S.mode === 'playing')) {
      trail.push({ x: fol.x, y: fol.y, w: 1.6 + 4.4 * (1 - Math.min(1, fol.speed / 3200)), t: now });
    }
    while (trail.length && now - trail[0].t > TRAIL_MS) trail.shift();
  }

  function drawFrameBox() {
    const x = mx(world.x0), y = my(world.y0), w = (world.x1 - world.x0) * K, h = (world.y1 - world.y0) * K;
    ctx.strokeStyle = 'rgba(236,229,211,.09)'; ctx.lineWidth = 1; ctx.setLineDash([2, 6]);
    ctx.beginPath(); ctx.roundRect(x, y, w, h, 16); ctx.stroke(); ctx.setLineDash([]);
    ctx.fillStyle = 'rgba(236,229,211,.2)'; ctx.font = '600 10px "Cascadia Mono", Consolas, monospace'; ctx.textAlign = 'left';
    ctx.fillText(`${Math.round(world.x1 - world.x0)} × ${Math.round(world.y1 - world.y0)}`, x + 12, y + h - 10);
  }

  function drawBlooms(now) {
    for (let i = blooms.length - 1; i >= 0; i--) {
      const b = blooms[i], u = (now - b.t0) / 1100;
      if (u >= 1) { blooms.splice(i, 1); continue; }
      const e = ease.outBack(Math.min(1, u * 1.4)), a = Math.pow(1 - u, 1.5), cx = mx(b.x), cy = my(b.y);
      for (let k = 0; k < b.n; k++) {
        const ang = b.rot + k / b.n * TAU + u * .9, d = 5 + 26 * e;
        ctx.save(); ctx.translate(cx + Math.cos(ang) * d, cy + Math.sin(ang) * d); ctx.rotate(ang);
        ctx.fillStyle = rgba(col.c, .5 * a); ctx.beginPath(); ctx.ellipse(0, 0, 11 * (1 - u * .5), 4.4 * (1 - u * .4), 0, 0, TAU); ctx.fill(); ctx.restore();
      }
      ctx.strokeStyle = rgba(col.c, .8 * a); ctx.lineWidth = 1.6; ctx.beginPath(); ctx.arc(cx, cy, 3 + 40 * ease.outExpo(u), 0, TAU); ctx.stroke();
      ctx.fillStyle = rgba(col.c, a); ctx.beginPath(); ctx.arc(cx, cy, 3.4 * (1 - u * .4), 0, TAU); ctx.fill();
    }
  }

  function drawTrail(now) {
    ctx.lineCap = 'round';
    for (let i = 1; i < trail.length; i++) {
      const a = trail[i - 1], b = trail[i], age = (now - b.t) / TRAIL_MS, f = Math.pow(1 - age, 1.7);
      ctx.strokeStyle = rgba(col.c, f * .95); ctx.lineWidth = b.w * (.35 + .65 * f);
      ctx.beginPath(); ctx.moveTo(mx(a.x), my(a.y)); ctx.lineTo(mx(b.x), my(b.y)); ctx.stroke();
    }
  }

  function drawSeed() {
    if (!fol.on) return;
    const x = mx(fol.x), y = my(fol.y), L = Math.min(30, fol.speed * K / 70), ang = Math.atan2(fol.vy, fol.vx);
    const g = ctx.createRadialGradient(x, y, 0, x, y, 30); g.addColorStop(0, rgba(col.c, .4)); g.addColorStop(1, rgba(col.c, 0));
    ctx.fillStyle = g; ctx.beginPath(); ctx.arc(x, y, 30, 0, TAU); ctx.fill();
    ctx.save(); ctx.translate(x, y); ctx.rotate(ang); ctx.fillStyle = rgba(col.c, 1);
    ctx.beginPath(); ctx.moveTo(-L, 0); ctx.quadraticCurveTo(-L * .35, -6.4, 0, -6.4); ctx.arc(0, 0, 6.4, -Math.PI / 2, Math.PI / 2); ctx.quadraticCurveTo(-L * .35, 6.4, -L, 0); ctx.fill();
    ctx.fillStyle = 'rgba(12,18,14,.85)'; ctx.beginPath(); ctx.arc(1.4, 0, 2, 0, TAU); ctx.fill(); ctx.restore();
  }

  function drawStage(now) {
    ctx.setTransform(DPR, 0, 0, DPR, 0, 0); ctx.clearRect(0, 0, W, H);
    drawFrameBox();
    const v = S.view, live = S.mode === 'recording';
    if (v && !live) {
      const tint = col.c;
      if (S.mode === 'idle' || S.mode === 'countdown') {
        const g = reduce ? 1 : clamp((now - S.growStart) / 1500, 0, 1), up = ease.outExpo(g);
        if (g < 1) { strokePath(ctx, v, Math.floor(up * v.pts.length), .95, tint); markClicks(ctx, v, v.pts[Math.max(0, Math.floor(up * v.pts.length) - 1)].t, tint, 1); }
        else {
          if (S.preDirty) { pctx.setTransform(DPR, 0, 0, DPR, 0, 0); pctx.clearRect(0, 0, W, H); strokePath(pctx, v, v.pts.length, .95, [201, 226, 101]); markClicks(pctx, v, Infinity, [201, 226, 101], 1); S.preDirty = false; }
          ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.drawImage(pre, 0, 0); ctx.setTransform(DPR, 0, 0, DPR, 0, 0);
        }
      } else { // playing: the recorded path becomes a faint score the ghost follows
        ctx.globalAlpha = .22; strokePath(ctx, v, v.pts.length, 1, BONE); ctx.globalAlpha = 1;
      }
    }
    drawTrail(now); drawBlooms(now); drawSeed();
  }

  /* ------------------------------------------------------------------ the pulse (living blob) */
  const N = 9, blob = { amp: .05, spd: .9, rot: 0, r: 58 };
  const corePath = $('#core'), haloPath = $('#halo'), sheenPath = $('#sheen'), markBlob = $('#markBlob');
  const f1 = n => n.toFixed(1);
  function blobD(t, r, amp, spd, rot, ph) {
    const p = [];
    for (let i = 0; i < N; i++) {
      const a = i / N * TAU + rot;
      const k = 1 + amp * (Math.sin(t * spd * (1 + i * .13) + i * 1.7 + ph) * .6 + Math.sin(t * spd * .7 * (1 + i * .07) + i * 2.9 + ph) * .4);
      p.push([Math.cos(a) * r * k, Math.sin(a) * r * k]);
    }
    let d = `M${f1(p[0][0])},${f1(p[0][1])}`;
    for (let i = 0; i < N; i++) {
      const p0 = p[(i - 1 + N) % N], p1 = p[i], p2 = p[(i + 1) % N], p3 = p[(i + 2) % N];
      d += `C${f1(p1[0] + (p2[0] - p0[0]) / 6)},${f1(p1[1] + (p2[1] - p0[1]) / 6)} ${f1(p2[0] - (p3[0] - p1[0]) / 6)},${f1(p2[1] - (p3[1] - p1[1]) / 6)} ${f1(p2[0])},${f1(p2[1])}`;
    }
    return d + 'Z';
  }
  function drawBlob(now, dt) {
    const t = now / 1000, m = S.mode;
    const targetEnergy = clamp(fol.speed / 2600, 0, 1);
    S.energy = lerp(S.energy, m === 'recording' || m === 'playing' ? targetEnergy : 0, .12);
    const tgt = {
      idle: [.045, .9, 0], countdown: [.075, 2.1, .4],
      recording: [.06 + .2 * S.energy, 1.8 + 3.4 * S.energy, .2], playing: [.07 + .09 * S.energy, 1.5 + 1.5 * S.energy, .5],
    }[m];
    const k = reduce ? 1 : .06;
    blob.amp = lerp(blob.amp, reduce ? .02 : tgt[0], k); blob.spd = lerp(blob.spd, tgt[1], k); blob.rot += tgt[2] * dt / 1000;
    corePath.setAttribute('d', blobD(t, blob.r, blob.amp, blob.spd, blob.rot, 0));
    haloPath.setAttribute('d', blobD(t, blob.r * 1.17, blob.amp * 1.5, blob.spd * .8, -blob.rot, 2.4));
    sheenPath.setAttribute('d', blobD(t, blob.r, blob.amp, blob.spd, blob.rot, 0));
    // the logo mark breathes too, slowly
    markBlob.setAttribute('d', blobD(t, 13, .07, .7, 0, 1));
  }
  function ripple() {
    if (reduce) return;
    const c = document.createElementNS(svgNS, 'circle'); c.setAttribute('r', '62'); els.rings.append(c);
    c.animate([{ transform: 'scale(1)', opacity: .75 }, { transform: 'scale(1.55)', opacity: 0 }], { duration: 1000, easing: 'cubic-bezier(.16,1,.3,1)' }).onfinish = () => c.remove();
  }

  /* ------------------------------------------------------------------ main loop */
  let last = performance.now(), frames = 0;
  function frame(now) {
    const dt = Math.min(64, now - last); last = now; frames++;
    col.c = mix(col.c, RGB[S.mode], reduce ? 1 : .07);
    stepFollower(dt, now); drawStage(now); drawBlob(now, dt);
    requestAnimationFrame(frame);
  }

  /* ------------------------------------------------------------------ backend events */
  function setMode(m) {
    const prev = S.mode; S.mode = m; els.body.dataset.mode = m;
    renderStatus(); renderPlayBtn();
    if (m === 'countdown' || m === 'recording' || m === 'playing') resetLive();
    if (m === 'idle') { els.prog.style.strokeDasharray = '0 100'; fol.on = false; if (prev !== 'idle') { renderHead(); S.growStart = performance.now(); S.preDirty = true; } }
    if (m === 'recording' || m === 'playing') { els.hint.classList.add('off'); ripple(); }
    if (m === 'recording') { els.timer.textContent = fmtTimer(0); }
  }

  api.on('trace:state', setMode);
  api.on('trace:countdown', n => {
    if (!n) return;
    els.count.textContent = String(n);
    els.count.classList.remove('tick'); void els.count.offsetWidth; els.count.classList.add('tick');
  });
  api.on('trace:tick', onTick);
  api.on('trace:saved', async sum => {
    S.recs.unshift(sum); renderList(false);
    const first = els.list.firstElementChild; if (first) { first.style.setProperty('--i', '0'); }
    toast(t('saved')); await select(sum.id);
  });
  api.on('trace:empty', () => toast(t('empty'), true));
  api.on('trace:error', m => toast(String(m), true));
  api.on('trace:done', () => { renderHead(); });

  /* ------------------------------------------------------------------ wiring */
  els.pulse.addEventListener('click', toggleRecord);
  els.play.addEventListener('click', startPlay);
  $('#min').addEventListener('click', () => api.win.minimize());
  $('#close').addEventListener('click', () => api.win.close());
  $('#lang').addEventListener('click', () => { lang = lang === 'ar' ? 'en' : 'ar'; store.set('trace.lang', lang); applyLang(); requestAnimationFrame(() => segs.forEach(s => s.place(false))); });
  addEventListener('resize', () => { layout(); segs.forEach(s => s.place(false)); });
  if (IS_APP) addEventListener('contextmenu', e => e.preventDefault());
  new ResizeObserver(() => layout()).observe(cv);

  (async function init() {
    applyLang(); layout();
    try { await refreshList(); } catch (e) { toast(String(e), true); }
    if (S.recs[0]) await select(S.recs[0].id); else { renderHead(); renderPlayBtn(); }
    requestAnimationFrame(frame);
    document.fonts && document.fonts.ready.then(() => segs.forEach(s => s.place(false)));
    window.__trace = { S, api };
  })();
})();
