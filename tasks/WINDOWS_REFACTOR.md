# InkFlow Windows 端架构优化与重构计划

2026-12-30 · **P0、P1 源码已接入，Windows 11 实机待验证** · [产品目标](../docs/GOALS.md) · [当前架构](plan.md) · [跨平台运行时](INPUT_RUNTIME.md) · [Windows 指南](../source/windows/README.md)

用户在 Word 里按住 Ctrl 听写，切到微信再回来，旧结果不能落到新的输入框。用户在表格里换单元格时，候选窗要跟着正确的编辑位置。游戏愿意自己画候选时，选词和取消仍要生效。即使 Rune 进程退出，键盘也应能完成当前输入。

**本轮保留现有输入核心和进程边界，重写 Windows 适配中决定“写到哪里、何时写、谁能操作候选”的部分。** 先让 Windows 11 x64 的日常输入可靠，再扩展到 32 位应用和特殊宿主。交付范围以第 5 节为准，清风的功能清单不作为 InkFlow 的需求清单。

[清风代码复用清单](#reuse) · [文件级去留](#files) · [日常输入 P0](#p0) · [应用覆盖与发布 P1](#p1) · [收尾依据](#acceptance)

## 本轮实施记录

2026-12-30 工作区。下表描述本次改动。后文的风险分析、行号和删除清单基于改造前的工作区，保留用于对照。验证范围见[验证记录](../docs/VERIFICATION.md#Windows-管道-v11-局部检查)。

| 编号 | 已接入 | 待验证或保留的边界 |
| --- | --- | --- |
| P0-1 | [TIP](../source/windows/tsf/tip.cpp) 区分焦点目标和任务代次。长按允许延迟读锁，行内预览只排一份更新，终态撤销待写预览。正文写入后单独处理选区和组合收尾 | Word 锁拒绝、快速松键、选区替换和切换文档需实测 |
| P0-2 | [光标定位](../source/windows/tsf/caret.h) 供候选和任务共用。删除鼠标兜底。退化位置使用[清风原文件](../source/windows/third_party/windinput/README.md)，有效布局到达后恢复展示 | Java、表格和滚动场景需实际宿主 |
| P0-3 | [候选对象](../source/windows/tsf/candidates.h) 接入应用高亮、确认、取消、按键和原始编码提交，共享会话按当前页映射到已有 Rime 动作。强制接管时不绘制本地窗 | 需支持 TSF 接管的应用验证通知顺序 |
| P0-4 | [语言栏和系统状态](../source/windows/tsf/language.h) 使用共同模式入口及托盘图标绘制。[显示属性](../source/windows/tsf/display.h) 只标记自己的行内组合 | 系统语言栏、应用偏好与快捷键联动需实测 |
| P0-5 | [配置快照](../source/windows/tsf/preferences.cpp) 复用文件戳和修订。撤掉同步字数请求，按焦点通过托盘反馈。编辑管道 v11，画面管道保持 v6 | 保留原超时预算，尚无端到端延迟测量 |
| P0-6 | [Host](../source/windows/host/main.rs) 有限重试。只有 GPU 专项错误选择 CPU。[诊断](../source/windows/desktop/health.rs) 共用会话内托盘采样、管道状态和已有插件订阅信息 | 后端指最近成功绘制。编辑目标失焦后显示未知。未做崩溃注入 |
| P1-1 | [原生构建](../source/windows/CMakeLists.txt) 生成同源两份 TIP，复用服务路径校验。WOW64 与 x64 视图分别注册，x64 管理公共配置。两种安装入口都处理逆序撤销 | 已检查 32 位语法。尚未生成双架构安装包或注册组件 |
| P1-2 | [应用规则](../source/windows/README.md#窗口规则) 支持中文标识，按进程、类、类加完整标题逐级覆盖。复用应用规则映射、事务、撤销和设置页。同一精确条件只有一个键 | 未发现需另设提交方式的可复现场景，沿用 TSF 范围写入与核心配对 |
| P1-3 | 沉浸式激活按仅应用接管处理，安全模式继续禁用。[窗口](../source/windows/panel/panel.cpp) 按目标屏幕和 DPI 更新像素与命中区域 | 按原计划，待 Windows 11 验证普通沉浸式宿主后再登记对应支持类别。未放宽管道权限 |
| P1-4 | [打包](../source/windows/package.py)、[校验](../source/windows/release/verify.py)、签名遍历与 [Accept](../source/windows/release/Accept.ps1) 覆盖两份 DLL。CI 发布检出包含产物清单 | 未执行原生 MSVC 构建、签名、安装、发布和 Windows 11 验收 |

## 1. 对照依据和适用范围

- InkFlow 基线为 `18db227` 加 2026-12-30 工作区未提交的 Windows、核心、插件、绑定与桌面代码。以下符号对应这份工作区。Windows 预览包、Linux 已安装版本和工作区可能不同。
- 清风基线为 [WindInput 992ddbd](https://github.com/huanfeng/WindInput/tree/992ddbdbb69647ddacb5014242a7ac119c103043)，另核对了 [v0.126.0 的提交 e3d8938](https://github.com/huanfeng/WindInput/tree/e3d8938eb155aa130f8cec8a2c93e419410843cd)。代码复用固定到提交，不能随 `main` 自动更新。
- “已有”表示找到了源码和调用方。“风险”表示代码路径可能触发问题。清风记录的 Word、Excel、微信、Java 和游戏行为用来选择验证场景，不能当作 InkFlow 的故障记录。下文的完成条件均未在本次文档工作中执行。

## 2. 目标架构与保留边界

~~~text
Windows 应用进程
  InkFlow-TIP.dll
    按键试探、焦点、编辑锁、系统中英文状态、应用自绘接口
    候选坐标、Win32 窗口、命中转发、原生候选窗
       ├─ 输入管道 ── InkFlow-Host ── Session ── Rime 工作进程
       ├─ 绘制管道 ── InkFlow-Panel ── Rune 布局、交互、动画、像素
       ├─ 快捷动作 ── EditTask ── PsychoScript 插件与现有服务
       └─ 异步通知 ── 托盘 ── 现有反馈连接 ── 核心事件线程

设置中心 / CLI / MCP ── Operations 与 Store ── 运行配置、项目、诊断
~~~

**先分清三个不同的“候选窗”。** 应用接管时，应用通过 TSF 读取并操作候选。InkFlow 自绘时，[TIP 内的窗口](../source/windows/panel/panel.cpp)负责位置和显示，[独立 Panel](../source/windows/panel/main.rs)负责 Rune 绘制。选择原生样式或 Rune 出错时，由 [NativePanel](../source/windows/panel/native.cpp) 显示简化窗口。后两者都由 InkFlow 承载，不能把“选择原生样式”解释为“游戏接管”。

| 责任 | 唯一依据 | 本轮保留的实现 |
| --- | --- | --- |
| 文字可以写到哪里 | 获得编辑权限后仍有效的 TSF 上下文与范围 | [Tip、Edit、discard](../source/windows/tsf/tip.cpp)，[COM 对象管理](../source/windows/tsf/com.h) |
| 候选顺序、分页、高亮、选词与学习 | 当前 Rime 会话及页令牌 | [Session](../source/core/src/session.rs)、[Rime 客户端](../source/core/src/rime.rs)、[librime 调用](../source/rime/main.cpp) |
| 通用按键、语言偏好、插件任务 | 共享策略和实际焦点来源 | [actions.h](../source/core/actions.h)、[EditTask](../source/plugins/client.h)、[事件线程](../source/core/src/events.rs) |
| 主题、交互、着色器、GPU 资源回收 | Rune 项目和已有绘制生命周期 | [主题](../source/ui/src/theme.rs)、[绘制](../source/ui/src/surface.rs)、[Panel 循环](../source/windows/panel/server.rs) |
| 应用设置和 AI 修改 | 同一份字段定义、校验、事务与撤销 | [Registry](../source/desktop/src/registry.json)、[Store](../source/desktop/src/lib.rs)、[Operations](../source/desktop/src/operations.rs)、[Frontend](../source/desktop/src/frontend.rs) |
| 进程与连接 | Windows 登录会话、用户权限、安装身份 | [托盘](../source/windows/tray/main.cpp)、[监听器](../source/windows/ipc/listener.rs)、[客户端](../source/windows/ipc/client.cpp) |

保留 TIP 的按键试探和正式处理分离。试探可记录手势、目标和动作，不能推进 Rime、写文档或实际选词。保留只读、密码、无痕、禁用输入和安全模式限制。插件与渲染器只提交意图，不持有 TSF 编辑权限。正常打字不等待 AI、插件回调或绘制完成。

<a id="reuse"></a>

## 3. 清风代码如何复用

### 3.1 可以直接引入的两个小文件

清风[许可说明](https://github.com/huanfeng/WindInput/tree/992ddbdbb69647ddacb5014242a7ac119c103043#许可证)标明主项目自 v0.127.0 起采用 GPL-3.0-or-later。InkFlow [尚未指定自有代码许可证](../README.md)。本计划只从下表所列的 [MIT 历史提交](https://github.com/huanfeng/WindInput/blob/e3d8938eb155aa130f8cec8a2c93e419410843cd/LICENSE)取文件。**当前只做选型，仓库尚未引入清风源码。**

| 固定源文件 | 实际要用的判断 | 已核对的 Git blob |
| --- | --- | --- |
| [ImmCandidateFormPolicy.h](https://github.com/huanfeng/WindInput/blob/e3d8938eb155aa130f8cec8a2c93e419410843cd/wind_tsf/include/ImmCandidateFormPolicy.h) | `IsCandidateFormPositioned`、`AcceptCandidateFormPoint` 判断应用是否明确给了位置、落点是否在有效显示区 | `89e2567e09f90ba811d506b1f8360de0319b0f83`。与本次对照的清风主分支文件完全相同 |
| [CaretDefaultPosPolicy.h](https://github.com/huanfeng/WindInput/blob/e3d8938eb155aa130f8cec8a2c93e419410843cd/wind_tsf/include/CaretDefaultPosPolicy.h) | `IsHostDefaultPosition` 识别三个相同的退化矩形，`AllowCompositionRectFallback` 判断组合矩形能否作为位置来源 | `d18b1a8a7f8e58b295ea85907317d71ab44509a9`。后续版本有改动，只使用该提交中需要的函数 |

落地时随 P0-2 一起完成以下操作。

1. 取固定提交的原文件，按表核对 Git blob，放入 `source/windows/third_party/windinput/`。保留原命名空间和文件头。无须编译清风、引入 Rust 工作区或增加运行时下载。
2. 同目录保存上游 `LICENSE` 和来源说明，记录仓库、提交、文件路径、blob、用途和本地修改。保留 `Copyright (c) 2026 WindInput Contributors` 和完整 MIT 文本。经 [package.py](../source/windows/package.py) 放进暂存目录 `licenses/windinput/`，保证 ZIP 和安装包都带上声明。
3. InkFlow 只补采集坐标、转换坐标系和决定何时调用这些函数的部分。用 Windows SDK 常量核对头文件里的 IMM 标志。不要另写一份等价矩形比较器。只有在访问 IMM32 的 TIP 目标上链接 `imm32`。
4. 升级上游代码要重新核对来源和许可。当前分支的修复不能直接补进 MIT 历史文件。若实机发现判断过宽，应先收紧 InkFlow 的调用条件，记录触发场景。

### 3.2 只借鉴或放弃的部分

| 清风来源 | 决策与替代 |
| --- | --- |
| [UiElementPolicy.h](https://github.com/huanfeng/WindInput/blob/e3d8938eb155aa130f8cec8a2c93e419410843cd/wind_tsf/include/UiElementPolicy.h) | 借鉴“显式接管”和“读过候选”的区别。InkFlow 在按键回复中已有可见页快照，读取接口不发起同步查询。读取候选本身不能自动触发接管 |
| [EditableContextPolicy.h](https://github.com/huanfeng/WindInput/blob/e3d8938eb155aa130f8cec8a2c93e419410843cd/wind_tsf/include/EditableContextPolicy.h) | 现有 `restricted`、`blockedControl` 和 `sensitive` 已覆盖相应检查。保留现有路径，缺哪种宿主证据再补哪一种 |
| [wind-supervise](https://github.com/huanfeng/WindInput/tree/992ddbdbb69647ddacb5014242a7ac119c103043/wind_input/crates/wind-supervise) | 该 crate 的 `Cargo.toml` 标注 MPL-2.0。可评估其中独立的 `backoff.rs`，本轮先修现有两处退出策略。不要为一个计数器再引入进程管理库。若后续确需采用，单独核对文件许可、源码提供方式和工作区依赖 |
| [TextService.cpp](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/wind_tsf/src/TextService.cpp)、[KeyEventSink.cpp](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/wind_tsf/src/KeyEventSink.cpp) | 参考宿主行为和 TSF 调用顺序。沿用 InkFlow 编辑会话、候选令牌和快捷键分派，避免复制它的整个服务、消息号和键盘状态机 |
| [compat.toml](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/data/compat.toml)、[占位字符处理](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/wind_tsf/include/CompositionPlaceholder.h) | 只取复现场景。InkFlow 浮层使用组合范围作锚点，默认不写占位空格、零宽字符。禁止把上游应用名单和绕行手段整体移植 |
| 清风的引擎、主题、扩展宿主、共享内存协议、安装器与远程编译系统 | 不引入。现有 Rime、Rune、PsychoScript、命名管道、NSIS 和 Windows CI 分别承担这些职责 |

<a id="files"></a>

## 4. 文件级去留清单

下表的删除项与替代实现同时交付，更新所有调用方后移除旧入口。按职责拆出平台逻辑，保留 TIP、窗口和输入服务的主体。现有的原生候选窗、GPU 故障恢复、超时保护是运行时能力，继续保留。

| 文件与入口 | 删除或收拢 | 重写与复用 | 交付 |
| --- | --- | --- | --- |
| [tsf/tip.cpp](../source/windows/tsf/tip.cpp) 的 `focus`、`OnSetFocus`、`OnPushContext`、`OnPopContext` | 无条件把内部文档切换当作完整失焦再激活 | 区分应用、文档和编辑目标，复用 `revision`、`source` 与 COM 引用 | P0-1 |
| 同文件 `pollTask`、`process`、`replace`、`cancel` | 定时器要求同步锁、所有失败一律当作未写入的处理 | 复用 `Edit` 和 `edit`，按任务阶段决定是否可延迟，明确部分写入结果 | P0-1 |
| 同文件 `locate`、`OnLayoutChange`、`startEditTask` | 将所有退化坐标归为一种结果，分散的坐标判断 | 只在 Windows 内提取一个定位函数，候选与任务共用证据，分别决定能否展示 | P0-2 |
| [panel/panel.cpp](../source/windows/panel/panel.cpp)、[native.cpp](../source/windows/panel/native.cpp) | 禁止在两个窗口实现里各猜一次光标位置 | 接收可信锚点，保留 DPI、屏幕边界、移动复用、命中和原生显示 | P0-2、P1-3 |
| [tsf/candidates.h](../source/windows/tsf/candidates.h)、`publishCandidates`、`pick` | 拆开本地点击与应用自绘操作的来源判断，保留对本地旧点击的拒绝 | 扩展同一候选对象和动作分派，复用 Rime 选词及高亮 | P0-3 |
| [tsf/dll.cpp](../source/windows/tsf/dll.cpp)、[tsf/com.h](../source/windows/tsf/com.h)、[tray/main.cpp](../source/windows/tray/main.cpp) | 收拢模式写入点、重复状态通知和相互回写 | 由当前 TSF 焦点实例同步系统状态，托盘继续显示、管理服务 | P0-4 |
| [tsf/preferences.cpp](../source/windows/tsf/preferences.cpp) 与 [preferences.h](../source/windows/tsf/preferences.h) | 每次到检查间隔就完整读配置、重复解析同一版本 | 复用文件戳、`RuntimeBindings`、`chooseLanguage` 和应用作用域 | P0-5、P1-2 |
| [ipc/status.h](../source/windows/ipc/status.h)、[ipc/client.cpp](../source/windows/ipc/client.cpp)、[host/server.rs](../source/windows/host/server.rs) | 上屏后在编辑线程同步等待字数通知回复，依赖指针宽度的来源打包 | 沿用异步反馈、当前用户管道、前台来源绑定、单一事件发布点 | P0-5、P1-1 |
| [host/main.rs](../source/windows/host/main.rs)、[desktop/health.rs](../source/windows/desktop/health.rs) | 启动失败永久退出监护，累计一次故障后始终强制 CPU，单凭管道可连接推断正常 | 在现有监护循环重置故障计数，补真实状态来源 | P0-6 |
| [CMakeLists.txt](../source/windows/CMakeLists.txt)、[build.ps1](../source/windows/build.ps1)、[安装目录](../source/windows/installer/) | 将整个程序只能以 x64 编译的约束缩到确需 x64 的目标，解除 TIP 与服务必须同目录的假设 | 同源生成两份 TIP，服务、插件、管理端与资源仍各一份 | P1-1 |

## 5. 具体实施顺序

P0 覆盖此前对照中的七项工作。焦点与上屏共用同一个编辑目标，合为第一项，以免在两个改动中重复改写取消流程。P1 将窗口层级与多屏放在一起，将应用规则与特殊上屏放在一起。编号用于追踪交付，不能靠增加更多子项目推迟完成。

<a id="p0"></a>

### P0-1　保证文字只写一次，且只写入原输入框

**当前风险。** [普通按键](../source/windows/tsf/tip.cpp#L1015)在同步编辑锁内推进引擎，鼠标选词和插件最终提交已经允许延迟执行。长按触发和插件要求写入行内预编辑时，[定时器](../source/windows/tsf/tip.cpp#L384)仍要求同步锁。Word 等应用可能拒绝这类请求。参阅[微软编辑会话约定](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-requesteditsession)和[清风的上屏记录](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/docs/architecture/tsf-commit-edit-session-notes.md)。

| 触发来源 | 编辑约束 | 失败处理 |
| --- | --- | --- |
| 普通按键 | 保持 `OnTestKeyDown` 试探、`OnKeyDown` 核验、取得同步写锁后执行 | 未执行且已明确拒绝时不推进引擎。不能先放行按键，再排队执行同一次输入 |
| 长按定时器 | 复用 `edit` 申请允许异步的只读会话。回调时重查焦点、手势、按键是否仍按下、项目版本和启动条件 | 已松键、切走或取消则结束，禁止迟到的回调重新开始录音 |
| 浮层、行内预览 | 纯 `overlay` 只绘制。行内预览用允许异步的写会话，同一任务最多一个待执行更新，只保留最新内容 | 终态先作废预览。禁止旧结果覆盖新预览或最终文字 |
| 选词、结束、取消 | 沿用 `pick`、`atTaskCaret`、`discard` 的目标复查。取消只能触碰已分离的旧组合，清除前比对原文 | 已失效则丢弃。不得通过模拟按键把不确定的内容再投给前台窗口 |

重写时遵守以下顺序。

1. 复用现有的 `source`、`revision`、`context`、`composition`、`taskFrame` 和候选令牌。区分线程前后台、文档切换、顶层输入上下文变化。相同目标的重复通知不反复重启任务，真正切换目标立刻使旧操作失效。即使进程名相同，也不能跨输入框沿用组合。参考[清风焦点分层](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/docs/architecture/tsf-docmgr-focus-semantics.md)。
2. `RequestEditSession` 的请求返回值和回调执行结果分开处理。`TF_S_ASYNC` 只表示排队成功。回调按值保存文本和必要的 COM 引用，删除 `&reading` 等对栈变量的捕获。不要把 `editing` 置真后一直等异步锁，也不要把一次调用的 `TfEditCookie` 带到下一次。
3. 在 `replace` 标出文档真正发生修改的位置。区分尚未写入、正文已写但选区或组合收尾失败、成功结束。`SetText` 已成功后，后续失败只能处理原组合的收尾，不能把原键再交给应用、删除新正文或重放提交。结果未知时结束相关会话，下一次输入重新取得状态。
4. 校验选区在原范围内，复用已有光标偏移转换，区分 TSF 的 UTF-16 单元、核心的 UTF-8 字节和反馈的 Unicode 标量数。异步插件没有组合时继续用 `ITfInsertAtSelection`。只在确认成功后发送一次提交反馈。

**完成条件**　选中一段文字后可输入替换，取消不误删用户新输入的内容。长按后快速松开、任务执行中切换文档、连续预览后立即确认，均无晚启动、重复上屏、错投或残留预编辑。仅有浮层预览时不修改编辑器。

### P0-2　候选窗跟随正确位置，避免打字时跳动

在 `source/windows/tsf/` 收拢 `locate`、任务锚点和布局变化使用的位置采集，保留 `Panel::position` 负责屏幕边界和避让。采集函数返回有效位置、等待布局或不可见三种结果，附带坐标来源供诊断。它不直接移动窗口。

1. 正常路径只读当前视图和目标范围。优先使用有效的 `GetTextExt` 屏幕矩形。裁剪、不可见的全零矩形、视图被销毁时隐藏，不借用别处的光标。`TS_E_NOLAYOUT` 等待对应布局通知，不忙轮询。参阅 [GetTextExt](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontextview-gettextext)。
2. 只有在位置退化或证据冲突时，才补查同一视图下的组合起点、组合整体与可见区域。组合矩形只能在可见范围内作为补充。没有组合的插件任务不能假造另外两份证据。
3. 用第 3 节的 MIT 判断识别三个一致的退化矩形。仅在这种有证据的情况下读取 [ImmGetCandidateWindow](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immgetcandidatewindow)。成对取得、释放输入上下文，用对应客户窗口转换屏幕坐标，并核对位置样式及显示区。屏幕落点和文字矩形下沿含义不同，不能再次叠加整行高度。
4. 保留 `GetGUIThreadInfo` 对真实系统光标和窗口归属的核验。普通查询失败且有可信同源光标时才使用。若仍无法确定则等待新布局。绝不拿鼠标位置、桌面角落或上一文档的坐标补位。
5. 在现有 `pendingLayout` 去重基础上区分最新采样、认可的锚点、实际显示位置。只有新证据通过检查才移动。同页同缩放直接移动原窗口。悬停、翻页和动画不改变定位依据。新输入框、真实换行、滚动、显示器或 DPI 变化重新定位，不能用防抖掩盖真实移动。参考[清风的多应用记录](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/docs/architecture/caret-position-host-compat-notes.md)。

**插件浮层的特殊情况。** 目前 [startEditTask](../source/windows/tsf/tip.cpp#L336) 在获取光标失败后会取鼠标位置，`OnLayoutChange` 对活动任务只处理视图销毁。去掉鼠标兜底，允许有效的任务浮层随原视图重新定位。屏幕锚点与文档插入范围分开验证，不能凭屏幕坐标证明能上屏，也不能因一时看不到光标就把已有任务改投其他输入框。需要可见确认界面的任务在没有可靠显示位置时不可静默确认。

**完成条件**　记事本不增加常规查询次数。浏览器滚动、表格换格、聊天框长句换行、Java 编辑器退化坐标分别有明确结果。位置未知时键盘选词继续工作，恢复可见后按当前页重显。主题命中区域不随窗口移动而错位。

### P0-3　让应用完整接管候选操作

当前 [Candidates](../source/windows/tsf/candidates.h) 已向应用提供当前可见页的只读快照。扩展同一个对象，接入 [ITfCandidateListUIElementBehavior](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nn-msctf-itfcandidatelistuielementbehavior)。沿用 Windows SDK，确有工具链缺少声明时只补接口声明和正确 IID。同步核对 `QueryInterface`、对象引用计数、断开与回调重入。

| 应用调用 | 接入现有输入能力 | 必须避免 |
| --- | --- | --- |
| `SetSelection(index)` | 校验可见页、令牌和相对行号，给共享会话补一个按行高亮的入口。会话映射到 Rime 下标，调用已有 `Action::Highlight` | 不用一串方向键模拟，不上屏，不把相对行号当全局下标 |
| `Finalize()` | 确认同一组合内最新有效选择，走 `PICK` 和已有上屏处理。Rime 部分选词后仍有组合时继续展示 | 不能提交界面上的省略文本，不能确认上一页的高亮 |
| `Abort()` | 结束当前候选交互，依原组合取消语义清理页面及预编辑 | 不清除已提交文字，也不干扰随后取得焦点的任务 |

- 将 `pick` 的本地窗口检查改成按来源校验。只有当前显示方能发起该类选词。`BeginUIElement`、`Show` 和 `UpdateUIElement` 可能同步触发读取或焦点变化，先准备快照，返回后复查目标。应用只查询数量或字符串不代表它已经接管。保留当前可见页对应一张 TSF 列表的约定，页间导航交给 Rime。
- `uiOnly` 是硬约束。即使 `BeginUIElement` 返回异常、应用又通知显示，或 Rune 失败，也不能弹出本地候选窗。应用接管时保留行内预编辑，限制仅针对需要独立视图的任务。
- 清除旧的行为回调与快照后再结束 UI 元素。读取接口只取本地快照。紧邻的高亮和确认需要按调用顺序作用于同一候选身份。若高亮刷新改变令牌，只能在确认是本次高亮产生的新快照后继续，不能放宽对外部旧令牌的检查。
- [协议定义](../source/bindings/spec/protocol.json)中的 Rime `HIGHLIGHT` 已经存在，缺的是 TIP 到 [Host](../source/windows/host/server.rs) 的通路。复用当前请求的令牌和行号字段，经 [wire.rs](../source/windows/ipc/wire.rs) 校验后转入 [Session](../source/core/src/session.rs)。新操作沿用现有动作定义和生成器，禁止创建另一套候选缓存和分页器。
- P1-3 对确需搜索框集成的宿主再补 `ITfIntegratableCandidateListUIElement` 的按键路由与选择样式，复用同一对象。该接口不保证解决游戏的身份白名单问题，详见[清风游戏兼容记录](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/docs/design/game-compat-tsf-uielement.md)。

**完成条件**　应用和 InkFlow 不会同时画两份候选。应用连续高亮并确认、取消、翻页后选词与普通键盘路径结果一致。切换窗口后旧回调无效。候选读取不新增引擎往返。

### P0-4　同步系统语言状态，统一预编辑外观的归属

1. 由当前焦点 TIP 订阅 Windows 的 `GUID_COMPARTMENT_KEYBOARD_OPENCLOSE` 与 `GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION`，接入 `ITfCompartmentEventSink`。激活时注册，停用时解除订阅并释放语言栏项目。启用失败仍可正常使用键盘。
2. 首次进入应用按 `chooseLanguage` 和已有记忆选择初值。后续有效的系统切换、Shift、快捷键与语言栏操作进入同一模式变更入口。先按 `pending` 处理未完成组合，状态变化后更新系统、托盘及插件。只改负责的转换位，保留其他位。忽略相同值、自己写回的通知及失焦实例的迟到通知。
3. 用 `ITfLangBarItemButton` 显示及切换当前状态，托盘保留设置、服务恢复和登录启动。不要让每个文档各写一套偏好。清风的[模式同步记录](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/docs/architecture/tsf-openclose-compartment-semantics.md)可供选择宿主场景。
4. 需要显示行内组合时使用 TSF 显示属性，只标记自有的组合范围，完成、取消和异常终止都清理。浮层预览及候选窗内编码不向正文写装饰、空格或下划线。预编辑位置仍由已有 `preedit` 设置和应用接管关系决定。

**完成条件**　系统切换、快捷键、托盘及语言栏结果一致，单次切换不产生循环通知。按住修饰键执行应用快捷键不误切换。临时焦点往返不反复重置用户所选语言，已上屏文字不残留组合样式。

### P0-5　把无关等待移出打字路径

- **配置读取**　当前 `Preferences::refresh` 在满足约 350 ms 检查间隔后读取并解析 `runtime.conf`。复用 `uiLanguage` 已使用的文件戳检查，合并重复读取，文件有变化才读取整个快照。用发布修订确认新版本，读取中断不发布半份规则。`modes.conf` 仍独立检查。组合期间固定本轮键位与规则，新版本在下一次安全切换点生效。
- **上屏反馈**　当前 `delivered` 在成功写入后调用 `Client::key(INK_PIPE_COMMITTED)` 等待 Host 回复。改走 [托盘的异步通知](../source/windows/ipc/status.h)和已有反馈连接。只传来源与已提交标量数，在发送端仍检查无痕状态。同步更新托盘、`wire::request`、Host 消息分类及 `Event::Committed` 发布，删除 Windows 编辑连接里仅为这条通知设置的请求分支。不得为反馈创建 Rime 会话或在两个通道重复计数。
- **顺序与压力**　同一来源的聚焦、提交和失焦保持顺序，不能把旧计数记在新窗口。仅合并同一有效来源的相邻计数，溢出和断连计入已有诊断。统计失败不重放文字。提前按 P1-1 的跨位宽要求定义消息，不再加依赖 64 位指针的字段。
- **超时**　保留输入管道当前 200 ms 传输预算、Host 170 ms 调用预算和已有引擎截止时间。它们是故障保护值，不能当作正常延迟或端到端上限。区分连接、排队、Rime 执行、应用编辑、首帧与实际显示。仅有管道数据时不能宣称测出了可见延迟。

**完成条件**　配置未变时不重复解析，连续组词不因设置发布而改变键义。普通上屏不等待插件统计回复。统计慢、断管或插件退出时文字正确，关闭所有插件仍可输入。

### P0-6　让用户知道哪一层失败，恢复时不影响打字

[托盘](../source/windows/tray/main.cpp)已经用 Job Object 管理 Host，并限制异常重启。[Host](../source/windows/host/main.rs)负责 Panel 的生存期。当前 Panel 启动失败会直接结束监护。进程退出后重启间隔逐次增加，后续启动被强制使用 CPU，稳定运行后也不会重置。不要再启动一个守护服务。

1. 区分启动失败、短时反复退出、长时间稳定后退出和正常关闭。启动失败与异常退出进入同一有限退避，连续失败后停止自动拉起并保留原生候选。稳定运行后重置计数。Host 正常停止时禁止重启子进程。
2. 只有和 GPU 初始化或绘制相关的故障才临时选 CPU。没有退出原因时不要猜。保留用户渲染偏好，允许明确重启或下个安全启动周期重新尝试。CPU 运行稳定不应立即在打字中途来回切换后端。
3. [Windows health](../source/windows/desktop/health.rs) 目前用 `WaitNamedPipeW` 判断端点是否可用，返回的是配置偏好。保留连通性检查，分别报告实际运行情况。复用 [现有诊断操作](../source/desktop/src/operations.rs)、[设置页](../source/desktop/src/settings/pages.rs)和[运行状态采样](../source/services/src/lib.rs)，不给 MCP 和 CLI 各写一套探测逻辑。

| 要回答的问题 | 数据提供方 | 不确定时的行为 |
| --- | --- | --- |
| 当前是否有有效输入目标，谁画候选 | TIP 按焦点变化报告激活标记、进程位数、渲染归属、锚点来源和命中的规则 ID | 焦点过期显示未知，不从运行中的托盘推断 |
| 为什么没有上屏 | TIP 记录请求编辑、写入、收尾三个阶段的错误类别，Host 记录超时和队列统计 | 区分拒绝、失效和结果未知，不记录正文 |
| 目前是否真的使用 GPU | Panel 报告实际后端、最近成功帧与进程身份，Host 报告退出和恢复原因 | 新进程不得沿用旧 PID 的采样。无样本时只显示偏好 |
| 反馈为什么没有送达 | 托盘和现有事件线程报告失效、合并、丢弃及断开计数 | 区分停用、无订阅和发送失败 |

采用低频汇总或状态变化时更新，在会话和进程切换时作废。诊断不记录真实按键、候选、输入正文或窗口标题。复用现有授权与当前用户范围。故障排查不能给每次按键增加同步文件写入。

**完成条件**　可区分服务未启动、管道忙、编辑被拒、定位等待、应用接管和渲染异常。Panel 连续崩溃不拖垮输入，恢复后只存在一个有效实例。用户在设置中心看到的状态与 AI 读到的一致。

<a id="p1"></a>

### P1-1　同一套服务支持 32 位和 64 位应用

这里的目标是 **Windows 11 x64 上运行的 32 位应用**。进程内 DLL 要匹配应用位数，进程外的 Rime、Host、Panel、PsychoScript 和设置中心仍用 x64。参阅[微软文本服务并排注册要求](https://learn.microsoft.com/en-us/windows/win32/tsf/64-bit-platform-considerations)和[清风双架构构建入口](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/scripts/dev.ps1)。

| 环节 | 具体改动 |
| --- | --- |
| 消息 | `status::newSource` 现在把线程 ID 和焦点代次装入一个 `WPARAM`，x86 会丢高位。内部使用固定宽度来源标识。焦点建立消息分开传两个 32 位值，由托盘校验前台线程后绑定。后续通知必须匹配当前绑定、代次和事件范围。提交计数等额外数据不能占用来源高位。严禁把指针或整个 C++ 结构体发到另一进程 |
| 原生编译 | [CMake](../source/windows/CMakeLists.txt) 的 x64 构建保留托盘和 TIP。Win32 构建只产出同源 TIP 及其链接的 IPC、窗口和资源代码。核对 COM 导出名、调用约定、指针宽度、命中事件和定时器。两套输出目录分开，检查 PE 架构，避免同名 DLL 覆盖 |
| 安装身份 | 建议保持 x64 文件在安装根，x86 在 `x86/InkFlow-TIP.dll`。修改 `sameInstallation` 为按已知安装布局推导唯一根，再核对服务进程真实路径。[startEditTask](../source/windows/tsf/tip.cpp#L343) 也从 DLL 目录拼出 `InkFlow-Plugins.exe`，必须与服务身份校验共用安装根。不要因 DLL 换目录放宽身份校验或搜索任意父目录 |
| 构建和清单 | 同步 [build.ps1](../source/windows/build.ps1)、[artifacts.json](../source/windows/artifacts.json)、[package.py](../source/windows/package.py)、[签名与核验](../source/windows/release/)。生成清单、哈希、签名和安装校验均覆盖两份 DLL，同一份共享资源只发一次 |
| 注册和卸载 | 复用 [dll.cpp](../source/windows/tsf/dll.cpp) 的 CLSID、语言与配置标识。由对应位数的注册程序写入各自注册视图。同步 [NSIS](../source/windows/installer/InkFlow.nsi)、[PowerShell 安装](../source/windows/installer/Install.ps1)和[卸载](../source/windows/installer/Uninstall.ps1)。部分失败按本次成功步骤逆序撤销，最后移除共享项。不得误删用户数据或留下重复输入法 |

**完成条件**　同一名用户在 32 位、64 位应用间切换，系统只列出一个 InkFlow。两端都能打字、选词、触发插件、切换状态，连接同一套服务，焦点不会串线。卸载后两个注册视图均无残留。只生成两个 DLL 不能算完成。

### P1-2　让应用规则能区分窗口，处理确有差异的提交行为

清风的[按窗口匹配设计](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/docs/design/compat-window-match.md)有参考价值。同一个程序的文档区、查找窗口和浮动工具栏可能需要不同行为。保留 InkFlow 的应用级默认值，让更具体的规则只覆盖显式指定的字段。

1. **先解决应用身份。** 目前 `Preferences::applicationId` 对非 ASCII 名称返回空，且 [C++ 校验](../source/core/actions.h#L130)、[Rust 校验](../source/core/src/pack.rs#L27)、Store、作用域与管道均有限制。不要只删除一个字符判断。Windows 端统一从可执行文件名取得应用标识，明确大小写、扩展名、UTF-8 字节上限及禁止字符。配置输入、运行文件、TSF 和托盘采用同一规则。保留 Linux 的标识语义，不按截断前缀合并两个应用。
2. **再细分窗口。** 在已有应用规则下增加可选窗口类条件，只有窗口类不足以区分明确场景时才允许用户选择标题条件。先按应用取基础规则，再按具体程度逐字段覆盖。同等优先级冲突在保存时提示。仅在目标或配置修订变化时重算。读取不到时沿用应用规则。标题只参与本地匹配，不写入诊断、反馈或学习库。
3. **共用发布路径。** 注册表定义支持范围，设置中心、CLI、MCP 共用 [Store 校验](../source/desktop/src/lib.rs)和[发布事务](../source/desktop/src/publication.rs)。在 `Frontend::supports` 说明哪些只对 TSF 生效。保留锁、预览、冲突检测、撤销和未提交字段。沿用现有运行文件，禁止新增独立 `compat.toml` 或另一套规则编辑器。
4. **先处理能复现的差异。** 对多行粘贴、成对标点、表格中预编辑的行为，先检查普通 TSF 范围替换、换行表示和选区偏移。确有差异时让平台按获准规则选择原生提交方式。配对逻辑仍由 `Session::complete_pair` 管理。不能因为一个应用出错就默认改写剪贴板、注入键盘事件或向所有文档插入占位字符。

**完成条件**　中文名称应用能命中明确规则。同一应用的两个窗口可以分别决定预编辑位置，不改变其他窗口的输入方案、快捷键和插件。规则生效、撤销和诊断使用相同的匹配结果。某个特殊应用没有复现依据时，不添加专用配置开关。

### P1-3　补齐特殊宿主与多屏体验

- **沉浸式环境。** 目前 `ActivateEx` 将安全模式与沉浸式激活同时排除。[注册入口](../source/windows/tsf/dll.cpp)也只登记了基础键盘和 UI 元素能力。拆开判断，在普通沉浸式宿主验证注册、激活、管道权限、应用自绘和受限视图。能完成正常输入后再声明对应能力。保留安全模式和不具备必要权限时的限制，不扩大服务管道访问范围。
- **层级与接管。** Windows 搜索框、置顶工具和全屏应用先尝试 TSF 接管。复用已经编进 TIP 的窗口承载逻辑，避免照搬清风的第二条宿主代理渲染链。支持不了的场景明确报告原因，禁止冒用其他输入法名称、CLSID 或配置标识。
- **混合缩放。** 对照 [Win32 窗口定位](../source/windows/panel/panel.cpp)、[渲染请求](../source/windows/ipc/render.cpp)和 [Rune 输出](../source/windows/panel/main.rs)，统一锚点、目标显示器工作区、物理像素和主题逻辑坐标。只在边界换算一次。保留同 DPI 下直接移动窗口的优化，变更 DPI 后必须让像素与命中区域一起失效。不得修改宿主进程的全局 DPI 模式。

**完成条件**　应用接管和自绘模式分别验证，搜索框与普通文本框之间切换无双窗、抢焦点或残留。跨屏后点击标签与实际提交一致。对不允许外部窗口的应用，禁用不可见的交互任务，普通键盘输入独立可用。

### P1-4　构建、签名和实机交付

复用 [.github/workflows/windows.yml](../.github/workflows/windows.yml) 在 Windows 上用原生 MSVC 构建。同一提交生成 ZIP、安装包、文件清单和校验值。沿用现有[版本、签名和发布流程](../source/windows/release/README.md)，预览包如实标明签名状态。正式签名须由已有受控环境执行，不能把签名凭证放入源码或预览产物。

[清风的 Linux 开发脚本](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/scripts/dev.sh)和[远程构建说明](https://github.com/huanfeng/WindInput/blob/992ddbdbb69647ddacb5014242a7ac119c103043/scripts/lib/remote-build.sh)提供了分离开发、构建与体验验证的实例。InkFlow 已有原生构建入口，不另建 SSH 构建系统，也不要求 Linux 开发机常驻本地 Windows 虚拟机。

| 可以使用的环境 | 能确认什么 | 不能替代什么 |
| --- | --- | --- |
| Linux 工作区 | 查实现、核对协议两端、审阅配置和发布清单 | Windows 激活、上屏和动画手感 |
| Windows CI | MSVC 构建、生成产物、静态清单及签名检查 | 登录桌面、真实输入焦点、应用交互 |
| 可交互的远程 Windows 11 桌面 | 安装、注册、Office 与浏览器行为，前提是按键由远端输入法实际处理 | 本地显示延迟、真实显卡与独占全屏。客户端先组词再粘入的结果无效 |
| Windows 11 实体机或体验用户 | 真实输入、混合 DPI、GPU、焦点和特定游戏 | 只确认实际用到的系统、程序版本和场景 |

**完成条件**　清晰区分构建成功、签名、安装通过和已验证场景。复用 [Accept.ps1](../source/windows/release/Accept.ps1) 记录签名候选版的发布核验，预览版按已有平台指南记录实际结果。没有对应环境时保留“未验证”，不把构建结果升级为日常可用结论。

## 6. 跨模块交付边界

**合并顺序**　先做 P0-1，固定异步操作与失效语义。P0-2 和 P0-3 共用这个目标，后者确定谁有权展示候选，前者只在本地承载时定位。P0-4 复用同一焦点和组合收尾规则。P0-5 统一反馈来源后，再由 P0-6 汇总状态。P1-1 从第一份双架构产物起就要同时修改安装和卸载。P1-2 确定规则后再落实 P1-3 的特殊宿主差异。P1-4 用上述同一批产物验证，不能拿旧预览包替代。

### 同一变更必须覆盖的调用方

| 修改点 | 同步处理 |
| --- | --- |
| 候选行为、反馈类别与来源标识 | [协议源](../source/bindings/spec/protocol.json) → [生成器](../source/bindings/generate.py) → [C++ 定义](../source/bindings/generated/pipe.h)与 [Rust 定义](../source/bindings/generated/pipe.rs) → 客户端、托盘、Host 校验和分派。共享动作若改变，再核对 [C ABI](../source/core/input.h)、[桥接](../source/core/src/bridge.rs)、Fcitx5 和 IBus。Windows 专有逻辑不进入 Linux |
| Windows 管道语义 | 变更输入管道语义时提升其版本，只有画面格式实际变化才动 Panel 协议。两个客户端位数使用相同定宽字段。继续验证长度、令牌、索引、来源、登录会话、用户和程序路径。一次发布全套匹配程序，不提供旧协议重试或双读 |
| 模式与应用条件 | 注册字段 → Store → 发布快照 → Windows 规则读取 → 前端能力描述、设置页、CLI 和 MCP。更新 [Windows 指南](../source/windows/README.md)及[用户指南](../docs/GUIDE.md) |
| 进程恢复和诊断 | 状态生产方 → [Windows health](../source/windows/desktop/health.rs) → [设置页](../source/desktop/src/settings/pages.rs)与 `diagnostics_read`。保留已有插件状态和内存样本字段，不让客户端自行猜测状态 |
| 安装架构、许可和签名 | 生成目标、产物清单、两个安装入口、反注册、卸载、发布核验、第三方声明和 [Windows CI](../.github/workflows/windows.yml) 同批更新 |

### 有测量证据再考虑的优化

当前每帧像素经[命名管道](../source/windows/ipc/render.cpp)传给 TIP。以 800 × 160 **物理像素**、每像素 4 字节、每秒 60 个完整新帧计算，原始像素量约 29.3 MiB/s。宽高都翻倍时约 117.2 MiB/s。这是估算，不包含复用旧帧、帧率变化、内存复制与 GPU 回读，不能用来断定管道已是瓶颈。

优先保留当前异步绘制、合并待画页面、同页移动、事件队列、空闲回收和原生回退。只有实测发现传输或复制持续挤占帧预算，才评估 Windows 文件映射。届时仍用原管道传控制与帧序号，校验尺寸、步幅、偏移和命中区域。共享内存不能消除所有复制，也不保证改善 GPU 回读。不要提前维护两套传输协议。

**本轮不做**　自研转换引擎、重写 Rune、第二套插件或 IPC 框架、Windows 10 与 ARM64 发行、便携版、独立更新器、游戏身份伪装和按进程名堆叠特例。保留现有应用规则、候选映射、插件自由定制及用户数据。

<a id="acceptance"></a>

## 7. 收尾依据

以下场景待 Windows 实机确认。按改动选择相关场景，实机结果沿用[验证记录](../docs/VERIFICATION.md)，记录构建提交、系统和应用位数、现象及仍未验证的部分。使用合成内容和隔离用户目录。

| 场景 | 交付判断 | 对应工作 |
| --- | --- | --- |
| 记事本、Word 中选区替换、取消和快捷键 | 正文只改变一次，未吞掉应用快捷键，失败不残留组合 | P0-1、P0-4 |
| 浏览器两个输入框间切换、听写松键、任务延迟返回 | 放弃过期目标，浮层不产生文档下划线，提交不串框 | P0-1 |
| 微信长句、Excel 换格、Java 编辑器、跨屏滚动 | 位置来源可解释，不跳回旧格，不因悬停改变锚点 | P0-2、P1-3 |
| 支持应用自绘的宿主 | 只有一份候选，选中、确认、取消、过期动作处理正确 | P0-3 |
| 系统中英文切换、应用偏好、中文程序名 | 系统和托盘一致，目标窗口命中规则，撤销后恢复 | P0-4、P1-2 |
| 连续打字、慢插件、渲染进程退出 | 编辑不等待统计，键盘可用，诊断能区分故障与正常停用 | P0-5、P0-6 |
| 同一台 Windows 11 的 x86 与 x64 应用 | 只显示一个输入法，使用同一组服务，可以完整卸载 | P1-1、P1-4 |

**停止条件**　P0 以输入正确、候选可信、故障可定位为界。P1 以明确的宿主覆盖和可核对的发行结果为界。若只完成源码，状态写“已接入，待验证”。清风后续新增功能不自动扩大本计划。
