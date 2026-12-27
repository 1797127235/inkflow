# InkFlow 0.5 源码与构建

- ../app/studio.py 与 ../app/visual.py 实现 GTK 4 工作台。../app/scenes.py 和 ../app/composer.py 实现三种可编辑场景的光标定位与拼音预编辑，../app/gallery.py 负责实时候选对比。../app/library.py 管理草稿、版本、安装目录原子切换，../app/designer.py 提供模型请求及导入。../app/preview.py 在后台串行调用独立的水杉查询和 Rune 预览进程。
- core/ 是可独立构建的 Rust 静态库。平台提供水杉 ABI 1.1、资源与数据路径。每个输入上下文在同一事件线程持有一个会话。core/input.h 定义抽象键、带版本的选词操作和 UTF-8 预编辑范围。调用方须在下一次调用前复制输出。当前只有 Linux 平台适配器。
- core/src/config.rs 分开基础与学习数据路径。无个人路径的预览始终关闭学习。session.rs 在组词起始读取设置，合并候选并映射原始行号。可选的辅助查询不学习，合成候选不会被误记为原生首选。整句修改保留未选中的文字。
- plugin/lookup.cpp 逐行使用同一输入核心，ui/src/studio.rs 使用相同 TSX 和真实字体测量，返回 RGBA 和点击区域。
- plugin/inkflow.cpp 实现 Fcitx5 输入法引擎、每输入上下文一个水杉会话、候选修订号校验、提交、回退及 Shell 和渲染器之间的协调。
- ui/src/main.rs 是独立的 Rune 渲染进程。Fcitx5 经 SOCK_SEQPACKET 发送当前页，Rune 在本机 GPU 离屏绘制，回读为预乘 RGBA 后写入三个 memfd 槽位。D-Bus 传递文件描述符、帧号、锚点和点击区域。Shell 异步读出本帧并上传纹理。路径有回读和拷贝。
- ui/src/theme.rs 处理磁盘主题、试排、热替换与回退。ui/src/join.rs 负责文字与候选布局，将 Rune 轮廓按奇偶规则转换为水平命中条。ui/src/generated.rs 是本版已生成的绑定快照。../sdk 下有 TypeScript 声明、运行时工具及使用指南，../themes 下有十套日常主题和五套实验示例。构建时嵌入 SDK 与兜底的素笺，正常使用时从安装目录读取主题。
- ../extension/ 是正式 GNOME Shell 扩展，只负责展示、定位和转发选词意图。Fcitx5 核对当前输入上下文、视图和引擎修订号后调用 commitString。../app/trial.py 是普通 GTK 4 文本框，不实现拼音解码或候选绘制。
- ../lib/libmsime_engine.so.1 是水杉官方 C API 0.1.2 预编译件，头文件见 include。原有许可证、源代码链接及归属声明见 ../licenses/SOURCE.txt 和 ../licenses/。全拼 2.0.41 数据包见 ../resources/README.md 和 ../resources/licenses/。来源为 [水杉发布页](https://github.com/metasequoiaime/msime/releases/tag/msime-engine-capi-v0.1.2)。
- Rune 与 PsychoScript 使用 pins.json 指定的提交。prepare.py 取对应 GitHub 源码归档，校验 Git 提交标识，将 Rune 清单中的 PsychoScript 依赖改为本地路径。仓库为 [Rune](https://github.com/anomalyco/rune) 与 [PsychoScript](https://github.com/anomalyco/psychoscript)。

## 从源码重新构建

日常安装不需要本节操作。在 source 目录下操作。使用相同架构的 Ubuntu 构建环境、C++20、Fcitx5 5.1.19 开发头文件、Rustup 和 Rust 1.99.1、Python 3.12 以上、binutils。首次构建渲染器需要网络以及 Cargo 依赖。上游项目随提交固定。

```bash
bash build.sh plugin
bash build.sh ui
```

插件默认查找 /usr/include/Fcitx5，也可用 FCITX_HEADERS 指定包含 Core、Config、Utils、Module 的目录。工程使用完整的水杉官方动态库。构建结果在 build 目录。已有源码压缩包时，可提前运行 `python3 prepare.py --archives 归档目录`，目录内文件名为 rune.tar.gz 与 psychoscript.tar.gz。

要试用自己的构建，请在备份的解压目录中替换 lib 内的对应产物，保留相邻的 libmsime_engine.so.1。下面的命令在安装包根目录执行，只对已审阅的本地构建更新校验清单。请先卸载旧版再安装新版。

```bash
find . -type f ! -path './SHA256SUMS' ! -path './source/target/*' ! -path './source/rune/*' ! -path './source/psychoscript/*' -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SHA256SUMS
```

本包仅供本机试用。第三方引擎、词库、字体、框架和依赖的授权各自独立。请保留随包的声明与许可证。

## 仓库构建与绑定维护

从 GitHub 获取源码时，请先在**仓库根目录**运行 `bash build.sh`。它会获取引擎、词库和头文件，编译插件与渲染器，最后在 `build/` 中生成带校验清单的压缩包。上方单独构建步骤适用于已有这些依赖的目录。

可将 `pins.json` 中的两份水杉归档按原文件名放到仓库的 `.cache/archives/`。同一目录中也可以放入 `rune.tar.gz` 和 `psychoscript.tar.gz`。如果本机已缓存 Cargo 依赖，设置 `CARGO_NET_OFFLINE=true` 即可离线构建。切换上游版本时请使用干净目录，避免复用其他版本已解压的源码。

以下命令从仓库根目录执行。生成器依赖 Rust 1.99.1 工具链中的 rustfmt。检查不会修改已提交的 SDK 文件。

```bash
python3 source/bindings/generate.py --scan source/rune --check
```

扫描工具将 Rune 的当前接口与 `source/bindings/spec/upstream.json` 对比。核对接口和 `spec/policy.json` 的导出范围后，运行 `python3 source/bindings/generate.py` 更新 Rust 绘图绑定、TS 类型、示例和[绘图接口表](bindings/generated/API.md)。候选词宿主节点由 `ui/src/join.rs` 实现，类型放在 `spec/jsx.in` 中。可独立修改输入法主题，无需运行生成器。
