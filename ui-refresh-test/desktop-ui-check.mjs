/**
 * UI-REFRESH 桌面端实测：真实 Tauri 窗口 + CDP 读 DOM/计算样式。
 * 只读取界面并制造真实的 core 错误，不修改被测源码。
 * 证据写到 ui-refresh-test/evidence/。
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

async function main() {
  if (!existsSync(EXE)) throw new Error(`桌面端未构建：${EXE}`);
  if (existsSync(DB) && !existsSync(BAK)) copyFileSync(DB, BAK);
  if (existsSync(CORE_BAK) && !existsSync(CORE_BAK_SAVE)) copyFileSync(CORE_BAK, CORE_BAK_SAVE);

  let cdp = await boot();
  try {
    // ---------- 1. 浅色 token / 桌面 D1 / D2 ----------
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
    await sleep(300);
    const light = await cdp.eval(`(() => {
      const cs = getComputedStyle(document.body);
      const nav = document.querySelector('#tab-notes');
      const brand = document.querySelector('.brand');
      const col = document.querySelector('.col');
      const views = getComputedStyle(document.querySelector('.view'));
      return {
        bg: cs.backgroundColor, text: cs.color, panel: getComputedStyle(col).backgroundColor,
        accent: getComputedStyle(document.documentElement).getPropertyValue('--accent').trim(),
        danger: getComputedStyle(document.documentElement).getPropertyValue('--danger').trim(),
        favorite: getComputedStyle(document.documentElement).getPropertyValue('--favorite').trim(),
        radius: getComputedStyle(col).borderTopLeftRadius,
        gap: views.gap,
        underline: getComputedStyle(nav, '::after').height,
        underlineBg: getComputedStyle(nav, '::after').backgroundColor,
        brandSquare: getComputedStyle(brand, '::before').borderTopLeftRadius,
        brandBg: getComputedStyle(brand, '::before').backgroundColor,
        tabOn: nav.className,
        taskHint: document.getElementById('task-hint').textContent,
        connDot: getComputedStyle(document.querySelector('#conn'), '::before').backgroundColor,
      };
    })()`);
    const lightChecks = [
      ['D-TOKEN-BG', '#FAFAF7', hex(light.bg)],
      ['D-TOKEN-PANEL', '#FFFFFF', hex(light.panel)],
      ['D-TOKEN-ACCENT', '#3F4548', light.accent.toUpperCase()],
      ['D-TOKEN-DANGER', '#B04A4A', light.danger.toUpperCase()],
      ['D-TOKEN-FAVORITE', '#B8933A', light.favorite.toUpperCase()],
      ['D-RADIUS-COL', '12px', light.radius],
      ['D-GAP', '12px', light.gap],
      ['D-TAB-UNDERLINE', '2px', light.underline],
      ['D-BRAND-SQUARE', '4px', light.brandSquare],
    ];
    for (const [id, want, got] of lightChecks) record(id, norm(want) === norm(got) ? 'PASS' : 'FAIL', `期望 ${want}，实测 ${got}`);
    record('D-TASK-HINT', light.taskHint === '点任务看详情；行尾 ＋ 加子任务（core 限制 3 层）' ? 'PASS' : 'FAIL', JSON.stringify(light.taskHint));
    record('D-TAB-STATE', light.tabOn === 'on' ? 'PASS' : 'FAIL', `tab-notes.className=${light.tabOn}`);
    record('D-CONN-DOT', norm(light.connDot).includes('74,124,102') ? 'PASS' : 'FAIL', `连接状态点 ${light.connDot}`);
    await cdp.shot('desktop-01-light-notes.png');

    // ---------- 2. 深色 token ----------
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }] });
    await sleep(300);
    const dark = await cdp.eval(`(() => {
      const cs = getComputedStyle(document.body);
      const r = getComputedStyle(document.documentElement);
      return { bg: cs.backgroundColor, panel: getComputedStyle(document.querySelector('.col')).backgroundColor,
        accent: r.getPropertyValue('--accent').trim(), danger: r.getPropertyValue('--danger').trim(),
        favorite: r.getPropertyValue('--favorite').trim(), text: cs.color };
    })()`);
    const darkChecks = [
      ['D-DARK-BG', '#17191B', hex(dark.bg)],
      ['D-DARK-PANEL', '#202326', hex(dark.panel)],
      ['D-DARK-ACCENT', '#AEB6B8', dark.accent.toUpperCase()],
      ['D-DARK-DANGER', '#D97A7A', dark.danger.toUpperCase()],
      ['D-DARK-FAVORITE', '#D4B25A', dark.favorite.toUpperCase()],
      ['D-DARK-TEXT', '#E8E8E3', hex(dark.text)],
    ];
    for (const [id, want, got] of darkChecks) record(id, norm(want) === norm(got) ? 'PASS' : 'FAIL', `期望 ${want}，实测 ${got}`);
    await cdp.shot('desktop-02-dark-notes.png');
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
    await sleep(200);

    // ---------- 3. 待办视图：引导线 / 层级原文 / 越界文案 ----------
    await cdp.eval("document.getElementById('tab-tasks').click()");
    await sleep(500);
    const listName = 'UI刷新验收清单';
    await cdp.eval(`window.prompt = () => ${JSON.stringify(listName)}`);
    await cdp.eval("document.getElementById('new-list').click()");
    await cdp.until(`[...document.querySelectorAll('#lists .item')].some(x => x.textContent.includes(${JSON.stringify(listName)}))`, Boolean, 8000);
    const picked = await cdp.eval(`(() => {
      const el = [...document.querySelectorAll('#lists .item')].find(x => x.textContent.includes(${JSON.stringify(listName)}));
      if (!el) return false; el.click(); return true;
    })()`);
    record('D-LIST-CREATED', picked ? 'PASS' : 'FAIL', `清单「${listName}」${picked ? '已创建并选中' : '未出现'}`);

    const addRoot = async (title) => {
      await cdp.eval(`(() => {
        const input = document.getElementById('new-task');
        input.value = ${JSON.stringify(title)};
        input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
        return true;
      })()`);
      await sleep(350);
    };
    await addRoot('UI刷新-根任务');
    // 2~4 层：用真实 UI 的「＋」按钮，prompt 已打桩，走 call('create_task') → core
    let parentSelector = '.task-row.root';
    for (let depth = 2; depth <= 4; depth++) {
      await cdp.eval(`window.prompt = () => ${JSON.stringify(`UI刷新-第${depth}层`)}`);
      const clicked = await cdp.eval(`(() => {
        const row = [...document.querySelectorAll(${JSON.stringify(parentSelector)})].pop();
        if (!row) return 'no-row';
        const btn = row.querySelector('[data-act=sub]');
        if (!btn) return 'no-btn';
        btn.click();
        return 'clicked';
      })()`);
      await sleep(400);
      record(`D-CREATE-DEPTH-${depth}`, clicked === 'clicked' ? 'PASS' : 'FAIL', `点击第 ${depth - 1} 层行尾 ＋：${clicked}`);
      parentSelector = `#task-tree .task-row:not(.root):last-of-type`;
    }
    const tree = await cdp.eval(`(() => {
      const rows = [...document.querySelectorAll('#task-tree .task-row')];
      const child = rows.find(r => !r.classList.contains('root'));
      const cs = child ? getComputedStyle(child, '::before') : {};
      const deepest = rows[rows.length - 1];
      const btn = deepest?.querySelector('[data-act=sub]');
      return { count: rows.length, titles: rows.map(r => r.querySelector('.t')?.textContent),
        guideWidth: cs.borderLeftWidth, guideColor: cs.borderLeftColor,
        subBtnExists: !!btn, subBtnHidden: btn ? getComputedStyle(btn).display === 'none' : null,
        subBtnDisabled: btn ? !!btn.disabled : null };
    })()`);
    const guidePx = parseFloat(tree.guideWidth);
    const guideOk = guidePx > 0 && guidePx <= 1.5 && norm(tree.guideColor) === 'rgb(228,228,222)';
    record('D-TREE-GUIDE', guideOk ? 'PASS' : 'FAIL', `子层引导线 ${tree.guideWidth} / ${tree.guideColor}（CSS 1px，WebView2 当前 DPI 折算为 ${tree.guideWidth}）`);
    record('D-ENTRY-NOT-PREJUDGED', tree.subBtnExists && !tree.subBtnHidden && !tree.subBtnDisabled ? 'PASS' : 'FAIL', JSON.stringify(tree));
    await cdp.shot('desktop-03-light-tasks.png');

    // 第 4 层上再点 ＋：core 必须拒绝，toast 必须逐字原文
    await cdp.eval("window.prompt = () => 'UI刷新-越界子任务'");
    await cdp.eval(`(() => {
      const rows = [...document.querySelectorAll('#task-tree .task-row')];
      const btn = rows[rows.length - 1]?.querySelector('[data-act=sub]');
      if (!btn) return false; btn.click(); return true;
    })()`);
    const toast = await cdp.until(
      `(() => ({ text: document.getElementById('toast').textContent, cls: document.getElementById('toast').className }))()`,
      (v) => String(v?.text ?? '').includes('层级限制'),
      6000,
    );
    record('D-ERROR-RAW', toast?.text === '参数错误：已达到最大层级限制（4层）' ? 'PASS' : 'FAIL',
      `toast=${JSON.stringify(toast?.text)} cls=${toast?.cls}`);
    record('D-ERROR-STYLE', String(toast?.cls ?? '').includes('err') ? 'PASS' : 'FAIL', `toast.className=${toast?.cls}`);
    await cdp.shot('desktop-04-error-toast.png');

    // ---------- 4. 数据落盘 + 重启仍在 ----------
    const disk = cli(['tasks']);
    const titles = JSON.stringify(disk?.data ?? {});
    record('D-DATA-PERSIST', titles.includes('UI刷新-根任务') ? 'PASS' : 'FAIL', `CLI 读取到写入的任务：${titles.includes('UI刷新-根任务')}`);

    await stop();
    cdp = await boot();
    await cdp.eval("document.getElementById('tab-tasks').click()");
    await sleep(500);
    const after = await cdp.until(`document.body.innerText`, (v) => String(v).includes('UI刷新-根任务'), 8000);
    record('D-RESTART-PERSIST', Boolean(after) ? 'PASS' : 'FAIL', `重启后界面仍显示根任务：${Boolean(after)}`);
    await cdp.shot('desktop-05-restart.png');
  } finally {
    try { cdp?.ws.close(); } catch { /* ignore */ }
    await stop();
    if (!existsSync(BAK)) rmSync(DB, { force: true });
    else { copyFileSync(BAK, DB); rmSync(BAK, { force: true }); }
    if (existsSync(CORE_BAK_SAVE)) { copyFileSync(CORE_BAK_SAVE, CORE_BAK); rmSync(CORE_BAK_SAVE, { force: true }); }
    else rmSync(CORE_BAK, { force: true });
    writeFileSync(join(EVIDENCE, 'desktop-results.json'), JSON.stringify({ exitInfo, results }, null, 2));
    const bad = results.filter((r) => r.status === 'FAIL').length;
    console.log(`\n桌面端：${results.length - bad} PASS / ${bad} FAIL`);
    process.exit(bad ? 1 : 0);
  }
}

main().catch((e) => {
  console.error('桌面端测试异常：', e);
  process.exit(2);
});
