# InkFlow · Linux 桌面版

[构建入口](#从源码重新构建) · [缓存与隔离测试](#构建缓存与隔离测试) · [离线构建和绑定](#仓库构建与绑定维护) · [配置与 MCP](../README.md#配置与-mcp)

## Language · 语言 · 語言

- 输入习惯 → 界面语言、中文输出。使用内置繁体输出时请关闭 Fcitx5 额外的简繁过滤器，以免二次转换。
- 輸入習慣 → 介面語言、中文輸出。選擇「繁體」後重新輸入拼音即可看到繁體候選。
- Input → Interface language or Chinese output. Select Traditional to show and commit traditional characters. English mode is unchanged.

## IBus 原生接入（预览）

[IBus 引擎](ibus/engine.cpp) 由 IBus 守护进程按需启动，动态链接系统 libibus-1.0（LGPL-2.1+，见 [许可](../../licenses/IBus-copyright)）和已有的 libxkbcommon。它独立调用 [C ABI](../core/input.h)，与 Fcitx5 共用[应用策略](plugin/applications.h)和[快捷键文件解析](plugin/keymap.h)。解码、调序、数字选词和上屏均由原来的 Rust 会话处理。使用方法和差异见 [IBus 预览](../../docs/GUIDE.md#ibus-预览)。

- 每个引擎实例持有一个会话。同一实例可被 IBus 交给不同输入框。焦点、字段类型变化或停用时丢弃组词，用 `IBUS_ENGINE_PREEDIT_CLEAR` 避免失焦上屏。将 UTF-8 字节偏移换成字符位置后发布预编辑。只在客户端提供程序名时匹配应用规则。
- 原生 LookupTable 只显示核心当前页。IBus 的 CandidateClicked 未携带输入上下文和候选页令牌，当前忽略这条消息，避免延迟点击选中另一页。快捷键选第二或第三项仍校验当前页令牌。
- `install.sh --ibus` 生成用户数据目录下的 `inkflow/ibus/inkflow.xml` 和用户配置目录下的 `environment.d/90-inkflow-ibus.conf`，在原有 `IBUS_COMPONENT_PATH` 或系统组件路径后追加本目录。清理可识别的 IBus 用户注册缓存，由重新登录后的守护进程重建。系统组件、Fcitx5 配置和 GNOME 扩展保持原状。
- 在仓库完整构建后或解压目录中运行 `bash tests/ibus.sh`。测试使用临时 HOME、XDG 目录、D-Bus、IBus 守护进程和两个输入上下文，检查安装、升级、获取焦点、预编辑、选词、隐私和卸载。它不启动 GNOME Shell，桌面面板外观和实际键盘输入要另行验收。

## Fcitx5 一次按键如何上屏

1. [Fcitx5 插件](plugin/inkflow.cpp) 根据输入框、应用规则和快捷键处理按键，向 [Rust 核心](../core/src/session.rs) 发送输入事件。
2. 水杉 Session 生成候选。InkFlow 根据设置调整首选、合并重复显示项，并保留显示行对应的引擎下标。
3. 选择系统候选时，由 Fcitx5 展示。自绘模式下，[Rune 面板](../ui/src/main.rs) 绘制当前页，[GNOME 扩展](extension/extension.js) 定位并转发点击。
4. 插件与核心校验焦点、视图和候选令牌后，按引擎下标选词。正文由 Fcitx5 提交给应用。

## 模块与依赖

- v0.18 直接依赖 [msime-engine 0.2.0 的 Session](https://docs.rs/crate/msime-engine/0.2.0/source/src/session/mod.rs)，使用 `segment_raw_boundaries`、`set_caret`、`expand_initial_candidates`。调频次数走 `FrequencyAdjustmentOptions`，详情只在显式请求时读取 [水杉离线释义](https://docs.rs/crate/msime-engine/0.2.0/source/src/host/glosses.rs)。调权页调用 `stream_dictionary_state` 和 [edit_bundled_dictionary_entry](https://docs.rs/crate/msime-engine/0.2.0/source/src/user_dictionary/bundled.rs)，与用户自己新增的词条分开。
- [Fcitx5 的 InputMethodEngineV3](https://github.com/fcitx/fcitx5/blob/5.1.19/src/lib/fcitx/inputmethodengine.h) 负责子模式标签和预编辑点击。仅把可映射到原始拼音的 ASCII 位置发送给核心。`INK_CARET` 用 `row` 传原始字母偏移，复用令牌校验。`*-native` 规则只覆盖该应用的候选窗。
- [Rune](https://github.com/anomalyco/rune/tree/fe9b5cfd5409a32d66958d3ecad4645197ae2c75/crates/rune-text) 提供文字测量。长行截断采用二分查找，保留完整候选供详情和上屏使用。CPU 与 GPU 共用同一排版路径。
- `installer/manage.py` 按框架核对安装标记。Fcitx5 检查安装目录、扩展、插件、输入法和应用入口，IBus 检查安装目录和应用入口，并单独核对注册文件与环境配置。升级时在同一个数据目录暂存原件，保留用户目录中的词库和主题记录，重建运行配置。安装期异常会触发恢复。配置写入依赖原子替换，多文件升级不能抵抗断电。
- `InkFrame.tool` 同步当前本地模式。计算、日期、Unicode、符号、拆字均通过水杉 Session 的字符入口处理，表情按需调用 Fcitx5 的 IEmoji::query。用户导入的独立词库和快捷短语使用水杉 QuickPhrase，保留原候选索引供点击和上屏。
- `applications.conf` 的 `renderer` 接受 auto（默认）、native、cpu、gpu，单应用 `rule.<id>=native` 走原生列表。切换时释放上一套画面和 IPC。卸载插件时直接回收子进程，避免重新启用已停止的 Fcitx5 事件循环。
- `core/src/config.rs` 把纠错、光标后编辑、英文候选数量、符号及快捷短语映射到水杉的 `SessionOptions`。简拼使用 `QuickPhraseEntry` 和原生词行。`core/src/session.rs` 处理候选排序、显示、去重、改句、点选和上屏。当前有两处使用水杉内部接口，分别是 `ranking.rs` 的整句重排和 `session.rs` 的 F8 离线释义。升级时需核对这两处调用。
- `core/input.h` 和 Rust 的帧结构支持 9 项。固定位置仍限制在 1～5。插件、查词程序、Rune 面板和 Shell 扩展须一起升级。旧 ABI 不能混用。Fcitx5 支持定位提交时调用 `commitStringWithCursor`，否则用客户端预编辑暂存右符号。失焦、离开输入法、敏感字段和显式取消均需丢弃它。
- `desktop/src/lexicon.rs` 仅读取文本数据，词条交给 `inkflow-dict` 按水杉公开接口校验和写入。批量清理先在本地备份，然后再次对比词条内容和权重。无痕模式由插件在当前进程维护，核心切换到基础会话时丢弃正在使用的个人会话。
- [设置中心](../desktop/src/settings/) 使用 Rune 原生控件。默认快捷键来自 [shortcuts.conf](../../app/shortcuts.conf)。Rust 配置层生成 keymap.conf 和 input.conf。插件使用 Fcitx5 Key 与 GlobalConfig 解析按键，保留系统全局绑定。
- core/src/bin/inkflow-dict.rs 通过标准输入接收本地 JSON 请求，调用水杉的个人词典枚举、校验和编辑接口。新设置或词库更新会改变配置代次，下次组词重新建立原生会话。自动学习与访问个人库分开。预览无个人路径。
- 系统候选的可用操作由 Rust 基于水杉快照决定，跟随当前页传给 Shell。右键菜单发回视图序号、行号和操作，插件校验调用者、当前焦点与视图，Rust 再校验页面令牌和操作权限，并将显示行映射回水杉行号。
- [主题管理](../desktop/src/themes.rs) 基于 [nocturne](../../themes/nocturne/) 生成墨黑、细线和白瓷，负责导入、校验、发布与撤销。
- core/ 是可独立构建的 Rust 库，同时生成静态库和动态库。通过 Cargo 直接依赖 `msime-engine = 0.2.0`。平台提供资源与数据路径，每个输入上下文在同一事件线程持有一个水杉 `Session`。core/input.h 定义抽象键、带版本的选词操作和 UTF-8 预编辑范围。调用方须在下一次调用前复制输出。Windows 使用同一 Rust 核心，平台接入见 [Windows 文档](../windows/README.md)。
- core/src/config.rs 分开基础与学习数据路径。无个人路径的预览始终关闭学习。组词起始读取设置，映射到 `SessionOptions`。水杉负责拼音、组句、混输、纠错、改句和学习。
- core/src/session.rs 读取 `display_snapshot` 和 `candidate_revision`。`preferred` 处理用户简拼、时间短语和英文写法。启用神经排序且没有其他候选被提前时，`Ranker::choose` 决定是否调整首选。`final_neighbor` 单独处理全拼末尾邻键误触。满足条件时检查前 18 行，隐藏显示重复的完整候选，保留消耗拼音范围不同的前缀候选。选词调用 `select` 或 `finish`，改句从高亮候选进入 `conversion_left_from`。如引擎同时改动邻字，保留用户未选中的文字，放弃该次整句学习。
- plugin/lookup.cpp 逐行使用同一输入核心，ui/src/studio.rs 使用相同 TSX 和真实字体测量，返回 RGBA 和点击区域。
- `plugin/applications.h` 根据应用标识和字段类型选择输入模式。Fcitx5 从 `program()` 和 `capabilityFlags()` 取值，IBus 从焦点事件和输入用途取值。设置中心发布 `inkflow-studio/applications.conf`，两个入口分别维护 `modes.conf` 中的应用语言记忆。重获焦点或字段类型变化时丢弃上一段预编辑和临时上下文。
- 全拼由水杉解码，关闭逐切分的 `neural_keyboard`。启用神经排序后，共享核心通过 [水杉输入运行时使用的重排函数](https://github.com/metasequoiaime/msime/blob/9677977c315bc8c775b790dd4509f7f92af96041/crates/input-runtime/src/runtime.rs#L2802-L2837) `msime_engine::ordering::rerank_pick` 选择整句首选。该模块是水杉内部接口，升级引擎时需核对 `ranking.rs` 中的候选映射和评分单位。模型权重由各输入框共享，前缀缓存独立。没有模型时保留原顺序。
- InkFlow 从前 16 行筛选覆盖全部按键的等长整句，水杉最多比较其中 9 项。四字以上完整全拼可跨切分比较，手动分隔和简拼保持同一读音。传给水杉的词网格分沿用原来的 0.2 权重和“得”字补语加分。全拼词典同音词单独使用水杉的 `rerank_context` 和语言模型，只有前文明确支持时才调整首选。
- 双拼保留水杉原生 `neural_keyboard` 和 `set_rescoring_context`，避免多条同音整句挤掉首页的其他读法。英文识别、网址和后续词联想来自水杉。上下文调到首位的词典候选通过空格确认时，用水杉的 `set_frequency_adjustment` 暂停本次调频，选词后立即恢复。重选使用 `INK_REPLACE` 先核对原生候选能否覆盖整段拼音，避免把未上屏的前缀写进词频。数字键在完整英文词和普通选词之间的分配由 core/src/session.rs 处理。
- plugin/inkflow.cpp 实现 Fcitx5 输入法引擎、每输入上下文一个水杉会话、候选修订号校验、提交、回退及 Shell 和渲染器之间的协调。
- 经 Fcitx5 的 IBus 前端输入时，在更新预编辑前记录当前行的插入位置。横向滚动时不跟随越界的拼音末尾。换行、缩放、切换输入框或结束组词时重新定位。
- 自动模式先启动 Rune CPU。主题有动画、声明需要 GPU 或 CPU 绘制失败时，渲染进程请求切换。新进程在独立缓冲区完成预热后接管当前页，旧进程退出。手动模式固定后端。
- ui/src/main.rs 是独立的 Rune 渲染进程。Fcitx5 经 SOCK_SEQPACKET 发送当前页，「Rune 静态」模式用 Rune 的 CpuPainter、Scene 和文字图集直接绘制，转换预乘 BGRA 为 RGBA。「Rune 动画」模式保留 GPU 离屏绘制和回读。两者都使用三个 memfd 槽位。D-Bus 传递文件描述符、帧号、锚点和点击区域。Shell 异步读出本帧并上传纹理。「系统候选」模式不启动渲染进程。
- [ui/src/theme.rs](../ui/src/theme.rs) 处理磁盘主题、试排、热替换与回退。ui/src/join.rs 负责文字与候选布局，将 Rune 轮廓按奇偶规则转换为水平命中条。ui/src/generated.rs 是本版已生成的绑定快照。[SDK](../../sdk/README.md) 包含 TypeScript 声明与运行时工具。[themes](../../themes/) 下的 12 套横排主题和 5 套实验主题会随程序安装。[docs/themes](../../docs/themes/) 中的 6 个 JSON 是供用户手动导入的示例，打包时随文档复制，不注册为内置主题。构建时嵌入 SDK 与兜底的素笺，正常使用时从安装目录读取主题。
- extension/ 是正式 GNOME Shell 扩展，只负责展示、定位和转发选词意图。Fcitx5 核对当前输入上下文、视图和引擎修订号后调用 commitString。
- [水杉原生引擎](https://crates.io/crates/msime-engine/0.2.0) 编入 `libinkflow_core.so`，由插件和命令行查词程序共用。安装包内的 `licenses/rust/SOURCE.txt` 列出锁定的依赖和源码链接。全拼 2.0.41 数据包见 ../../resources/README.md 和 ../../resources/licenses/。来源为 [水杉发布页](https://github.com/metasequoiaime/msime/releases/tag/msime-engine-capi-v0.1.2)。
- [水杉整句排序模型 model-v1](https://github.com/metasequoiaime/chinese-ime-lm/releases/tag/model-v1) 使用原版 sentence-model.safetensors，SHA-256 见 pins.json，声明见 ../../licenses/sentence-model-Apache-2.0.txt。
- Rune 与 PsychoScript 使用 pins.json 指定的提交。prepare.py 取对应 GitHub 源码归档，校验 Git 提交标识，将 Rune 清单中的 PsychoScript 依赖改为本地路径。仓库为 [Rune](https://github.com/anomalyco/rune) 与 [PsychoScript](https://github.com/anomalyco/psychoscript)。

## 离线输入对比

用同一套词库对比新旧版时，执行 `bash tests/compare.sh 旧版解压目录/lib [typing-chat-v1.tsv] [typing-tatoeba-v1.tsv]`。脚本分别载入两份动态库，输出失配明细、首选、前五、空格上屏和逐键耗时分位数。详见[验证记录](../../docs/VERIFICATION.md)。

完成根目录构建后，执行 `bash tests/quality.sh` 或 `bash tests/quality.sh /绝对路径/词表.tsv`。每行依次为类别、按键、预期首选，以制表符分隔。按键限英文字母和单引号。程序输出输入及前五候选，请勿使用敏感语料。`normal` 类别另与关闭纠错的会话比较。详见[当前验证口径](../../docs/VERIFICATION.md#如何复查-linux-版本)。

## 性能与故障处理

- `source/linux/build.sh` 将同一 Cargo.lock 和同一组功能分别编译为基础版和 `glibc-hwcaps/x86-64-v3/libinkflow_core.so`。两个入口的 RUNPATH 都是 `$ORIGIN`，随包保留整个 lib 目录。处理器不具备 v3 指令时由 glibc 使用基础版。安装包不依赖构建机的 CPU 型号。
- 普通输入框激活时发起 `prepare_runtime_paths_for`，准备范围取决于个人词库及无痕状态。若按键提前到达会等待同一任务。停用时先收回后台任务，再关闭水杉。输入中的引擎不跨线程。按设置文件元数据复用解析结果，词表跨会话共享，C ABI 缓冲复用至清理。
- Fcitx5 事件循环只允许一帧处于绘制或提交状态，并保留最新待绘页。用视图序号丢弃过期结果。绘制停滞 220 ms 或工作进程启动超出 8 秒后回退，自动重启间隔从 250 ms 递增到 8 秒。扩展不可用时保留原生候选。隐藏时通过 `H` 停止动画并清除当前页。空闲约 30 秒后释放水杉查询缓存，通过 `I` 释放临时画布或 GPU 回读缓冲。渲染进程、主题和 Shell 连接保持就绪。恢复连接或收到有效光标矩形时，插件只为当前仍有焦点的输入上下文重新发布最新候选。备用候选由 Fcitx5 管理，不拼入正文预编辑。
- `ui/src/surface.rs` 在 Rune 的 `render_runtime_to_offscreen_with` 中按 384、768 或 1152 的宽度复用 `rune_staging::Readback`，映射后逐行写入共享内存。`ui/src/watch.rs` 用 inotify 和套接字共同等待，发生变化后合并 50 ms 内的通知。订阅不可用时每秒检查一次。
- `plugin/health.h` 保存两个 128 项耗时环形缓冲和计数器。`desktop/src/health.rs` 通过会话 D-Bus 的 `org.inkflow.Diagnostics` 调用 `Status` 和 `RestartPanel`。百分位和进程 PSS 按需计算。点击和选词仍只接受已绑定的 GNOME Shell 发送的请求。
- 复测纯输入核心时，可从构建后的仓库根目录运行下列命令。工作目录须为空，勿使用真实个人目录。

```bash
(
set -e
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
mkdir "$tmp/profile"
c++ -std=c++20 -O2 -Isource/core tests/latency.cpp -Llib -linkflow_core -Wl,-rpath,"$PWD/lib" -o "$tmp/measure"
HOME="$tmp" "$tmp/measure" "$PWD/resources" "$tmp/profile"
)
```

## 从源码重新构建

以下命令均从**仓库根目录**执行。参见 [依赖与安装步骤](../../README.md#安装与试用)。首次构建需要 Rustup、Rust 1.99.1、Python 3.12 以上、binutils、C++20、GNU Make、util-linux 和 Fcitx5、ALSA 开发头文件（含 `libasound2-dev`）。同时构建 IBus 引擎需要 `libibus-1.0-dev`、`libxkbcommon-dev` 和 `pkg-config`。缺少开发包会跳过该引擎，并移除上一次构建的 IBus 二进制，避免误打包。

| 命令 | 作用 | 产物 |
| --- | --- | --- |
| `bash build.sh` | 准备词库和模型，编译所有组件，更新根目录 `lib/`，生成并校验安装包 | `build/InkFlow-0.18.0-Ubuntu26.04-x86_64.tar.gz` |
| `bash source/linux/build.sh` | 编译以下两组程序 | `source/linux/build/` |
| `bash source/linux/build.sh plugin` | 两种 CPU 目标的输入核心、词典工具、Fcitx5 插件、可选的 IBus 引擎和查词工具 | `source/linux/build/` |
| `bash source/linux/build.sh ui` | Rune 候选窗、设置中心、配置工具与 MCP 服务 | `source/linux/build/` |

插件默认查找 `/usr/include/Fcitx5`。可用 `FCITX_HEADERS` 指定包含 Core、Config、Utils、Module 的目录。核心使用 Cargo 的 `release` 配置，面板和桌面程序共用 `prototype` 配置。

**局部编译不会更新根目录的 `lib/` 或安装包。** [回放检查](../../docs/VERIFICATION.md#如何复查-linux-版本)使用根目录的可执行文件和缓存中的核心静态库。改完代码后先运行 `bash build.sh`，避免混用新旧产物。升级时使用新包中的脚本，Fcitx5 执行 `bash install.sh`，IBus 执行 `bash install.sh --ibus`，详见[安装与试写](../../docs/GUIDE.md#安装与试写)。

## 构建缓存与隔离测试

以下命令从仓库根目录执行，需要 GNU Make、util-linux 和 Rust 1.99.1。使用 `bash build.sh` 打包，日常编译使用 `bash source/linux/build.sh`。设置 `INKFLOW_JOBS` 调整编译并发，默认 6。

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
  cargo +1.99.1 test --manifest-path source/Cargo.toml --locked --profile prototype -p inkflow-desktop -p inkflow-panel --lib
)
```

### 隔离测试

隔离测试使用 `bash tests/isolated.sh 命令 参数...`。脚本在独立的 HOME、XDG 目录和 D-Bus 会话中执行给定命令，桌面测试命令自行启动 GNOME Shell。测试正常退出、出错、超时或收到可捕获的终止信号后会回收本次临时目录。临时目录默认创建在 `TMPDIR` 或 `/tmp` 下，可用 `INKFLOW_TEST_ROOT` 指定父目录。默认超时 100 秒，使用 `INKFLOW_TEST_TIMEOUT` 调整。需要保留截图和日志时设置 `INKFLOW_KEEP_TEST=1`。强制杀进程或断电可能留下临时文件。

## 仓库构建与绑定维护

`source/engine.py` 优先读取仓库 `.cache/archives/` 中的水杉词库和模型，缺少时查找统一缓存中的 `archives/`，再按需下载并校验。[pins.json](../pins.json) 记录了文件名和校验值。`source/prepare.py` 复用统一缓存中的 `sources/`。若要首次离线准备 Rune 和 PsychoScript，请把 `rune.tar.gz` 和 `psychoscript.tar.gz` 一起放到仓库的 `.cache/archives/`。

工具链、系统依赖、Cargo 依赖及上述资源备齐后，可运行 `CARGO_NET_OFFLINE=true bash build.sh`。该变量只控制 Cargo 联网，缺少的外部资源仍可能由 Python 脚本下载。

以下命令从仓库根目录执行。生成器依赖 Rust 1.99.1 工具链中的 rustfmt。检查不会修改已提交的 SDK 文件。

```bash
(
  source source/linux/cache.sh
  inkflow_lock_cache
  inkflow_prepare
  python3 source/bindings/generate.py --scan source/rune --check
)
```

扫描工具将 Rune 的当前接口与 `source/bindings/spec/upstream.json` 对比。核对接口和 `spec/policy.json` 的导出范围后，运行 `python3 source/bindings/generate.py` 更新 Rust 绘图绑定、TS 类型、示例和[绘图接口表](../bindings/generated/API.md)。候选词宿主节点由 `ui/src/join.rs` 实现，类型放在 `spec/jsx.in` 中。可独立修改输入法主题，无需运行生成器。
