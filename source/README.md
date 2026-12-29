# InkFlow 源码与构建

两个平台分别维护系统输入接口、窗口、构建和安装流程，共用 Rust 输入核心、Rime 方案、Rune 渲染器、PsychoScript 功能插件和桌面管理操作。

| 平台 | 源码与说明 | 根目录构建入口 | 输入路径 |
| --- | --- | --- | --- |
| Linux x86_64 | [linux/](linux/README.md) | `bash build.sh` | Fcitx5 → 核心 → Rune 与 GNOME 扩展或系统候选窗。另有 IBus → 核心 → 系统候选窗预览 |
| Windows 11 x64 开发预览 | [windows/](windows/README.md) | `./build.ps1` | TSF → 命名管道 → 输入服务与核心 → Rune 离屏绘制与 Win32 分层窗口 |

## 共用代码

- [core/](core/src/session.rs) 管理输入上下文、页令牌和上屏结果。Linux 通过 [C ABI](core/input.h) 调用，Windows 输入服务直接使用 Rust API。候选页、高亮、选词、词条和简繁转换由 Rime 处理。
- [plugins/](plugins/src/main.rs) 按需启动订阅进程和私有编辑任务。PsychoScript 负责模块与脚本实例，[服务执行器](services/src/lib.rs) 执行异步请求。订阅不获得编辑权。独立窗口沿用 Rune，草稿补字沿用 Rime。参阅[项目协议](../plugins/README.md)。
- [voice/](voice/README.md) 提供录音、可选本地解码、重采样和脚本音频数据访问。[官方项目](../plugins/dictation/)与用户项目共用同一 PsychoScript 入口。Fcitx5、IBus 和 Windows TSF 共用[任务客户端](plugins/client.h)，各自检查焦点和写入位置。普通拼音输入无需启动录音进程。
- [build_paths.py](build_paths.py) 统一源码依赖和资源准备使用的路径及版本清单。[engine.py](engine.py) 按 [pins.json](pins.json) 准备 Rime 和语音资源。[rime/prepare.py](rime/prepare.py) 在目标平台编译 [Rime 进程](rime/main.cpp) 和六种拼音方案。[prepare.py](prepare.py) 负责 Rune 和 PsychoScript。
- [Rime 客户端](core/src/rime.rs) 通过匿名管道传送按键和候选结果。日常输入不需要 MCP、网络或系统 Rime 服务。详见[架构方案](../tasks/plan.md)。
- [ui/](ui/src/) 的库提供两端共用的脚本编译、布局、命中区域和 CPU/GPU 绘制。[shader.rs](ui/src/shader.rs) 通过 PsychoScript 的 HostNode 把项目内的 WGSL 绑定到 Rune ElementShader。语义校验直接使用同一版本 Rune 的 rune-wgsl，GPU 管线编译与缓存由 Rune 管理。Linux 入口在 [ui/src/main.rs](ui/src/main.rs)，Windows 入口在 [windows/panel/main.rs](windows/panel/main.rs)。[desktop/](desktop/src/) 提供共用的 Rune 设置中心、配置、CLI 和 MCP 工具。Windows 本地目录、快捷键和诊断适配位于 [windows/desktop/](windows/desktop/)。
- [主题](../themes/) 和 [SDK](../sdk/README.md) 与平台目录分开维护。

Linux 安装包、安装器和应用版本取自 [Cargo.toml](Cargo.toml) 的工作区版本。Windows 独立发行，版本标签或 [version.json](windows/version.json) 经 [同一解析器](windows/release/version.py) 生成安装包版本及 PE 文件版本。构建、绑定生成和 CI 的 Rust 工具链均取自 [pins.json](pins.json)。

## 随包资源

仓库根目录的 `resources/` 由构建脚本准备，Git 忽略该目录。Linux 和 Windows 安装包都从以下三个目录收集资源。

| 目录 | 内容 |
| --- | --- |
| `resources/rime/` | `bin/` 存放 Rime 工作进程和运行库，`data/` 存放雾凇拼音词库、六种拼音方案和预编译索引。许可声明见 `licenses/` 和 `data/LICENSE`。 |
| `resources/voice/` | 离线听写使用的 X-ASR 模型和词表。 |
| `resources/licenses/voice/` | 离线听写模型、运行库的许可与第三方声明。 |

拼音转换只使用随包的 Rime。个人学习数据保存在用户目录中，不随安装包分发。

以下文件表使用 Linux 的路径。Windows 用户数据与命令见 [Windows 指南](windows/README.md#设置中心与输入偏好)。Linux 的编译步骤见[源码构建](linux/README.md#从源码重新构建)和[缓存管理](linux/README.md#构建缓存)。

## 界面语言与中文输出

在设置中心第一项「输入习惯 / 輸入習慣 / Input」中可分别设置以下两项。Linux 和 Windows 使用同一份设置。

- **界面语言 / 介面語言 / Interface language** 可选跟随系统、简体中文、繁體中文或 English。默认跟随系统，繁体中文地区使用繁体，其余中文地区使用简体，其他语言回退到英文。它只控制界面，不改变中英文输入模式。此项仅允许本地修改。
- **中文输出 / 中文輸出 / Chinese output** 默认简体。选择繁体后从下一次拼音输入生效。例如输入 `zhongguo`，首选和上屏均为「中國」。英文输入方式不变，Unicode 指定码位、网址、符号和计算工具保留原样。Linux 下 Fcitx5 的简繁转换是另一层全局过滤器，使用内置转换时建议关闭该过滤器。

Choose **Input → Interface language** to change the UI. **Chinese output → Traditional** converts Pinyin candidates and committed text without changing English mode. This setting does not add a new keyboard layout.

在「輸入習慣」選擇「介面語言」與「中文輸出」。繁體輸出沿用現有拼音方案，切換後從下一次輸入生效。

`ui_language`（`auto`、`zh-CN`、`zh-TW`、`en`）和 `output_script`（`simplified`、`traditional`）由共用 Store 校验。设置中心的 [文案表](desktop/src/locale.json) 以简体原文为键，值依次为繁体与英文。用户创建的词库和主题名称保持原样。

[界面语言解析](desktop/src/locale.rs)在发布时将跟随系统解析为具体语言，写入 `runtime.conf`。Fcitx5、IBus、GNOME 和 TSF 读取这一结果。系统语言改变后重新打开设置中心即可刷新。Linux 安装器通过随包的 `inkflow-config --language` 查询系统语言，无需打开个人配置。

[Rime 方案生成器](rime/schema.rs)配置 OpenCC 的 simplifier 过滤器。个人方案可[自行控制过滤链](../docs/GUIDE.md#谁负责繁简转换)。[Lua 译码器](rime/inkflow_entries.lua)负责词库范围匹配及短语模板，通过共享的 [Rime 查询](rime/inkflow_decode.lua)取得双拼读音。

## 自动化与原生扩展

[共享操作](desktop/src/operations.rs)接受 CLI 和 MCP 请求。Linux 安装目录的 inkflow 指向 lib/inkflow-cli，Windows 使用 InkFlow-CLI.exe。[原生程序管理](services/src/native.rs)由功能插件实例持有，外部画面通过 [Rune 接收端](ui/src/frames.rs) 进入所属视图。调用方式和平台差异见[插件 SDK](../plugins/README.md)。

[CLI](desktop/src/bin/inkflow-cli.rs)解析参数、文件与标准输入，[MCP](desktop/src/bin/inkflow-mcp.rs)负责 stdio 工具协议。两者共用 `Operations` 的请求类型、检查和处理逻辑。设置中心本地操作直接使用 Store。AI 管理开关和细分范围控制自动化请求，不参与已安装插件的运行判断。

插件 SDK 的 `authoring` 和 `examples` 通过 [plugin_sdk](desktop/src/plugins.rs) 及 [stock](plugins/project.rs) 嵌入程序。修改仓库中的 SDK 文档后，已安装的 CLI 和 MCP 仍返回原有内容。要更新返回值，需重新编译并替换相应程序，再让 MCP 客户端重连。

## 功能插件

[实时协作](plugins/src/channels.rs)在现有订阅进程中分发 JSON 通知、维护最新状态并匹配动作请求。常驻脚本复用插件队列，独立快捷动作进程通过[本地套接字](plugins/src/local.rs)接入持有应用范围锁的订阅进程。Linux 使用标准库，Windows 使用锁文件中已有的 uds_windows（MIT）提供相同的本地套接字接口，无需附带额外服务。

[目录](plugins/project.rs)由设置中心、CLI 和 MCP 经 Store 发布。工作进程按当前应用解析依赖及事件。插件更新按业务逻辑和视图区分版本，具名调用固定逻辑版本。[项目包](desktop/src/packages.rs)复用 PsychoScript 标准库 compression 功能中的 ZIP，按内容摘要保存对象。设置目录中的 `runtime.conf` 引用项目索引。`state` 保存私有状态，`status` 保存实例诊断，`objects` 保存内容对象，`exchange` 用于文件交换。

[原生程序](services/src/native.rs)只按项目声明的当前平台入口启动。宿主在临时目录还原文件并校验内容，程序以当前用户身份执行。新安装、更新与重新编译都没有独立的批准流程。项目目录 `revision` 防止并发覆盖，`logicVersion` 用于依赖匹配，资源 SHA-256 用于文件完整性与去重。它们都不代表用户授权。

PsychoScript 没有可直接用于服务的 WebSocket 客户端，Rune 的热更新连接仅供开发。持久连接使用 tokio-tungstenite 0.30（MIT）和 rustls，沿用 Tokio 运行时，在 Linux 和 Windows 使用同一份 Rust 实现，无需额外部署服务进程或动态库。HTTP 沿用现有服务执行器。普通 Rime 按键路径不创建连接。

## 打字音效

[音效模块](sound/src/lib.rs) 通过 CPAL 0.18.2（Apache-2.0）连接 Linux ALSA 或 Windows WASAPI。[打字音效插件](../plugins/sounds/)选择[随包实录样本](sound/samples/KEYBOARDS.md)，按操作类别控制启用情况和音量。输入核心只发送分类事件。播放器按需打开设备，空闲后释放。

## 配置与 MCP

Rune 设置中心、CLI 和 MCP 共用 `Store`。Linux 默认配置在 `${XDG_DATA_HOME:-$HOME/.local/share}/inkflow-studio/`。配置层将运行文件写入安装目录 `inkflow/` 和设置目录 `inkflow-studio/`。

| 数据 | 保存位置（相对于 `inkflow-studio/`） | 使用方式 |
| --- | --- | --- |
| 输入偏好、快捷键 | `preferences.json`、`bindings.json` | 分别写入工作目录的 `input.conf` 和设置目录的 `runtime.conf` |
| 应用规则与语言记忆 | `applications.json`、`modes.conf` | 规则和部分输入偏好写入 `inkflow-studio/runtime.conf`，三个输入前端通过 [LanguageMemory](core/actions.h) 独立刷新和保存语言记忆 |
| 独立词库 | `packs.json` | 由 [collections.rs](desktop/src/collections.rs) 校验，发布到 `input.conf` |
| 快捷短语与模板 | `vocabulary.txt` | 只保存用户自定义的短语和写法，默认空表 |
| AI 管理范围、撤销记录 | `ai.json`、`history.json` | 每次调用检查权限，最多保留最近 20 次 AI 修改，合计上限 8 MB |

配置读取区分缺失和损坏。设置、快捷键、短语、词库、范围、权限和撤销记录通过 Store 读取，读取失败会中止相关操作。功能项目的源码、视图素材和目录索引按内容摘要写入 `objects`。索引保存项目引用、开关、选项、动作键位和应用绑定。`runtime.conf` 同时发布索引引用、平台快捷键和应用规则，设置中心、CLI 和 MCP 共用[插件发布流程](desktop/src/plugins.rs)。

设置中心只接受符合当前平台字段的完整 `inkflow-settings-9` 文件，导入时整组替换设置、快捷键、应用规则、独立词库、词库范围和短语。MCP 的 `config_apply` 和 CLI 的 `config apply` 按提供的字段合并，省略的规则保留。两条路径的差异见[备份与迁移](../docs/GUIDE.md#备份与迁移)。

- [registry.json](desktop/src/registry.json) 记录字段名、类型、默认值、取值范围及权限。设置 `application: true` 可向 runtime.conf 发布。新字段编译后自动参与发现、校验、导出、修改和撤销。学习和隐私选项使用 `privacy` 权限，仅限本地的选项使用 `local`。输入引擎负责实现行为，界面按需增加控件。
- [Store](desktop/src/lib.rs) 为设置中心、CLI 和 MCP 提供稀疏修改、冲突检查、权限校验、变更记录与重新加载。通过 `config_describe` 获取可用字段，`config_apply` 的 `preview=true` 不写入偏好。修改词库范围时需携带预览返回的版本标识。`config_export` 结果可传回 `config_apply` 合并，应用规则值为 null 时移除。仅同步授权字段，不复制用户词典。使用 `undo_last` 回退上次 AI 修改。

### 发布与恢复

[Publication](desktop/src/publication.rs) 在 Store 锁内收集最终写入内容，仅为有变化的目标保存原值。运行配置、方案目录、主题选择和撤销历史共用目标路径解析。发布和恢复都会最后写入 `input.conf`。主题资源和 Rime 编译产物独立准备，发布失败后不会被当作当前选择，也不会自动删除。

输入核心只在运行文件缺失时采用默认配置。已有文件必须通过字段、范围、词条和方案标识校验。损坏时不打开新会话，不会把坏数据写回用户配置。词库范围模拟使用同一份发布格式和独立的合成数据。

### Rime 个人方案

[能力声明](../docs/GUIDE.md#方案支持哪些开关)来自最终合并的方案。混输组件名属于模板，通用变体生成器只读取声明。关闭学习时由宿主隔离目录，Rime 禁用主译码器和具名译码器的用户词典。空闲会话只持有弱引用，未完成组词保留进程。工作进程在初始化 librime 前独占用户目录，退出后释放。同一学习目录只允许一个写入进程。旧版仍在组词时，新组合使用所选新版的只读变体。旧组合结束后，新组合可恢复学习。若占用来自其他进程，至少间隔一秒再在新组合开始时尝试获取目录锁。只读期间的选择不补写。

[Store](desktop/src/programs.rs) 管理 `rime.json` 目录和 `rime/<版本>/` 中的源码、索引及四种运行配置。新版本在临时目录、配置锁外编译。每个版本的 `artifacts.json` 记录源码、Lua、四份方案与编译索引的摘要。发布前持锁复核授权、目录、随包版本和产物，切换与撤销涉及启用已有版本时也检查产物。配置、撤销记录及 `input.conf` 共用中断恢复流程。工作进程按版本和学习状态分开，现有组词保留旧进程。学习目录为用户数据下的 `rime-learning/<learning_id>/`，按方案、模板、词典与拼写规则区分。目录内的固定入口按进程加载对应版本的 Lua。目录项必须包含 `learning_id`、`custom_output`、`use_entries` 和 `capabilities`，旧目录格式会被拒绝。个人脚本只在对应方案内加载，执行超时结束工作进程。参阅[授权、调用示例和限制](../docs/GUIDE.md#rime-个人方案)。

方案可在 [Rime SDK](rime/SDK.md) 声明服务。输入核心和 Rune 界面共用的 [inkflow-services](services/src/lib.rs) 在后台通过 Tokio 执行异步请求。Rune 仓库的阻塞式客户端需要另接 TLS，实现异步取消还要维护额外传输逻辑。这里统一使用 reqwest 0.12 的 rustls 后端和 futures-util 适配 PsychoScript 的 HttpBody。前两项采用 MIT 或 Apache-2.0，Tokio 采用 MIT。Linux 和 Windows 共用同一实现，HTTPS 和 PsychoScript 编译器会增加核心构建依赖和二进制体积。无需安装第二套脚本解释器。服务脚本与主题分别运行，按键线程只派发请求、取回结果。方案、主题和快捷键共用 Store 发布记录。

桌面端使用 `yaml-rust2` 0.10.4（MIT 或 Apache-2.0，关闭默认编码功能）读取 YAML 事件。原有 JSON 解析器不能处理 Rime 的块语法。解析阶段检查重复键、指令和嵌套深度，保留原始标量，再生成交给 librime 的配置。该依赖编入 Linux 和 Windows 桌面端，不引入新的运行时动态库。[Lua 环境](desktop/src/program_loader.lua) 嵌入桌面程序，复用随包 librime-lua。

[方案目录](rime/schemes.json)统一提供内置方案的标识、名称、模板及合成样例。内置方案和个人方案共用[变体生成器](rime/schema.rs)，由 librime 编译索引。生成、发布和打开方案时共用[混输与学习模式定义](rime/schemes.rs)。工作进程直接使用核心指定的完整方案 ID。双拼键位通过[个人方案](../docs/GUIDE.md#定制双拼)编辑。词库范围试打使用内置方案，不运行个人 Lua。个人方案通过 `project_apply` 一次提交完整源码、目录版本和可选的启用开关。部署不启动输入会话。

[发布事务](desktop/src/publication.rs)统一管理设置、方案目录、撤销记录和主题选择。新主题在隐藏目录中准备，写入恢复日志后才对外可见。恢复只撤回带有本次随机标记的新增目录。进程意外退出后可能留下不可枚举的 `.publish-*` 暂存目录。设置窗口在同一把锁下读取各组配置。读取失败时提供打开目录与重新加载入口。[协议定义](bindings/spec/protocol.json)通过现有绑定生成器同步输入动作、Rime 命令、候选窗尺寸和 Windows 输入管道常量。随包主题由 [themes.txt](themes.txt) 指定。

### 配置独立词库与快捷短语

授权「独立词库与词条」「快捷短语与模板」后，向 `config_apply` 提交下面的预览请求。确认后把 `preview` 改成 `false`。省略 `preview` 会直接尝试写入。同一请求里的两个分组一起校验，可以一起撤销。

```json
{
  "preview": true,
  "packs": {"开发": {"enabled": true, "entries": [["xiangmuzhoubao", "项目周报"]]}},
  "phrases": {"weekly": "{{date}} 周报{{nl}}本周进展"}
}
```

每个词库按名称整体替换，短语按编码替换。未提及的项目不变，传 `null` 删除指定项目。先从 `config_describe` 读取已有定义和 `schema`。词库需要 `enabled` 开关和非空 `entries` 列表，每项依次填写编码（1 至 64 个小写英文字母）和词条（最多 160 字节）。最多 32 个词库，含停用词库共 10000 条，格式化后的词库配置最多 900000 字节。

### 按键与候选

Fcitx5、IBus 和 Windows TSF 各自读取系统按键，再由[共享快捷键规则](core/actions.h)按当前组合状态解析工具、翻页、选词和音节编辑动作。工具使用 [Rime 方案](../docs/GUIDE.md#日常工具)中对应翻译器的配置。普通组词的回车和 Esc 交给 Rime，切换语言时的原码提交独立处理。

[输入会话](core/src/session.rs)决定是否能补齐配对标点。Fcitx5 根据输入框能力决定移动光标或暂存闭合符。Windows 输入服务生成文本和光标位置，再由管道编码，TSF 在编辑会话中提交。IBus 保留原生候选交互。

### 应用规则和全局配置

[设置中心](desktop/src/lib.rs)将应用语言和系统候选偏好写入 `runtime.conf`。[Linux 插件](linux/plugin/applications.h)和 [Windows 文本服务](windows/tsf/preferences.cpp)根据应用标识读取规则。打开「智能识别输入框」后，数值、网址等专用输入框优先使用英文。

[输入核心](core/src/config.rs)在 `input.conf` 更新后重新读取设置。核心保留来源编号，按应用标识与总开关筛选独立词库，在选择首个匹配词和去重前排除不可用来源。Linux 的 `ink_focus` 和 Windows 的连接前导消息在会话上绑定应用，不改写全局偏好。`inline` 控制快捷短语混排。[Rune 候选窗](ui/src/main.rs)使用全局主题，IBus 使用系统候选窗。[主题排查说明](../sdk/README.md#故障处理和边界)

[独立词库校验](core/src/pack.rs)供 Store 和核心共用。核心按当前应用的来源掩码查询原始编码和 Rime 预编辑读音，合并本地短语后保留每一项的 Rime 下标。无痕不使用自定义内容。

开启学习的普通会话使用内置方案的 `rime/` 或个人方案的 `rime-learning/<learning_id>/`。只读进程使用临时目录和关闭用户词典的独立方案。内置资源随包提供，个人方案从已部署版本读取索引及 Lua 模块。

`phrases` 与设置中心「快捷短语」共用用户数据目录里的 `vocabulary.txt`。模板展开使用本地时间。选中短语时直接提交该项并清空 Rime 组合，不把自定义词写入学习记录。

[短语保存](desktop/src/lexicon.rs)以打开编辑框时的快照为基准，按编码计算变更，再持锁与当前值比较。若有同一编码发生不同修改，整次保存返回冲突，界面保留草稿。未改动的编码不写回。MCP 的 `config_apply` 仍按请求里指定的编码写入，预览不会锁定后续版本。[回归验证](../docs/VERIFICATION.md#短语复查)

配置备份不包含主题代码。主题需单独导出和导入，见[备份与迁移](../docs/GUIDE.md#备份与迁移)。

### 范围预览与试打

同时授予 `packs` 和 `applications`。先从 `config_describe` 查看定义，按需创建独立词库。以下请求假设已有「项目」词库。向 `config_apply` 提交范围变更的预览。

```json
{"pack_scopes":{"项目":{"applications":["code"]}},"preview":true}
```

向 `pack_scope_test` 传入同一提案与模拟应用。可选的 `scheme` 省略时用当前选定的内置方案，可传六种方案的配置标识。每次传 1 至 16 个模拟应用。试打独立于真实按键和学习数据，不改变用户设置。

```json
{"name":"项目","proposed":{"applications":["code"]},"applications":["code","chat"],"scheme":"xiaohe"}
```

返回各模拟应用的 `before`、`after` 命中标记、`global_control_ok` 和 `commit_ok`。另附未知应用及首个模拟应用的无痕结果。实际总开关关闭时，目标词库在两种范围下都不参与。检查合成数据只能验证规则和核心行为，需在平台上另外验证实际应用标识。

确认后将同一 `config_apply` 补丁的 `preview` 设为 `false` 并传入上次预览返回的 `revision`。标识绑定补丁和涉及的词库、范围快照，其他设置独立变动不阻塞。发生冲突后重新预览。删除有限定范围的词库也要执行此流程。提交 `{"pack_scopes":{"项目":null},"preview":true}` 预览解除限制，试打恢复全局用 `"proposed":null`。未提及的范围维持原样。

Store 在 `pack-scopes.json` 中按词库名保存范围，运行时和词条一起发布到 `input.conf`。多文件变更共用设置目录里的 `store-publication.json` 恢复记录，提交成功移除。中断后下次打开 Store 或持锁操作先恢复。若本次切换了 runtime.conf，最后写入该文件，恢复时按其摘要区分已生效与未生效。解析异常时拒绝发布，保留原文件。范围与已安装词库由同一套规则检查。

### 修改单项设置

例如，授权「输入设置」后，向 `config_apply` 传入以下参数可先查看将每页候选数改成 7 的差异。确认后将 `preview` 改为 `false` 再调用一次。

```json
{"settings": {"count": 7}, "preview": true}
```

- `linux/installer/mcp.sh` 启动 [inkflow-mcp](desktop/src/bin/inkflow-mcp.rs)。它使用官方 [MCP Rust SDK](https://github.com/modelcontextprotocol/rust-sdk) 和 stdio 通信。客户端按需启动服务，每次调用检查本地授权。依赖版本记录在 Cargo.lock。
- [项目工具](desktop/src/operations.rs)提供 `project_sdk`、`project_list`、`project_read`、`project_package`、`project_apply`、`project_select`、`project_bind`、`project_launch`、`project_remove`。详见[架构与源码去留](../tasks/plan.md)和 [Rune API 4](../sdk/README.md)。
