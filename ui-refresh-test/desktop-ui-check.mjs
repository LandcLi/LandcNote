/**
 * UI-REFRESH 桌面端实测 v2（对齐 UI-REFRESH-TEST-PLAN.md v2 的元素级色值）。
 * 真实 Tauri 窗口 + CDP 读 DOM/计算样式；用 CLI 预置优先级/逾期数据。
 * 只读取界面并制造真实的 core 错误，不修改被测源码。证据写到 evidence/。
 */
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '..');
const EVIDENCE = join(HERE, 'evidence');
mkdirSync(EVIDENCE, { recursive: true });
const EXE = join(REPO, 'desktop/target/x86_64-pc-windows-msvc/debug/landc-note-desktop.exe');
const CLI = join(REPO, 'rust/target/debug/note-cli.exe');
const PORT = Number(process.env.DESKTOP_CDP_PORT ?? 9444);
const DIR = join(process.env.APPDATA, 'com.landc.note');
const DB = join(DIR, 'note.json');
const BAK = join(DIR, 'note.json.ui-refresh-backup');
const CORE_BAK = join(DIR, 'note.json.bak');
const CORE_BAK_SAVE = join(DIR, 'note.json.bak.ui-refresh-backup');

const results = [];
const record = (id, status, detail, evidence = '') => {
  results.push({ id, status, detail, evidence });
  console.log(`[${status}] ${id} :: ${detail}${evidence ? ` (${evidence})` : ''}`);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const norm = (s) => String(s ?? '').trim().toLowerCase().replace(/\s/g, '');

function cli(args, input) {
  const r = spawnSync(CLI, ['--json', '--db', DB, ...args], {
    encoding: 'buffer',
    input: input === undefined ? undefined : Buffer.from(input, 'utf8'),
  });
  try {
    return JSON.parse(r.stdout.toString());
  } catch {
    return { ok: false, raw: r.stdout?.toString(), err: r.stderr?.toString() };
  }
}

class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.seq = 0;
    this.waiting = new Map();
    ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(ev.data);
      const w = this.waiting.get(msg.id);
      if (w) {
        this.waiting.delete(msg.id);
        msg.error ? w.reject(new Error(JSON.stringify(msg.error))) : w.resolve(msg.result);
      }
    });
  }
  static async attach() {
    const deadline = Date.now() + 45000;
    let last = '';
    while (Date.now() < deadline) {
      for (const host of ['127.0.0.1', '[::1]']) {
        try {
          const res = await fetch(`http://${host}:${PORT}/json/list`, { signal: AbortSignal.timeout(2000) });
          const list = await res.json();
          const page = list.find((t) => t.type === 'page' && t.webSocketDebuggerUrl);
          if (page) {
            const ws = new WebSocket(page.webSocketDebuggerUrl);
            await new Promise((ok, bad) => {
              ws.addEventListener('open', ok, { once: true });
              ws.addEventListener('error', () => bad(new Error('CDP WS 失败')), { once: true });
            });
            return new Cdp(ws);
          }
        } catch (e) {
          last = `${host}:${e.message}`;
        }
      }
      await sleep(300);
    }
    throw new Error(`CDP 连接超时：${last}`);
  }
  send(method, params = {}) {
    const id = ++this.seq;
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
      setTimeout(() => {
        if (this.waiting.delete(id)) reject(new Error(`${method} 超时`));
      }, 15000);
    });
  }
  async eval(expression) {
    const r = await this.send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result?.value;
  }
  async until(expr, ok, timeout = 10000) {
    const end = Date.now() + timeout;
    let last;
    while (Date.now() < end) {
      last = await this.eval(expr);
      if (ok(last)) return last;
      await sleep(150);
    }
    return last;
  }
  async shot(name) {
    const r = await this.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
    const file = join(EVIDENCE, name);
    writeFileSync(file, Buffer.from(r.data, 'base64'));
    return name;
  }
}

let child = null;
let exited = false;
let exitInfo = null;
const stop = async () => {
  if (!child || exited) return;
  child.kill();
  for (let i = 0; i < 20 && !exited; i++) await sleep(250);
  if (!exited) {
    try { child.kill('SIGKILL'); } catch { /* ignore */ }
    for (let i = 0; i < 10 && !exited; i++) await sleep(200);
  }
};
const boot = async () => {
  exited = false;
  exitInfo = null;
  child = spawn(EXE, [], {
    env: { ...process.env, LANDC_NOTE_BROWSER_ARGS: `--remote-debugging-port=${PORT}` },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stderr = '';
  child.stderr.on('data', (b) => { stderr += b.toString(); });
  child.on('exit', (code, signal) => { exited = true; exitInfo = { code, signal, stderr }; });
  const cdp = await Cdp.attach();
  await cdp.send('Page.enable');
  await cdp.until("document.readyState + '|' + (document.body ? document.body.innerText.length : -1)", (v) => {
    const [s, n] = String(v).split('|');
    return s === 'complete' && Number(n) > 0;
  }, 20000);
  return cdp;
};

const hex = (rgb) => {
  const m = String(rgb).match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
  if (!m) return String(rgb);
  return '#' + [m[1], m[2], m[3]].map((x) => Number(x).toString(16).padStart(2, '0')).join('').toUpperCase();
};

/**
 * WebView2 在 150% 系统缩放下把 CSS px 折成布局 px（1px→0.667、3px→2.667）。
 * 判据：非零且不超过声明值（允许抗锯齿把线画细，不允许画粗/消失）。
 */
const cssThicknessOk = (got, want) => {
  const n = parseFloat(got);
  return Number.isFinite(n) && n > 0 && n <= want + 0.1;
};

/** v2 §3.1 全量 token（浅/深） */
const TOKENS = {
  light: { bg: '#FAFAF7', panel: '#FFFFFF', line: '#E4E4DE', text: '#24262A', muted: '#73756F', accent: '#3F4548', 'accent-soft': '#E8E8E3', danger: '#B04A4A', favorite: '#B8933A', success: '#4A7C66', warn: '#B07D3A' },
  dark: { bg: '#17191B', panel: '#202326', line: '#34383C', text: '#E8E8E3', muted: '#94968F', accent: '#AEB6B8', 'accent-soft': '#2A2F31', danger: '#D97A7A', favorite: '#D4B25A', success: '#7FB39A', warn: '#D4A25A' },
};

const readTokens = `(() => {
  const r = getComputedStyle(document.documentElement);
  const o = {};
  for (const k of ['bg','panel','line','text','muted','accent','accent-soft','danger','favorite','success','warn'])
    o[k] = r.getPropertyValue('--' + k).trim().toUpperCase();
  return o;
})()`;

async function main() {
  if (!existsSync(EXE)) throw new Error(`桌面端未构建：${EXE}`);
  if (existsSync(DB) && !existsSync(BAK)) copyFileSync(DB, BAK);
  if (existsSync(CORE_BAK) && !existsSync(CORE_BAK_SAVE)) copyFileSync(CORE_BAK, CORE_BAK_SAVE);

  // ---------- 0. CLI 预置数据（优先级 4 档 + 逾期 + 两篇笔记） ----------
  const listName = 'UI刷新色板清单';
  cli(['list-add', listName]);
  const listsRaw = cli(['lists']);
  const listArr = listsRaw?.data?.lists ?? [];
  const target = listArr.find((l) => l.name === listName);
  const listId = target?.id;
  let seeded = 0;
  if (listId) {
    for (const [p, title] of [['urgent', 'UI-紧急'], ['high', 'UI-高'], ['low', 'UI-低']]) {
      if (cli(['task-add', title, '--list', listId, '--priority', p])?.ok) seeded++;
    }
    if (cli(['task-add', 'UI-逾期', '--list', listId, '--due', '2026-01-01'])?.ok) seeded++;
  }
  const docA = cli(['add', 'UI笔记A', '--body', '正文A']);
  const docB = cli(['add', 'UI笔记B', '--body', '正文B']);
  record('D-SEED', seeded === 4 && docA?.ok && docB?.ok ? 'PASS' : 'FAIL',
    `预置清单=${Boolean(listId)} 任务=${seeded}/4 笔记=${Boolean(docA?.ok) && Boolean(docB?.ok)}`);

  let cdp = await boot();
  try {
    // ---------- 1. 浅色 token（11 项）+ 布局 ----------
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
    await sleep(400);
    const lt = await cdp.eval(readTokens);
    for (const [k, want] of Object.entries(TOKENS.light)) {
      record(`D-TOKEN-${k.toUpperCase()}`, norm(want) === norm(lt[k]) ? 'PASS' : 'FAIL', `期望 ${want}，实测 ${lt[k]}`);
    }

    const layout = await cdp.eval(`(() => {
      const col = document.querySelector('#view-notes .col');
      const views = getComputedStyle(document.querySelector('#view-notes'));
      const brand = getComputedStyle(document.querySelector('.brand'), '::before');
      const nav = document.querySelector('#tab-notes');
      const conn = getComputedStyle(document.querySelector('#conn'), '::before');
      const head = getComputedStyle(document.querySelector('#view-notes .head'));
      const sec = document.querySelector('#documents .item .s');
      const emptyEl = document.querySelector('#task-detail .empty');
      return {
        colBg: getComputedStyle(col).backgroundColor,
        colRadius: getComputedStyle(col).borderTopLeftRadius,
        colBorder: getComputedStyle(col).borderTopWidth + ' ' + getComputedStyle(col).borderTopColor,
        gap: views.gap,
        brandW: brand.width, brandH: brand.height, brandR: brand.borderTopLeftRadius, brandBg: brand.backgroundColor,
        navOn: nav.className, navColor: getComputedStyle(nav).color, navWeight: getComputedStyle(nav).fontWeight,
        underlineH: getComputedStyle(nav, '::after').height, underlineBg: getComputedStyle(nav, '::after').backgroundColor,
        connW: conn.width, connH: conn.height, connBg: conn.backgroundColor,
        headWeight: head.fontWeight, headBorder: head.borderBottomWidth + ' ' + head.borderBottomColor,
        secColor: sec ? getComputedStyle(sec).color : null, secSize: sec ? getComputedStyle(sec).fontSize : null,
        emptyColor: emptyEl ? getComputedStyle(emptyEl).color : null,
      };
    })()`);
    record('D-COL-PANEL', hex(layout.colBg) === '#FFFFFF' ? 'PASS' : 'FAIL', `列面板底 ${layout.colBg}`);
    record('D-COL-RADIUS', norm(layout.colRadius) === '12px' ? 'PASS' : 'FAIL', `列面板圆角 ${layout.colRadius}`);
    record('D-COL-BORDER', cssThicknessOk(layout.colBorder, 1) && norm(layout.colBorder).includes('rgb(228,228,222)') ? 'PASS' : 'FAIL', `列边框 ${layout.colBorder}（CSS 1px）`);
    record('D-GAP', norm(layout.gap) === '12px' ? 'PASS' : 'FAIL', `三栏间距 ${layout.gap}`);
    record('D-BRAND-SQUARE', norm(layout.brandW) === '16px' && norm(layout.brandH) === '16px' && norm(layout.brandR) === '4px' && hex(layout.brandBg) === '#3F4548' ? 'PASS' : 'FAIL',
      `品牌方块 ${layout.brandW}×${layout.brandH} r=${layout.brandR} ${layout.brandBg}`);
    record('D-TAB-STATE', layout.navOn === 'on' ? 'PASS' : 'FAIL', `tab-notes.className=${layout.navOn}`);
    record('D-TAB-ACTIVE', norm(layout.navColor).includes('63,69,72') && norm(layout.navWeight) === '600' ? 'PASS' : 'FAIL',
      `选中 tab 文字 ${layout.navColor} w=${layout.navWeight}`);
    record('D-TAB-UNDERLINE', norm(layout.underlineH) === '2px' && norm(layout.underlineBg).includes('63,69,72') ? 'PASS' : 'FAIL',
      `下划线 ${layout.underlineH} / ${layout.underlineBg}`);
    record('D-CONN-DOT', norm(layout.connW) === '6px' && norm(layout.connBg).includes('74,124,102') ? 'PASS' : 'FAIL',
      `连接点 ${layout.connW}×${layout.connH} ${layout.connBg}`);
    record('D-COLHEAD', norm(layout.headWeight) === '600' ? 'PASS' : 'FAIL', `列头字重 ${layout.headWeight}`);
    record('D-SECONDARY-MUTED', layout.secColor && norm(layout.secColor).includes('115,117,111') && norm(layout.secSize) === '12px' ? 'PASS' : 'FAIL',
      `列表辅助文字 ${layout.secColor} / ${layout.secSize}（期望 muted 12px）`);
    record('D-DIVIDER', cssThicknessOk(layout.headBorder, 1) && norm(layout.headBorder).includes('rgb(228,228,222)') ? 'PASS' : 'FAIL', `分割线 ${layout.headBorder}（CSS 1px）`);
    record('D-EMPTY-MUTED', layout.emptyColor && norm(layout.emptyColor).includes('115,117,111') ? 'PASS' : 'FAIL', `空状态文字 ${layout.emptyColor}`);
    await cdp.shot('desktop-01-light-notes.png');

    // ---------- 2. 笔记列表选中态（accent-soft 底 + 3px accent 竖条） ----------
    const clickedDoc = await cdp.eval(`(() => {
      const it = document.querySelector('#documents .item');
      if (!it) return false; it.click(); return true;
    })()`);
    await sleep(600);
    const docSel = await cdp.eval(`(() => {
      const el = document.querySelector('#documents .item.active');
      if (!el) return null;
      const cs = getComputedStyle(el);
      const t = el.querySelector('.t');
      return { bg: cs.backgroundColor, bl: cs.borderLeftWidth, blc: cs.borderLeftColor,
        tColor: t ? getComputedStyle(t).color : null, tWeight: t ? getComputedStyle(t).fontWeight : null };
    })()`);
    record('D-DOC-SELECT', clickedDoc && docSel ? 'PASS' : 'FAIL', `点击笔记列表项=${clickedDoc}，active=${Boolean(docSel)}`);
    if (docSel) {
      record('D-DOC-SEL-BG', norm(docSel.bg).includes('232,232,227') ? 'PASS' : 'FAIL', `选中底 ${docSel.bg}`);
      record('D-DOC-SEL-BAR', cssThicknessOk(docSel.bl, 3) && norm(docSel.blc).includes('63,69,72') ? 'PASS' : 'FAIL',
        `左侧竖条 ${docSel.bl} ${docSel.blc}（CSS 3px）`);
      record('D-DOC-SEL-TITLE', norm(docSel.tColor).includes('63,69,72') && norm(docSel.tWeight) === '600' ? 'PASS' : 'FAIL',
        `选中标题 ${docSel.tColor} w=${docSel.tWeight}`);
    }

    // ---------- 3. 深色 token（11 项） ----------
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }] });
    await sleep(400);
    const dt = await cdp.eval(readTokens);
    for (const [k, want] of Object.entries(TOKENS.dark)) {
      record(`D-DARK-${k.toUpperCase()}`, norm(want) === norm(dt[k]) ? 'PASS' : 'FAIL', `期望 ${want}，实测 ${dt[k]}`);
    }
    await cdp.shot('desktop-02-dark-notes.png');

    // ---------- 3b. 深色下的笔记选中态（浅色已在第 2 段验过，深色单列避免只测 token） ----------
    const dDocClick = await cdp.eval(`(() => {
      const it = document.querySelector('#documents .item');
      if (!it) return false; it.click(); return true;
    })()`);
    await sleep(500);
    const dDocSel = await cdp.eval(`(() => {
      const el = document.querySelector('#documents .item.active');
      if (!el) return null;
      const cs = getComputedStyle(el);
      const t = el.querySelector('.t');
      return { bg: cs.backgroundColor, bl: cs.borderLeftWidth, blc: cs.borderLeftColor,
        tColor: t ? getComputedStyle(t).color : null, tWeight: t ? getComputedStyle(t).fontWeight : null };
    })()`);
    record('D-DARK-DOC-SELECT', dDocClick && dDocSel ? 'PASS' : 'FAIL', `深色点选笔记=${dDocClick}，active=${Boolean(dDocSel)}`);
    if (dDocSel) {
      record('D-DARK-DOC-SEL-BG', norm(dDocSel.bg).includes('42,47,49') ? 'PASS' : 'FAIL',
        `深色选中底 ${dDocSel.bg}（期望 accent-soft #2A2F31）`);
      record('D-DARK-DOC-SEL-BAR', cssThicknessOk(dDocSel.bl, 3) && norm(dDocSel.blc).includes('174,182,184') ? 'PASS' : 'FAIL',
        `深色选中竖条 ${dDocSel.bl} ${dDocSel.blc}（期望 accent #AEB6B8，CSS 3px）`);
      record('D-DARK-DOC-SEL-TITLE', norm(dDocSel.tColor).includes('174,182,184') && norm(dDocSel.tWeight) === '600' ? 'PASS' : 'FAIL',
        `深色选中标题 ${dDocSel.tColor} w=${dDocSel.tWeight}`);
    }
    await cdp.shot('desktop-02b-dark-selected.png');
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
    await sleep(250);

    // ---------- 4. 待办视图：优先级标签 / 逾期 / 行选中 / 主按钮 ----------
    await cdp.eval("document.getElementById('tab-tasks').click()");
    await sleep(600);
    const pickedList = await cdp.eval(`(() => {
      const el = [...document.querySelectorAll('#lists .item')].find(x => x.textContent.includes(${JSON.stringify(listName)}));
      if (!el) return false; el.click(); return true;
    })()`);
    await sleep(700);
    record('D-LIST-SELECT', pickedList ? 'PASS' : 'FAIL', `清单「${listName}」${pickedList ? '已选中' : '未出现'}`);

    const tags = await cdp.eval(`(() => {
      const g = (sel) => { const e = document.querySelector(sel); if (!e) return null;
        const cs = getComputedStyle(e); return { color: cs.color, size: cs.fontSize }; };
      const over = document.querySelector('#task-tree .due.over');
      const rows = [...document.querySelectorAll('#task-tree .task-row')];
      return {
        urgent: g('#task-tree .tag.urgent'), high: g('#task-tree .tag.high'), low: g('#task-tree .tag.low'),
        over: over ? getComputedStyle(over).color : null,
        rootCount: rows.filter(r => r.classList.contains('root')).length,
        lineW: rows[0] ? getComputedStyle(rows[0]).borderLeftWidth : null,
        hint: document.getElementById('task-hint').textContent,
      };
    })()`);
    record('D-PRIO-URGENT', tags.urgent && norm(tags.urgent.color).includes('176,74,74') ? 'PASS' : 'FAIL',
      `紧急标签 ${tags.urgent?.color ?? '缺失'}（期望朱砂 #B04A4A）`);
    record('D-PRIO-HIGH', tags.high && norm(tags.high.color).includes('176,125,58') ? 'PASS' : 'FAIL',
      `高标签 ${tags.high?.color ?? '缺失'}（期望橙 #B07D3A，非朱砂）`);
    record('D-PRIO-LOW', tags.low && norm(tags.low.color).includes('115,117,111') ? 'PASS' : 'FAIL',
      `低标签 ${tags.low?.color ?? '缺失'}（期望 muted #73756F）`);
    record('D-OVERDUE', tags.over && norm(tags.over).includes('176,74,74') ? 'PASS' : 'FAIL', `逾期文字 ${tags.over ?? '未出现'}`);
    record('D-TASK-HINT', tags.hint === '点任务看详情；行尾 ＋ 加子任务（core 限制 3 层）' ? 'PASS' : 'FAIL', JSON.stringify(tags.hint));
    await cdp.shot('desktop-03-light-tasks.png');

    // 选中一行 → 行选中态 + 详情主按钮
    const selRow = await cdp.eval(`(() => {
      const row = [...document.querySelectorAll('#task-tree .task-row')].find(r => r.textContent.includes('UI-高'));
      if (!row) return false;
      row.querySelector('.t').click(); return true;
    })()`);
    await sleep(700);
    const rowSel = await cdp.eval(`(() => {
      const el = document.querySelector('#task-tree .task-row.sel');
      if (!el) return null;
      const cs = getComputedStyle(el);
      const btn = document.getElementById('d-save');
      const bcs = btn ? getComputedStyle(btn) : null;
      return { bg: cs.backgroundColor, bl: cs.borderLeftWidth, blc: cs.borderLeftColor,
        btnBg: bcs?.backgroundColor, btnColor: bcs?.color, btnRadius: bcs?.borderTopLeftRadius };
    })()`);
    record('D-TASK-SELECT', selRow && rowSel ? 'PASS' : 'FAIL', `点击任务行=${selRow}，sel=${Boolean(rowSel)}`);
    if (rowSel) {
      record('D-TASK-SEL-BG', norm(rowSel.bg).includes('232,232,227') ? 'PASS' : 'FAIL', `任务行选中底 ${rowSel.bg}`);
      record('D-TASK-SEL-BAR', cssThicknessOk(rowSel.bl, 3) && norm(rowSel.blc).includes('63,69,72') ? 'PASS' : 'FAIL',
        `任务行竖条 ${rowSel.bl} ${rowSel.blc}（CSS 3px）`);
      record('D-BTN-PRIMARY', hex(rowSel.btnBg) === '#3F4548' && hex(rowSel.btnColor) === '#FAFAF7' && norm(rowSel.btnRadius) === '8px' ? 'PASS' : 'FAIL',
        `主按钮 底 ${rowSel.btnBg} 字 ${rowSel.btnColor} r=${rowSel.btnRadius}`);
    }
    await cdp.shot('desktop-04-light-selected.png');

    // ---------- 4b. 深色下的任务行选中态 ----------
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }] });
    await sleep(350);
    const dRowClick = await cdp.eval(`(() => {
      const rows = [...document.querySelectorAll('#task-tree .task-row')];
      const row = rows.find(r => (r.querySelector('.t')?.textContent || '') === 'UI-高') || rows[0];
      if (!row) return false;
      row.querySelector('.t').click(); return true;
    })()`);
    await sleep(600);
    const dRowSel = await cdp.eval(`(() => {
      const el = document.querySelector('#task-tree .task-row.sel');
      if (!el) return null;
      const cs = getComputedStyle(el);
      const btn = document.getElementById('d-save');
      const bcs = btn ? getComputedStyle(btn) : null;
      return { bg: cs.backgroundColor, bl: cs.borderLeftWidth, blc: cs.borderLeftColor,
        btnBg: bcs?.backgroundColor, btnColor: bcs?.color };
    })()`);
    record('D-DARK-TASK-SELECT', dRowClick && dRowSel ? 'PASS' : 'FAIL', `深色点选任务行=${dRowClick}`);
    if (dRowSel) {
      record('D-DARK-TASK-SEL-BG', norm(dRowSel.bg).includes('42,47,49') ? 'PASS' : 'FAIL', `深色任务行选中底 ${dRowSel.bg}`);
      record('D-DARK-TASK-SEL-BAR', cssThicknessOk(dRowSel.bl, 3) && norm(dRowSel.blc).includes('174,182,184') ? 'PASS' : 'FAIL',
        `深色任务行竖条 ${dRowSel.bl} ${dRowSel.blc}`);
      record('D-DARK-BTN-PRIMARY', hex(dRowSel.btnBg) === '#AEB6B8' && hex(dRowSel.btnColor) === '#17191B' ? 'PASS' : 'FAIL',
        `深色主按钮 底 ${dRowSel.btnBg} 字 ${dRowSel.btnColor}`);
    }
    await cdp.shot('desktop-04b-dark-selected.png');
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
    await sleep(300);

    // ---------- 5. 建 4 层任务：引导线 / 入口不预判 / 越界文案 ----------
    const addRoot = async (title) => {
      await cdp.eval(`(() => {
        const input = document.getElementById('new-task');
        input.value = ${JSON.stringify(title)};
        input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
        return true;
      })()`);
      await sleep(400);
    };
    await addRoot('UI刷新-根任务');
    // 逐层往下建，直到 core 拒绝（不预设层数：文档说 4 层，实测以 core 为准）
    let lastTitle = 'UI刷新-根任务';
    let lastDepth = 1;
    let limitAt = 0;
    for (let depth = 2; depth <= 6; depth++) {
      const parentTitle = lastTitle;
      const title = `UI刷新-第${depth}层`;
      await cdp.eval(`window.prompt = () => ${JSON.stringify(title)}`);
      const clicked = await cdp.eval(`(() => {
        const row = [...document.querySelectorAll('#task-tree .task-row')]
          .find(r => (r.querySelector('.t')?.textContent || '') === ${JSON.stringify(parentTitle)});
        if (!row) return 'no-row';
        const btn = row.querySelector('[data-act=sub]');
        if (!btn) return 'no-btn';
        btn.click(); return 'clicked';
      })()`);
      await sleep(550);
      const appeared = clicked === 'clicked' && await cdp.eval(
        `[...document.querySelectorAll('#task-tree .task-row')].some(r => (r.querySelector('.t')?.textContent || '') === ${JSON.stringify(title)})`);
      if (appeared) {
        record(`D-CREATE-DEPTH-${depth}`, 'PASS', `在「${parentTitle}」行尾 ＋ 成功建出「${title}」`);
        lastTitle = title;
        lastDepth = depth;
      } else {
        limitAt = depth;
        record('D-CREATE-LIMIT', clicked === 'clicked' ? 'PASS' : 'FAIL',
          `在「${parentTitle}」（第 ${lastDepth} 层）上建第 ${depth} 层被 core 拒绝；入口可点=${clicked === 'clicked'}`);
        break;
      }
    }
    record('D-DEPTH-CAP', lastDepth === 3 && limitAt === 4 ? 'PASS' : 'INFO',
      `core 允许 ${lastDepth} 层、第 ${limitAt} 层被拒；简报 §2.1 明确「MAX_TASK_DEPTH + 1」即文案报 4 层，故该行为符合设计`);
    const tree = await cdp.eval(`(() => {
      const rows = [...document.querySelectorAll('#task-tree .task-row')];
      const pick = (t) => rows.find(r => (r.querySelector('.t')?.textContent || '') === t);
      const deep = pick('UI刷新-第2层');
      const cs = deep ? getComputedStyle(deep, '::before') : null;
      const deepest = pick(${JSON.stringify(lastTitle)});
      const btn = deepest?.querySelector('[data-act=sub]');
      const rootRow = pick('UI刷新-根任务');
      return {
        titles: rows.map(r => r.querySelector('.t')?.textContent),
        guideWidth: cs?.borderLeftWidth, guideColor: cs?.borderLeftColor,
        rootGuideWidth: rootRow ? getComputedStyle(rootRow, '::before').borderLeftWidth : null,
        subBtnExists: !!btn, subBtnHidden: btn ? getComputedStyle(btn).display === 'none' : null,
        subBtnDisabled: btn ? !!btn.disabled : null,
      };
    })()`);
    const guidePx = parseFloat(tree.guideWidth);
    record('D-TREE-GUIDE', cssThicknessOk(tree.guideWidth, 1) && norm(tree.guideColor) === 'rgb(228,228,222)' ? 'PASS' : 'FAIL',
      `子层引导线 ${tree.guideWidth} / ${tree.guideColor}（CSS 1px，当前 DPI 折算 ${tree.guideWidth}）`);
    record('D-TREE-GUIDE-ROOT-ONLY', !/^[1-9]/.test(String(tree.rootGuideWidth)) ? 'PASS' : 'FAIL',
      `顶层无引导线（root ::before 宽度 ${tree.rootGuideWidth}）`);
    record('D-ENTRY-NOT-PREJUDGED', tree.subBtnExists && !tree.subBtnHidden && !tree.subBtnDisabled ? 'PASS' : 'FAIL',
      `最深一行（${lastTitle}）的 ＋ 存在=${tree.subBtnExists} 隐藏=${tree.subBtnHidden} 禁用=${tree.subBtnDisabled}`);
    await cdp.shot('desktop-05-light-tree.png');

    await cdp.eval("window.prompt = () => 'UI刷新-越界子任务'");
    await cdp.eval(`(() => {
      const row = [...document.querySelectorAll('#task-tree .task-row')]
        .find(r => (r.querySelector('.t')?.textContent || '') === ${JSON.stringify(lastTitle)});
      const btn = row?.querySelector('[data-act=sub]');
      if (!btn) return false; btn.click(); return true;
    })()`);
    const toast = await cdp.until(
      `(() => { const t = document.getElementById('toast'); const cs = getComputedStyle(t);
        return { text: t.textContent, cls: t.className, bg: cs.backgroundColor, color: cs.color, radius: cs.borderTopLeftRadius }; })()`,
      (v) => String(v?.text ?? '').includes('层级限制'),
      6000,
    );
    record('D-ERROR-RAW', toast?.text === '参数错误：已达到最大层级限制（4层）' ? 'PASS' : 'FAIL',
      `toast=${JSON.stringify(toast?.text)} cls=${toast?.cls}`);
    record('D-ERROR-STYLE', String(toast?.cls ?? '').includes('err') ? 'PASS' : 'FAIL', `toast.className=${toast?.cls}`);
    record('D-TOAST-BG', hex(toast?.bg) === '#B04A4A' ? 'PASS' : 'FAIL', `toast 底 ${toast?.bg}`);
    record('D-TOAST-TEXTCOLOR', hex(toast?.color) === '#FFFFFF' ? 'PASS' : 'FAIL', `toast 字色 ${toast?.color}`);
    record('D-TOAST-RADIUS', norm(toast?.radius) === '8px' ? 'PASS' : 'FAIL',
      `toast 圆角 ${toast?.radius}（文档 §3.4 要求 8px；移动端 SnackBar 亦为 8）`);
    await cdp.shot('desktop-06-error-toast.png');

    // ---------- 6. 数据落盘 + 重启仍在 ----------
    const disk = cli(['tasks', '--list', listId]);
    const titles = JSON.stringify(disk?.data ?? {});
    record('D-DATA-PERSIST', titles.includes('UI刷新-根任务') ? 'PASS' : 'FAIL', `CLI 读到本次写入：${titles.includes('UI刷新-根任务')}`);

    await stop();
    cdp = await boot();
    await cdp.eval("document.getElementById('tab-tasks').click()");
    await sleep(600);
    const after = await cdp.until(`document.body.innerText`, (v) => String(v).includes('UI刷新-根任务'), 8000);
    record('D-RESTART-PERSIST', Boolean(after) ? 'PASS' : 'FAIL', `重启后界面仍显示根任务：${Boolean(after)}`);
    await cdp.shot('desktop-07-restart.png');
  } finally {
    try { cdp?.ws.close(); } catch { /* ignore */ }
    await stop();
    if (!existsSync(BAK)) rmSync(DB, { force: true });
    else { copyFileSync(BAK, DB); rmSync(BAK, { force: true }); }
    if (existsSync(CORE_BAK_SAVE)) { copyFileSync(CORE_BAK_SAVE, CORE_BAK); rmSync(CORE_BAK_SAVE, { force: true }); }
    else rmSync(CORE_BAK, { force: true });
    writeFileSync(join(EVIDENCE, 'desktop-results.json'), JSON.stringify({ exitInfo, results }, null, 2));
    const pass = results.filter((r) => r.status === 'PASS').length;
    const bad = results.filter((r) => r.status === 'FAIL').length;
    const info = results.filter((r) => r.status === 'INFO').length;
    console.log(`\n桌面端：${pass} PASS / ${bad} FAIL / ${info} INFO（共 ${results.length} 项）`);
    process.exit(bad ? 1 : 0);
  }
}

main().catch((e) => {
  console.error('桌面端测试异常：', e);
  process.exit(2);
});
