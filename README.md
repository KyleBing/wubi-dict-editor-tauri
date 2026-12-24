<img src="src-tauri/icons/128x128@2x.png" width="120" alt="五笔码表助手" />

# 五笔码表助手 (Tauri)

用于管理 [Rime](https://github.com/rime) 五笔词库的跨平台桌面工具，主要服务于 [rime-wubi86-jidian](https://github.com/KyleBing/rime-wubi86-jidian) 方案。

> **Vue 3 + Rust + Tauri 2** ，支持 `macOS`、`Windows`、`Linux` 
> 交流群：[878750538](https://qm.qq.com/q/diB60IDijm)


<img width="1404" height="912" alt="wubi-dict-editor-004-index" src="https://github.com/user-attachments/assets/de1ba250-ba62-4cd3-bdc6-d2d909245c4a" />

<img width="1362" height="912" alt="wubi-dict-editor-002-分组-分析" src="https://github.com/user-attachments/assets/bb5c0a38-7dc3-4aaa-9b6d-4ccb9c6acae3" />
<img width="1404" height="912" alt="wubi-dict-editor-003-分析-重码分析" src="https://github.com/user-attachments/assets/64f7c769-f18e-4ef9-8ad9-2c0b6bd4c5e9" />

<img width="972" height="752" alt="wubi-dict-editor-005-设置" src="https://github.com/user-attachments/assets/b1995410-dcec-4b32-9dcf-bf054e04b6fa" />
<img width="972" height="752" alt="wubi-dict-editor-006-设置-2" src="https://github.com/user-attachments/assets/214835d1-3a5b-4011-a0ab-0b3f2214b3a2" />



## 性能与体积（Apple M1 Pro，macOS arm64 实测）

### 与旧版 Electron 对比

| 指标 | Electron 版 (1.3.13) | Tauri 2 版 (2.0.0) | 对比 |
| --- | --- | --- | --- |
| 安装包（`.dmg`） | 94 MB | **3.97 MiB** | 缩减约 **96%** |
| 应用体积（`.app`） | 223 MB | **7.31 MiB** | 缩减约 **97%** |
| 2 × 80 万词条解析 + 比对 | 1256 ms | **449 ms**（解析 109 ms + 比对 340 ms） | 提速约 **2.8×** |

### 核心操作耗时（Rust Release 基准）

测试环境：Apple M1 Pro（macOS arm64），`cargo test --release`，合成 YAML 码表（含 1500 个常用单字及 2–3 字词组；10 万条约 1.73 MiB，80 万条约 13.9 MiB，编码含大量重码）。

| 操作 | 10 万词条 | 80 万词条 | 说明 |
| --- | ---: | ---: | --- |
| YAML 解析 | **7.3 ms** | **50.7 ms** | 单次 `Dict::parse_yaml` |
| YAML 序列化 | **2.2 ms** | **25.9 ms** | `Dict::serialize_yaml` |
| 虚拟列表分页切片 | **0.06 ms** | **0.04 ms** | 中段取 200 行 `get_slice` |
| 词条检索（全表扫描） | **0.95 ms** | **7.9 ms** | `apply_search`（词条匹配） |
| 编码检索（全表扫描） | **1.2 ms** | **11.3 ms** | `apply_search`（编码匹配） |
| 常用 1500 字同码排查 | **6.6 ms** | **72.3 ms** | 词在前 + 仅看无更短前置（80 万条命中 19,267 条） |
| 编码全部重码 | **11.8 ms** | **96.6 ms** | 高重码压力（80 万条命中 799,300 条） |
| 全表排序 | **10.8 ms** | **127.8 ms** | `Dict::sort` |
| 词条查重 | **5.0 ms** | **257.3 ms** | 80 万条命中 304,503 条 |

> 所有词库、索引、视图切片、选区与差集均常驻 **Rust 内存**，重计算在后台线程池（`tokio::task::spawn_blocking`）执行；前端仅通过自定义虚拟滚动按视口拉取分页数据（200 行/页），并对超大列表做滚动高度缩放以避免 WKWebView 高度截断。

## 主要功能

### 1. 词库编辑（主窗口）
- 支持普通码表与分组码表（`dict_grouped: true`），保留原 YAML 头部、注释与分组结构
- 词条增删改、编码自动生成、重码弹窗与跨词库同码检索、上下移位（含调换权重）、批量选择（支持 `Shift` 连选；底部状态栏可全选、清选、反选）与跨词库/分组移动。主窗口搜索可勾选「正则」，按正则匹配词条和编码。扩展词库同样可增删改查；管理员操作时同步线上数据。
- 分组增删改、重命名与顺序调整。
- 一键排序词条、添加通用权重、添加到拼音词库、上传选中词条到线上扩展词库、更新线上扩展词库镜像。
- 右侧「替换」标签可对当前搜索/筛选结果或选中词条批量改正编码、词条、权重、备注；可勾选正则（`[]()` 等按正则解释，替换可用 `$1`、`$&`），不勾选则按普通文字查找替换。先预览再应用；管理员处理扩展词库时同步线上。
- 一键触发 Rime 部署（macOS `Squirrel --reload` / Windows `WeaselDeployer.exe /deploy`）。

### 2. Git 风格本地码表对比
- 在右侧面板「同步与对比 → 本地码表对比」中，**任意当前打开的码表**都可选择一个本地文件进行左右分栏对比。
- **仅按 `(编码, 词条)` 比对**，忽略权重、备注与分组差异（避免外部纯文本码表产生大量误报）。
- **全部差异**按 `(编码, 词条)` 相间排列，方便对照同码及相近词条；支持筛选 `全部差异` / `仅左边` / `仅右边` 及关键词实时过滤。
- 支持单条 `←` / `→` 同步、行内删除 `×`，以及对当前筛选结果的批量同步；左右两侧均在内存中修改，需显式点击保存才会写回磁盘。
- **格式与自动去头**：
  - 支持 **自动识别**、**Rime YAML**、**一词一码（`wc`）**、**一码一词（`cw`）**、**一码多词（`cww`）**，以及 `Tab` / `空格` 分隔符。
  - 自动识别 **UTF-8（含 BOM）**、**UTF-16 LE / BE** 编码。
  - 自动跳过常见头部与尾部标记（`[Text]`、`[Data]`、`[数据]`、`[词库]`、`BEGIN_TABLE` / `END_TABLE`、`---` / `...`）以及注释、元数据与表头行；写回对比文件时自动保留原头尾。

### 3. 查重与查错
- **词条查重**：支持按单字 / 词组查找「全部重复」或「多余部分」。
- **编码查重**（按 Rime 实际候选顺序判断：`sort: by_weight` 按数值权重降序，否则按文件顺序，同时支持分组码表）：
  - **与单字重码**：同一编码同时包含单字与词条。
  - **全部重码**：同一编码出现 2 条及以上。
  - **单字在前**：同码下所有单字排在词条前面。
  - **词在单字前**：同码下存在词条排在单字前面（标注 `#N 词↑`）。
- **编码查错**：单字 / 词组错码检测，并支持一键纠正选中词条编码。

### 4. 词库分析
- **可拆分词条**：以配置主词库及其表头 `import_tables` 关联的五笔词库为语料，找出可由已有词条拼成的词（**两词**：两端各 ≥2 字；**词+字**：一词 ≥2 + 单字）；并标注拆分部件是否为其编码首位（`★★` / `★`，词+字带 `·字`）。每条还会标明是否重码：无同码其它词面时为 `无重码`，否则显示名次与同码词面（如 `#1/2 重码 中华人民`）。可按拆分方式、首位条件与是否重码筛选；分组码表可点选排除某些分组（不作为被拆分对象，仍计入语料，排除选择按文件记住）。

### 5. 码表批处理工具（`Cmd/Ctrl + T`）
- 支持 5 种文本格式（`cww`、`cw`、`wc`、`w`、`rime_auto`）与分隔符读写及导出。
- 词长筛选、排序、打乱、去重、移除权重 0、移除主词库已有词条、批量生成编码、移入 Rime 词库、本地双码表快速对比。

### 6. 配置与外观（`Cmd/Ctrl + ,`）
- 码表目录（内置 Rime / 梅峰快捷目录）、输入法部署程序探测、操作偏好、外观（跟随系统 / 浅色 / 深色主题，12–16px 字号）、同步账号与会话管理。
- 直接复用旧版配置文件：
  - `~/wubi-dict-editor/config.json`（保留未知字段，自动迁移旧版 `/portal/` 地址）
  - `~/wubi-dict-editor/dict_map.txt`
  - 三方同步基线快照保存于应用数据目录的 `sync-base/`。

## 快捷键

| 快捷键 | 功能 |
| --- | --- |
| `Cmd/Ctrl + S` | 保存当前码表 |
| `Cmd/Ctrl + ,` | 打开配置窗口（亦可在顶部菜单打开） |
| `Cmd/Ctrl + T` | 打开码表批处理工具 |
| `Cmd/Ctrl + Shift + Alt + I` / `F9` | 全局呼出窗口 |
| `↑` / `↓` | 移动选中词条 |

## 关于同步

> 单个词库最大限制在 40,000 条。云端同步比对包含权重与备注。

| 用途 | 地址 |
| --- | --- |
| 默认请求地址 | `https://kylebing.cn/wubi/portal/` |
| 注册 / 管理后台 | `https://kylebing.cn/wubi/manager/#/register` |
| 说明站 | `https://kylebing.cn/wubi/` |

1. 前往管理后台注册账号后，在 **配置 → 同步** 中登录。
2. 推荐先点击 **对比差异后同步** 预览差异，再选择方向（**更多同步方式** 中提供快捷按钮）：
   - `本地 + 云`：将云端独有词条并入本地后上传
   - `本地 → 云`：用本地词库覆盖云端备份
   - `本地 ← 云`：用云端备份覆盖本地（需保存写入文件）
3. 用户词库（`wubi86_jidian_user.dict.yaml`）支持基于三方合并的**自动同步**。

## 开发与构建

### 环境要求
- Node.js 18+ 与 [pnpm](https://pnpm.io/)
- [Rust](https://www.rust-lang.org/) 工具链（1.77+）
- Tauri 2 对应平台的系统构建依赖（macOS 需 Xcode Command Line Tools；Windows 需 WebView2 + MSVC；Linux 需 `webkit2gtk` 等，参见 [Tauri 官方文档](https://v2.tauri.app/start/prerequisites/)）

### 常用命令

```bash
# 安装前端依赖
pnpm install

# 启动开发模式（前端热更新 + Rust 自动重编）
pnpm tauri dev

# 构建前端产物
pnpm build

# 打包发布版
pnpm tauri build
```

### 运行测试与基准

```bash
cd src-tauri

# 运行 Rust 单元测试
cargo test --lib

# 运行 2 × 80 万词条解析与比对基准测试（Release 优化）
cargo test --release --lib bench_800k_compare -- --ignored --nocapture

# 运行 10 万 / 80 万词条核心操作基准测试（Release 优化）
cargo test --release --lib bench_core_ops -- --ignored --nocapture
```

## 目录结构

```text
.
├── index.html / tool.html / config.html   # 多窗口 Vite 入口
├── public/assets/                         # 样式、字体与图标资源
├── src/
│   ├── components/                        # VirtualList、CompareDiffView、DiffModal、EditWordModal
│   ├── pages/                             # index（主窗）、tool（批处理）、config（配置）
│   ├── utils/                             # appearance、helpers、constants、useTips
│   └── style-overrides.css                # Tauri / Vue 3 补充样式
└── src-tauri/
    ├── capabilities/                      # Tauri 2 权限配置
    ├── icons/                             # 各平台应用图标
    ├── tauri.conf.json                    # Tauri 应用与打包配置
    └── src/
        ├── dict.rs                        # 词库解析、序列化、排序、查重与增删改
        ├── dict_map.rs                    # 单字编码表与五笔取码
        ├── diff.rs                        # 双词库比对与三方合并
        ├── pinyin.rs                      # 拼音词库追加
        ├── state.rs                       # 会话状态、视图切片与对比状态
        ├── commands.rs                    # Tauri IPC 命令
        ├── api.rs                         # Portal API 客户端（reqwest + rustls）
        ├── update.rs                      # GitHub Release 手动检查更新
        ├── config.rs                      # 配置读写与 Rime 部署路径解析
        └── lib.rs / main.rs               # 菜单、窗口管理、快捷键与入口
```

## 发版与检查更新

- 推送 `v*` 标签触发 [GitHub Actions Release](.github/workflows/release.yml)，构建 macOS / Windows / Linux 安装包并发布 Release。
- 菜单「关于 → 检查更新」或配置页「更新」会请求 GitHub `releases/latest` 比对版本；**仅手动检查**，不会自动弹窗提醒。有新版本时可打开页面或下载对应平台安装包。

## 开源协议

[GNU General Public License v3.0](./LICENSE)
