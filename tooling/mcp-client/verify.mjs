/**
 * 用**真实 MCP 客户端**（官方 SDK）验 `note-mcp`。
 *
 * ## 为什么要单独一份，而不是继续扩 `mcp-contract.sh`
 *
 * `mcp-contract.sh` 是我自己拼 JSON-RPC 字符串喂 stdin —— 它只能证明
 * 「我以为的协议」通，证明不了「别人实现的协议」通。这两件事差得很远：
 *
 * 1. 握手会协商 `protocolVersion`。手拼的脚本要什么给什么，永远看不出
 *    「服务器回声了一个它其实没实现的版本」这种问题。
 * 2. `tools/list` 的 `inputSchema` 必须是合法 JSON Schema。手拼的脚本只查了
 *    我在意的几个字段，SDK 会用 spec 的 schema 全量校验。
 * 3. `tools/call` 的返回必须是 `{content:[...], isError?}`。手拼的脚本按路径取值，
 *    取到了就算过；少一个字段、类型不对，客户端会拒收，而脚本不会。
 * 4. 客户端会发 `notifications/initialized`，服务器若给通知回了响应，客户端会把
 *    那条响应当成「下一个请求的应答」，错误随机落到别处 —— 这是典型的
 *    「协议实现错一步，症状出现在三步之后」。
 *
 * 所以这一份的价值不是「再多几条断言」，是**换一个不是我写的实现来看**。
 *
 * ## 它覆盖了 03-now.md 里写的「只能人做」那一半
 *
 * 原文：「MCP 客户端里的真实握手与 tool 选择没验，那只能进宿主点验」。
 * 前半句（握手）这里覆盖了。后半句（tool 选择）剩下的是「模型看了 description
 * 会不会选对」—— 那需要模型在环，仍然只能人点验或另做评估集。这里不假装验过，
 * 只把「模型能看到的全部信息」（名字 / 描述 / schema / instructions）钉住，
 * 让 description 的退化变成一次红，而不是等模型选错才发现。
 *
 * 用法：
 *   node tooling/mcp-client/verify.mjs
 * 环境：
 *   LANDCNOTE_MCP / LANDCNOTE_CLI  两个可执行文件（默认取 rust/target/debug 下）
 *   LANDCNOTE_ISSUE                ticket-issue，可选（缺省跳过票据段）
 * 退出码：0 全过｜1 有失败｜2 环境不满足
 *
 * stdout 只放结果与诊断；MCP 服务器自己的 stderr 原样透传（它在 stderr 上打
 * `[note-mcp] …` 的日志，那是诊断信息，不影响协议）。
 */

import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { McpError } from "@modelcontextprotocol/sdk/types.js";

const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, "../..");
const exe = (p) => (process.platform === "win32" ? `${p}.exe` : p);

const MCP = process.env.LANDCNOTE_MCP || join(REPO, "rust/target/debug", exe("note-mcp"));
const CLI = process.env.LANDCNOTE_CLI || join(REPO, "rust/target/debug", exe("note-cli"));
const ISSUE = process.env.LANDCNOTE_ISSUE || join(REPO, "rust/target/debug", exe("ticket-issue"));

for (const [name, p] of [["note-mcp", MCP], ["note-cli", CLI]]) {
  if (!existsSync(p)) {
    console.error(`找不到 ${name}：${p}\n先跑 cargo build -p note-cli -p note-mcp`);
    process.exit(2);
  }
}

// ---------------------------------------------------------------------------
// 断言台
// ---------------------------------------------------------------------------
let ok = 0;
let bad = 0;
const section = (t) => console.log(`\n\x1b[1m${t}\x1b[0m`);

function pass(desc) {
  ok += 1;
  console.log(`  \x1b[32m✔\x1b[0m ${desc}`);
}
function fail(desc, want, got) {
  bad += 1;
  console.log(`  \x1b[31m✗\x1b[0m ${desc}`);
  console.log(`      期望：${want}`);
  console.log(`      实际：${got}`);
}
const eq = (desc, want, got) => (String(want) === String(got) ? pass(desc) : fail(desc, want, got));
const truthy = (desc, v) => (v ? pass(desc) : fail(desc, "真值 / 非空", JSON.stringify(v)));
const bytes = (buf) => Buffer.from(buf ?? "");

/** 从 text 里抠出 request_id，供 CLI 对照跑复用（拒绝回执里带着它）。 */
const ridOf = (text) => (/\b((?:req|mcp)-[0-9a-zA-Z_-]+)/.exec(text) || [, ""])[1];

/** text 里出现的拒因（`"reason":{"unavailable":…}` 或 `"reason":"revoked"`）→ 变体名。 */
const REASONS = {
  malformed: "Malformed",
  expired: "Expired",
  revoked: "Revoked",
  subject_mismatch: "SubjectMismatch",
  not_covered: "NotCovered",
  unavailable: "Unavailable",
};
const reasonOf = (text) => {
  const m = /"reason"\s*:\s*\{?\s*"([a-z_]+)"/.exec(text);
  return m ? (REASONS[m[1]] ?? m[1]) : "";
};

// ---------------------------------------------------------------------------
// 装配：临时库 + 真实数据
// ---------------------------------------------------------------------------
const W = mkdtempSync(join(tmpdir(), "ln-mcpsdk-"));
const DB = join(W, "note.json");
const REVOKE = join(W, "revoke.txt");

function cli(args, envExtra = {}) {
  const r = spawnSync(CLI, args, {
    encoding: "buffer",
    env: { ...process.env, LANDCNOTE_DB: DB, ...envExtra },
  });
  if (r.error) throw r.error;
  return { code: r.status, out: r.stdout, err: r.stderr?.toString() ?? "" };
}
function cliJson(args, envExtra) {
  const r = cli(["--json", ...args], envExtra);
  try {
    return JSON.parse(r.out.toString());
  } catch {
    throw new Error(`CLI 输出不是 JSON（exit=${r.code}）：${r.out.toString().slice(0, 300)}${r.err}`);
  }
}

// 用 CLI 自己造数据：MCP 的价值是「另一个入口看到同一份数据」，
// 若数据也由 MCP 造，这条断言就成了自证。
const docTitle = "跨入口可见性";
function addNote(title, body) {
  const r = spawnSync(CLI, ["--json", "--db", DB, "add", "--body", "@-", "--", title], {
    encoding: "buffer",
    input: Buffer.from(body, "utf8"),
  });
  return JSON.parse(r.stdout.toString()).data;
}
const doc = addNote(docTitle, "第一行\n第二行");
const list = cliJson(["list-add", "验证清单"]).data;
const task = cliJson(["task-add", "被 MCP 标记的任务", "--list", list.id]).data;

/** MCP 的 text 比 CLI 的 stdout 少一个尾随换行（`clip_trailing_newline`）。 */
function eqText(desc, mcpText, cliBuf) {
  const a = bytes(mcpText + "\n");
  if (a.equals(bytes(cliBuf))) return pass(desc);
  fail(desc, cliBuf.toString().slice(0, 300), a.toString().slice(0, 300));
}

/** 起一个 server，返回 {client, close}。env 完全由调用方给 —— 配置错本身就是被测项。 */
async function connect(envExtra) {
  const transport = new StdioClientTransport({
    command: MCP,
    args: [],
    env: { ...process.env, LANDCNOTE_CLI: CLI, LANDCNOTE_DB: DB, ...envExtra },
    stderr: "inherit",
  });
  const client = new Client({ name: "landcnote-verify", version: "1.0.0" });
  await client.connect(transport);
  return client;
}

/** 单发几行 JSON-RPC，返回解析好的响应数组（用来验「通知不回响应」这类帧级行为）。 */
function rawOnce(env, lines) {
  const r = spawnSync(MCP, [], {
    input: lines.map((l) => `${l}\n`).join(""),
    encoding: "utf8",
    env: { ...process.env, LANDCNOTE_CLI: CLI, LANDCNOTE_DB: DB, ...env },
  });
  return (r.stdout ?? "")
    .split("\n")
    .filter((l) => l.trim())
    .map((l) => JSON.parse(l));
}

const callText = async (client, name, args) => {
  const r = await client.callTool({ name, arguments: args });
  return { text: r.content?.[0]?.text ?? "", isError: r.isError === true, raw: r };
};

try {
  // =========================================================================
  // 一、握手：真实客户端能连上，且服务器没在声明里撒谎
  // =========================================================================
  section("一、握手（官方 SDK 客户端）");
  const c1 = await connect({});
  const ver = c1.getServerVersion();
  truthy("initialize 往返成功", ver);
  eq("serverInfo.name", "landc-note", ver?.name);
  truthy("serverInfo.version 非空", ver?.version);

  const caps = c1.getServerCapabilities() ?? {};
  truthy("capabilities.tools 存在", Boolean(caps.tools));
  // 声明了没实现的能力，比不声明更坏：客户端会照着去调（D023 同源判据）。
  eq("capabilities 只声明了 tools", "tools", Object.keys(caps).sort().join(","));

  // 协商出来的版本必须在 SDK 的支持表里 —— 不在的话 SDK 会在 connect 里就抛，
  // 所以走到这里本身已经是证据。剩下的两件是帧级行为，SDK 不替我们验：
  // ① 服务器回的必须是**自己的**版本，不是客户端要的那个；
  // ② `notifications/initialized` 不能得到响应（回了就会被当成下一条请求的应答，
  //    错误随后随机落到别处 —— 协议实现错一步、症状出现在三步之后）。
  const raw = rawOnce({}, [
    JSON.stringify({
      jsonrpc: "2.0",
      id: 1,
      method: "initialize",
      params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "probe", version: "1" } },
    }),
    JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }),
    JSON.stringify({ jsonrpc: "2.0", id: 2, method: "ping" }),
  ]);
  eq("两问两答（通知不产生响应）", 2, raw.length);
  eq("initialize 回自己的版本，不回声客户端要的", "2024-11-05", raw[0]?.result?.protocolVersion);
  eq("通知之后的下一条请求仍能对上号", 2, raw[1]?.id);

  // =========================================================================
  // 二、发现：模型选工具时能看到的全部信息
  // =========================================================================
  section("二、tools/list");
  const { tools } = await c1.listTools();
  eq("tool 数量", 7, tools.length);
  const names = tools.map((t) => t.name).sort().join(",");
  eq(
    "tool 名字集合",
    "lists,note_create,note_delete,note_read,search,task_done,tasks",
    names,
  );

  const thin = tools.filter((t) => (t.description ?? "").trim().length < 15).map((t) => t.name);
  eq("每个 tool 都有够长的 description（模型全靠它选）", "", thin.join(","));

  const noSchema = tools.filter((t) => t.inputSchema?.type !== "object").map((t) => t.name);
  eq("每个 tool 的 inputSchema 都是 object", "", noSchema.join(","));

  // 身份必须是宿主配置，不是 tool 参数 —— 模型能声明「我是谁」，审计就不可信。
  const identityLeak = tools
    .filter((t) => {
      const props = Object.keys(t.inputSchema?.properties ?? {});
      return props.some((p) => ["as", "ticket", "subject", "on_behalf_of", "pubkey"].includes(p));
    })
    .map((t) => t.name);
  eq("没有 tool 暴露身份参数", "", identityLeak.join(","));

  // =========================================================================
  // 三、调用：结果与 CLI 逐字节相同（跨入口一致）
  // =========================================================================
  section("三、tools/call（与 CLI 逐字节对照）");

  const s = await callText(c1, "search", { query: docTitle });
  eq("search 的 isError", false, s.isError);
  {
    const rid = ridOf(s.text);
    const cliRun = cli(["--json", ...(rid ? ["--request-id", rid] : []), "search", "--", docTitle]);
    eqText("search 文本与 CLI 逐字节相同", s.text, cliRun.out);
  }

  const rd = await callText(c1, "note_read", { id: doc.id });
  {
    const rid = ridOf(rd.text);
    const cliRun = cli(["--json", ...(rid ? ["--request-id", rid] : []), "show", "--", doc.id]);
    eqText("note_read 文本与 CLI 逐字节相同（含换行）", rd.text, cliRun.out);
  }
  truthy("note_read 拿到了正文", rd.text.includes("第二行"));

  const created = await callText(c1, "note_create", { title: "MCP 造的笔记", body: "MCP 写的正文" });
  eq("note_create 成功", false, created.isError);
  // 反方向：MCP 写进去的，CLI 读得出来。
  const viaCli = cliJson(["search", "MCP 造的笔记"]);
  truthy("MCP 写的笔记 CLI 看得到", JSON.stringify(viaCli).includes("MCP 造的笔记"));

  const done = await callText(c1, "task_done", { id: task.id });
  eq("task_done 成功", false, done.isError);
  {
    const all = cliJson(["tasks"]).data ?? [];
    const flat = JSON.stringify(all);
    truthy("task_done 落盘（CLI 视角 done=true）", /"done"\s*:\s*true/.test(flat) && flat.includes(task.id));
  }

  // 同一会话连续调用：证明进程没在每次调用后退出、也不需要重握手。
  const seq = [];
  for (const n of ["lists", "tasks", "search"]) {
    const args = n === "search" ? { query: "验证" } : {};
    seq.push((await callText(c1, n, args)).isError);
  }
  eq("同一会话连续 3 次调用都成功", "false,false,false", seq.join(","));

  // 大正文：MCP 层按行读写 stdin/stdout，正文里的换行是最容易把协议撑坏的东西。
  {
    const big = Array.from({ length: 2000 }, (_, i) => `第 ${i} 行：跨行正文不该把 JSON 撑坏`).join("\n");
    const r = await callText(c1, "note_create", { title: "大正文", body: big });
    eq("≈100KB 正文的 note_create 成功", false, r.isError);
    const back = await callText(c1, "note_read", { id: JSON.parse(r.text).data.id });
    truthy("大正文读回来一字不丢", back.text.includes("第 1999 行"));
  }

  // =========================================================================
  // 四、协议错误：参数错要走 JSON-RPC error，不能靠 isError 混过去
  // =========================================================================
  section("四、协议错误");
  const expectMcpError = async (desc, name, args, wantCode = -32602) => {
    try {
      const r = await c1.callTool({ name, arguments: args });
      fail(desc, `McpError ${wantCode}`, `没报错，返回 isError=${r.isError}`);
    } catch (e) {
      if (e instanceof McpError && e.code === wantCode) pass(desc);
      else fail(desc, `McpError ${wantCode}`, `${e?.constructor?.name}: ${e?.message}`);
    }
  };
  await expectMcpError("未知 tool → -32602", "no_such_tool", {});
  await expectMcpError("缺必填参数 → -32602", "note_read", {});
  // 类型错：宿主（或模型）传了字符串数字时，必须报错而不是静默当 0 —— 静默降级
  // 会让模型以为「限制了 10 条」，实际拿的是默认值。
  await expectMcpError("参数类型错 → -32602", "search", { query: "验证", limit: "abc" });

  await c1.close();

  // =========================================================================
  // 五、票据：能读、不能删、撤销即失效（同一套 tool 定义，只换宿主配置）
  // =========================================================================
  if (!existsSync(ISSUE)) {
    section("五、票据（跳过：找不到 ticket-issue）");
    console.log(`      ${ISSUE}`);
  } else {
    section("五、票据（只读票 / 撤销）");
    const keyFile = join(W, "key.hex");
    const kg = spawnSync(ISSUE, ["keygen", "--out", keyFile], { encoding: "utf8" });
    const pub = kg.stdout.trim();
    if (!pub) throw new Error(`keygen 没打出公钥：${kg.stderr}`);
    const issue = (...caps) =>
      spawnSync(
        ISSUE,
        [
          "issue",
          "--key", keyFile,
          "--subject", "u-verify",
          "--kind", "user",
          ...caps.flatMap((c) => ["--cap", c]),
        ],
        { encoding: "utf8" },
      ).stdout.trim();

    const roTicket = issue("note:read?created_after=-30d", "notebook:read", "folder:read", "task:read", "task_list:read");
    const ticketEnv = { LANDCNOTE_TICKET: roTicket, LANDCNOTE_PUBKEY: pub, LANDC_REVOCATIONS: REVOKE };
    // 撤销表先建空文件：**不存在**是另一种语义（fail-closed 的 Unavailable，见第六段），
    // 不能与「存在但为空」混成一件事。
    writeFileSync(REVOKE, "");
    const authArgs = ["--ticket", roTicket, "--pubkey", pub, "--revocations", REVOKE];

    const c2 = await connect(ticketEnv);
    try {
      const r = await callText(c2, "search", { query: docTitle });
      eq("只读票能读（search）", false, r.isError);

      const del = await callText(c2, "note_delete", { id: doc.id });
      eq("只读票删除 → isError（不是静默失败）", true, del.isError);
      eq("只读票删除的拒因", "NotCovered", reasonOf(del.text));
      // 拒绝回执要与 CLI 逐字节相同：模型看到的就是 CLI 会说的那句，没有 MCP 加工。
      {
        const rid = ridOf(del.text);
        const cliRun = cli(
          ["--json", ...(rid ? ["--request-id", rid] : []), ...authArgs, "note-rm", "--yes", "--", doc.id],
        );
        eqText("拒绝回执与 CLI 逐字节相同", del.text, cliRun.out);
      }
      truthy("被拒之后数据还在", cliJson(["show", "--", doc.id])?.data != null);

      // 撤销：同一个客户端不重连 —— 撤销必须下一条命令就生效（无缓存）。
      const nonce = JSON.parse(Buffer.from(roTicket.split(".")[0], "base64url").toString("utf8")).nonce;
      spawnSync(ISSUE, ["revoke", "--file", REVOKE, "--nonce", nonce], { encoding: "utf8" });
      const after = await callText(c2, "note_delete", { id: doc.id }).catch((e) => ({ isError: false, text: String(e) }));
      eq("撤销后同会话立即失效", true, after.isError);
      eq("撤销后的拒因", "Revoked", reasonOf(after.text));
    } finally {
      await c2.close();
    }

    // =========================================================================
    // 六、配置错：必须启动失败，不能「成功但答错」
    // =========================================================================
    section("六、配置错（不许静默降级）");
    const expectConnectFail = async (desc, env) => {
      try {
        const c = await connect(env);
        // 连上了就再问一句：真答了数据才算「假装成功」，这比直接失败坏得多。
        let answered = "";
        try {
          answered = (await callText(c, "lists", {})).text.slice(0, 80);
        } catch (e) {
          answered = `(tool 报错：${e?.message})`;
        }
        await c.close().catch(() => {});
        fail(desc, "connect 失败", `连上了，且 lists 返回：${answered}`);
      } catch {
        pass(desc);
      }
    };
    await expectConnectFail("没给 LANDCNOTE_DB → 拒绝启动", { LANDCNOTE_DB: "" });
    await expectConnectFail("给了 TICKET 没给 PUBKEY → 拒绝启动", { LANDCNOTE_TICKET: roTicket, LANDCNOTE_PUBKEY: "" });
    await expectConnectFail("配了 ACT_AS 但没票 → 拒绝启动", { LANDCNOTE_ACT_AS: "u-x" });

    // 撤销表不可达：**fail-closed**。这条与「已撤销」必须分开 —— 前者重试就好，
    // 后者要重签；混成一个拒因会让 agent 去重签一张本来就好的票。
    const c3 = await connect({
      LANDCNOTE_TICKET: roTicket,
      LANDCNOTE_PUBKEY: pub,
      LANDC_REVOCATIONS: join(W, "no-such-dir", "revoke.txt"),
    });
    const r3 = await callText(c3, "search", { query: docTitle });
    eq("撤销表不可达 → 拒绝（fail-closed，不是放行）", true, r3.isError);
    eq("撤销表不可达的拒因", "Unavailable", reasonOf(r3.text));
    eq("Unavailable 标了可重试", true, /"retryable"\s*:\s*true/.test(r3.text));
    await c3.close();
  }
} finally {
  try {
    rmSync(W, { recursive: true, force: true });
  } catch {
    /* 临时目录删不掉不影响结论 */
  }
}

console.log(`\n${bad === 0 ? "\x1b[32m" : "\x1b[31m"}结果：${ok} 过 / ${bad} 败\x1b[0m`);
process.exit(bad === 0 ? 0 : 1);
