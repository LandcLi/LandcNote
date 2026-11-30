#!/usr/bin/env node
// 读 `LANDCNOTE_TRACE` 生成的追踪日志，回答一个问题：**哪一次落盘把别人的记录弄没了**。
//
// 为什么需要它：并发丢记录**无法从事后状态反推** —— 事后只能看到少了几条，
// 看不到是谁在哪一步少的。核心层在 `LANDCNOTE_TRACE=<文件>` 时会把
//   加载走了哪条分支（main / backup-recopy / bootstrap）
//   每次落盘看到的磁盘条数、写出的条数、基准条数
// 追加进那个文件，本脚本按落盘顺序读回来做两件事。
//
// ## 判据一：磁盘比上一次写出的还少
//
// 写者都被同一把锁串行化，所以 SAVE 行的顺序就是真实的落盘顺序。
// 只要出现「这一次读到的磁盘条数 < 上一次写出去的条数」，就说明主文件**倒退**了 ——
// 有一个不是最新版的来源覆盖了它。`LOAD(bootstrap)` 或 `LOAD(backup-recopy)`
// 就是那个来源。
//
// 每轮演练开始时会故意建新库，所以「上一轮末尾 → 本轮第一笔」必然是一次
// 从 0 开始，那是**预期内**的边界，会单独标成 round-start，不计入回归。
//
// ## 判据二：一次落盘丢掉了自己基准里的记录
//
// `gone=` 非空表示这一方把别人已经写进 base 的记录弄没了。正常的「删除优先」
// 合并也会出现这个字段，但并发加记录的场景里不该有 —— 出现就是缺陷。
//
// 用法：
//   LANDCNOTE_TRACE=/path/trace.log N=60 ROUNDS=3 bash tooling/concurrency-drill.sh
//   node tooling/trace-report.mjs /path/trace.log
// 退出码：0 = 没有回归，1 = 有回归（可直接当门禁用）。

import { readFileSync } from "node:fs";

const file = process.argv[2];
if (!file) {
  console.error("用法：node tooling/trace-report.mjs <trace.log>");
  process.exit(2);
}

const lines = readFileSync(file, "utf8").split(/\r?\n/).filter(Boolean);

// pid → 最后一次 LOAD 的分支。同一 pid 可能在多轮里复用，所以只用于「就近归因」；
// 判据本身不依赖这个映射（它只看 SAVE 行的数字）。
const loads = new Map();
for (const l of lines) {
  const m = l.match(/pid=(\d+) LOAD branch=([a-z-]+)(?: tasks=(\d+))?/);
  if (m) loads.set(m[1], { branch: m[2], tasks: m[3] ?? "0" });
}

let prevOut = null;
let prevPid = null;
const regressions = [];
const goneRows = [];
const branches = new Map();
let saves = 0;

for (const l of lines) {
  const load = l.match(/pid=(\d+) LOAD branch=([a-z-]+)/);
  if (load) branches.set(load[2], (branches.get(load[2]) ?? 0) + 1);

  const m = l.match(
    /pid=(\d+) SAVE base=(\d+) disk=(\S+) out=(\d+) gone=(\S+) lost=(\S+) merge_events=(\d+)/,
  );
  if (!m) continue;
  saves++;
  const [, pid, base, disk, out, gone, lost, ev] = m;
  const diskN = disk === "none" ? null : Number(disk);
  const outN = Number(out);

  if (gone !== "-" || lost !== "-") {
    goneRows.push({ pid, base: Number(base), disk, out: outN, gone, lost, ev: Number(ev) });
  }

  if (prevOut !== null && diskN !== null && diskN < prevOut) {
    regressions.push({
      pid,
      load: loads.get(pid) ?? { branch: "?", tasks: "?" },
      base: Number(base),
      disk: diskN,
      out: outN,
      ev: Number(ev),
      prevOut,
      prevPid,
      // 磁盘归零 = 本轮新建库的边界（演练每轮用新目录），不算回归。
      roundStart: diskN === 0,
    });
  }
  if (diskN !== null) {
    prevOut = outN;
    prevPid = pid;
  }
}

const real = regressions.filter((r) => !r.roundStart);
const starts = regressions.filter((r) => r.roundStart);

console.log(`落盘 ${saves} 次`);
console.log(
  "加载分支：" +
    ([...branches.entries()].map(([k, v]) => `${k}=${v}`).join("  ") || "(无)"),
);
if (starts.length) {
  console.log(`轮边界（磁盘归零后重建）：${starts.length} 次，预期内，不计回归`);
}

if (goneRows.length) {
  console.log(`\n⚠ 有 ${goneRows.length} 次落盘丢掉了自己基准里的记录：`);
  for (const r of goneRows) {
    console.log(
      `  pid=${r.pid} base=${r.base} disk=${r.disk} out=${r.out} gone=${r.gone} lost=${r.lost} merge_events=${r.ev}`,
    );
  }
}

if (real.length) {
  console.log(`\n✘ ${real.length} 次「磁盘比上一次写出更少」（主文件倒退）：`);
  for (const r of real) {
    console.log(
      `  pid=${r.pid} LOAD(${r.load.branch} tasks=${r.load.tasks}) ` +
        `base=${r.base} disk=${r.disk} out=${r.out} ` +
        `← 上一笔写出 ${r.prevOut}（pid=${r.prevPid}）`,
    );
  }
  process.exit(1);
}

console.log("\n✔ 没有回归：所有落盘都在最新版本上继续，主文件没有倒退");
process.exit(goneRows.length ? 1 : 0);
