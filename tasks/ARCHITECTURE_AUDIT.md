# InkFlow 全仓架构审计

> 这是重写前的审计记录。文中工具名、文件位置与限制仅描述审计时的版本。当前源码去留、接口和边界见[运行架构](plan.md)、[Rune 项目接口](../sdk/README.md)和[Rime 接口](../source/rime/SDK.md)。


## 重构进展

2026-12-29 · 本表逐项对应原报告的 63 个编号。A 组 6 项，B 组 8 项，C 组 12 项，D 组 8 项，E 组 10 项，F 组 10 项，G 组 9 项。每行给出当前行为和可追溯的源码入口。下方保留原始审计证据。

本轮修改 29 项，已有实现 25 项，按设计保留 6 项，按要求移除 3 项。

**本轮修改**指此次补齐的代码或文档。**已有实现**指工作区此前已完成的变更。**按设计保留**指原审计明确需要保留的职责。**按要求移除**指用户后续决定删除的流程或资产。结论限于源码审阅，未编译、运行测试、打包或实机验收。

### A 方案、双拼与部署

| 编号 | 处理 | 当前行为及依据 |
| --- | --- | --- |
| A1 | 已有实现 | 删除专用双拼配置、换键页面、权限、MCP 工具及第二套构建路径。五套双拼保留，AI 通过 [Rime 方案接口](../source/desktop/src/bin/inkflow-mcp.rs)改写拼写和预编辑规则。 |
| A2 | 本轮修改 | [方案目录](../source/rime/schemes.json)提供内置 ID、名称、schema、全拼属性和样例。构建器、注册表及核心消费同一目录，工作进程接收完整 schema ID。MCP 引用模板列表。 |
| A3 | 本轮修改 | [变体生成器](../source/rime/schema.rs)共用混输、学习声明和阶段列表。内置模板只登记实际存在的英文组件。个人方案引用未注册组件时拒绝部署。自定义 Lua 负责遵守声明。 |
| A4 | 本轮修改 | [内置生成器](../source/rime/variants.rs)从方案目录取得全拼属性，[个人方案](../source/desktop/src/programs.rs)校验最终的 inkflow/full。Lua 直接读取方案，核心不再推断。 |
| A5 | 按要求移除 | 删除个人方案试打。唯一保留的[词包范围模拟](../source/desktop/src/scopes.rs)用合成数据和内置方案，报告实际使用的 ID，不执行个人 Lua。 |
| A6 | 已有实现 | [YAML 解析](../source/rime/schema.rs)与[部署限制](../source/desktop/src/programs.rs)约束路径、组件和源码。拼写和词典由 librime 编译。受限 Lua 加载器不提供操作系统级隔离。 |

### B 输入与候选

| 编号 | 处理 | 当前行为及依据 |
| --- | --- | --- |
| B1 | 已有实现 | [会话](../source/core/src/session.rs)仅插入用户显式直出项并消除与直出项的重复。普通候选保留 Rime 顺序、原始下标及分页令牌。 |
| B2 | 已有实现 | 普通词汇交给 Rime 方案词典。[应用词包](../source/core/src/pack.rs)保留启停、作用域、明确编码与隐私隔离。 |
| B3 | 已有实现 | 移除 Rust 枚举时间组合，交由[随包 Lua](../source/rime/inkflow.lua)按当前输入生成。动态短语模板仍按用户定义展开。 |
| B4 | 已有实现 | [构建模板](../source/rime/prepare.py)移除内置 custom_phrase。快捷短语按显式编码匹配，普通英文和拼音竞争由 Rime 处理。 |
| B5 | 已有实现 | [工作进程](../source/rime/main.cpp)查询当前方案的译码器及前缀。未注册工具不发送猜测的字母。 |
| B6 | 本轮修改 | [按键分派](../source/core/src/session.rs)仅在有可见候选时接管候选导航。组词中没有候选时，方向和翻页键也交回 Rime，回车、退出和分段沿用方案编辑逻辑。 |
| B7 | 本轮修改 | [核心](../source/core/src/config.rs)与 Rime 只保留一个繁简转换方。方案接管后直出项保持原文。[设置中心](../source/desktop/src/settings/pages.rs)和 MCP 明示控制权与保存偏好。 |
| B8 | 按设计保留 | 纠错拼写规则保留在[随包模板](../source/rime/prepare.py)，混输和重复尾键处理保留在[Lua](../source/rime/inkflow.lua)，宿主没有另建排序器。 |

### C 配置、方案与持久化

| 编号 | 处理 | 当前行为及依据 |
| --- | --- | --- |
| C1 | 本轮修改 | [部署目录](../source/desktop/src/programs.rs)拆分显示名、运行版本、学习标识。[核心](../source/core/src/config.rs)允许旧组词结束，新组词使用新版。独占锁被占用时使用新版只读变体，期间不学习、不补写。 |
| C2 | 本轮修改 | [方案摘要](../source/desktop/src/programs.rs)为设置中心和 MCP 提供相同的内置偏好、当前方案及有效能力。无痕用内置方案，范围模拟标记个人方案是否启用。 |
| C3 | 本轮修改 | [直接部署](../source/desktop/src/programs.rs)无强制预览、凭证或试打。新版本编译一次。复用、启用或撤销涉及的版本用同一清单核对源码、Lua、变体、prism 和适用的 table，发布前复核授权、版本及资源。 |
| C4 | 按设计保留 | [移除方案](../source/desktop/src/programs.rs)仅改目录和当前选择，保留可能被进程、撤销历史引用的版本和个人学习库。[指南](../docs/GUIDE.md#设置无法读取时)已写明。 |
| C5 | 本轮修改 | [发布日志](../source/desktop/src/publication.rs)覆盖配置、选择、历史、运行文件和带标记的新主题目录。写入失败按日志恢复，运行输入文件最后发布。通用改动入口回到 Store。 |
| C6 | 本轮修改 | [Store](../source/desktop/src/lib.rs)持锁读取设置快照和导出备份。撤销检查涉及的方案与选中项、主题修订及选择、词包范围或短语编码。写入和历史变更共同提交。 |
| C7 | 本轮修改 | [读取与恢复](../source/desktop/src/publication.rs)区分缺失、格式错误和超限。损坏配置阻止覆盖，[设置窗口](../source/desktop/src/settings/mod.rs)提供错误信息、打开目录和重新加载。Windows 手动启动失败可进入设置。 |
| C8 | 已有实现 | [运行发布](../source/desktop/src/lib.rs)按消费者拆分输入、快捷键、界面语言与应用规则。逐键配置没有麦克风、界面语言或专用换键源字段。 |
| C9 | 本轮修改 | [发布器](../source/desktop/src/publication.rs)跳过相同字节。[会话选项](../source/core/src/config.rs)不再因音量变化失效，播放器仍使用最新音效配置。 |
| C10 | 本轮修改 | [短语编解码](../source/desktop/src/lexicon.rs)集中在同一模块。批量编辑使用打开时的映射，按编码提交差异。[共享限制](../source/core/src/pack.rs)供编辑、导入和核心读取使用。 |
| C11 | 本轮修改 | [轻量词包导入](../source/desktop/src/lexicon.rs)识别数值权重并丢弃，拒绝不支持的三列记录。需要真实权重时使用 Rime 词典。 |
| C12 | 按设计保留 | [配置与授权](../source/desktop/src/lib.rs)区分整组导入、按授权导出、局部修改和撤销。设置备份不包含学习记录、主题源码或个人方案目录。 |

### D Rune 主题与渲染

| 编号 | 处理 | 当前行为及依据 |
| --- | --- | --- |
| D1 | 本轮修改 | [共享项目命令](../source/desktop/src/operations.rs)、设置中心及 MCP 进入[同一发布入口](../source/desktop/src/themes.rs)。导入禁止覆盖，同一主题再次选择也能补齐保存与运行选择。 |
| D2 | 已有实现 | 删除默认主题字符串替换和 theme_style 专用工具。AI 通过[主题读写接口](../source/desktop/src/bin/inkflow-mcp.rs)修改 Rune 源码。 |
| D3 | 本轮修改 | [主题包入口](../source/desktop/src/themes.rs)统一读取命令行和设置中心导入文件。资源、模块、清单、大小限制由[共用规则](../source/ui/src/assets.rs)解释。 |
| D4 | 已有实现 | [主题存储](../source/desktop/src/themes.rs)只保留可恢复源码、运行副本及选择，停止写入无人读取的 applied 和 night 快照。旧文件保持原位。 |
| D5 | 已有实现 | [修订值](../source/desktop/src/themes.rs)按当前序列化计算，覆盖源码和资源。旧指纹不匹配即拒绝撤销。 |
| D6 | 本轮修改 | [主题枚举](../source/desktop/src/themes.rs)只读清单并返回 ID 和名称。设置和 MCP 同步读取已选主题，枚举不执行脚本、不解码贴图，启用前仍做完整校验。 |
| D7 | 本轮修改 | [候选上限](../source/bindings/spec/protocol.json)供设置、核心、C ABI、平台及[主题校验器](../source/ui/src/theme.rs)使用。校验器的代码覆盖从 1 到上限的各高亮位置。 |
| D8 | 按设计保留 | [SDK 生成器](../source/bindings/generate.py)、[布局命中](../source/ui/src/join.rs)和[绘制](../source/ui/src/surface.rs)跨平台共用。同主题加载失败保留成功版，跨主题失败使用安全主题。 |

### E 平台输入

| 编号 | 处理 | 当前行为及依据 |
| --- | --- | --- |
| E1 | 本轮修改 | [TSF](../source/windows/tsf/preferences.cpp)生成小写且不含末尾 .exe 的应用 ID。[语言记忆](../source/core/actions.h)与[词包](../source/core/src/pack.rs)按同一平台规则拒绝无效标识。Linux 保留点号，未知应用仅用全局项。 |
| E2 | 已有实现 | Fcitx5 和 IBus 共用 [DirectInput](../source/linux/plugin/applications.h) 的路径、数字、分隔符与退格状态。事件放行仍由前端执行。 |
| E3 | 已有实现 | Rime 产生标点，[核心](../source/core/src/session.rs)统一决定配对意图。平台按选区和光标能力提交，Windows 序列化只编码回复。 |
| E4 | 已有实现 | [共享快捷键](../source/core/actions.h)把选第二、第三项转换为可见行选择，三个前端均携带令牌。不存在的行不替换为数字键。 |
| E5 | 已有实现 | [共享确认状态](../source/core/actions.h)管理删除时限和页令牌。[Windows 回复](../source/windows/ipc/wire.rs)传递动作权限，核心再次检查。 |
| E6 | 已有实现 | [pendingAction](../source/core/actions.h)统一原码、确认候选和取消。平台确认焦点与编辑目标后执行。 |
| E7 | 本轮修改 | [LanguageRule 与 LanguageMemory](../source/core/actions.h)共用语言选择、文件更新、标识校验及 256 项限制。终端识别、密码框和只读保护留在前端。 |
| E8 | 本轮修改 | [Store](../source/desktop/src/lib.rs)统一设置、MCP、发布的能力判断。IBus 不显示渲染器或单应用面板选项，只修改语言时保留其他框架的面板偏好。Windows 按 TSF 能力裁剪。 |
| E9 | 本轮修改 | [默认快捷键](../app/shortcuts.conf)由 Store 派生并发布。窗口与 Windows 初始化命令共用初始化流程，缺失时生成，用户禁用项不重置。 |
| E10 | 按设计保留 | [公共决策](../source/core/actions.h)已抽离。[Fcitx5](../source/linux/plugin/inkflow.cpp)保留重选与周边文本校验，[IBus](../source/linux/ibus/engine.cpp)保留系统候选窗，[TSF](../source/windows/tsf/tip.cpp)保留编辑锁和焦点检查。 |

### F 进程、协议与音频

| 编号 | 处理 | 当前行为及依据 |
| --- | --- | --- |
| F1 | 本轮修改 | [预热与正式输入](../source/core/src/config.rs)共用有效选项。只读个人方案仍可使用个人代码，无痕排除个人代码、词包与学习。占用时只改变当前组合的学习权限。 |
| F2 | 已有实现 | [Windows 输入服务](../source/windows/host/main.rs)启动只预热，删除发送模拟字母再清空的路径。 |
| F3 | 本轮修改 | [协议定义](../source/bindings/spec/protocol.json)生成动作、Rime 命令与请求边界、启动状态、Windows 管道及通知常量。GNOME 操作菜单也读取生成值。各端保留消息校验。 |
| F4 | 本轮修改 | [面板定义](../source/bindings/generated/panel.rs)统一尺寸、命中带、槽位、候选数、提交帧大小和帧数上限。[GNOME](../source/linux/extension/extension.js)与 [Windows](../source/windows/panel/panel.cpp)保留各自的边界检查。 |
| F5 | 已有实现 | 删除无调用的 chooseRoute。[定位模块](../source/linux/extension/placement.js)仅保留实际使用的坐标与边缘处理。 |
| F6 | 已有实现 | [VoiceGesture](../source/voice/client.h)统一长按、点按、重复、释放及组合取消。物理按键、定时、焦点和提交留在平台。 |
| F7 | 已有实现 | [共享偏好解析](../source/desktop/src/preferences.rs)供设置与[听写](../source/voice/src/devices.rs)使用。禁用语音时不发布有效触发键，录音前再次读取设置。 |
| F8 | 已有实现 | [音效映射](../source/sound/src/lib.rs)同时驱动设置选项和播放器，明确区分合法默认与未知素材。听写识别、录音提示和键盘音效保持独立。 |
| F9 | 已有实现 | [语言解析](../source/desktop/src/locale.rs)统一解析系统及指定语言，Store 发布具体值。Linux 安装器可在未安装时调用同一解析器。界面语言与繁简输出分开。 |
| F10 | 按设计保留 | [Linux 诊断](../source/desktop/src/health.rs)和 [Windows 诊断](../source/windows/desktop/health.rs)维持各自可观测范围。输入、渲染和 Rime 进程分离，逐键路径无需 MCP。 |

### G 构建、发布和文档

| 编号 | 处理 | 当前行为及依据 |
| --- | --- | --- |
| G1 | 本轮修改 | [Windows 打包](../source/windows/package.py)以实际载荷生成安装和卸载清单，排除两个 ZIP 专用脚本，不依赖 app 目录。[卸载](../source/windows/installer/Uninstall.ps1)只删除列出的文件与空目录。 |
| G2 | 已有实现 | [内置主题清单](../source/themes.txt)供设置列表及[两平台打包](../source/engine.py)读取。只复制指定主题的模块及声明资源，Windows 单独提供 moonrise 示例。 |
| G3 | 已有实现 | Linux 版本来自[工作区](../source/Cargo.toml)，Windows 发行版本来自[版本文件](../source/windows/version.json)并由[统一解析器](../source/windows/release/version.py)派生。Rust 工具链由 [pins.json](../source/pins.json)指定。 |
| G4 | 本轮修改 | [Linux 产物清单](../source/linux/artifacts.sh)驱动暂存、复制和入包，保留可选 IBus 和优化库。[Windows 清单](../source/windows/artifacts.json)驱动 Cargo 二进制选择、复制与打包，两个工作区仍独立输出。 |
| G5 | 已有实现 | [Linux 安装器](../source/linux/installer/manage.py)按管理标记确认归属，保留原主题备份，仅将不冲突的自有目录放回新安装。不会用旧内置目录覆盖新包。 |
| G6 | 本轮修改 | [构建路径](../source/build_paths.py)统一源码和资源准备使用的缓存、归档、版本清单位置。源码检出、平台词典编译、离线模型和用户部署各自独立。 |
| G7 | 按要求移除 | 专用换键检查随测试目录和单元测试移除。用户仍可通过[词包范围功能](../source/desktop/src/scopes.rs)检查合成范围，未增加新的测试入口。 |
| G8 | 按要求移除 | 按用户后续决定，不恢复已删除的测试套件。保留[核心示例](../source/core/examples/quality.rs)、主题加载校验和构建入口的职责区分。[历史记录](../docs/VERIFICATION.md)不代表当前版本已通过验证。 |
| G9 | 本轮修改 | [目标](../docs/GOALS.md)、[定位](../docs/PRODUCT.md)、[架构决策](plan.md)、[使用指南](../docs/GUIDE.md)和[开发清单](todo.md)各自维护。修正范围默认方案、学习目录占用和配置恢复说明，本表取代分批进度。 |

---

## 原始审计快照

> 以下内容来自重构前的 06a8cfa 和当时的工作区。下文的行号、旧路径、检查命令和实施建议仅作历史依据。当前状态见上方 63 项处理结果。

### 当时的结论

InkFlow 的目标是让用户日常打字顺手，候选窗好看，并能让 AI 按个人习惯改输入行为和外观。**让 Rime 管输入规则，Rune 管候选窗，InkFlow 管系统接入、权限和发布。每种定制只保留一条生效路径。** 用户可以拥有多份方案和主题。AI 改完后，预览、发布、日常输入和撤销都应能说清采用哪一版。

目前只查到一条实际的拼音转换引擎路径。最大的浪费发生在引擎周围。InkFlow 一边允许 AI 直接编写方案，一边继续用专用字段、模板改写、按键拦截和候选插队决定同一件事。即使某项设置写入成功，用户也可能看不到效果。

| 最值得先处理的现象 | 直接原因 | 裁决 |
| --- | --- | --- |
| 启用个人方案后，专用换键不影响日常输入，词库试打仍按换键结果打字 | 两条方案发布路径，试打又自行推导键位 | 删除专用换键链，保留五种双拼和全拼模板，统一按实际方案试打。见 A1–A5 |
| AI 改排序后，首位仍可能是别的词 | Rime 返回后，宿主按自己的规则插入短语、时间和词包 | 普通语言候选交给 Rime。明确要求直出的条目与按应用隔离的规则单独处理。见 B1–B4 |
| 改了工具前缀或绑定，按快捷键仍输入旧编码 | 宿主直接模拟输入固定字母，并提前消费一部分按键 | 方案定义编码和语言行为，宿主只为明确的界面操作保留按键。见 B5–B7 |
| 修改个人方案名称也可能像是忘记了选词习惯 | 编译版本同时充当学习目录名 | 分开处理方案身份、部署版本及学习数据。见 C1 |

### 可以直接据此做的取舍

| 裁决 | 对象 |
| --- | --- |
| **停止维护独立实现** | 双拼专用换键路径 A1、主题源码字符串替换 D2、Windows Panel 的独立写入 D1。先让通用入口承接相应结果 |
| **可单独清理** | 未参与行为判断的核心配对字段 C8、导入后丢弃的权重计算 C11、只写不读的两个主题快照 D4、未接入的路由选择 F5。仅删除生产代码中的冗余读写，不动个人文件 |
| **合并** | 方案目录与变体 A2–A5、发布与恢复 C5–C6、主题包规范 D3、应用标识和平台决策 E1–E9、协议及发行清单 F3–F4 和 G1–G4 |
| **交给 Rime** | 拼写、常规词典、候选权重、纠错、混输、语言类工具。时间短语 B3 须先在方案内接住现有效果 |
| **保留** | 无痕隔离、焦点与令牌校验、应用范围、明确直出、实际选词映射、系统提交、主题执行隔离、独立授权及恢复 |

另外有两项独立问题应直接看 E1 和 G1。Windows 语言规则与限定词库使用的应用名有分歧，ZIP 脚本安装要求的目录也没有被打进包。

**判断方法**　同一决策若有两个可独立变化的来源，按冲突处理。同样规则在多处手写，按重复维护处理。两端验证同一消息、读取同一发布结果、执行不同系统 API，以及从单一规格生成代码，均按各自职责评估。下文「删除」指移除生产代码及其入口，所有裁决均为建议，本次没有删除代码或用户文件。

## 现在一次输入经过哪里

1. Fcitx5、IBus 或 TSF 判断焦点、字段类型、快捷键、是否放行。部分按键在这里就被处理。
2. 共享 `Session` 在新一轮输入时读取运行配置，选择普通或无痕会话，处理候选窗操作，其余请求经 Rust 工作进程客户端进入 C++ 的 librime 调用层。见 [session.rs L424](../source/core/src/session.rs#L424)、[rime.rs L55](../source/core/src/rime.rs#L55)、[main.cpp L94](../source/rime/main.cpp#L94)。
3. 内置或个人 Rime 方案负责拼写、分段、翻译、词典、过滤与学习。返回后 `Session` 还会加入宿主候选、分页、转换显示文字并记录真实候选下标。Rune 或系统候选窗展示结果，平台负责实际提交。
4. 设置中心和 MCP 通过 `Store` 改源数据并发布运行文件。日常打字不需要连接 AI。审计沿发布和读取两端检查，依据是最终执行的代码。

## A　方案、双拼和部署

### A1　删除双拼专用定制通道，保留双拼本身　·　已确认冲突

以小鹤双拼交换两个韵母键为例。

| 路径 | 读什么、写什么 | 最后谁使用 |
| --- | --- | --- |
| 专用换键 | [设置页](../source/desktop/src/settings/layouts.rs#L14) 使用 [registry.json L176](../source/desktop/src/registry.json#L176) 的五个独立字段。MCP 用 [`rime_keymap`](../source/desktop/src/bin/inkflow-mcp.rs#L250) 读取、用 [`config_apply`](../source/desktop/src/bin/inkflow-mcp.rs#L190) 写入。[layouts.rs L93](../source/desktop/src/layouts.rs#L93) 对已编译模板做字符串替换，生成 `ink_*` 和 `rime-layouts` | [lib.rs L548](../source/desktop/src/lib.rs#L548) 发布 `rime_layout`。普通内置方案能用到 |
| 个人方案 | [programs.rs L289](../source/desktop/src/programs.rs#L289) 直接从内置模板或空方案构建，叠加 YAML、词典和 Lua，不读取换键产物 | [programs.rs L431](../source/desktop/src/programs.rs#L431) 发布 `rime_program`。[rime.rs L74](../source/core/src/rime.rs#L74) 选择个人目录，[main.cpp L94](../source/rime/main.cpp#L94) 不接受个人方案和换键指纹同时传入 |
| 词库范围试打 | [scopes.rs L168](../source/desktop/src/scopes.rs#L168) 读取内置方案和换键表，[inkflow-dict.rs L9](../source/core/src/bin/inkflow-dict.rs#L9) 从固定的北京编码出发换第二键 | 这条路径不能证明当前个人方案按同样按键能出词 |

两条编译路径最终都调用 [programs.rs L255](../source/desktop/src/programs.rs#L255) 的 `deploy_schema`。重复部分是上面的方案生成、配置、存储、发布与解释。另一个容易遗漏的触发条件是无痕模式。[session.rs L424](../source/core/src/session.rs#L424) 清空个人方案并禁用学习和个人词条，仍可保留内置换键。**保留无痕隔离**，无痕使用明确的内置安全方案，绝不能为了键位一致而执行用户 Lua。

**删除边界**　先把 [layouts.rs L16](../source/desktop/src/layouts.rs#L16) 的内置 ID 映射移给共用模板目录，解除 [programs.rs L362](../source/desktop/src/programs.rs#L362) 的依赖。将换键需求直接表达为 Rime 拼写规则和预编辑格式。一起移除专页、导航、翻译、五个字段、专用校验与预览、旧授权和 MCP 工具、`layout_test`、`trial_layout`、`rime_layout`、指纹传输和 `ink_*` 分支。保留通用部署函数及其原生调用，`--layout` 可随调用方一同改成准确的名称。不要把仅获准换键的权限升级成执行 Lua 的权限。现有个人文件留在原处，不做双读、自动迁移或静默清理。

### A2–A6　把同一个方案解释一次

| 编号与裁决 | 源码证据与影响 | 应保留的边界 |
| --- | --- | --- |
| A2 合并内置方案目录 | [prepare.py L14](../source/rime/prepare.py#L14)、[layouts.rs L16](../source/desktop/src/layouts.rs#L16)、[programs.rs L10](../source/desktop/src/programs.rs#L10)、[registry.json L196](../source/desktop/src/registry.json#L196)、[config.rs L80](../source/core/src/config.rs#L80)、[rime.rs L226](../source/core/src/rime.rs#L226)、[main.cpp L21](../source/rime/main.cpp#L21) 分别维护名称、允许值或编号。Rust 和 C++ 若调换顺序，会把合法编号解释成另一方案 | 只维护一份内置 ID、schema ID 和稳定协议映射。构建及运行端消费同一份数据。首道的拼写规则生成 [prepare.py L43](../source/rime/prepare.py#L43) 是模板内容，保留 |
| A3 合并方案变体生成 | [prepare.py L178](../source/rime/prepare.py#L178) 用文本替换，[programs.rs L337](../source/desktop/src/programs.rs#L337) 用树操作，[layouts.rs L93](../source/desktop/src/layouts.rs#L93) 又重写四个变体。`_zh` 针对指定英文翻译器，`_ro` 修改主 translator。不能据此承诺任意 Lua 和自定义 translator 都遵循同一开关 | 内置与个人方案共用同一变体定义和生成逻辑。宿主决定是否允许学习和加载个人代码，具体语言过滤交给方案。自定义方案只声明真正支持的开关 |
| A4 删除重复的全拼推断 | [programs.rs L311](../source/desktop/src/programs.rs#L311) 允许 YAML 指定 `inkflow/full`，[inkflow.lua L10](../source/rime/inkflow.lua#L10) 读取方案信息，[programs.rs L431](../source/desktop/src/programs.rs#L431) 又仅按 `base == quanpin` 发布 `rime_full`。独立方案可以声明全拼，日期键依然按双拼处理 | 消除对全拼布尔值的跨层猜测。若工具仍需元数据，由最终方案提供，缺失时明确不可用 |
| A5 合并试打的方案解析 | [programs.rs L527](../source/desktop/src/programs.rs#L527) 与 [inkflow-dict.rs L119](../source/core/src/bin/inkflow-dict.rs#L119) 已可对个人方案做隔离试打。配置只带部分输出选项，另写 `inline=0`。[scopes.rs L168](../source/desktop/src/scopes.rs#L168) 走另一套键位推断 | 共用生效方案选择和会话创建。方案试打只验指定合成样例，词库范围试打仅额外装入合成词包与应用标识。仅有词库授权时不得借试打一并执行未经允许的个人代码，此时应标明只验证范围规则。无法推导个人编码时使用明确样例或标明未验证。预览不能冒充真实个人候选排序 |
| A6 收窄自定义格式 | [programs.rs L34](../source/desktop/src/programs.rs#L34)、[programs.rs L90](../source/desktop/src/programs.rs#L90)、[programs.rs L144](../source/desktop/src/programs.rs#L144) 自行解析受限 YAML、合并数组与对象、限制路径和组件。与完整的原生 Rime 配置处理有边界差异 | InkFlow 负责允许提交什么及如何隔离部署，Rime 负责解释和编译输入规则。保留限制与明确报错，避免再发明一组拼音、排序、纠错配置语法。[program_loader.lua L1](../source/desktop/src/program_loader.lua#L1) 是受限加载环境，不能等同于操作系统沙箱 |

## B　谁决定输入和候选

### B1　合并候选优先级，普通词序交给 Rime　·　已确认冲突

[session.rs L155](../source/core/src/session.rs#L155) 的 `render` 在允许宿主条目、非工具态、有原始输入、光标在末尾且预编辑读音为 ASCII 时，依次查原码和去分隔符的显示码。每个编码先加快捷短语或时间词，再加匹配应用的词包，最后追加 Rime 候选并排除与前缀重复的结果。这里的 `render` 已经在决定词序。**即使 Rime 的过滤器把某个词降权或排除，宿主也可能把它重新放回第一位。**

- 交给 Rime 的内容包括常规词典、词频、英文权重、长词偏好、联想、纠错、去重及普通候选顺序。允许随方案交付默认规则。不要在 Rust、设置项或 MCP 为每一种偏好再写一遍排序器。
- InkFlow 保留显式直出指令的权限和作用域，保留可见行到 `Target::Rime` 或直接提交项的映射、选词令牌与点击校验。[session.rs L225](../source/core/src/session.rs#L225) 的两种提交结果含义不同。直接上屏不等价于在 Rime 中选中一条可学习候选。
- `host_entries=false` 会同时关掉短语、时间与词包。这是总开关，无法解释为“仅关闭重复排序”。不能靠默认关闭全部宿主条目完成清理。

| 编号与裁决 | 证据与具体处理 |
| --- | --- |
| B2 拆分普通词典和按应用词包 | [collections.rs L107](../source/desktop/src/collections.rs#L107) 导入后保留轻量编码和词条，[pack.rs L1](../source/core/src/pack.rs#L1) 负责匹配和作用范围。[programs.rs L219](../source/desktop/src/programs.rs#L219) 则交给 Rime 编译方案词典。普通词汇用方案词典。应用启停、私密隔离、用户明确指定的直出项留在 InkFlow。只有具备等价作用域、切换时不串词后，才能删除对应插入逻辑 |
| B3 删除宿主穷举时间词的逻辑 | [config.rs L122](../source/core/src/config.rs#L122) 用日期词、时段、小时和分钟拼出最多 1,152 个组合。“明天下午三点”这类词交给默认方案词典或 Lua，保留用户显式短语的优先级。[已有工作进程回放](../docs/VERIFICATION.md#L25) 中，绕开 Rust 处理后 `mingtianjiudian` 命中“明天酒店”，直接删除会失去现有保障。当前日期工具与短语里的动态占位符 [session.rs L92](../source/core/src/session.rs#L92) 含义不同，不能指望删除循环后由日期工具自动覆盖 |
| B4 合并普通短语的来源 | [config.rs L125](../source/core/src/config.rs#L125) 还用 ASCII、长度和混输开关判断词条能否出现。普通英文词和拼音竞争应在方案内处理。[prepare.py L110](../source/rime/prepare.py#L110) 已移除内置 `custom_phrase` 翻译器，当前没有两份默认短语表同时运行。保留按编码编辑、冲突检查和动态文本展开，不把私人短语交给 AI 读取 |
| B5 删除硬编码工具前缀 | [session.rs L499](../source/core/src/session.rs#L499) 直接发送 `U`、`cC`、`rq`、`date`、`uU`。个人方案换了前缀或删除工具，原快捷键仍会发出字母。具体编码及识别器交给 Rime，宿主快捷键只触发方案明确提供的动作，缺失时不发送猜测的编码 |
| B6 划清按键所有权 | [session.rs L458](../source/core/src/session.rs#L458) 提前消费翻页、方向、选词数字、空格、回车和 Escape 等。Rime 的绑定只有收到按键才能生效。保留可见候选窗导航、点击、展开和明确的系统快捷键。组合编辑与分段优先复用 Rime 当前 navigator，写清冲突优先级，避免向 AI 承诺任意按键都能覆盖 |
| B7 保留单一最终繁简输出 | [prepare.py L110](../source/rime/prepare.py#L110) 已移除默认 `simplifier@traditionalize`。[script.rs L1](../source/core/src/script.rs#L1) 与 [session.rs L139](../source/core/src/session.rs#L139) 统一处理显示和提交，能覆盖宿主条目。个人方案可另行引入转换。默认保留宿主最终输出，若指定方案接管就只让其处理一次，并明确直出条目的范围。没有证据支持直接删掉现有转换 |
| B8 保留已在 Rime 内运行的质量规则 | [prepare.py L95](../source/rime/prepare.py#L95) 给模板补拼写规则，[inkflow.lua L17](../source/rime/inkflow.lua#L17) 处理特定英文和尾部输入情况。它们属于随包方案，可由 AI 改写。[已有质量记录](../docs/VERIFICATION.md) 记录的是组合效果，无法证明某一条规则可以无损移除。不要再在核心复制同类候选修正 |

## C　个人方案、设置、MCP 和持久化

### C1　把个人方案的身份与编译版本分开　·　高影响

[programs.rs L559](../source/desktop/src/programs.rs#L559) 用随包资源版本、加载器和完整源对象计算版本值，源对象中有名称。[programs.rs L431](../source/desktop/src/programs.rs#L431) 把版本值发布给核心。打开学习时，[config.rs L348](../source/core/src/config.rs#L348) 和 [rime.rs L62](../source/core/src/rime.rs#L62) 用它选择 `rime-programs/<版本>` 目录。由此可推知，**即使只改显示名称，重新发布后也会切换学习目录**。原学习记录还在原位置，不能表述为已被删除。

保留每个版本独立的脚本、编译文件和模块缓存。仅在词典和编码语义相同、数据归属明确时，让同一方案继续使用自己的学习数据。不能直接把所有版本指到同一目录，现有加载器会校验同名文件，跨方案共享还会污染学习记录。涉及用户旧数据的处理应由用户决定。

| 编号与裁决 | 定位、影响和处理边界 |
| --- | --- |
| C2 合并生效方案的解析 | [pages.rs L179](../source/desktop/src/settings/pages.rs#L179) 同时呈现内置选择和个人选择。[programs.rs L402](../source/desktop/src/programs.rs#L402) 的目录只返回个人激活项与模板列表，内置项另存于设置。[programs.rs L473](../source/desktop/src/programs.rs#L473) 个人方案发布仍调用 `runtime_layout`。保留内置偏好供停用和无痕使用，但让各入口使用同一套生效方案判断。界面已有“内置方案（无痕时使用）”提示。设置、MCP 与试打都显示一致结果，避免把未生效的改动说成已经切换 |
| C3 合并预览与部署的产物判定 | [programs.rs L575](../source/desktop/src/programs.rs#L575) 先校验预览凭证，应用时仍重新编译和试打。[programs.rs L621](../source/desktop/src/programs.rs#L621) 若版本目录已存在，仅比较源文件、Lua 和四份 schema，未见同时比较 prism、table。预览通过不能证明复用的本地产物相同。把源、资源版本、编译结果作为同一组核验对象。保留重新授权和冲突检查。不为省一次编译引入常驻缓存服务 |
| C4 明确移除、撤销与磁盘保留 | [programs.rs L496](../source/desktop/src/programs.rs#L496) 从目录中移除方案，版本仍可能由运行中的进程或 [lib.rs L566](../source/desktop/src/lib.rs#L566) 的历史引用。保留这种隔离，把“移出列表”和“删除个人数据”分开描述。不能按当前列表直接清空旧目录 |
| C5 合并事务与恢复 | [scopes.rs L91](../source/desktop/src/scopes.rs#L91) 名为词库范围，实际还备份方案、设置、快捷键、历史和输出配置。[lib.rs L703](../source/desktop/src/lib.rs#L703) 按改动类型选择日志恢复或重发旧配置，[programs.rs L464](../source/desktop/src/programs.rs#L464) 再组织一次，[themes.rs L397](../source/desktop/src/themes.rs#L397) 失败时只尝试切回主题。把写入清单、提交、恢复及通知收回 `Store`，由同一清单决定写哪些文件和恢复哪些文件。词库范围只处理范围。保留各类资源独立的准备过程 |
| C6 合并冲突判断的公共步骤 | [lexicon.rs L112](../source/desktop/src/lexicon.rs#L112) 按编码比较，[scopes.rs L54](../source/desktop/src/scopes.rs#L54) 按受影响数据比较，[programs.rs L489](../source/desktop/src/programs.rs#L489) 按整本方案目录比较，[themes.rs L418](../source/desktop/src/themes.rs#L418) 比较前后两个主题。整本比较可能因另一方案变化而拒绝撤销。统一持锁重读、比较、写入及成功后弹出历史的流程，保留各类操作实际依赖的数据范围。撤销涉及激活项时一并校验它 |
| C7 分离读取缺失和文件损坏 | [lib.rs L344](../source/desktop/src/lib.rs#L344) 把缺失、超限和解析失败都变成空值。[collections.rs L268](../source/desktop/src/collections.rs#L268)、[lexicon.rs L100](../source/desktop/src/lexicon.rs#L100) 在部分读取失败后返回默认内容。[programs.rs L393](../source/desktop/src/programs.rs#L393) 已能区分不存在和读坏。写入前复用后一种语义，避免后续保存把未能读取的个人内容当空数据覆盖。这是静态风险，未确认发生过数据丢失 |
| C8 删除无消费者的运行字段 | [lib.rs L548](../source/desktop/src/lib.rs#L548) 把所有设置写进 `input.conf`，包含界面语言、麦克风选择及换键源字符串。[config.rs L76](../source/core/src/config.rs#L76) 只消费一部分。`Options.paired` 只见定义、默认值和赋值，实际开关由平台读取。按消费者发布，删除无用途的核心字段。保留 `applications.conf`、快捷键文件等派生结果，保证平台无须运行设置程序 |
| C9 减少无关设置触发输入更新 | [lib.rs L543](../source/desktop/src/lib.rs#L543) 任意设置变化都能重写输入配置并更新时间戳。[config.rs L28](../source/core/src/config.rs#L28) 将 `generation` 纳入选项相等性，[session.rs L432](../source/core/src/session.rs#L432) 新一轮输入可重开上下文。只在实际输入内容变化时推进输入版本。没有测量延迟，也不能据此断言每次都重启进程 |
| C10 收回短语重复解析 | [lexicon.rs L7](../source/desktop/src/lexicon.rs#L7)、[collections.rs L14](../source/desktop/src/collections.rs#L14)、[collections.rs L258](../source/desktop/src/collections.rs#L258)、[lib.rs L555](../source/desktop/src/lib.rs#L555)、[config.rs L8](../source/core/src/config.rs#L8) 多次在文本、映射、换行与竖线格式之间转换，重复规定 32 字节键、160 字节值和 500 条上限。将编解码和上限放到已有共享词条逻辑附近。保留编辑器行号错误、持锁逐条合并以及核心对外部文件的防御校验 |
| C11 删除被丢弃的权重计算 | [lexicon.rs L67](../source/desktop/src/lexicon.rs#L67) 解析并裁剪 `weight`，[collections.rs L121](../source/desktop/src/collections.rs#L121) 明确不保留权重。轻量词包导入可以识别三列格式并明示忽略权重，删除无消费者的赋值。需要真实词频时使用 Rime 词典路径。保留对不支持行的拒绝，不能把它们当成普通词条 |
| C12 保留备份、补丁及授权的差异 | [lib.rs L425](../source/desktop/src/lib.rs#L425) 是按授权导出，[lib.rs L790](../source/desktop/src/lib.rs#L790) 是完整设置分组替换，[inkflow-mcp.rs L187](../source/desktop/src/bin/inkflow-mcp.rs#L187) 是局部修改。设置备份并不包含个人方案目录、主题源码和学习库。明确导出范围，不把“完整设置”扩大成全部个人数据，不能为统一接口把私有内容塞进 MCP |

**权限是边界，不能随代码一起合并。** [inkflow-mcp.rs L196](../source/desktop/src/bin/inkflow-mcp.rs#L196) 的通用工具已经能列出、读取、预览、写入、切换及移除个人方案。当前实现中，Rime 方案与 Lua 脚本随 MCP 服务开启，主题、普通设置和词库仍分别授权。[programs.rs L607](../source/desktop/src/programs.rs#L607) 在锁外编译后再次检查权限、资源和版本，这一步有实际作用。`preview_token` 证明请求参数一致，不能据此推断用户亲自阅读了预览。

## D　Rune、主题管理和渲染

### D1　Windows 有两条主题导入和激活路径　·　已确认冲突

- 设置中心和 MCP 走 [themes.rs L56](../source/desktop/src/themes.rs#L56) 的 `unpack`、[themes.rs L355](../source/desktop/src/themes.rs#L355) 的 `switch_theme`，通过 `Store` 持锁校验，选择时维护 `active` 和 `selection.json`。
- 已删除的 Theme.ps1 直接调用 Panel。[main.rs L66](../source/windows/panel/main.rs#L66) 又拆一次主题包、验证、创建目录并写文件。[main.rs L119](../source/windows/panel/main.rs#L119) 单独写 `active` 和通知文件，没有经过同一把 Store 锁，也没有同步 `selection.json`。此时运行选择与保存选择可能不同。Linux 的 [inkflow-config.rs L26](../source/desktop/src/bin/inkflow-config.rs#L26) 确实有恢复时读取 `selection.json` 的路径，不能把这个文件当死数据删掉。

**合并到 Store**。保留命令行按指定 ID 导入、禁止覆盖、列出和选择的能力。让命令行调用同一份本地管理代码，Panel 保留加载、校验渲染和绘制。删除 Panel 的独立发布与激活实现。Windows 构建当前只打包 Settings、MCP 等程序，不能假定 Linux 的配置命令已经随 Windows 发货。

### D2　默认主题的定制重现了双拼的问题

[themes.rs L216](../source/desktop/src/themes.rs#L216) 的 `style` 同时修改 manifest 和替换 [nocturne 源码中的两段字符串](../themes/nocturne/index.tsx#L4)。只要主题作者调整空格或变量写法，字符串替换就可能不发生，而清单依然显示已经改过。[mod.rs L328](../source/desktop/src/settings/mod.rs#L328) 会搜索相同主题并复用，[inkflow-mcp.rs L312](../source/desktop/src/bin/inkflow-mcp.rs#L312) 的 `theme_style` 单独走创建路径。

**删除对 TSX 源文本的字符串替换和专用 AI 写入分支**。如果保留面向人的简便样式选择，让它修改默认主题明确读取的同一份参数或选择预设，统一调用主题发布。AI 通过 `theme_read` 和 `theme_apply` 改主题。保留默认主题本身，普通主题无需支持这几个专有选项。

| 编号与裁决 | 定位、影响和处理边界 |
| --- | --- |
| D3 合并主题包规则 | [themes.rs L12](../source/desktop/src/themes.rs#L12)、[theme.rs L65](../source/ui/src/theme.rs#L65)、[theme.rs L95](../source/ui/src/theme.rs#L95)、[theme.rs L148](../source/ui/src/theme.rs#L148) 重写 ID、模块名、清单长度、文件数量、单文件和总字节限制。像已共用的 [assets.rs L1](../source/ui/src/assets.rs#L1) 一样共用纯规则。保留导入校验和热加载校验，磁盘文件可以被用户直接修改 |
| D4 删除只有写入的快照 | [themes.rs L392](../source/desktop/src/themes.rs#L392) 另写 `applied/<id>.json`，[mod.rs L343](../source/desktop/src/settings/mod.rs#L343) 写 `night.json`，仓库中未定位到相应读取。[themes.rs L155](../source/desktop/src/themes.rs#L155) 实际读运行目录或 `themes/<id>.json`，[manage.py L230](../source/linux/installer/manage.py#L230) 保留运行主题目录。停止写无消费者的两份文件，保留可恢复的源码、运行副本和选择记录，不清理旧文件 |
| D5 删除为旧版本专写的序列化 | [themes.rs L105](../source/desktop/src/themes.rs#L105) 的 `quoted` 明示复刻 v0.13 Python 字符转义，供主题修订值使用。采用当前固定序列化方法，继续覆盖源码和图片。旧撤销记录若指纹不匹配就拒绝覆盖，不双算、不改写历史 |
| D6 合并列表与加载的重复工作 | [themes.rs L183](../source/desktop/src/themes.rs#L183) 为取显示名逐个走 `files`，包含图片加载、编码和校验。[mod.rs L335](../source/desktop/src/settings/mod.rs#L335) 查找已有样式时再读。枚举只读必要元数据，发布与执行前保留完整验证。列表需区分可发现与已通过校验 |
| D7 合并候选数量约束 | [theme.rs L280](../source/ui/src/theme.rs#L280) 的通用校验仅遍历 1 至 5 项，[studio.rs L20](../source/ui/src/studio.rs#L20) 和 [session.rs L157](../source/core/src/session.rs#L157) 支持到 9 项。让原有校验读取实际范围，避免“通过”暗示已覆盖展开页。无需再建主题测试框架 |
| D8 保留一套运行时和生成绑定 | [generate.py L347](../source/bindings/generate.py#L347) 同时生成 Rust、TS、类型与接口数据。[join.rs L439](../source/ui/src/join.rs#L439) 负责布局和命中，[surface.rs L1](../source/ui/src/surface.rs#L1) 负责绘制，[main.rs L1](../source/windows/panel/main.rs#L1) 已复用这些代码。生成物、不同主题作品及各后端绘制不计作重复开发。[theme.rs L358](../source/ui/src/theme.rs#L358) 的同主题失败保留成功版、跨主题失败切安全主题必须保留 |

## E　Linux、Windows 和跨平台输入

### E1　统一应用标识，修正语言规则与词库范围的分歧　·　高影响

用合成应用 `editor.exe` 举例。[preferences.cpp L68](../source/windows/tsf/preferences.cpp#L68) 取进程名、小写化并去掉 `.exe`，[preferences.cpp L112](../source/windows/tsf/preferences.cpp#L112) 查语言规则时却查 `editor` 和 `editor.exe` 两种写法。[tip.cpp L602](../source/windows/tsf/tip.cpp#L602) 通过管道传入的是 `editor`，[server.rs L69](../source/windows/host/server.rs#L69) 将它交给 `Session.focus`。[config.rs L223](../source/core/src/config.rs#L223) 的词库掩码只精确查一次，[pack.rs L15](../source/core/src/pack.rs#L15) 允许 ID 带点。

因此，若用户把语言规则和词库范围都填成 `editor.exe`，语言规则可以命中，同名范围词库却可能落空。[scopes.rs L185](../source/desktop/src/scopes.rs#L185) 的合成试打还允许传入完整名称，无法证明 TSF 实际报出的 ID 相同。**选择唯一的 Windows 规范 ID**，在设置、MCP、试打、应用规则、语言记忆和词包使用同一表达，移除双查。Linux 保留桌面应用 ID 及其中的点号，不能全平台统一去后缀。未知应用仅使用全局词包。

### E2–E9　平台接收事件，共享层解释操作

| 编号与裁决 | 证据及用户可见影响 | 合并到哪里、留下什么 |
| --- | --- | --- |
| E2 合并路径和数字放行规则 | [inkflow.cpp L1430](../source/linux/plugin/inkflow.cpp#L1430) 和 [engine.cpp L315](../source/linux/ibus/engine.cpp#L315) 各存路径、波浪号和数字状态，两处写出相同的 `.-:/%` 分隔符及退格判断 | 沿用 Linux 共享头文件做法，复用一个判断及状态重置函数。系统事件放行、成对符号跳过和按键反馈留给各前端。Windows 已在 [mod.rs L8](../source/windows/desktop/mod.rs#L8) 移除不支持的字段 |
| E3 合并成对符号决策 | [inkflow.cpp L1019](../source/linux/plugin/inkflow.cpp#L1019) 和 [wire.rs L112](../source/windows/ipc/wire.rs#L112) 各维护同样九组符号。Windows 在序列化回复时直接改提交文本。[session.rs L336](../source/core/src/session.rs#L336) 还需推进引号状态 | Rime 负责将按键转换成标点，核心只用一份开闭表和配对意图。平台先明确光标能力，再执行提交、光标移动或临时预编辑。序列化函数只编码结果。无痕、特殊字段和无法可靠控制光标时保留限制 |
| E4 统一选第二、第三候选的语义 | [inkflow.cpp L1341](../source/linux/plugin/inkflow.cpp#L1341) 与 [engine.cpp L296](../source/linux/ibus/engine.cpp#L296) 检查行数后发 `PICK`。[preferences.cpp L187](../source/windows/tsf/preferences.cpp#L187) 直接映射为字符 2 和 3。[session.rs L483](../source/core/src/session.rs#L483) 在候选不足或工具态下可能继续将数字交给 Rime | 三端统一发送可见行选择意图，带令牌核验。行不存在时不插入数字。保留实体数字键作为输入工具内容的能力 |
| E5 合并删除确认和动作能力 | [inkflow.cpp L1353](../source/linux/plugin/inkflow.cpp#L1353) 与 [tip.cpp L586](../source/windows/tsf/tip.cpp#L586) 各做 2.5 秒确认。Linux 先用行操作掩码判断，Windows 回复 [wire.rs L126](../source/windows/ipc/wire.rs#L126) 未携带该掩码，可能提示确认后才被 [session.rs L417](../source/core/src/session.rs#L417) 拒绝 | 共享操作是否可用和确认失效规则。平台负责提示、计时和焦点失效。核心仍根据令牌、行号与动作复核，绝不删最后一道检查 |
| E6 合并切换语言时的组合处置 | [inkflow.cpp L1191](../source/linux/plugin/inkflow.cpp#L1191)、[engine.cpp L249](../source/linux/ibus/engine.cpp#L249)、[tip.cpp L428](../source/windows/tsf/tip.cpp#L428) 分别解释 `finish`、`cancel` 和原码提交。[session.rs L405](../source/core/src/session.rs#L405) 已有原码提交动作 | 统一从设置到核心动作的映射。平台保留确认当前编辑目标、结束预编辑、提交和取消的时机，尤其不能跨焦点补交 |
| E7 合并语言记忆策略 | [applications.h L115](../source/linux/plugin/applications.h#L115)、[preferences.cpp L103](../source/windows/tsf/preferences.cpp#L103) 分别解释应用规则、`-native`、记忆、默认语言和 256 条淘汰。Linux 主要随 `applications.conf` 刷新记忆，Windows 在策略变化时重读 | 共享优先级和记忆上限，通用设置只解释一次。保留平台提取进程名、终端识别、密码和只读判定、系统输入范围。不要让一套通用判断放宽任一平台的敏感字段保护 |
| E8 合并快捷键及能力声明 | [lib.rs L60](../source/desktop/src/lib.rs#L60) 过滤 Windows 注册表，[pages.rs L225](../source/desktop/src/settings/pages.rs#L225) 和 [pages.rs L475](../source/desktop/src/settings/pages.rs#L475) 在 IBus 页面另外隐藏部分操作，[lib.rs L425](../source/desktop/src/lib.rs#L425) 的参数说明按注册表和授权枚举。IBus 下界面隐藏不代表 MCP 同步隐藏 | 用同一份前端能力信息约束界面、说明、写入和运行发布。[keymap.h L18](../source/linux/plugin/keymap.h#L18) 已共用文件读取。保留 Fcitx 保留键、IBus 的 XKB、Windows 的 VK 解析。[health.rs L8](../source/desktop/src/health.rs#L8) 的提前提示与 [shortcuts.h L25](../source/linux/plugin/shortcuts.h#L25) 实时避让都需要 |
| E9 统一默认值及缺配置行为 | [默认快捷键](../app/shortcuts.conf) 由 Store 读取，Linux 在缺运行文件时另读默认表，[keys.h L14](../source/windows/tsf/keys.h#L14) 与 [preferences.cpp L195](../source/windows/tsf/preferences.cpp#L195) 还有硬编码组合。[mod.rs L110](../source/windows/desktop/mod.rs#L110) 仅按文件存在或部分 Rime 字段比较决定初始化。默认内置且无换键时，缺 `input.conf` 也可能不触发发布 | 初始化复用 Store 的运行文件生成逻辑，明确区分缺配置与用户禁用快捷键。保留故障时安全的基本按键处理，删除重复的可配置快捷键默认决策。不要把每次启动都变成覆盖个人设置 |

### E10　按职责缩小大文件

[inkflow.cpp L205](../source/linux/plugin/inkflow.cpp#L205) 的 Engine 同时连接 Fcitx、维护候选窗进程、传送帧、处理语音、撤回重选、标点、应用策略和事件。[tip.cpp L132](../source/windows/tsf/tip.cpp#L132) 也交织 COM 编辑、焦点、热键、语音和候选动作。最有价值的拆分就是移走上表中的重复决策。**不以文件长度为理由重建平台框架**。保留 Fcitx 的 surrounding text 校验和重选保护、IBus 的原生候选窗、TSF 编辑锁与选区校验。它们各自决定能否向目标应用安全提交文字。

## F　进程、协议、语音和声音

| 编号与裁决 | 证据与边界 |
| --- | --- |
| F1 分开学习、个人代码和无痕三个概念 | [config.rs L334](../source/core/src/config.rs#L334) 的 `prepare(personal_allowed)` 实际只约束学习，没有像 [session.rs L424](../source/core/src/session.rs#L424) 那样清除个人方案。[inkflow.cpp L1735](../source/linux/plugin/inkflow.cpp#L1735) 传 `!privateMode`，[engine.cpp L479](../source/linux/ibus/engine.cpp#L479) 固定传 false。预热仍可能加载个人脚本或准备一份稍后用不到的上下文。预热与实际打开共用一次策略计算，显式区分普通只读、个人方案隔离试打及无痕。这里没有证据显示真实无痕按键发给了个人 Lua |
| F2 去掉真实配置下的隐式模拟输入 | [main.rs L57](../source/windows/host/main.rs#L57) 在普通启动中先 `prepare(true)`，再向会话发送一个 `n` 并清空。个人方案的处理器可以看到这次合成输入。保留在接收限时 TSF 请求前准备引擎的需求。若必须模拟首键，使用隔离上下文，避免改变真实方案的运行状态。`--check` 的显式合成回放另有用途 |
| F3 合并协议常量 | [input.h L9](../source/core/input.h#L9) 和 [session.rs L15](../source/core/src/session.rs#L15) 分别写动作编号，[rime.rs L283](../source/core/src/rime.rs#L283) 与 [main.cpp L117](../source/rime/main.cpp#L117) 分别写工作进程操作码。[client.h L8](../source/windows/ipc/client.h#L8)、[wire.rs L3](../source/windows/ipc/wire.rs#L3)、[reply.h L23](../source/windows/ipc/reply.h#L23) 分别写声音事件号、帧头和长度。每种协议只维护一份常量及字段约定，保留两端解析和拒绝异常消息的逻辑。Linux 借用 UTF-8、Windows UTF-16 和 Rime 工作进程协议各有用途 |
| F4 合并渲染边界常量 | [join.rs L7](../source/ui/src/join.rs#L7)、[inkflow.cpp L53](../source/linux/plugin/inkflow.cpp#L53)、[extension.js L14](../source/linux/extension/extension.js#L14)、[render.cpp L70](../source/windows/ipc/render.cpp#L70) 各写 1152 × 384、缓冲区或命中带上限。共用尺寸和上限来源，留住 GNOME 各帧序号、共享内存校验和 Windows 管道长度校验。[server.rs L11](../source/windows/panel/server.rs#L11) 只收可视内容的分离设计应保留 |
| F5 删除未接入的路由草案 | [placement.js L3](../source/linux/extension/placement.js#L3) 的 `chooseRoute` 列出多种显示路径，仓库内未见调用。[extension.js L10](../source/linux/extension/extension.js#L10) 仅导入 `place` 和 `stageRect`。删除孤立选择函数及过时说明，保留真实坐标转换和屏幕边缘处理。不要据此把草案里的后端写成已支持 |
| F6 合并听写触发状态 | [client.h L13](../source/voice/client.h#L13) 已共用长按时间、子进程、释放和最终结果门禁，[inkflow.cpp L1476](../source/linux/plugin/inkflow.cpp#L1476)、[engine.cpp L351](../source/linux/ibus/engine.cpp#L351)、[tip.cpp L685](../source/windows/tsf/tip.cpp#L685) 仍分别判断单独长按、组合取消、免提点按和松开。将相同状态转换放到现有 C++ 公共客户端附近，计时器、物理键、焦点所有者及文本提交留给系统。不要重复实现识别器 |
| F7 合并语音配置解释 | [devices.rs L8](../source/voice/src/devices.rs#L8) 自行拼接设置目录并读取 `settings.json`，[main.rs L262](../source/voice/src/main.rs#L262) 逐一解释字符串和缺省值，[registry.json L17](../source/desktop/src/registry.json#L17) 与 [lib.rs L841](../source/desktop/src/lib.rs#L841) 同时决定开关和快捷键。共用路径及本地配置解析规则，保留录音前再次检查。设置页 [voice.rs L50](../source/desktop/src/settings/voice.rs#L50) 的试说电平和错误展示与正式听写共用识别进程，试说不能上屏 |
| F8 合并声音标识，保留不同音频职责 | [registry.json L68](../source/desktop/src/registry.json#L68) 维护五种素材的 ID 和名称，[lib.rs L50](../source/sound/src/lib.rs#L50) 再映射成内部录音，默认 `paw` 由通配分支处理。用一份明确映射区分合法默认和未知值。设置预听与输入已复用 `Config::set` 和播放器。声学识别、录音提示、按键音虽都涉及音频，不能据此合并进一个常驻服务 |
| F9 合并语言判断规则 | [locale.rs L14](../source/desktop/src/locale.rs#L14)、[applications.h L20](../source/linux/plugin/applications.h#L20)、[manage.py L30](../source/linux/installer/manage.py#L30) 与 [preferences.cpp L95](../source/windows/tsf/preferences.cpp#L95) 维护环境变量、繁体地域或 Windows 语言编号。Rust 拆分子标签，Linux 其他实现以精确值或前缀判断。统一规则和已解析的界面语言，安装器仍应能独立运作。界面语言和上屏繁简继续分开 |
| F10 保留平台监控与进程隔离 | [health.h L1](../source/linux/plugin/health.h#L1) 汇总时间，[health.rs L154](../source/desktop/src/health.rs#L154) 读取桌面状态，[health.rs L1](../source/windows/desktop/health.rs#L1) 只查询当前会话端点。不要伪造跨平台等价状态。[server.rs L41](../source/windows/host/server.rs#L41) 维护输入会话，[server.rs L43](../source/windows/panel/server.rs#L43) 管绘制，[main.cpp L80](../source/rime/main.cpp#L80) 管引擎。可以共用监听及错误规范，不能为了少一个进程把主题脚本放进 TSF 或把 AI 调用放到逐键路径 |

## G　构建、安装、测试资产和文档

### G1　Windows ZIP 安装清单已经分叉　·　发布阻断风险

[Windows 指南](../source/windows/README.md#L20) 明确给出解压后运行 `Install.ps1` 的安装方式。[package.py L87](../source/windows/package.py#L87) 至打包结束没有向暂存目录放入 `app`。[Install.ps1 L6](../source/windows/installer/Install.ps1#L6) 将 `app` 列为必需项，然后逐项检查。按当前脚本从空目录生成并解压 ZIP，在符合安装前置条件时会在这里触发 `Missing app`。[Uninstall.ps1 L33](../source/windows/installer/Uninstall.ps1#L33) 又手写同一份目录清单。

[verify.py L15](../source/windows/release/verify.py#L15) 的必备文件中没有这一项，Test-Installer.ps1 L13 走的是 Setup 可执行文件。[InkFlow.nsi L137](../source/windows/installer/InkFlow.nsi#L137) 从暂存目录装载，不能把脚本版的问题推断到 Setup 版。这里依据源码判断，未实机安装。

**处理**　Windows 的快捷键默认值已由 [lib.rs L75](../source/desktop/src/lib.rs#L75) 在编译时嵌入。未找到需要运行时 `app` 目录的 Windows 消费者。删除脚本中无依据的强制项，安装与卸载从同一份实际发布清单生成，明确排除测试工具和仅属于 ZIP 的脚本。复用 [package.py L49](../source/windows/package.py#L49) 按已知文件生成移除指令的做法，避免按顶层目录递归删除用户后来放进去的内容。若产品只分发 Setup，才考虑整体下线手动安装脚本和指南中的对应说明。

### G2–G9　减少需要人手同步的清单

| 编号与裁决 | 源码依据和建议 |
| --- | --- |
| G2 合并随包主题清单 | [themes.rs L7](../source/desktop/src/themes.rs#L7)、[package.sh L40](../source/linux/package.sh#L40)、[package.py L114](../source/windows/package.py#L114)、现有检查脚本 各列 17 个内置主题。两个打包器还单独处理 glass 的 `palette.ts` 和 whale 的 PNG。用一份随包 ID 和允许文件声明驱动打包、设置列表和通用枚举。Windows 额外示例 moonrise 单独标记。工作区的 neko、snownight 没有由此自动成为发行主题，不应全目录打包 |
| G3 合并版本与工具链来源 | [pins.json L2](../source/pins.json#L2)、[Cargo.toml L7](../source/Cargo.toml#L7)、[manage.py L25](../source/linux/installer/manage.py#L25)、[manage.py L160](../source/linux/installer/manage.py#L160) 和 [manage.py L496](../source/linux/installer/manage.py#L496) 分别写 Linux 版本。Rust 工具链又写在 [cache.sh L19](../source/linux/cache.sh#L19)、[build.sh L29](../source/linux/build.sh#L29)、[build.ps1 L44](../source/windows/build.ps1#L44)、[generate.py L293](../source/bindings/generate.py#L293)、[engine.py L108](../source/engine.py#L108) 和 [CI](../.github/workflows/windows.yml#L50)。同一发行线只维护一份版本和工具链。Windows 的 [version.json L2](../source/windows/version.json#L2) 是独立预览发行线，应与自身标签及文件版本一致 |
| G4 合并产物清单，保留构建层次 | [根构建脚本](../build.sh#L8)、[build.sh L35](../source/linux/build.sh#L35)、[package.sh L21](../source/linux/package.sh#L21) 分别维护生成、复制和入包的二进制集合。[build.ps1 L53](../source/windows/build.ps1#L53) 和 [package.py L87](../source/windows/package.py#L87) 也分别列工具名。让每个平台的复制和打包读取同一份产物清单。保留 Linux 局部构建不更新根 `lib`、可选 IBus、CPU 优化版本和 Windows 分离的 Cargo 输出目录 |
| G5 删除旧版本专用升级决策，保留数据保护 | [manage.py L210](../source/linux/installer/manage.py#L210) 写死旧版本名单，[manage.py L228](../source/linux/installer/manage.py#L228) 复制整棵旧主题目录覆盖新包，可能使同名内置主题仍是旧代码。区分用户自有主题、编辑过的内置副本与随包文件。无法确认归属时保留原件并明确提示，不能按目录名判断用户从未改过。保留安装事务、失败恢复和卸载保护 |
| G6 划清构建缓存和用户部署目录 | [prepare.py L21](../source/prepare.py#L21) 管理 Rune 与 PsychoScript 源码，[engine.py L98](../source/engine.py#L98) 调度 Rime 和语音资源，[prepare.py L121](../source/rime/prepare.py#L121) 依据平台与构建输入做缓存。它们准备的对象不同，不能简单删除两个脚本。可复用路径解析和归档校验。Windows 与 Linux 的 Rime 依赖和本地产物不同，保留按平台准备，不能跨平台复制编译词典 |
| G7 删除失去产品对象的专用检查 | pack_scope.py 已包含换键授权、五方案交换及导出断言。这些段落随 A1 退役后将失去验证对象。按仓库约定，用户明确要求调整测试时再移除这些段落，保留词包范围、冲突和隐私相关场景。check.sh 的固定按键是独立的预期值，若从被检查的转换表反向生成，错误也会跟着通过 |
| G8 保留不同层次的验证入口 | quality.sh 经 [quality.rs L8](../source/core/examples/quality.rs#L8) 使用共享会话，测到的是包含宿主处理的可见候选。compare.sh 比较构建，IBus 脚本 经过平台。核对单个规则时按问题选一条路径。不要把它们串成每次改动都要执行的流程，也不要把会话结果称为纯引擎排序 |
| G9 合并状态说明和待办来源 | [目标](../docs/GOALS.md#L99)、[产品定位](../docs/PRODUCT.md#L84)、[架构计划](plan.md#L66)、[清单](todo.md#L18) 和 [使用指南](../docs/GUIDE.md#L52) 都在描述当前能力或顺序。旧的 [功能对照](../other.md#L9) 仍按全拼描述独立词库，和当前预编辑读音路径不同。目标只描述结果，使用指南描述实际入口，计划只记录架构决策，清单只跟踪已决定的工作。保留历史验证条件和个人想法，不从想法集自动派生功能 |

## 收敛后的职责分工

| 如果用户想改…… | 唯一负责的地方 | InkFlow 的配合工作 |
| --- | --- | --- |
| 双拼、零声母、辅助码、简拼、拼写纠错 | Rime 方案的拼写和分段规则 | 提供模板、合成试打、部署、选择与撤销 |
| 词典、混输、排序、过滤、语言类工具 | Rime 方案、词典及 Lua | 提供默认质量方案、受控加载、权限、故障隔离 |
| “这个缩写始终直接上屏”“只让指定应用看到这份词包” | InkFlow 决定显式直出和生效范围，普通语言排序交给 Rime | 保留作用域、用户私有数据、无痕及可解释的候选来源，禁止双重注入 |
| 快捷键、选中候选、翻页、切换语言 | InkFlow 共享会话决定宿主动作，方案决定输入规则 | 平台识别实体按键、确认焦点、操作选区并提交。每个事件只有一个最终处理者 |
| 颜色、动效、字体、候选布局和点击形状 | Rune 主题与 SDK | 宿主测量、提供候选、校验布局、发布及恢复。主题不能改实际选词目标 |
| 修改方案或主题、预览、启用、撤销 | Store 是发布者，MCP 和设置中心是入口 | 授权按资源区分。AI 不进入日常按键路径，不增加另一套插件或聊天系统 |
| 麦克风、听写、按键反馈、桌面窗口 | 已有语音、声音及平台模块 | 共享相同决策，保留各自的系统设备、窗口和隐私检查 |

### 什么时候可以停下这次整理

**若现在只做一件事，先把双拼定制统一到个人方案。** 以“把小鹤 K、L 对调”为例，AI 能读到实际采用的方案，在同一份源码上改拼写和显示，预览和日常输入使用同一套编码，撤销能恢复原方案。词库试打能指出自己使用的方案，无痕仍隔离个人代码。做完这件事，无需再开发一个专用的零声母、模糊音或排序编辑器。

其余条目按触发条件处理。G1 应在下一次 Windows ZIP 发布前解决。B1、C1、D1、E1 和 F1 直接影响候选、学习、主题选择、范围或代码加载，优先于整理常量和文件布局。纯维护项在改到相应模块时顺带收敛。**审计编号用于定位证据，不等于需要逐项立项的开发清单。**

判断新需求时，先确定它能否通过现有 Rime 源码、Rune 主题或已有 Store 设置完成。能完成就交付一份可读、可部署、可撤销的定制内容。只有实际缺少宿主能力时，才改 InkFlow 本体，并同时指出哪个现有决策入口将被取代。

## 审计口径与局限

- 查阅工作区文件清单与相关文档，按配置写入、发布、逐键读取、选择提交、恢复、打包的调用关系交叉检索，并用连续代码片段比对辅助定位。范围涵盖核心、Rime、桌面与 MCP、SDK 与内置主题、Fcitx5、IBus、GNOME Shell、Windows TSF／Host／Panel、语音、声音、安装、发布、CI 和现有检查入口。
- 已区分可直接对照的重复实现、可能触发的行为差异、没有定位到消费者的代码和设计取舍。没有对第三方依赖内部、二进制、词典每个条目、模型、图片和每个主题的美术内容做同源性鉴定。生成文件只追溯生成源。未发现调用只表示本仓库当前可见范围，不能证明外部工具从不使用。
- 本次仅撰写审计文档。未编译、运行测试、安装、切换输入法、操作用户配置或执行个人脚本。历史结果以[已有验证记录](../docs/VERIFICATION.md)为准。未直接测量时间、磁盘节省或实机故障，不能将静态推断写成已经复现的故障。
