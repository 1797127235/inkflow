# InkFlow 架构决策

2026-12-29 · [产品定位](../docs/PRODUCT.md) · [定制边界](../docs/GOALS.md) · [验证记录](../docs/VERIFICATION.md) · [跨平台运行时重构计划](INPUT_RUNTIME.md)

本文记录当前实现。桌面端 [CLI 与 MCP](../source/desktop/src/operations.rs) 已共用操作层。功能插件可携带 [原生程序](../source/services/src/native.rs)，由 Rune [接收画面](../source/ui/src/frames.rs)。设计目标、职责划分、源码去留与实施顺序见[基座与插件架构设计及重构计划](PLATFORM_AND_PLUGINS.md)。已接入多插件目录、具名调用、内容寻址资源和 ZIP 分发、持久连接、独立视图热更新及实例诊断，项目格式见[功能插件 SDK](../plugins/README.md)。

## 决策与用户体验

**Rime 是唯一的转换引擎。** 用户安装一份 InkFlow，就能离线输入中文。用户选择的是全拼、双拼等方案。转换规则交给 Rime 生态，InkFlow 专注于输入体验、Rune 视觉系统和通过 AI 定制整套输入法。

转换行为由 Rime 方案表达，候选窗和独立窗口由 Rune 项目表达，跨应用规则由 InkFlow 管理。开启 AI 管理后，MCP 和 CLI 都能发布 Rime 方案、Lua 脚本和功能插件，主题设计和应用偏好分别授权。AI 通过同一套方案接口提交完整源码，编译和部署不依赖试打或预览凭证。

**插件启用后可直接运行。** MCP 和 CLI 共用项目发布与启停操作。一次性程序和常驻会话均以当前系统账户运行，更新后无需另行批准。宿主校验平台、程序入口、文件路径和内容完整性。详见[使用指南](../docs/GUIDE.md#功能插件和分享)。

## 当前交付状态

| 范围 | 当前进度 | 判断依据 |
| --- | --- | --- |
| 通用插件 | 听写、音效和独立窗口已使用同一项目目录，可分别修改、启停和限定应用 | [内置项目](../source/plugins/project.rs)与[发布流程](../source/desktop/src/plugins.rs) |
| 第三方 SDK | 支持独立程序、常驻会话和 Rune 外部画面。适配程序由项目提供 | [插件 SDK](../plugins/README.md#原生程序)与[画面接收端](../source/ui/src/frames.rs) |
| Linux Fcitx5 | 0.18.0 本地构建已替换桌面程序、CLI 和 MCP。Codex 重连后读取到新版 SDK | [本次部署记录](../docs/VERIFICATION.md#linux-0180-桌面更新) |
| Windows TSF | 同源 x64 和 x86 TIP 共用 x64 服务。已接入异步任务、应用选词、语言栏、窗口规则和分层诊断。双架构安装、沉浸式激活与 Windows 11 实机体验待验收 | [Windows 平台说明](../source/windows/README.md#预编辑位置与应用自绘候选) · [Windows 重构计划](WINDOWS_REFACTOR.md) |
| IBus | 预览版采用系统候选窗。本次桌面使用 Fcitx5 | [平台差异](../docs/GUIDE.md#ibus-预览) |

## 跨平台输入运行时

[五项重构](INPUT_RUNTIME.md)已落实到源码。共用 [C++ 前端策略](../source/core/actions.h) 负责动作、语言规则、绑定作用域、直通和重选条件，[任务客户端](../source/plugins/client.h) 管理手势、草稿编辑和终态。平台持有系统编辑目标，Rust Session 持有 Rime 组合和候选。按键试探不推进组合。

[事件线程](../source/core/src/events.rs)单独保存活动来源，反馈只携带来源和类别。Linux 由输入会话报告，Windows 托盘用独立反馈连接明确报告焦点与直通按键，Host 不为反馈创建 Rime 会话。插件作用域只跟随有效焦点，编辑任务不能跨输入框提交。

[Frontend](../source/desktop/src/frontend.rs) 为设置中心、MCP、CLI 提供同一份安装能力。插件在动作触发时读取 [target](../plugins/README.md#判断当前输入框的能力)。Windows 接入为源码状态，未在 Windows 11 验收。本节描述仓库版本，不改变前文已有桌面部署记录。

## 已实施的运行架构

~~~text
Linux   Fcitx5 / IBus → input.h / bridge.rs ┐
Windows TSF → 命名管道 → InkFlow-Host       ├→ core::Session ⇄ rime::Context ⇄ inkflow-rime ⇄ librime
                                          │        ↓
设置中心 / AI 工具 → Store → 运行配置 ──────┘    Page / KeyResult → 平台上屏与候选窗
                                                    ├─ Rune 主题 / 系统候选
                                                    └─ 选词意图 → 原输入上下文
~~~

| 组件 | 当前职责 | 边界 |
| --- | --- | --- |
| [Rime 进程](../source/rime/main.cpp) | 初始化 librime、选择方案、处理按键、移动光标、选择和删除候选、取出预编辑与提交结果 | 每个进程只使用一套数据目录。没有水杉依赖、运行时引擎选择器或第二套解码器 |
| [方案构建](../source/rime/prepare.py) | 编译字典和拼写索引，提供中英混输开关，生成禁用用户词典的只读配置 | 原生数据按目标平台生成。随包固定版本，无需系统 Rime |
| [Rust 客户端](../source/core/src/rime.rs)与[运行配置](../source/core/src/config.rs) | 管理进程与会话、配置快照、词库索引和预热 | 匿名管道只连接父子进程。网络、AI、主题都不进入转换路径 |
| [输入会话](../source/core/src/session.rs) | 将 Rime 当前页封装为焦点绑定的快照，处理平台意图、事件通知、过期动作和上屏返回值 | 选择时把页内位置加上引擎页偏移，交回当前 Rime 会话 |
| [异步服务](../source/services/src/lib.rs) | 同一份服务定义、Tokio 调度、HTTP 和 PsychoScript 执行 | Rime 的结果回到原组合，Rune 的结果回到发起调用的 Promise |
| [独立窗口](../source/ui/src/application.rs) | Rune App 与 SharedWindowSpec 共用[原生窗口声明和脚本操作](../sdk/README.md#原生窗口配置)。GNOME 扩展按请求处理 Wayland 窗口位置和层级 | 独立进程不持有编辑器提交令牌 |
| [设置中心、MCP 与 CLI](../source/desktop/src/lib.rs) | 共用字段注册、授权、变更预览、冲突检查与发布 | 内置方案使用枚举，个人方案使用受校验的版本目录。个人学习库、真实按键和组合正文不进入 MCP |
| [Linux](../source/linux/README.md) 与 [Windows](../source/windows/README.md) | 识别焦点和隐私、系统标点配对、按键分发、管理编辑会话和提交文字 | 平台负责确认目标输入框有效。渲染器没有上屏权限 |
| [Rune](../source/ui/src/) 与 [SDK](../sdk/README.md) | 布局、绘制、动画、文字测量、命中区域 | 主题可以决定显示方式。选择的含义由核心保存 |
| [功能插件](../source/plugins/src/main.rs) | 每输入宿主的订阅进程和每次动作的编辑进程 | 脚本、项目状态、Rune 独立窗口、服务调用。平台保留提交权 |
| [语音](../source/voice/README.md) | 设备进程采集，独立原生程序解码 | 由插件选择电平、本地解码、整段或分块采样、音频编码、服务请求和确认方式 |

### 基座可靠性

[五项重构](FOUNDATION_REFACTOR.md) 已接入源码。本节描述仓库代码，不代表已经部署到桌面或完成实机验收。

- [Rime 客户端](../source/core/src/rime.rs) 每进程一条管道线程，启动握手、请求和关闭分别限时。内置和个人方案共用故障处理。断管、超时或损坏回复使共享连接的上下文失效。新请求按需重建，不重放结果未知的动作。Windows Host 将排队时间计入引擎调用预算。
- [观察进程](../source/plugins/src/observe.rs) 按实例停止路由，只回收已退出的线程。状态读取、保存与异常退出复用实例锁和诊断。脚本失败后暂停，修改项目或重新启用可再启动。
- [随包项目](../plugins/stock.json) 按各自 bundle.json 在[构建时](../source/services/build.rs)装配。设置中心、CLI 和 MCP 共享[按字段撤销](../source/desktop/src/plugins.rs)与[发布恢复](../source/desktop/src/publication.rs)。项目批次以最终组合校验依赖，撤销前仅比较受影响字段。

### 插件如何执行

1. **写入项目。** [共享操作层](../source/desktop/src/operations.rs)处理 MCP 和 CLI 的请求。Store 比较插件目录的 `revision`，将源码、视图素材、目录索引写入 `objects`。通过 `runtime.conf` 同时切换索引、应用规则和快捷键。版本用于防止覆盖和识别过期实例，插件更新无需再次授权。
2. **选择运行方式。** [订阅进程](../source/plugins/src/observe.rs)接收输入事件，适合音效和常驻窗口。[编辑任务](../source/plugins/src/edit.rs)按动作启动，适合听写和需要确认的草稿。订阅事件不授予上屏权。
3. **跨插件协作。** [channels](../source/plugins/src/channels.rs) 在已有的 PsychoScript 实例之间投递一次性通知、重放最新状态和关联动作结果。普通快捷动作经[本地连接](../source/plugins/src/local.rs)接入，程序调用复用动作执行流程，结果交给发起者。只需执行独立异步任务时仍可声明 imports 与 exports。
4. **按需调用外部能力。** PsychoScript 可以调用 HTTP、WebSocket，或用 `job.native` 启动项目声明的程序。单次调用使用 `exec`，持续交互使用 `session`。Rune 的 `imeSurface` 可以显示程序提供的画面。宿主不负责下载或编译第三方 SDK。
5. **更新与停止。** [目录比较](../source/plugins/src/catalog.rs)将视图与业务逻辑分开。只修改 `views` 时保留业务实例，更新业务逻辑或停用会使相关任务失效。跨项目调用由提供方的启用范围与逻辑版本约束。

### 方案与数据

使用 [librime](https://github.com/rime/librime) 和 [雾凇拼音](https://github.com/iDvel/rime-ice)。[pins.json](../source/pins.json) 记录资源地址与 SHA-256。Linux 使用 Ubuntu 26.04 amd64 的 librime 1.16.1、Lua 模块及依赖。Windows 使用官方 1.19.0 x64 DLL。两个版本应分别验收。

内置方案标识和键位样例以[方案目录](../source/rime/schemes.json)为准。

首道用字表音节和键位生成拼写运算及预编辑格式。其余五套沿用上游方案。关闭混输时，去掉英文和中英词表翻译器，复用主词典与拼写索引。雾凇内置的自定义短语翻译器与繁体过滤器不参加处理，避免重复插入和重复转换。

[Rime Lua 翻译器](../source/rime/inkflow.lua)在六套方案中提供混输候选。构建时从雾凇英文扩展词表筛选术语，叠加[常用写法](../source/rime/terms.txt)。输入时按前缀查找第一个术语，优先选择较长的匹配。中文部分交给当前方案的 `script_translator`，中间插入英文时用音节分隔符保留两侧的组句上下文。关闭混输的 `_zh` 方案跳过术语识别。

全拼在上游简拼规则之后补充错序拼写。重复尾键纠错只尝试去掉末尾一个重复字母，要求改后命中多字词，保留原有候选。双拼默认使用各自键表，可在个人方案中自定义拼写规则。新增候选通过 Rime 本身的选词接口提交。

- 安装包的 `resources/rime/bin` 保存进程和动态库，`data/build` 保存预编译数据，其中 `*_ro.schema.yaml` 禁用用户词典。机器上已有的 Rime 配置不参与部署。
- 内置方案和个人方案的学习目录分开。个人方案将编译版本与学习标识分离，按词典、拼写和方案身份隔离学习记录。关闭学习用临时目录，无痕只打开内置方案并排除显式词库和快捷短语。旧会话占用同一学习目录时，新会话按新版只读方案输入，后续组合再取得写入权。
- [方案生成器](../source/rime/schema.rs)配置 Rime 的 OpenCC 过滤器。用户声明 `inkflow/output_script: rime` 时自行配置整个过滤链。随包数据来自已固定版本的 OpenCC 软件包。
- 设置、授权、撤销和用户词条只在数据缺失时使用默认值。源数据损坏时中止相关操作，设置中心允许打开配置目录和重新加载。配置与主题目录通过同一份发布日志恢复。主题导入、磁盘加载和热更新共用[主题包规则](../source/ui/src/assets.rs)。
- [语言记忆](../source/core/actions.h)和[插件按键和草稿状态](../source/plugins/client.h)由前端共用，系统焦点、计时和写入方式随平台而定。应用规则发布前由桌面端解析界面语言。

### 一次输入怎样完成

1. Fcitx5、IBus 或 TSF 识别焦点和系统快捷键。开始组词时读取当前应用的方案、界面、词库范围和偏好。Windows 由 [TSF](../source/windows/tsf/tip.cpp) 按 [UIElement](../source/windows/tsf/candidates.h) 协商候选显示权。应用接管时沿用行内组合，InkFlow 自绘时按应用或全局预编辑位置设置显示。
2. [Rime 客户端](../source/core/src/rime.rs)为进程准备独立的 staging 目录，写入页长和词条快照。词典索引来自已部署版本。会话打开时传入范围位图和开关。已开始的组词持有原进程。
3. librime 执行拼写、分段、译码、过滤和选词。[词条译码器](../source/rime/inkflow_entries.lua)按完整编码与双拼读音匹配，展开日期和换行。快捷短语及个人词条和普通词走同一菜单、同一选词路径。
4. C++ 只传输 Rime 当前页、页长、页码、末页标志、高亮位置、选择键和标签、预编辑、注释、方案动作和提交结果。Rust 不拼装另一份菜单。平台继续校验焦点、页令牌和输入范围。
5. Rune 的 `input` 信号通知页面变化，`frame` 用于绘制，`close` 通知结束。界面可在输入变化时并行发起请求。选词、提交、翻页与方案动作由候选窗当前指针事件发送给原输入上下文。
6. 需要改变输入结果的异步操作由 Lua 发起。PsychoScript 可以编排 HTTP、流和多个请求，Rust 在后台提供传输和取消。平台在输入线程上把完成值交给原 Rime 会话。界面请求各自拥有 Promise，切换页面撤销未完成的界面请求。

## 本次源码去留

| 决定 | 文件或入口 | 现在由谁负责 |
| --- | --- | --- |
| 删除 | `core/src/script.rs`、`zhhz`、Rust 日期模板函数 | Rime OpenCC 与 Lua 的 `os.date` |
| 删除 | `session.rs` 的 `Target::Literal`、候选拼接、去重和本地翻页，旧的 READ 操作 | Rime 菜单、highlight_candidate、change_page、select_candidate |
| 删除 | 固定 `index.tsx` 入口、分开的 `tsx` 与 `modules` 字段、强制导出 update | `manifest.entry`、`files`、Rune Sources、Host 信号和 Script.surface |
| 删除 | 界面到输入进程的 request 命令、ticket 和 reply 字段、单个等待槽 | Rune 的 async_function 与共享服务执行器 |
| 删除 | 两组分离的 MCP 方案和主题工具 | [共享操作层](../source/desktop/src/operations.rs)调用 Store，MCP 与 CLI 各自解析请求 |
| 重写 | [引擎协议](../source/bindings/spec/protocol.json)、[工作进程](../source/rime/main.cpp)、[会话](../source/core/src/session.rs) | 传输原生菜单，保留会话和平台映射 |
| 重写 | [项目文件](../source/ui/src/assets.rs)、[包读写](../source/desktop/src/themes.rs)、[加载](../source/ui/src/theme.rs)、[事件桥](../source/ui/src/interaction.rs) | JS、JSX、TS、TSX 共用项目格式。SDK 中的美术函数按需导入 |
| 直接复用 | [方案发布](../source/desktop/src/programs.rs)、[事务](../source/desktop/src/publication.rs)、[译码查询](../source/rime/inkflow_decode.lua) | 复用版本、锁、撤销和 Rime 自身的拼音解析 |
| 直接复用 | Rune AppSpec、SharedWindowSpec、WindowHandle、Script、PsychoScript | 组件、事件循环、原生窗口、布局、渲染、异步脚本 |
| 保留 | Linux 平台插件、GNOME 扩展、Windows TSF 与命名管道 | 系统焦点、按键转发、候选窗定位、编辑会话及最终上屏 |

## 开发与交付

AI 和设置中心都使用 Store。以下操作也可以[通过 CLI 调用](../docs/GUIDE.md#通过命令行管理-inkflow)。MCP 通过 `project_list` 发现方案、界面和功能插件，`project_sdk` 和 `project_read` 通过 `kind` 区分 `rime`、`ui` 和 `plugin`。用 `project_apply` 分别或联合发布，`project_select` 选择，`project_bind` 绑定应用，`project_launch` 启动原生界面，`project_remove` 按 kind 移出个人输入方案或功能插件。插件只提供当前源码，撤销使用共享历史中的 `undo_last`。项目工具统一操作入口，Rime 和 UI 可一起发布，功能插件独立发布并可附带快捷键。停用插件不改变已选方案或候选主题。

界面协议只接受 API 4。新建独立界面可先保存，再通过返回的 ID 启动。默认界面仍需能导出候选窗 render。独立进程拥有自己的 VM，主窗与附窗共享状态，候选窗与独立进程各自持有状态。独立进程读取启动时的全局方案服务，不向任意编辑器上屏。IBus 仍使用系统候选窗。

脚本可以直接使用 Rune 已绑定给 PsychoScript 的组件与事件。候选窗和独立窗口通过 `imeShader` 复用 Rune 的 ElementShader，AI 可将 WGSL 片元着色器随界面源码一起发布。脚本仍不能直接调用所有 Rune Rust API。候选窗的跨进程像素缓冲、页容量和资源上限见 `project_sdk(kind="ui")`。输入阶段的系统组合键由平台和 Rime 管理。独立窗口只接收自身焦点内的按键。

### 内存与唤醒

插件运行目录引用内容寻址的源码和视图素材。分发事件、读取设置和检查依赖只用目录元数据。每个插件 ID 只保留一份可重建的元数据缓存。启动实例时读取目标源码，首次打开视图时读取该视图需要的素材。只改窗口脚本时保留 Rune 的贴图和着色器。MCP 与 CLI 共用 `project_sdk` 的 `part` 和插件 `project_read` 的 `include_assets`，见[插件源码](../plugins/README.md#项目源码)。

独立窗口由 Rune 事件循环处理输入、动画和计时。窗口消息、异步结果和原生画面更新通过 Rune Waker 通知。原生帧接收线程继续遵循原有传输协议。持续绘制时使用 Rune 的轻量回收钩子和 PsychoScript 的增量 GC，空闲才收缩脚本缓存。插件事件实例在没有待处理任务和长连接且空闲 30 秒后收缩一次。

候选窗短暂隐藏时只清理页面和交互状态。Linux 复用 Fcitx5 的空闲通知，Windows 在当前 TSF 渲染管道关闭后等待 30 秒。新绘制请求取消空闲等待，选词停顿不会触发回收。

两端共用 [离屏渲染器](../source/ui/src/surface.rs)。空闲时释放 CPU 画布、临时缓存和 GPU 回读缓冲，保留已编译的主题、设备、渲染管线和当前尺寸的离屏纹理。图层预算在回收期间临时降到最多两个视口。Rune Host 的 `Retire` 负责同步图集、回收资源和安排非阻塞重试，平台事件循环只负责在截止时间唤醒。Linux 上复用 Rune 对 glibc 的后台堆回收及冷却机制。

候选窗保持隐藏时，按 Rune 的 30 秒回收间隔复查系统内存压力。出现压力时释放离屏纹理，按 Rune 图片预算策略降级或丢弃图片缓存，临时将保留图层预算降到零。随后恢复原预算，停止压力检查，首次绘制时按实际尺寸重新分配纹理。压力检测和堆回收都不进入逐键路径。

诊断样本中 `pressureTrim` 表示本次是否执行压力回收，Linux GPU 样本中的 `vulkanDirect` 表示 Rune 是否直接加载驱动。`scriptLiveBytesBeforeTrim` 和 `rendererBytesBeforeTrim` 用于和同次回收后的字段比较。渲染器统计的是自身纹理和缓冲区的逻辑大小，进程内存另看系统 PSS。

本次没有旧格式读取、自动迁移和旧工具别名。旧个人方案目录、界面包和安装目录原样保留。新二进制、配套 Rime 数据和界面源码必须一起发布。旧个人作品要按当前格式重新发布。
