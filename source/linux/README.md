# InkFlow · Linux 桌面版

[构建入口](#从源码重新构建) · [构建缓存](#构建缓存) · [离线构建和绑定](#仓库构建与绑定维护) · [配置与 MCP](../README.md#配置与-mcp)

## 会话、按键与插件任务

Fcitx5 与 IBus 通过 [同一套规则](../core/actions.h)选择命名动作和应用策略，使用 [共用任务客户端](../plugins/client.h) 和 [XKB 草稿适配](plugin/review.h)。C ABI 的上屏、直通和语言变化通知接收来源 InkSession，失焦时调用 ink_blur。旧焦点的通知不会让订阅切回原应用。

Fcitx5 在同步提交返回后重新核对上下文和代次。IBus 在引擎复用时重新绑定焦点 ID，任务只使用系统辅助文字。动作脚本读取 [target](../../plugins/README.md#判断当前输入框的能力) 选择输出方式。客户端没有报告光标位置时，不能保证检测同一框内的所有光标移动。部署时同时更新核心、原生入口、插件进程和管理工具。

## Language · 语言 · 語言

- 输入习惯 → 界面语言、中文输出。使用内置繁体输出时请关闭 Fcitx5 额外的简繁过滤器，以免二次转换。
- 輸入習慣 → 介面語言、中文輸出。選擇「繁體」後重新輸入拼音即可看到繁體候選。
- Input → Interface language or Chinese output. Select Traditional to show and commit traditional characters. English mode is unchanged.

## IBus 原生接入（预览）

[IBus 引擎](ibus/engine.cpp) 由 IBus 守护进程按需启动，动态链接系统 libibus-1.0（LGPL-2.1+，见 [许可](../../licenses/IBus-copyright)）和已有的 libxkbcommon。它独立调用 [C ABI](../core/input.h)，与 Fcitx5 共用[应用策略](plugin/applications.h)和[快捷键文件解析](plugin/keymap.h)。解码、调序、数字选词和上屏均由原来的 Rust 会话处理。使用方法和差异见 [IBus 预览](../../docs/GUIDE.md#ibus-预览)。

- 每个引擎实例持有一个会话。同一实例可被 IBus 交给不同输入框。焦点、字段类型变化或停用时丢弃组词，用 `IBUS_ENGINE_PREEDIT_CLEAR` 避免失焦上屏。将 UTF-8 字节偏移换成字符位置后发布预编辑。只在客户端提供程序名时匹配应用规则。
- 原生 LookupTable 只显示核心当前页。IBus 的 CandidateClicked 未携带输入上下文和候选页令牌，当前忽略这条消息，避免延迟点击选中另一页。快捷键选第二或第三项仍校验当前页令牌。
- `install.sh --ibus` 生成用户数据目录下的 `inkflow/ibus/inkflow.xml` 和用户配置目录下的 `environment.d/90-inkflow-ibus.conf`，在原有 `IBUS_COMPONENT_PATH` 或系统组件路径后追加本目录。清理可识别的 IBus 用户注册缓存，由重新登录后的守护进程重建。系统组件、Fcitx5 配置和 GNOME 扩展保持原状。

## Fcitx5 一次按键如何上屏

1. [Fcitx5 插件](plugin/inkflow.cpp) 根据输入框、应用规则和快捷键处理按键，向 [Rust 核心](../core/src/session.rs) 发送输入事件。
2. Rust 会话把按键传给随包的 `inkflow-rime`。[Lua 译码器](../rime/inkflow_entries.lua)将匹配的词库条目和快捷短语送入 Rime 菜单。Rime 返回预编辑、当前候选页、高亮位置和提交结果。
3. 选择系统候选时，由 Fcitx5 展示。自绘模式下，[Rune 面板](../ui/src/main.rs) 绘制当前页，[GNOME 扩展](extension/extension.js) 定位并转发点击。
4. 插件与核心校验焦点、视图和候选令牌后，按引擎下标选词。正文由 Fcitx5 提交给应用。

## 模块与依赖

- Fcitx5 与 IBus 共用功能插件进程 `lib/inkflow-plugins` 和[音频设备进程](../voice/README.md)。安装包内 `lib/workers/` 包含可执行文件及 CPU 动态库，`resources/voice/` 包含 X-ASR 模型。两者解压后合计约 193 MiB。安装前请保留至少 512 MiB 空间。默认通过 ALSA 录音，听写中的临时文字只在浮层显示。Fcitx5 可绘制 Rune 任务视图，IBus 使用系统辅助文本。Ubuntu 的 PipeWire 或 PulseAudio 桌面使用 `pulseaudio-utils` 提供的 pactl、parec 和 paplay 选择指定输入设备、临时静音和播放提示音。

- [Rime 构建脚本](../rime/prepare.py) 使用固定版本的 Ubuntu 26.04 amd64 软件包和雾凇拼音源码。需要 g++、dpkg-deb 和 Python。构建只解包依赖，无须安装系统 Rime。运行库和许可声明随 `resources/rime/` 分发。
- [Fcitx5 的 InputMethodEngineV3](https://github.com/fcitx/fcitx5/blob/5.1.19/src/lib/fcitx/inputmethodengine.h) 负责子模式标签和预编辑点击。仅把可映射到原始拼音的 ASCII 位置发送给核心。`INK_CARET` 用 `row` 传原始字母偏移，复用令牌校验。`*-native` 规则只覆盖该应用的候选窗。
- [Rune](https://github.com/anomalyco/rune/tree/fe9b5cfd5409a32d66958d3ecad4645197ae2c75/crates/rune-text) 提供文字测量。长行截断采用二分查找，保留完整候选供详情和上屏使用。CPU 与 GPU 共用同一排版路径。
- `installer/manage.py` 按框架核对安装标记。Fcitx5 检查安装目录、扩展、插件、输入法和应用入口，IBus 检查安装目录和应用入口，并单独核对注册文件与环境配置。同版本重装时备份原主题，只恢复与随包主题不重名的目录，重新发布运行配置。安装期异常会触发恢复。配置写入依赖原子替换，多文件升级不能抵抗断电。
- `InkFrame.tool` 表示由宿主快捷键发起的日期、计算、Unicode 或拆字输入。翻译器来自随包 Rime 方案。
- `runtime.conf` 的 `renderer` 接受 auto（默认）、native、cpu、gpu，单应用 `rule.<id>=native` 走原生列表。切换时释放上一套画面和 IPC。卸载插件时直接回收子进程，避免重新启用已停止的 Fcitx5 事件循环。
- `core/src/config.rs` 读取 Store 发布的 `input.conf`。切换方案在下次组词生效。
- `core/input.h` 和 Rust 帧支持每页 1 至 32 项。IBus 的系统候选表最多 16 项。候选点击须同时验证焦点、令牌和当前页行号。
- `desktop/src/lexicon.rs` 保存快捷短语。`inkflow-dict` 在隔离环境处理应用词库范围试打，不直接打开个人学习数据库。
- [设置中心](../desktop/src/settings/) 使用 Rune 原生控件。默认快捷键来自 [shortcuts.conf](../../app/shortcuts.conf)。Rust 配置层生成 runtime.conf 和 input.conf。插件使用 Fcitx5 Key 与 GlobalConfig 解析按键，保留系统全局绑定。
- [主题管理](../desktop/src/themes.rs) 按[随包清单](../themes.txt)列出内置主题，并负责导入、校验、发布与撤销。清单第一项[工坊](../../themes/workshop/)用于新建主题和恢复默认。
- `core/` 同时生成静态库和动态库。通过匿名管道连接 [Rime 工作进程](../rime/main.cpp)，进程只接收本机请求。
- 无痕与预览使用禁用用户词库的方案，启用学习时，内置方案在 `inkflow-user/rime/` 记录用户词频，个人方案使用 `inkflow-user/rime-learning/<learning_id>/`。关闭学习保留数据。
- `core/src/session.rs` 管理预编辑、局部选词、翻页和候选映射。繁简转换由 Rime 方案中的 OpenCC 过滤器处理。
- plugin/lookup.cpp 逐行使用同一输入核心，ui/src/studio.rs 使用同一套 Rune 界面项目和真实字体测量，返回 RGBA 和点击区域。
- `plugin/applications.h` 根据应用标识和字段类型选择输入模式。Fcitx5 从 `program()` 和 `capabilityFlags()` 取值，IBus 从焦点事件和输入用途取值。设置中心发布 `inkflow-studio/runtime.conf`，两个入口分别维护 `modes.conf` 中的应用语言记忆。重获焦点或字段类型变化时丢弃上一段预编辑和临时上下文。
- `plugin/inkflow.cpp` 管理 Fcitx5 焦点、按键、系统上屏和候选窗通信。
- 经 Fcitx5 的 IBus 前端输入时，在更新预编辑前记录当前行的插入位置。横向滚动时不跟随越界的拼音末尾。换行、缩放、切换输入框或结束组词时重新定位。
- 自动模式先启动 Rune CPU。主题有动画、声明需要 GPU 或 CPU 绘制失败时，渲染进程请求切换。新进程在独立缓冲区完成预热后接管当前页，旧进程退出。手动模式固定后端。
- ui/src/main.rs 是独立的 Rune 渲染进程。Fcitx5 经 SOCK_SEQPACKET 发送当前页，「Rune 静态」模式用 Rune 的 CpuPainter、Scene 和文字图集直接绘制，转换预乘 BGRA 为 RGBA。「Rune 动画」模式保留 GPU 离屏绘制和回读。两者都使用三个 memfd 槽位。D-Bus 传递文件描述符、帧号、锚点和点击区域。Shell 异步读出本帧并上传纹理。「系统候选」模式不启动渲染进程。
- [ui/src/theme.rs](../ui/src/theme.rs) 处理磁盘主题、试排、热替换与回退。ui/src/join.rs 将页面交给 Rune 布局和分发指针事件，组合原生交互区域和异形轮廓。ui/src/interaction.rs 把脚本命令和 Promise 连接到当前输入会话。ui/src/generated.rs 是本版已生成的绑定快照。[SDK](../../sdk/README.md) 包含 TypeScript 声明与运行时工具。[十一套内置主题](../../themes/)随程序安装。[日冕](../../docs/themes/eclipse.json)可单独导入。构建时嵌入 SDK 与[故障兜底界面](../../sdk/rescue/)，正常使用时从安装目录读取主题。
- extension/ 是正式 GNOME Shell 扩展，负责展示、定位和转发指针事件。Rune 处理控件交互，主题调用会话操作。Fcitx5 核对当前输入上下文、视图和引擎修订号后调用 commitString。
- Rune 与 PsychoScript 使用 pins.json 指定的提交。prepare.py 取对应 GitHub 源码归档，校验 Git 提交标识，将 Rune 清单中的 PsychoScript 依赖改为本地路径。仓库为 [Rune](https://github.com/anomalyco/rune) 与 [PsychoScript](https://github.com/anomalyco/psychoscript)。

## 更新桌面程序、CLI 和 MCP

安装目录默认为 `${XDG_DATA_HOME:-$HOME/.local/share}/inkflow`。CLI、MCP 和输入法工作进程各自加载程序文件，升级后的生效时机不同。

| 入口 | 从安装目录加载 | 更新后何时生效 |
| --- | --- | --- |
| Fcitx5 | `lib/libinkflow.so`、`lib/libinkflow_core.so` 和可用的硬件优化版本 | Fcitx5 重启后重新加载。面板与插件宿主由它按需启动 |
| 设置中心 | `lib/inkflow-settings` | 关闭已打开的设置窗口，再重新打开 |
| CLI | `inkflow` 指向 `lib/inkflow-cli` | 下一次执行命令时加载。安装目录之外能否直接使用 `inkflow` 取决于本机 PATH |
| MCP | `mcp.sh` 经 `scripts/mcp.sh` 启动 `lib/inkflow-mcp` | 在每个已连接的客户端重新连接服务或重启客户端。只重启 Fcitx5 不会替换这些进程 |

同一版本号可能对应不同的本地构建。判断客户端是否取得新接口，可对照它返回的 `project_sdk` 和实际加载的可执行文件。插件目录和资源在独立的 `inkflow-studio` 目录，详见[存储布局](../README.md#功能插件)。GNOME 扩展由 Shell 加载，更新方法见下节。

## 性能与故障处理

### GNOME 扩展升级

[独立窗口](../ui/src/window_wayland.rs)使用 Rune 的 Wayland 表面和 D-Bus 连接。[Shell 扩展](extension/windows.js)对 ConfigureWindow 单独核对总线发送进程、窗口 PID 与实例标识，按需调用 Mutter 的定位、置顶及窗口列表接口。只处理请求进程自己的窗口。这个入口不需要候选令牌，也没有候选提交权。桌面拒绝请求或尚未载入扩展时，查看 `window(surface,"state").desktop`。窗口可使用 Rune 的系统拖动区，Wayland 不保证交互时保持原焦点。

[扩展清单](extension/metadata.json)的版本号与 [Rune 界面 API](../bindings/spec/protocol.json) 分别维护，本版分别为 8 和 4。[Fcitx5 插件](plugin/inkflow.cpp)通过 D-Bus 的 `Bind` 发送共享内存文件描述符，[扩展](extension/extension.js)按槽位大小和数量校验缓冲区。更新共享内存布局时，插件、面板和扩展必须一起更新。

移动当前窗口时，扩展通过 Mutter 的 `grab-op-begin` 隐藏候选窗，并将 `Suspend` 和视图序号发给 Fcitx5。插件核对发送方、焦点和视图，停掉该页动画，保留 Rime 会话和客户端预编辑。结束移动、光标更新和异步结果均不会重新显示候选。下一次有效输入按最新光标位置发布新视图。实际失焦仍按原规则清理会话。

在 GNOME Shell 50.1 Wayland 上，替换磁盘文件后，当前会话可能继续运行旧扩展。按[使用指南](../../docs/GUIDE.md#确认-gnome-扩展已更新)核对加载版本，并在注销重登后检查 `ready` 和 `bound`。渲染进程可以先于扩展连接就绪。只有两项均为 1，才能确认候选窗链路已连接。[实机记录](../../docs/VERIFICATION.md#linux-桌面连接检查)

### 运行与恢复

- `source/linux/build.sh` 将同一 Cargo.lock 和同一组功能分别编译为基础版和 `glibc-hwcaps/x86-64-v3/libinkflow_core.so`。两个入口的 RUNPATH 都是 `$ORIGIN`，随包保留整个 lib 目录。处理器不具备 v3 指令时由 glibc 使用基础版。安装包不依赖构建机的 CPU 型号。
- 普通输入框激活时预备当前配置的会话。清空组合时复用会话，切换输入框和无痕状态时销毁旧上下文。
- Fcitx5 事件循环只允许一帧处于绘制或提交状态，并保留最新待绘页。用视图序号丢弃过期结果。绘制停滞 220 ms 或工作进程启动超出 8 秒后回退，自动重启间隔从 250 ms 递增到 8 秒。扩展不可用时保留原生候选。隐藏时通过 `H` 停止动画并清除当前页。空闲约 30 秒后释放空闲 Rime 会话，通过 `I` 释放临时画布或 GPU 回读缓冲。渲染进程、主题和 Shell 连接保持就绪。恢复连接或收到有效光标矩形时，插件只为当前仍有焦点的输入上下文重新发布最新候选。备用候选由 Fcitx5 管理，不拼入正文预编辑。
- `ui/src/surface.rs` 在 Rune 的 `render_runtime_to_offscreen_with` 中按实际视口分配并按需扩展 `rune_staging::Readback`，映射后逐行写入共享内存。`ui/src/watch.rs` 用 inotify 和套接字共同等待，发生变化后合并 50 ms 内的通知。订阅不可用时每秒检查一次。
- `plugin/health.h` 保存两个 128 项耗时环形缓冲和计数器。`desktop/src/health.rs` 通过会话 D-Bus 的 `org.inkflow.Diagnostics` 调用 `Status` 和 `RestartPanel`。百分位和进程 PSS 按需计算。点击和选词仍只接受已绑定的 GNOME Shell 发送的请求。

## 从源码重新构建

以下命令均从**仓库根目录**执行。参见 [依赖与安装步骤](../../README.md#安装与试用)。首次构建需要 Rustup、[固定版本的 Rust](../pins.json)、Python 3.12 以上、binutils、C++20、GNU Make、util-linux 和 Fcitx5、ALSA 开发头文件（含 `libasound2-dev`）。同时构建 IBus 引擎需要 `libibus-1.0-dev`、`libxkbcommon-dev` 和 `pkg-config`。缺少开发包会跳过该引擎，并移除上一次构建的 IBus 二进制，避免误打包。

| 命令 | 作用 | 产物 |
| --- | --- | --- |
| `bash build.sh` | 准备 Rime、词库和语音模型，编译所有组件，更新根目录 `lib/`，生成并校验安装包 | `build/InkFlow-<版本>-Ubuntu26.04-x86_64.tar.gz` |
| `bash source/linux/build.sh` | 编译以下两组程序 | `source/linux/build/` |
| `bash source/linux/build.sh plugin` | 两种 CPU 目标的输入核心、词典工具、Fcitx5 插件、可选的 IBus 引擎和查词工具 | `source/linux/build/` |
| `bash source/linux/build.sh ui` | Rune 候选窗、设置中心、配置工具、CLI 与 MCP 服务 | `source/linux/build/` |

插件默认查找 `/usr/include/Fcitx5`。可用 `FCITX_HEADERS` 指定包含 Core、Config、Utils、Module 的目录。核心使用 Cargo 的 `release` 配置，候选窗和桌面程序共用继承自 `release` 的 `desktop` 配置。它采用 ThinLTO 和体积优化，动画、绘制、布局、形状和 SVG 模块保留速度优化。

发布构建对 Rune 依赖也关闭开发调试断言。Linux 下由 Rune 根据桌面合成器和用户的显卡设置决定能否直接加载目标 Vulkan 驱动。InkFlow 不指定厂商或改写 Vulkan 环境变量。GPU 候选窗空闲后，内存诊断中的 `vulkanDirect` 表示当前实例实际是否采用直接加载。`false` 仍可正常使用 GPU。

首次创建 GPU 设备前，候选窗通过 Rune 的 `AppDirs` 定位并按需创建用户缓存根目录，便于驱动保存着色器缓存。目录只读时仍能绘制。比较启动耗时和内存时，应分别记录首次编译和驱动缓存生效后的数据。

**局部编译不会更新根目录的 `lib/` 或安装包。** 同版本重装时使用新包中的安装脚本，详见[安装与试写](../../docs/GUIDE.md#安装与试写)。

## 构建缓存

以下命令从仓库根目录执行，需要 GNU Make、util-linux 和 [固定版本的 Rust](../pins.json)。使用 `bash build.sh` 打包，日常编译使用 `bash source/linux/build.sh`。设置 `INKFLOW_JOBS` 调整编译并发，默认 6。

```bash
bash source/linux/cache.sh install
bash source/linux/build.sh
bash source/linux/cache.sh status
bash source/linux/cache.sh plan
bash source/linux/cache.sh prune  # 可选，实际执行回收
```

- `install` 仅供开发者使用。它校验 Kache 2.6.0 的 Linux x86_64 发行包并用 Cargo 安装 cargo-sweep 0.8.0。工具保存在 `${XDG_DATA_HOME:-$HOME/.local/share}/inkflow-build/bin`，不会编辑全局 Cargo 配置。没有这两个工具时仍能用 Cargo 构建。可用 `INKFLOW_KACHE=off` 停用 Kache，或用 `on` 要求它已安装。脚本保留用户自设的 RUSTC_WRAPPER。
- `source/Cargo.toml` 和 `source/Cargo.lock` 统一管理核心、候选窗和设置程序。两个 Rune 包一起构建，共用兼容的依赖和功能。输入核心的通用版和 x86-64-v3 版保留独立产物。Make 跟踪 C++ 源码、头文件、编译器版本和链接库的变化。
- 默认缓存位置是 `${XDG_CACHE_HOME:-$HOME/.cache}/inkflow-build`。可在首次构建前用 `INKFLOW_BUILD_CACHE` 指定独立的绝对路径。`sources/` 按两个提交号保存依赖源码，通过仓库内的链接引用。不要直接编辑共享副本。已有本地 Rune 和 PsychoScript 目录时可设 `INKFLOW_LOCAL_SOURCES=1` 使用原件。直接运行 Cargo 时可用下方的子 shell 示例，沿用项目缓存和构建锁。
- Cargo 使用 `target/`，Kache 使用 `kache/`。构建后 cargo-sweep 按 `INKFLOW_TARGET_LIMIT` 回收最旧的产物，默认 4GiB。`INKFLOW_SWEEP=off` 可关闭自动回收。自设其他 CARGO_TARGET_DIR 的目录不参与自动清理。Kache 的默认预算是 1GiB，可用 `INKFLOW_KACHE_LIMIT` 调整。两项都是回收目标。共享硬链接、索引、依赖源码、资源归档和正在编译的临时文件会影响实际占用。不要把不同目录单独统计的大小直接相加。
- `plan` 预览 cargo-sweep 的容量回收，`prune` 执行容量回收和 Kache 垃圾回收。只需检查占用时运行 `status`。用 `INKFLOW_PACKAGE_DIR` 可指定安装包输出目录。

需要单独运行 Cargo 时，将命令放在子 shell 中。这样不会改变当前终端的编译环境。

```bash
(
  source source/linux/cache.sh
  inkflow_lock_cache
  inkflow_prepare
  cargo build --manifest-path source/Cargo.toml --locked --profile desktop -p inkflow-desktop -p inkflow-panel
)
```

## 仓库构建与绑定维护

`source/engine.py` 优先读取仓库 `.cache/archives/` 中的 Rime、词库和语音资源，缺少时查找统一缓存中的 `archives/`，再按需下载并校验。[pins.json](../pins.json) 记录了文件名和校验值。`source/prepare.py` 复用统一缓存中的 `sources/`。若要首次离线准备 Rune 和 PsychoScript，请把 `rune.tar.gz` 和 `psychoscript.tar.gz` 一起放到仓库的 `.cache/archives/`。

工具链、系统依赖、Cargo 依赖及上述资源备齐后，可运行 `CARGO_NET_OFFLINE=true bash build.sh`。该变量只控制 Cargo 联网，缺少的外部资源仍可能由 Python 脚本下载。

以下命令从仓库根目录执行。生成器依赖 [固定版本的 Rust](../pins.json) 工具链中的 rustfmt。检查不会修改已提交的 SDK 文件。

```bash
(
  source source/linux/cache.sh
  inkflow_lock_cache
  inkflow_prepare
  python3 source/bindings/generate.py --scan source/rune --check
)
```

扫描工具将 Rune 的当前接口与 `source/bindings/spec/upstream.json` 对比。核对接口和 `spec/policy.json` 的导出范围后，运行 `python3 source/bindings/generate.py` 更新 Rust 绘图绑定、TS 类型、示例和[绘图接口表](../bindings/generated/API.md)。候选词宿主节点由 `ui/src/join.rs` 实现，类型放在 `spec/jsx.in` 中。可独立修改输入法主题，无需运行生成器。
