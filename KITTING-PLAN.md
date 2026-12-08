# LandcNote 迁到 LandcClientFrame

**状态：2026-12-08 已迁完（代码侧），本节是结论；下面第二节起是 2026-12-06 的审计原文，
作为记录保留。**

## 发生了什么（2026-12-08）

三个前置条件当时都对上了：G1 于 2026-12-05 关闭、`LandcClientFrame` 自 12-06 起没再动过
结构（只剩 CI 提交）、trace 变量名按 D074 选了「应用适配库名」。

| 文件 | 迁移后 | 净变化 |
|---|---|---|
| `src/ticket.rs` | 753 行 → 65 行（`pub use kit_ticket::ticket::*` + 本应用的 `res` 资源表） | −688 |
| `src/persist.rs` | 472 行 → 16 行（`pub use kit_store::persist::*`） | −456 |
| `src/merge.rs` | 378 行 → 10 行（`pub use kit_store::merge::*`） | −368 |
| `src/error.rs` | 43 行 → 12 行（`pub use kit_err::*`） | −31 |
| `src/subject.rs` | 删掉 `AuthContext` 那 138 行，改 `pub use kit_ticket::AuthContext` | −138 |
| 全仓合计 | — | **−1611 行**（1910 删 / 299 增） |

迁移时**必须一起改**、否则会静默出错的三处：

1. **trace 变量名**：`LANDCNOTE_TRACE` → `LANDCKIT_TRACE`（5 个文件）。
   `cross-host-drill.sh` 里留了一行旧名弃用提示，不留兼容分支。
   正负对照跑过：设旧名**不产生** trace 文件，设新名产生 2 行。
2. **`DEFAULT_LOCAL_OWNER`**：`model.rs` 原先自己写着字面量 `"u-1"`，与 kit 是两个定义。
   现在转发 kit 的常量 —— 哪天 kit 改了值，两处不会分裂。
3. **`mcp-contract.sh` 的「拒因恰好六种」**：它原本 grep `core-note/src/ticket.rs` 里的
   `pub enum DenyReason`。枚举搬走后它抓到空字符串、报「实际：」，看起来像断言写错。
   已改成读 kit 的源码，并在文件不在时**明确报错退出**（不把「找不到」当「零种」）。

## 验证到哪一步

| 项 | 结果 |
|---|---|
| `cargo test --workspace` | 迁移当时 **174 条全绿**（与基线同数，说明只搬不改）；同日补了 `LANDCNOTE_LOCAL_OWNER` 的单测后 **175** |
| `tooling/cross-host-drill.sh` | **30 过 / 0 败**，含判据二「长驻写者落盘走了合并（merge_events>0）」 |
| `tooling/concurrency-drill.sh` | **14 过 / 0 败** |
| `tooling/cli-contract.sh --no-build` | **90 过 / 0 败** |
| `tooling/mcp-contract.sh --no-build` | **69 过 / 0 败**（修掉上面第 3 条之后） |
| 变异（`res::note()` 返回 `"note-typo"`） | `go_ticket` 3 条变红 → 资源名映射是**真在跑**的，不是装饰 |
| Flutter / Dart | **未跑**：FFI 层不暴露 `Resource` / `ReadBounds`，`frb_generated.rs` 里零引用 ⇒ Dart 侧不该受影响 |
| 真机 | **未跑**，也不该由这一单跑（G1 那套是另一件事） |

## 还没解决的（不要写成「条件②已满足」）

**本仓库仍不能单独 clone 构建**：三个 kit crate 是 **path 依赖**
（`../../../LandcClientFrame/rust/kit-*`）。因此：

- `rust` / `ticket-e2e` / `windows-desktop` 三个 CI job 都加了一步
  「clone `LandcClientFrame` 到 `$GITHUB_WORKSPACE/../LandcClientFrame`，**钉到 sha
  `649779d`**」。钉住而不是取 main：path 依赖本身已让「库改了」对应用隐式，
  再取 main 就会让某天的红指向「昨天别人改了库」，而报错长在本应用的测试里。
- 出路的两个选项**已定（D093，2026-12-08）**：保持 **path 依赖 + CI 钉 sha**，
  不换 git 依赖（本机工具链离线优先，脚本普遍用 `--offline`；GitHub 还要走代理），
  也不 vendor（等于放第三份源码，会把「改库一处」的判据变成自欺）。
  代价是「本仓不能单独 clone 构建」成为**永久事实**，不是待办。
- 「改 kit 一处 → 应用侧零文件改动」这条判据**已在 Note 上跑过**（2026-12-08，同日补）：
  `bash tooling/one-file-check.sh --fast` → 5 项全 PASS，结论行「改库 1 个文件 →
  应用 0 个文件改动、行为随之改变」。锚点是 `AuthContext::owner()` 的
  `on_behalf_of ?? subject.id`：把它改成「谁的票归谁」后，`constraints` 那组断言立刻红
  （7 条），还原后重新全绿。**这一步做完，条件② 才能说「三个应用共用一份实现」** ——
  在此之前只能说「代码里没有第二份」。

---

# 以下是 2026-12-06 的审计原文（保留作记录）

**状态**：审计完成，**一行代码没改**。写于 2026-12-06。

**为什么当时不动**：`LandcNote` 是唯一还在 G1 门禁上的应用（D070 / `02-roadmap` 阶跃 4
入口条件第 2 条：迁完且门禁关闭）。边验收边换引擎，等于给正在验的产物换数据平面。

**时效**：下面的行数与差异行数是 2026-12-06 的快照。重算命令在最后，
判断「清单是否过期」只需重跑那一条。

---

## 一、量出来的账（不是估计）

对比 `LandcNote/rust/core-note/src/*` 与 `LandcClientFrame/rust/kit-*/src/*`：

| note 文件 | note 行数 | kit 对应 | kit 行数 | diff 差异行 | 差异性质 |
|---|---|---|---|---|---|
| `persist.rs` | 472 | `kit-store/persist.rs` | 472 | 34 | **纯注释 + import 路径**，逻辑逐行相同 |
| `error.rs` | 43 | `kit-err/lib.rs` | 64 | 21 | kit 是**超集**（多了 `code()`） |
| `merge.rs` | 378 | `kit-store/merge.rs` | 384 | 762 | **泛型化重写**（`merge_stores<T>`） |
| `ticket.rs` | 753 | `kit-ticket/ticket.rs` | 867 | 224 | kit 是超集（`Resource` newtype、`code()`、`from_str`、`all()`） |
| `subject.rs` | 428 | `kit-ticket/auth.rs` | 127 | 361 | **note 的更多**：`AuthContext` 只占约 190 行，其余是 `ReadView` / `WriteView` / 笔记业务 |

`core-note/src/store.rs`（1141 行）**不在清单里** —— 那是笔记的业务（实体 CRUD、
层级规则、读视图转发），kit 不装业务，这一条 D064 已经定过边界。

净减量级：约 **1800 行**（与 `LandcBookmark` 迁 kit 时的 −1792 行同量级）。
**这个数只是量级，别当承诺**：`subject.rs` 那 361 行差异要先拆完才知道实际能删多少。

---

## 二、逐文件的动作

### 1. `persist.rs` → 删，改 `pub use kit_store::{persist 的导出}`

逻辑完全相同，差异只有注释与 `use crate::error` → `use kit_err`。

**风险（唯一的，但会静默）**：诊断追踪的**环境变量名不同**。

| | 变量名 |
|---|---|
| `core-note/persist.rs` | `LANDCNOTE_TRACE` |
| `kit-store/persist.rs` | `LANDCKIT_TRACE`，兼容旧名 `LANDCBM_TRACE` |

kit 里**没有** `LANDCNOTE_TRACE`。迁完后果：设了 `LANDCNOTE_TRACE` 的人
**什么都拿不到，也不报错**（`var()` 失败就静默关掉追踪）。

依赖它的有 **5 处**（2026-12-06 grep，`--glob '!**/target/**'`）：

- `tooling/trace-report.mjs`（3 处，含用法示例）
- `tooling/cross-host-drill.sh`（2 处，其中一处是断言「读到追踪文件」）
- `tooling/concurrency-drill.sh`（2 处，含「条数对不上就跑归因报告」）
- `rust/core-note/src/lib.rs`（1 处 `var_os("LANDCNOTE_TRACE").is_some()`）

**`cross-host-drill.sh` 那条断言迁完会直接红** —— 这是好事（不会静默），但要知道它在等。

处置二选一，必须在迁移时**同时**决定，不能只删文件：

- **A —— 已定（2026-12-07，D074）：把 5 处改成 `LANDCKIT_TRACE`**，并在 drill 脚本里给一句
  `LANDCNOTE_TRACE` 的弃用提示（`echo` 一行即可，不保留兼容分支）。
  理由：`LANDCKIT_TRACE` 是**库**的名字，应用要换就自己适配；让 kit 认应用前缀
  等于把「共享库不认识任何应用」这条（D064）往回退一步。
- **B（否决）**：让 kit 的 persist 再加一个 `or_else(|| var("LANDCNOTE_TRACE"))`。

迁移完成时的判据（照抄可跑）：

```bash
grep -rn "LANDCNOTE_TRACE" rust/ tooling/ --include='*.rs' --include='*.sh' --include='*.mjs' \
  | grep -v '/target/'
# 期望：只剩弃用提示那一行 echo；`rust/` 下必须为空
```

**别用「设了 LANDCNOTE_TRACE 还能出 trace」来判** —— 迁移后它本来就该不出，
真正的判据是「设 `LANDCKIT_TRACE` 出 trace」+「脚本里没有残留的旧名」。

### 2. `error.rs` → 删，`pub use kit_err::*`

kit 是超集（多了 `code()`），删了不会少能力。42 行 → 1 行。

### 3. `merge.rs` → 删，改 1 处调用点

唯一调用点在 `core-note/src/lib.rs:124`：

```rust
let (mut merged, rep) = merge::merge_stores(&self.base, &local, &disk)?;
```

kit 版是 `merge_stores<T: DeserializeOwned>(...) -> CoreResult<(T, MergeReport)>`，
所以这里要加类型（`let (mut merged, rep): (NoteStore, _) = ...` 或 turbofish）。
**这是一处编译错误，不会静默** —— 属于好处理的类型。

测试 `src/tests/merge.rs` 里有 2 处 `crate::merge::merge_stores(...)`，同样要改。

### 4. `ticket.rs` → 删，`pub use kit_ticket::*`

kit 是超集，但 **`Resource` 从闭合枚举变成了 newtype（开放名）**（D064）。
迁移时要做的不是删文件，是**检查所有 `Resource` 的构造与匹配点**：

- `Resource::Bookmark` / `Resource::Folder` 这类枚举变体 → `Resource::new("note")` 之类
- `match resource { ... }` 穷尽匹配 → 改成按名字比较

这条在 `LandcBookmark` 迁的时候踩过（波及 `ReadBounds` / `Gate` / `allows`）。

### 5. `subject.rs` → **只删 `AuthContext` 那一段**，其余留着

428 行里只有约 190 行是 kit 的 `auth.rs` 对应物。剩下的是：

- `ReadView` / `WriteView`（kit 不认识任何应用，不该有）
- `impl NoteCore` 的 `read_as` / `write_as`
- 笔记业务方法（`notebooks` / `documents_in_folder` / `tasks` / `search` / `stats` …）

**这一条是对 D064 边界的正面验证**：kit 只装 `AuthContext`，不装应用的读视图。
所以这个文件会**拆成两个**：`subject.rs`（保留，≈240 行）与 `pub use kit_ticket::AuthContext`。

---

## 三、迁移后必须跑的验证（缺一条都不算完）

1. `cargo test --offline`（整个 `rust/` workspace，含 `note-cli` / `note-mcp`）
2. `bash tooling/cross-host-drill.sh` —— 它有一条「读到追踪文件」的断言
3. `bash tooling/concurrency-drill.sh`（设 `LANDCKIT_TRACE` 后才跑归因报告）
4. `tooling/mutation-check.sh`（如果 note 有；没有就手工对一处做变异）
5. **Flutter 侧**：`flutter test` + 真机（G1 门禁那套，不是这一单的事）

第 2、3 条不能省：它们验的正是第 1 条覆盖不到的「跨进程追踪」。

---

## 四、什么时候可以开始

三个条件全满足（D070 / `02-roadmap` 阶跃 4 入口）：

- [ ] `LandcNote` 的 G1 门禁关闭
- [ ] `LandcClientFrame` 的 crate 结构冻结（现在还在动：`Action::from_str`、
      `DenyReason::code()` 都是 2026-12-06 才加的）
- [ ] 决定 trace 变量名的处置（本文件第二节 1 的 A / B）

前两条不满足就动，得到的是「一边验收一边换引擎」。

---

## 五、怎么重算这份清单（防过期）

```sh
cd /z/software/conding/project/repos
K=LandcClientFrame/rust; N=LandcNote/rust/core-note/src
for pair in \
  "persist.rs:$K/kit-store/src/persist.rs:$N/persist.rs" \
  "error.rs:$K/kit-err/src/lib.rs:$N/error.rs" \
  "merge.rs:$K/kit-store/src/merge.rs:$N/merge.rs" \
  "ticket.rs:$K/kit-ticket/src/ticket.rs:$N/ticket.rs" \
  "subject.rs:$K/kit-ticket/src/auth.rs:$N/subject.rs"; do
  IFS=':' read -r name a b <<< "$pair"
  printf "%-12s kit=%-5s note=%-5s diff=%s\n" "$name" \
    "$(wc -l < "$a")" "$(wc -l < "$b")" "$(diff "$a" "$b" | grep -c '^[<>]')"
done
```

行数或 diff 一旦明显变化（比如 `persist.rs` 的 diff 从 34 涨到 200），说明 kit 或 note
已经各自改动过，这份清单的「可直接删」判断要重新做一遍。
