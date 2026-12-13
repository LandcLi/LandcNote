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
 *   node tooling/desktop-verify.mjs [--exe <路径>] [--port 9333] [--cdp-timeout 30000]
 *                                   [--no-sandbox] [--probe-no-sandbox] [--keep-data]
 *
 *   `--no-sandbox`：**自动化环境专用**。产品配置里没有这个开关 —— 2026-12-13 甲方双击
 *   确认过，正常桌面不需要它。但 CI / agent 会话里 WebView2 的渲染进程一起来就崩
 *   （`Inspector.targetCrashed`，而 CDP 仍然连得上），只有放开沙箱才能跑完断言。
 *   带上它就等于「测的是产品逻辑，不是产品的沙箱配置」，跑完要在报告里说明。
 *   `--probe-no-sandbox` 只在 CDP 连不上时生效：加 `--no-sandbox` 再起一次，
 *   用来分辨「Chromium 沙箱初始化失败」和「这个会话没有交互桌面」。**不改变判定**，
 *   第一回合失败就是失败 —— 探针只是把结论带回来，不让 CI 靠猜。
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
// CI 的冷 VM 上「起窗 + WebView2 首次建用户数据目录」比本机慢得多（Defender 会扫
// 一遍刚下载的可执行文件）。默认 30s 够本机用，CI 上调大；配合「进程一退就立刻失败」，
// 放宽超时不会让真正的崩溃多等一秒。
const CDP_TIMEOUT = Number(argOf("cdp-timeout", "30000"));
// 只在 CI 用：起不来时额外加 `--no-sandbox` 再试一次，把「Chromium 沙箱」和
// 「没有交互桌面」分开。探针不改变判定，只是让一次运行带回结论。
const RETRY_NO_SANDBOX = process.argv.includes("--probe-no-sandbox");
// 自动化环境专用，见文件头。产品的 tauri.conf.json 里**没有**这个开关。
const FORCE_NO_SANDBOX = process.argv.includes("--no-sandbox");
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

  /**
   * 连上页面。`aborted` 是「进程已经没了」的判据 —— 有它就**立刻失败**，
   * 不把 30 秒等满。
   *
   * 为什么要有这个参数：CI 首次跑出来的日志只有一句 `fetch failed`，
   * 30 秒后才知道连不上，而那时已经无从判断是「进程崩了」还是「端口没开」。
   * 进程若早就退出，等待就只是在掩埋证据。
   */
  static async attach(port, { timeoutMs = 30000, aborted = null, onProgress = null } = {}) {
    const deadline = Date.now() + timeoutMs;
    const beganAt = Date.now();
    let lastErr = "没有拿到 CDP 目标";
    let nextTick = 5000;
    // 两个回环地址都试。Chromium 的 DevTools HTTP 服务正常只听 127.0.0.1，
    // 但「听在 ::1 上」在别的机器上是个真实变体 —— 多试一个地址比多跑一趟 CI 便宜。
    const hosts = ["127.0.0.1", "[::1]"];
    while (Date.now() < deadline) {
      if (aborted?.()) throw new Error(`桌面端进程已退出（${aborted()}），CDP 无从连起`);
      for (const host of hosts) {
        try {
          const res = await fetch(`http://${host}:${port}/json/list`, {
            signal: AbortSignal.timeout(2000),
          });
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
          // `fetch failed` 是 undici 的外壳，真因在 cause.code（ECONNREFUSED 等）。
          // 不打出来就等着下一轮靠猜。
          const why = e.cause?.code ?? (e.name === "TimeoutError" ? "请求超时" : e.message);
          lastErr = `${host}:${port} → ${why}`;
        }
      }
      // 心跳：CI 日志里能看出「一直在试」还是「卡住了」，也顺便区分冷启动慢。
      const elapsed = Date.now() - beganAt;
      if (elapsed >= nextTick) {
        nextTick += 5000;
        onProgress?.(elapsed, lastErr);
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

// 起界面。参数走 `LANDC_NOTE_BROWSER_ARGS`（debug 构建里由 main.rs 接到 WebView2
// 的 API 值上），**不是** `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`。
//
// 2026-11-30 的教训：一开始用后者，本机 11/11 全绿，CI 上端口却从来没出现过。
// 原因是 wry 会**无条件**调 `set_additional_browser_arguments`
// （wry 0.57.3 `webview2/mod.rs:367`），而 WebView2 **157 让 API 值覆盖环境变量，
// 158 起才是合并** —— 本机 158、CI 157。于是同一个变量在一台机器上"成立"，
// 在另一台上根本不生效。「本机能跑」不是通路成立的证据，只是这台机器版本刚好配合。
let startedAt = 0;
let stdout = "";
let stderr = "";
let exitInfo = null;

function boot(extraBrowserArgs = "", timeoutMs = CDP_TIMEOUT) {
  startedAt = Date.now();
  stdout = "";
  stderr = "";
  exitInfo = null;
  exited = false;
  const args = [`--remote-debugging-port=${PORT}`, extraBrowserArgs].filter(Boolean).join(" ");
  child = spawn(EXE, [], {
    // 两个都设没有好处：WebView2 158 上会合并出两个重复的端口参数。
    env: { ...process.env, LANDC_NOTE_BROWSER_ARGS: args },
    // stdout 也接住：Tauri/wry 的启动错误有时走 stdout，忽略掉就等于闭眼。
    stdio: ["ignore", "pipe", "pipe"],
  });
  child.stdout.on("data", (b) => {
    stdout += b.toString();
  });
  child.stderr.on("data", (b) => {
    stderr += b.toString();
  });
  child.on("exit", (code, signal) => {
    exited = true;
    exitInfo = { code, signal };
    if (code !== 0 && code !== null) console.error(`桌面端退出码 ${code}\n${stderr.slice(0, 800)}`);
  });
  return Cdp.attach(PORT, {
    timeoutMs,
    aborted: () => (exitInfo ? `退出码 ${exitInfo.code}，信号 ${exitInfo.signal}` : null),
    onProgress: (ms, err) =>
      console.log(
        `  … 已等 ${(ms / 1000).toFixed(0)}s（进程${exitInfo ? "已退出" : "仍在"}；最近一次 ${err}）`,
      ),
  });
}

/** 关掉当前进程并等它真退出。重起前必须做，否则端口和数据目录会打架。 */
const stopChild = async () => {
  if (!child || exited) return;
  child.kill();
  await waitExit(3000);
  if (!exited) {
    try {
      child.kill("SIGKILL");
    } catch {
      /* 已经没了 */
    }
    await waitExit(2000);
  }
};

/**
 * 失败时把「为什么」摊开，而不是丢一句 `fetch failed`。
 *
 * 这一步在 CI 上才第一次跑，本机全绿；能自证的东西只有本机能证的那些，
 * 剩下的必须靠一次运行把证据带回来 —— 否则就是一轮一轮地猜。
 */
const diagnose = () => {
  const secs = ((Date.now() - startedAt) / 1000).toFixed(1);
  const probe = (cmd, args) => {
    try {
      const r = spawnSync(cmd, args, { encoding: "utf8", timeout: 15000 });
      return `${r.stdout ?? ""}${r.stderr ?? ""}`;
    } catch (e) {
      return `（${cmd} 探测失败：${e.message}）`;
    }
  };
  const wv = probe("tasklist", ["/FI", "IMAGENAME eq msedgewebview2.exe", "/NH"]);
  const wvCount = (wv.match(/msedgewebview2\.exe/gi) || []).length;
  // 机器上其他程序的 WebView2 也会被数进去（本机就是 6 个）。只有「父进程是本次
  // 这个桌面端」的才算数 —— 否则「浏览器进程在」可能是隔壁软件的，结论会指错方向。
  //
  // 这里不数个数，直接取命令行：`--remote-debugging-port` 在不在浏览器进程的
  // 命令行上，是「参数没送到 WebView2」和「送到了但 WebView2 不认」唯一的分界线。
  // 2026-11-30 那次 CI 的结论只能写「环境变量被忽略了」—— 那其实是猜的：
  // 浏览器进程起来了却没开端口，既可能是我们的变量没传下去，也可能是运行时拒绝，
  // 两种的下一步完全相反。一个字段就能分开，没必要再猜一轮。
  const ownRaw = child.pid
    ? probe("powershell", [
        "-NoProfile",
        "-Command",
        `Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.ParentProcessId -eq ${child.pid} } | Select-Object ProcessId,CommandLine | ConvertTo-Json -Compress`,
      ]).trim()
    : "";
  // null = 读不到（PS 不可用/无权限），0 = 确实没有 —— 两者不能混，混了就会
  // 把「我读不出来」说成「它没起来」。
  let ownList = null;
  if (child.pid) {
    try {
      const j = ownRaw ? JSON.parse(ownRaw) : [];
      ownList = Array.isArray(j) ? j : [j];
    } catch {
      ownList = null;
    }
  }
  const ownWv = ownList ? ownList.length : null;
  const anyCmd = (ownList ?? []).map((p) => String(p.CommandLine ?? "")).join(" ");
  const dbgArg = anyCmd ? (anyCmd.match(/--remote-debugging-port=(\d+)/i) || [])[0] ?? null : null;
  // 浏览器进程的 user-data-dir（顺便确认它和 app 用的是同一个）。
  // 注意：WebView2 嵌入式模式**不写** DevToolsActivePort —— 本机实测端口 9333
  // 正常 LISTENING 时该文件也不存在。所以「有没有这个文件」不能当证据，
  // 写了只会把正常状态说成异常（第一版就这么写了）。
  const udd = (anyCmd.match(/--user-data-dir="?([^"\s]+)"?/) || [])[1] ?? null;
  const wvVer = probe("powershell", [
    "-NoProfile",
    "-Command",
    `(Get-ItemProperty 'HKLM:\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue).pv`,
  ]).trim();
  // 存活判据以「我们自己的 exit 事件」为准，tasklist 只作旁证。
  // 第一版拿 tasklist 的输出当判据，且正则写死了产品 exe 名 —— 换个 exe 就报
  // 「进程不在了」，而心跳同时还在说「进程仍在」，两句话互相打架。
  const exeName = EXE.split(/[\\/]/).pop();
  const app = probe("tasklist", ["/FI", `IMAGENAME eq ${exeName}`, "/NH"]);
  const seenInList = new RegExp(exeName.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "i").test(app);
  const alive = !exited;
  const nets = probe("netstat", ["-ano", "-p", "tcp"]);
  const listening = nets
    .split(/\r?\n/)
    .filter((l) => l.includes(`:${PORT}`) && /LISTEN/i.test(l))
    .map((l) => l.trim());

  console.log("\n\x1b[1m诊断\x1b[0m");
  console.log(
    `  进程：${alive ? "仍在运行" : "不在了"}${exitInfo ? `（退出码 ${exitInfo.code}，信号 ${exitInfo.signal}）` : ""}；启动后 ${secs}s` +
      (seenInList === alive ? "" : `　⚠ tasklist 口径：${seenInList ? "在" : "不在"}`),
  );
  console.log(
    `  WebView2 浏览器进程：${ownWv === null ? `共 ${wvCount} 个（分不清归属）` : `属于本次桌面端 ${ownWv} 个（全机共 ${wvCount} 个）`}`,
  );
  console.log(`  端口 ${PORT} 监听：${listening.length ? listening.join(" | ") : "无人监听"}`);
  if (ownWv !== null && ownWv > 0) {
    console.log(`  浏览器命令行带 --remote-debugging-port：${dbgArg ? `是（${dbgArg}）` : "否"}`);
    if (udd) console.log(`  浏览器用户数据目录：${udd}`);
    // 完整命令行是判「谁挤掉了谁」的唯一依据。若这里**只有** wry 自己那串
    // （--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection）而一个字
    // 都不见我们的端口，那就不是「变量没传到 WebView2」，而是 API 参数把环境变量
    // 覆盖了 —— 两者的改法完全不同，靠猜会一轮一轮白跑。
    for (const p of ownList) {
      const c = String(p.CommandLine ?? "");
      console.log(`  浏览器命令行（pid ${p.ProcessId}）：${c.length > 600 ? `${c.slice(0, 600)}…` : c}`);
    }
  }
  if (wvVer) console.log(`  WebView2 运行时版本：${wvVer}`);
  // 企业策略 AdditionalBrowserArguments 一旦存在，会压过环境变量和 API 两者。
  const policies = [];
  for (const k of [
    "HKLM:\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2",
    "HKCU:\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2",
  ]) {
    const v = probe("powershell", [
      "-NoProfile",
      "-Command",
      `(Get-ItemProperty '${k}' -ErrorAction SilentlyContinue).AdditionalBrowserArguments`,
    ]).trim();
    if (v && !v.startsWith("（")) policies.push(`${k.includes("HKLM") ? "HKLM" : "HKCU"}: ${v}`);
  }
  console.log(`  企业策略 AdditionalBrowserArguments：${policies.length ? policies.join(" | ") : "未设置"}`);
  if (stdout.trim()) console.log(`  桌面端 stdout（前 800 字）：\n${stdout.slice(0, 800)}`);
  if (stderr.trim()) console.log(`  桌面端 stderr（前 800 字）：\n${stderr.slice(0, 800)}`);

  // 把可能的岔路直接写成结论，省掉下一轮对着数字猜的功夫。
  let guess;
  if (exitInfo) {
    guess = "桌面端自己退出了 —— 若是 0xc0000135/0xc000007b，缺的是运行库而非桌面会话；" +
      "若 stderr 里有 WebView2 / E_FAIL，是运行时初始化失败";
  } else if (!alive) {
    guess = "进程在监听期间消失了，但没有退出事件 —— 可能被外部关掉（崩溃弹窗、杀软）";
  } else if (ownWv === 0 || (ownWv === null && wvCount === 0)) {
    guess = "进程活着，但它没有拉起任何一个 WebView2 浏览器进程 → 窗口没建起来。" +
      "托管 runner 上最可能是这个会话没有可用的交互桌面";
  } else if (listening.length === 0) {
    guess = dbgArg
      ? "命令行确实带上了调试端口，但它没开 → WebView2 自己没进入调试模式" +
        "（运行时版本或会话窗口站），不是我们传参的问题"
      : "浏览器进程在，命令行里却没有 --remote-debugging-port → 参数在 WebView2 启动前就丢了" +
        "（这是我们这一侧的问题，可修；不是环境限制）";
  } else {
    guess = "端口在监听但 HTTP 探测不通 → 回环地址/IPv6 的问题，而不是桌面会话";
  }
  console.log(`  \x1b[33m结论倾向\x1b[0m：${guess}`);
};

let cdp;
let diagnosed = false;
try {
  console.log("\n\x1b[1m一、进程与调试端口\x1b[0m");
  if (FORCE_NO_SANDBOX) {
    console.log("  \x1b[33m注意：本次带 --no-sandbox（自动化环境），测的是产品逻辑而非沙箱配置\x1b[0m");
  }
  let firstErr = null;
  try {
    cdp = await boot(FORCE_NO_SANDBOX ? "--no-sandbox" : "");
  } catch (e) {
    firstErr = e;
    console.log(`  \x1b[31m✗\x1b[0m 生产参数下起不来：${e.message}`);
    diagnose();
    diagnosed = true;

    // 第二回合：只加 `--no-sandbox`，看 CDP 是否变得可连。
    // 这是**探针**，不改判定 —— 它回答的是「首次失败是 Chromium 沙箱初始化，
    // 还是这个会话没有交互桌面」，两个结论的后续动作完全不同：
    // 前者在 CI 里放开沙箱即可，后者得换 runner 或者退回人工。
    // 不带着探针跑，就只能一轮一轮地猜（这一轮已经猜过了）。
    if (RETRY_NO_SANDBOX) {
      console.log("\n\x1b[1m探针：加 --no-sandbox 再来一次（不改变判定）\x1b[0m");
      await stopChild();
      try {
        const probeCdp = await boot("--no-sandbox", Math.min(CDP_TIMEOUT, 45000));
        console.log(
          "  \x1b[33m→ 加 --no-sandbox 就能连上：首次失败是 Chromium 沙箱初始化，不是没有桌面\x1b[0m",
        );
        try {
          probeCdp.ws.close();
        } catch {
          /* 已断 */
        }
      } catch (e2) {
        console.log(
          `  \x1b[33m→ 加 --no-sandbox 仍连不上（${e2.message}）：更像这个会话没有可用的窗口站/桌面\x1b[0m`,
        );
        diagnose();
      }
      await stopChild();
    }
    throw firstErr;
  }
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

  // -------------------------------------------------------------------------
  // 三、运行中写入：这才是「跨端覆盖」的场景
  // -------------------------------------------------------------------------
  //
  // 上面第二段全部是**窗口起来之前**写的夹具。桌面端在 `open()` 时就把它们读进
  // 内存了，所以那些断言验的是「启动时加载」—— 桌面端之后无论怎么保存，这些记录
  // 都在它的基准里，**永远不会被覆盖**。2026-12-01 做过双变异验证（同时去掉
  // `refresh()` 与三方合并），上面那些断言依然全绿，证明它们对「覆盖」没有证明力。
  //
  // 有证明力的写法是：窗口已经在跑 → CLI 再写 → 界面刷新看到 → 界面保存一次 →
  // CLI 回头查还在不在。这条链上任何一环把别人的写入当不存在，最后一步就少东西。
  const LIVE_NOTE = "运行中写入的笔记";
  const LIVE_TASK = "运行中写入的待办";
  const ln = cli(["add", "--body", "@-", "--", LIVE_NOTE], "窗口开着的时候写的");
  const lt = cli(["task-add", LIVE_TASK, "--list", tl.data?.id ?? ""]);
  truthy("运行中写入夹具成功（窗口已开着）", ln.ok === true && lt.ok === true);

  // 回笔记视图并点一次笔记本：`setView('notes')` 自己不重载文档，`selectNotebook`
  // 才会 invoke `list_documents` —— 桌面端每个命令前都 `refresh()`，这一下才把
  // 磁盘上的新增拉进内存。没有 refresh 的实现会在这里露出马脚。
  await cdp.eval("document.getElementById('tab-notes').click()");
  await cdp.eval(`(() => {
    const el = document.querySelector('#notebooks .item');
    if (!el) return 'no-notebook';
    el.click();
    return 'clicked';
  })()`);
  const sawNote = await cdp.waitForText(LIVE_NOTE);
  truthy(`界面刷新后看到运行中写入的「${LIVE_NOTE}」`, sawNote);

  // 切到待办（bootTasks 会重新拉清单与任务），再勾选一次 —— 这一步让桌面端**保存**。
  await cdp.eval("document.getElementById('tab-tasks').click()");
  const sawTask = await cdp.waitForText(LIVE_TASK);
  truthy(`待办视图看到运行中写入的「${LIVE_TASK}」`, sawTask);

  if (sawTask) {
    const liveClicked = await cdp.eval(`(() => {
      const row = [...document.querySelectorAll('.task-row')]
        .find((r) => r.textContent.includes(${JSON.stringify(LIVE_TASK)}));
      if (!row) return 'no-row';
      const box = row.querySelector('input[type=checkbox]');
      if (!box) return 'no-checkbox';
      box.click();
      return 'clicked';
    })()`);
    eq("运行中写入的任务可勾选", "clicked", liveClicked);

    if (liveClicked === "clicked") {
      await sleep(1000);
      // 桌面端刚保存过（走的是 set_task_done → save）。两条独立的记录都要还在：
      // 一条是它自己刚改的任务，一条是 CLI 在它不知情时写的笔记。
      const liveHits = cli(["search", LIVE_NOTE]).data?.hits ?? [];
      truthy(
        `桌面端保存后，CLI 运行中写的笔记仍在（跨端覆盖）`,
        liveHits.some((h) => h.title === LIVE_NOTE),
      );
      const liveTasks = (cli(["tasks"]).data?.tasks ?? []).filter((t) => t.title === LIVE_TASK);
      eq(
        `桌面端保存后，CLI 运行中写的任务仍在且为完成态`,
        "1/true",
        `${liveTasks.length}/${liveTasks[0]?.done}`,
      );
    }
  }
} catch (e) {
  fail("桌面端验证中断", "跑完所有断言", e.message);
  // 只有「连不上」这一类才值得摊环境：断言失败（DOM 结构变了）摊进程信息是噪音。
  if (!cdp && !diagnosed) diagnose();
} finally {
  try {
    cdp?.ws.close();
  } catch {
    /* ignore */
  }
  console.log(`\n${bad === 0 ? "\x1b[32m" : "\x1b[31m"}结果：${ok} 过 / ${bad} 败\x1b[0m`);
  await cleanup(bad === 0 ? 0 : 1);
}
