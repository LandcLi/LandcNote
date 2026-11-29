/**
 * 桌面端「也能看到」的自动化证据。
 *
 * ## 它回答的是哪句话
 *
 * `02-roadmap.md` 阶跃 1 出口条件二：**CLI 写进去的，桌面端也能看到**。
 * 2026-11-25 那次是人工点的（Win32 消息级点击 + 截图，脚本在 `C:\Temp\winui.py`，
 * 没入库，机器一换就作废）。这份把同一件事变成一条命令。
 *
 * ## 为什么不点鼠标了
 *
 * 上次踩了两个坑：`PrintWindow` 抓 WebView2 会拿到陈旧帧（必须 BitBlt 从屏幕 DC 抓）；
 * 点击坐标要按实测像素来，估差 5～10px 就只是选中行、没勾上。
 * 两者都是**用像素猜结构**的代价。WebView2 支持 DevTools 协议，直接读 DOM 就没有猜：
 * 「页面上有没有这行字」变成 `document.body.innerText` 里的一次字符串查找，
 * 「点了按钮会怎样」变成一次 `.click()` + 等状态收敛。
 *
 * ## 边界（别把绿当全绿）
 *
 * 它验的是**读方向**：数据在磁盘上 → 桌面端渲染出来。写方向（在界面上改，
 * CLI 读得到）只覆盖了「点标签切换视图」这一层，没有覆盖正文编辑与保存。
 * 那部分仍只有 2026-11-25 的手点记录。
 *
 * 用法：
 *   node tooling/desktop-verify.mjs [--exe <路径>] [--port 9333] [--keep-data]
 * 退出码：0 全过｜1 有失败｜2 环境不满足
 *
 * ## 会动你的真实数据目录（有备份）
 *
 * Tauri 的 `app_data_dir()` 是 `%APPDATA%\<identifier>`，没有环境变量能改，所以
 * 只能往真目录里写。脚本开工前把 `note.json` 复制成 `note.json.verify-backup`，
 * 收工时还原。`--keep-data` 可以留着自己点着看。
 */

import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, "..");
const WIN = process.platform === "win32";
const argOf = (name, dflt) => {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 && process.argv[i + 1] ? process.argv[i + 1] : dflt;
};
const EXE =
  argOf("exe", null) ||
  join(REPO, "desktop/target", WIN ? "x86_64-pc-windows-msvc/debug" : "debug", WIN ? "landc-note-desktop.exe" : "landc-note-desktop");
const PORT = Number(argOf("port", "9333"));
const KEEP = process.argv.includes("--keep-data");
const CLI = join(REPO, "rust/target/debug", WIN ? "note-cli.exe" : "note-cli");

if (!existsSync(EXE)) {
  console.error(`找不到桌面端可执行文件：${EXE}\n先跑 tooling/build-desktop.ps1`);
  process.exit(2);
}
if (!process.platform || !process.env.APPDATA) {
  console.error("这个脚本只处理 Windows（%APPDATA% 定位数据目录）");
  process.exit(2);
}

let ok = 0;
let bad = 0;
const pass = (d) => {
  ok += 1;
  console.log(`  \x1b[32m✔\x1b[0m ${d}`);
};
const fail = (d, want, got) => {
  bad += 1;
  console.log(`  \x1b[31m✗\x1b[0m ${d}\n      期望：${want}\n      实际：${got}`);
};
const eq = (d, want, got) => (String(want) === String(got) ? pass(d) : fail(d, want, got));
const truthy = (d, v) => (v ? pass(d) : fail(d, "真值", JSON.stringify(v)));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---------------------------------------------------------------------------
// 数据目录：备份 → 写入夹具 → 收工还原
// ---------------------------------------------------------------------------
const DIR = join(process.env.APPDATA, "com.landc.note");
const DB = join(DIR, "note.json");
const BAK = join(DIR, "note.json.verify-backup");
// core 自己在保存时会写 `note.json.bak`（崩溃恢复用）。它也是"你的数据"的一部分，
// 一起备份/还原，否则收工后目录里会留一个和我们夹具版本对不上的陈旧备份。
const CORE_BAK = join(DIR, "note.json.bak");
const CORE_BAK_SAVE = join(DIR, "note.json.bak.verify-backup");
const TITLE = "桌面端可见性";
const TASK = "桌面端待办";

if (existsSync(DB) && !existsSync(BAK)) copyFileSync(DB, BAK);
if (existsSync(CORE_BAK) && !existsSync(CORE_BAK_SAVE)) copyFileSync(CORE_BAK, CORE_BAK_SAVE);

function cli(args, input) {
  const r = spawnSync(CLI, ["--json", "--db", DB, ...args], {
    encoding: "buffer",
    input: input === undefined ? undefined : Buffer.from(input, "utf8"),
  });
  try {
    return JSON.parse(r.stdout.toString());
  } catch {
    return { ok: false, raw: r.stdout?.toString(), err: r.stderr?.toString() };
  }
}

let child;
// 收尾：先杀进程、**等它真的退出**，再还原数据目录。
//
// 顺序不能反。2026-11-29 实测过一次反过来的后果：`child.kill()` 是异步的，
// 紧接着就把备份复制回 note.json，而 app 退出时还会把内存里的状态刷一遍盘 ——
// 还原被它盖掉，用户的真实数据里就留下了我们的夹具（下一次跑还会「清单已存在」）。
// 一个只读验证脚本动了别人的数据，这种事故不该有第二次。
//
// 判据用 exit 事件的标志位，不看 `exitCode`：被信号杀死的进程 `exitCode` 恒为 null
// （信号在 `signalCode` 里），第一版按 `exitCode !== null` 判断，于是进程明明退了
// 还在报「没有退出」—— 验证脚本自己也得被验证。
let exited = false;
const waitExit = (ms) =>
  Promise.race([new Promise((r) => (exited ? r() : child.once("exit", r))), sleep(ms)]);

const cleanup = async (code) => {
  try {
    if (child && !exited) {
      child.kill();
      await waitExit(3000);
      if (!exited) {
        // kill 没生效（Windows 上偶发）：再补一刀，仍然等
        try {
          child.kill("SIGKILL");
        } catch {
          /* 已经没了 */
        }
        await waitExit(2000);
      }
      if (!exited) {
        console.error("警告：桌面端进程没有退出，数据还原可能与它的内存状态相撞");
      }
    }
  } catch {
    /* ignore */
  }
  if (!KEEP) {
    try {
      if (existsSync(BAK)) copyFileSync(BAK, DB);
      else rmSync(DB, { force: true });
      rmSync(BAK, { force: true });
      if (existsSync(CORE_BAK_SAVE)) copyFileSync(CORE_BAK_SAVE, CORE_BAK);
      else rmSync(CORE_BAK, { force: true });
      rmSync(CORE_BAK_SAVE, { force: true });
    } catch (e) {
      console.error(`还原数据目录失败：${e.message}`);
    }
  }
  process.exit(code);
};

// ---------------------------------------------------------------------------
// CDP：用一个极小的客户端，只实现 Runtime.evaluate
// ---------------------------------------------------------------------------
class Cdp {
  constructor(ws) {
    this.ws = ws;
    this.seq = 0;
    this.waiting = new Map();
    ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(ev.data);
      const w = this.waiting.get(msg.id);
      if (w) {
        this.waiting.delete(msg.id);
        msg.error ? w.reject(new Error(JSON.stringify(msg.error))) : w.resolve(msg.result);
      }
    });
  }

  static async attach(port, timeoutMs = 30000) {
    const deadline = Date.now() + timeoutMs;
    let lastErr = "没有拿到 CDP 目标";
    while (Date.now() < deadline) {
      try {
        const res = await fetch(`http://127.0.0.1:${port}/json/list`);
        const list = await res.json();
        // 只要 page：Tauri 可能还有 devtools 之类的目标
        const page = list.find((t) => t.type === "page" && t.webSocketDebuggerUrl);
        if (page) {
          const ws = new WebSocket(page.webSocketDebuggerUrl);
          await new Promise((res2, rej) => {
            ws.addEventListener("open", res2, { once: true });
            ws.addEventListener("error", () => rej(new Error("CDP WebSocket 连不上")), { once: true });
          });
          return new Cdp(ws);
        }
      } catch (e) {
        lastErr = e.message;
      }
      await sleep(250);
    }
    throw new Error(`等 CDP 超时（${timeoutMs}ms）：${lastErr}`);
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

  /** 在页面里求值，返回 JS 值（不是 RemoteObject）。 */
  async eval(expression) {
    const r = await this.send("Runtime.evaluate", {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (r.exceptionDetails) {
      const d = r.exceptionDetails.exception?.description ?? r.exceptionDetails.text;
      throw new Error(`页面里报错：${d}`);
    }
    return r.result?.value;
  }

  /** 等页面加载完成。cdp 一连上就求值会撞上"body 还不存在"，症状是 Uncaught。 */
  async waitForLoad(timeoutMs = 15000) {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      try {
        const st = await this.eval("document.readyState + '|' + (document.body ? document.body.innerText.length : -1)");
        const [ready, len] = String(st).split("|");
        if (ready === "complete" && Number(len) > 0) return;
      } catch {
        /* 还在解析，下一轮再看 */
      }
      await sleep(150);
    }
    throw new Error("页面 15s 内没渲染出内容");
  }

  /** 等到页面文本里出现某串，返回 true/false（不抛）。 */
  async waitForText(needle, timeoutMs = 8000) {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      if ((await this.eval("document.body.innerText")).includes(needle)) return true;
      await sleep(200);
    }
    return false;
  }

  /**
   * 反复求值直到满足条件，返回最后一次的值（超时不抛）。
   *
   * 为什么需要它：清单树和任务行是**异步加载**的，body 文本先出现、列表后到。
   * 第一版只给「笔记是否出现」做了 8 秒轮询，找清单/找任务行都是一次性求值 ——
   * 2026-11-29 本机就撞到过一次 8/11：清单没渲染完，`no-list` 之后三条连锁红，
   * 报错指向的是「清单列表里找不到」，真因是「还没加载」。CI 的冷启动只会更慢。
   *
   * 副作用要求：`expression` 必须**幂等**（重复执行等价于一次）。点击就别塞进来
   * —— 勾选框点两次等于没点，而且看起来还是绿的。
   */
  async until(expression, okFn, timeoutMs = 8000) {
    const deadline = Date.now() + timeoutMs;
    let last;
    while (Date.now() < deadline) {
      last = await this.eval(expression);
      if (okFn(last)) return last;
      await sleep(200);
    }
    return last;
  }
}

// ---------------------------------------------------------------------------
// 开工
// ---------------------------------------------------------------------------
console.log(`桌面端：${EXE}`);
console.log(`数据目录：${DIR}${existsSync(BAK) ? "（有既有数据，已备份）" : ""}`);

// 夹具：用 CLI 写，桌面端只能"看见"而不能"造"，否则这条断言是自证
const a1 = cli(["add", "--body", "@-", "--", TITLE], "桌面端应当能显示这段正文\n第二行");
const tl = cli(["list-add", "验证清单"]);
const a2 = cli(["task-add", TASK, "--list", tl.data?.id ?? ""]);
// 三步都要断言。此前只查了 a1/a2，`list-add` 失败时它静默落到默认清单，
// 后面三条断言会以「no-list / no-row」的样子红 —— 离真相（清单没建出来）很远。
const fixtureOk = a1.ok === true && tl.ok === true && a2.ok === true;
truthy("夹具写入成功（CLI 视角，笔记 + 清单 + 任务）", fixtureOk);
if (!fixtureOk) {
  console.log(JSON.stringify({ add: a1, listAdd: tl, taskAdd: a2 }, null, 2));
  await cleanup(1);
}

// 起界面。WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS 是 WebView2 loader 认的变量，
// 不需要改一行代码就能开调试端口 —— 这比"给桌面端加个测试开关"更干净：
// 验证手段不该留在产品里。
child = spawn(EXE, [], {
  env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` },
  stdio: ["ignore", "ignore", "pipe"],
});
let stderr = "";
child.stderr.on("data", (b) => {
  stderr += b.toString();
});
child.on("exit", (code) => {
  exited = true;
  if (code !== 0 && code !== null) console.error(`桌面端退出码 ${code}\n${stderr.slice(0, 800)}`);
});

let cdp;
try {
  console.log("\n\x1b[1m一、进程与调试端口\x1b[0m");
  cdp = await Cdp.attach(PORT);
  pass("窗口起来且 CDP 可连（说明 WebView2 真的在渲染）");
  await cdp.waitForLoad();
  pass("页面渲染完成（readyState=complete 且 body 有内容）");
  eq("页面标题", "LandcNote", await cdp.eval("document.title"));

  console.log("\n\x1b[1m二、CLI 写的，界面看得到（出口条件二）\x1b[0m");
  truthy(`笔记列表里出现「${TITLE}」`, await cdp.waitForText(TITLE));
  const stats = await cdp.eval("document.getElementById('stats').textContent");
  truthy(`统计条已渲染（${stats}）`, /笔记\s*\d+/.test(stats ?? ""));

  // 待办视图：点标签而不是猜坐标
  await cdp.eval("document.getElementById('tab-tasks').click()");
  eq(
    "切换视图后标签态正确",
    "on",
    await cdp.until("document.getElementById('tab-tasks').className", (v) => v === "on", 3000),
  );

  // 任务在「验证清单」里，而界面默认选中默认清单 —— 所以要先切清单。
  // 这一步顺带验了「清单切换会重新取树」，上一轮手点时是单独点过的。
  // 用 until 而不是一次性求值：清单树是异步拉的，body 文本先到、列表后到。
  // 重复点同一项是幂等的，所以点击可以放在里面。
  const picked = await cdp.until(
    `(() => {
      const el = [...document.querySelectorAll('#lists .item')]
        .find((x) => x.textContent.includes('验证清单'));
      if (!el) return 'no-list';
      el.click();
      return 'clicked';
    })()`,
    (v) => v === "clicked",
  );
  eq("清单列表里能找到「验证清单」并切过去", "clicked", picked);
  truthy(`待办视图渲染出「${TASK}」`, await cdp.waitForText(TASK));

  // 勾选框**不能**放进 until：点两次等于没点，而结果还是绿的。
  // 所以先等行出现（幂等的探测），再点一次。
  await cdp.until(
    `(() => {
      const row = [...document.querySelectorAll('.task-row')]
        .find((r) => r.textContent.includes(${JSON.stringify(TASK)}));
      return row ? 'row' : 'no-row';
    })()`,
    (v) => v === "row",
  );

  // 界面上勾一次完成 → 回磁盘看。这是写方向的最小一条：证明界面的动作
  // 真的落到同一份数据文件，而不是画在内存里。
  const clicked = await cdp.eval(`(() => {
    const row = [...document.querySelectorAll('.task-row')]
      .find((r) => r.textContent.includes(${JSON.stringify(TASK)}));
    if (!row) return 'no-row';
    const box = row.querySelector('input[type=checkbox]');
    if (!box) return 'no-checkbox';
    box.click();
    return 'clicked';
  })()`);
  eq("界面上勾选框可点（结构没变）", "clicked", clicked);
  if (clicked === "clicked") {
    await sleep(1000);
    const all = JSON.stringify(cli(["tasks"]).data ?? []);
    truthy("界面上勾选后，磁盘上 done=true（CLI 读同一份文件）",
      /"done":true/.test(all) && all.includes(TASK.replace(/"/g, "")));
  }
} catch (e) {
  fail("桌面端验证中断", "跑完所有断言", e.message);
  if (stderr) console.log(`      桌面端 stderr：${stderr.slice(0, 600)}`);
} finally {
  try {
    cdp?.ws.close();
  } catch {
    /* ignore */
  }
  console.log(`\n${bad === 0 ? "\x1b[32m" : "\x1b[31m"}结果：${ok} 过 / ${bad} 败\x1b[0m`);
  await cleanup(bad === 0 ? 0 : 1);
}
