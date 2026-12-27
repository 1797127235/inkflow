# InkFlow 0.9 源码与构建

- `core/src/config.rs` 把纠错、光标后编辑、英文候选数量、符号及快捷短语映射到水杉的 `SessionOptions`。简拼使用 `QuickPhraseEntry` 和原生词行。`core/src/session.rs` 只改动首选顺序和显示写法，统一处理点选、按键和上屏。避免依赖上游为自家产品保留的隐藏 host 接口。
- `core/input.h` 和 Rust 的帧结构支持 9 项。固定位置仍限制在 1～5。插件、查词程序、Rune 面板和 Shell 扩展须一起升级。旧 ABI 不能混用。Fcitx5 支持定位提交时调用 `commitStringWithCursor`，否则用客户端预编辑暂存右符号。失焦、离开输入法、敏感字段和显式取消均需丢弃它。
- `app/lexicon.py` 仅读取文本数据，词条交给 `inkflow-dict` 按水杉公开接口校验和写入。批量清理先在本地备份，然后再次对比词条内容和权重。无痕模式由插件在当前进程维护，核心切换到基础会话时丢弃正在使用的个人会话。
- ../app/center.py 是 GTK 4 设置中心。../app/shortcuts.conf 是按键默认值的唯一来源。library.py 将用户更改原子写入 keymap.conf 和 input.conf。plugin/shortcuts.h 调用 Fcitx5 Key 与 GlobalConfig 解析按键，优先保留全局绑定。系统文字输入、模式和候选操作由插件处理。
- core/src/bin/inkflow-dict.rs 通过标准输入接收本地 JSON 请求，调用水杉的个人词典枚举、校验和编辑接口。新设置或词库更新会改变配置代次，下次组词重新建立原生会话。自动学习与访问个人库分开。预览无个人路径。
- 系统候选的可用操作由 Rust 基于水杉快照决定，跟随当前页传给 Shell。右键菜单发回视图序号、行号和操作，插件校验调用者、当前焦点与视图，Rust 再校验页面令牌和操作权限，并将显示行映射回水杉行号。
- ../app/studio.py 与 ../app/visual.py 实现 GTK 4 工作台。../app/scenes.py 和 ../app/composer.py 实现三种可编辑场景的光标定位与拼音预编辑，../app/gallery.py 负责实时候选对比。../app/library.py 管理草稿、版本、安装目录原子切换，../app/designer.py 提供模型请求及导入。../app/preview.py 在后台串行调用独立的水杉查询和 Rune 预览进程。
- core/ 是可独立构建的 Rust 静态库。通过 Cargo 直接依赖 `msime-engine = 0.2.0`。平台提供资源与数据路径，每个输入上下文在同一事件线程持有一个水杉 `Session`。core/input.h 定义抽象键、带版本的选词操作和 UTF-8 预编辑范围。调用方须在下一次调用前复制输出。当前只有 Linux 平台适配器。
- core/src/config.rs 分开基础与学习数据路径。无个人路径的预览始终关闭学习。组词起始读取设置，映射到 `SessionOptions`。水杉负责拼音、组句、混输、纠错、改句和学习。
- core/src/session.rs 读取 `display_snapshot` 和 `candidate_revision`。只在个别歧义下将现有候选提到首位，显示行和引擎下标一一对应。选词调用 `select` 或 `finish`，改句从高亮候选进入 `conversion_left_from`。如引擎同时改动邻字，保留用户未选中的文字，放弃该次整句学习。
- plugin/lookup.cpp 逐行使用同一输入核心，ui/src/studio.rs 使用相同 TSX 和真实字体测量，返回 RGBA 和点击区域。
- plugin/applications.h 根据 Fcitx5 的 `program()` 与 `capabilityFlags()` 选择输入模式。应用策略由设置中心发布到 inkflow-studio/applications.conf，手动切换的语言由插件使用 `StandardPaths::safeSave` 写入 modes.conf。重获焦点或字段类型变化时丢弃上一段预编辑和临时上下文。
- 组句复用 `SessionOptions::sentence_association` 和 `set_rescoring_context`。`preferred` 仅在水杉生成的完整整句与神经模型候选具有相同规范读音时提升该模型候选，固定词序优先。英文识别、网址和后续词联想来自水杉。数字键在完整英文词和普通选词之间的分配由 core/src/session.rs 处理。
- plugin/inkflow.cpp 实现 Fcitx5 输入法引擎、每输入上下文一个水杉会话、候选修订号校验、提交、回退及 Shell 和渲染器之间的协调。
- ui/src/main.rs 是独立的 Rune 渲染进程。Fcitx5 经 SOCK_SEQPACKET 发送当前页，Rune 在本机 GPU 离屏绘制，回读为预乘 RGBA 后写入三个 memfd 槽位。D-Bus 传递文件描述符、帧号、锚点和点击区域。Shell 异步读出本帧并上传纹理。路径有回读和拷贝。
- ui/src/theme.rs 处理磁盘主题、试排、热替换与回退。ui/src/join.rs 负责文字与候选布局，将 Rune 轮廓按奇偶规则转换为水平命中条。ui/src/generated.rs 是本版已生成的绑定快照。../sdk 下有 TypeScript 声明、运行时工具及使用指南，../themes 下有十套日常主题和五套实验示例。构建时嵌入 SDK 与兜底的素笺，正常使用时从安装目录读取主题。
- ../extension/ 是正式 GNOME Shell 扩展，只负责展示、定位和转发选词意图。Fcitx5 核对当前输入上下文、视图和引擎修订号后调用 commitString。../app/trial.py 是普通 GTK 4 文本框，不实现拼音解码或候选绘制。
- [水杉原生引擎](https://crates.io/crates/msime-engine/0.2.0) 静态链接到插件和工作台查词程序。安装包内的 ../licenses/input/SOURCE.txt 列出锁定的依赖和源码链接。全拼 2.0.41 数据包见 ../resources/README.md 和 ../resources/licenses/。来源为 [水杉发布页](https://github.com/metasequoiaime/msime/releases/tag/msime-engine-capi-v0.1.2)。
- [水杉整句排序模型 model-v1](https://github.com/metasequoiaime/chinese-ime-lm/releases/tag/model-v1) 使用原版 sentence-model.safetensors，SHA-256 见 pins.json，声明见 ../licenses/sentence-model-Apache-2.0.txt。
- Rune 与 PsychoScript 使用 pins.json 指定的提交。prepare.py 取对应 GitHub 源码归档，校验 Git 提交标识，将 Rune 清单中的 PsychoScript 依赖改为本地路径。仓库为 [Rune](https://github.com/anomalyco/rune) 与 [PsychoScript](https://github.com/anomalyco/psychoscript)。

## 从源码重新构建

日常安装不需要本节操作。在 source 目录下操作。使用相同架构的 Ubuntu 构建环境、C++20、Fcitx5 5.1.19 开发头文件、Rustup 和 Rust 1.99.1、Python 3.12 以上、binutils。首次构建输入核心和渲染器时需要从网络获取 Cargo 依赖。上游项目随提交固定。

```bash
bash build.sh plugin
bash build.sh ui
```

插件默认查找 /usr/include/Fcitx5，也可用 FCITX_HEADERS 指定包含 Core、Config、Utils、Module 的目录。水杉引擎版本和校验值由 core/Cargo.lock 固定。构建结果在 build 目录。已有源码压缩包时，可提前运行 `python3 prepare.py --archives 归档目录`，目录内文件名为 rune.tar.gz 与 psychoscript.tar.gz。

要试用自己的构建，请在备份的解压目录中替换 lib 内的对应产物。下面的命令在安装包根目录执行，只对已审阅的本地构建更新校验清单。请先卸载旧版再安装新版。

```bash
find . -type f ! -path './SHA256SUMS' ! -path './source/target/*' ! -path './source/rune/*' ! -path './source/psychoscript/*' -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SHA256SUMS
```

本包仅供本机试用。第三方引擎、词库、字体、框架和依赖的授权各自独立。请保留随包的声明与许可证。

## 仓库构建与绑定维护

从 GitHub 获取源码时，请先在**仓库根目录**运行 `bash build.sh`。它会通过 Cargo 获取引擎，下载并校验全拼词库与组句模型，编译插件与渲染器，最后在 `build/` 中生成带校验清单的压缩包。上方单独构建步骤适用于已有这些依赖的目录。

可将 `pins.json` 中的水杉词库归档与 `sentence-model.safetensors` 按原文件名放到仓库的 `.cache/archives/`。同一目录中也可以放入 `rune.tar.gz` 和 `psychoscript.tar.gz`。如果本机已缓存 Cargo 依赖，设置 `CARGO_NET_OFFLINE=true` 即可离线构建。切换上游版本时请使用干净目录，避免复用其他版本已解压的源码。

以下命令从仓库根目录执行。生成器依赖 Rust 1.99.1 工具链中的 rustfmt。检查不会修改已提交的 SDK 文件。

```bash
python3 source/bindings/generate.py --scan source/rune --check
```

扫描工具将 Rune 的当前接口与 `source/bindings/spec/upstream.json` 对比。核对接口和 `spec/policy.json` 的导出范围后，运行 `python3 source/bindings/generate.py` 更新 Rust 绘图绑定、TS 类型、示例和[绘图接口表](bindings/generated/API.md)。候选词宿主节点由 `ui/src/join.rs` 实现，类型放在 `spec/jsx.in` 中。可独立修改输入法主题，无需运行生成器。
