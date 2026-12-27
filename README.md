# InkFlow

InkFlow 是一款本地运行的中文拼音输入法，支持全拼、五种双拼、个人词频学习、按应用记忆中英文、离线整句排序、全拼纠错和上屏前整句修改。Rust 输入核心直接调用水杉原生 API，Rune 负责绘制可定制的候选条。

**v0.12.0 · Linux 试用版** 目前验证的平台是 Ubuntu 26.04 x86_64、GNOME Shell 50 Wayland、Fcitx5 5.1.19。尚未提供 Windows 或 macOS 版本。

![InkFlow 在文档光标下方显示青岚候选条](docs/preview.png)

## v0.12 选词与个人偏好

- 输入 `nihap`，候选条给出“你好”，确认后不会留下末尾的 p。输入 `mingtianjiudian` 可选“明天九点”，输入 `bangwoxiegedockerfile` 可选“帮我写个 Dockerfile”。常用简拼和英文写法可在个人词库编辑。
- 打拼音时用 **Tab** 临时展开至多九项，**Shift + ← / →** 按音节定位，**F8** 查看所选候选的原文、读音和可用的离线释义。可改键或禁用。
- 水杉本地学习可选择触发次数，默认关闭。个人词库可查看和调整基础词的已学习权重。在“应用偏好”中可以同时指定启动语言和原生候选。
- 在侧栏搜索设置。打开“入门与备份”检查输入环境、导出或恢复输入选项、应用规则和快捷键。个人词条另行备份。
- [使用说明](docs/GUIDE.md#选词与改字) · [实际试打记录](docs/VERIFICATION.md)

## 日常输入与轻量候选

- 默认用 Rune 的 CPU 绘制静态主题。**外观与主题** 还能切换到 Fcitx5 原生候选或 Rune GPU 动画。个别应用候选窗错位时，可在 **应用偏好** 为它指定原生候选。
- 全拼模式下，输入 `openai`、`inkflow` 可优先得到 OpenAI、InkFlow。词表和混输开关在设置中心，短码、个人词条和固定位置仍有各自的优先规则。
- 中文模式下按 Shift + V 再输 `2*(3+4)` 可以得到 14。还支持金额大写、日期、Unicode、符号、拆字与表情。参见 [日常工具](docs/GUIDE.md#日常工具)。
- 从 v0.10 或 v0.11 升级时，关闭旧版设置窗口，解压新版，执行 `bash start.sh`，直接点 **升级至 0.12**。升级保留个人数据、已应用的主题和原有扩展开关。命令行入口为 `bash install.sh`。完成后请注销再登录。

## 输入响应与恢复

- 激活时在后台准备词库。系统根据处理器能力选择同一套水杉引擎的通用版或 x86-64-v3 版，保留本地整句模型。
- 连续输入时只绘制仍然有效的候选页。结束组词、停打约 30 秒后释放 Rune 进程。唤醒或重启期间可用原生候选继续输入。
- 打开 **设置中心 → 运行状态** 查看延迟、内存和回退次数，也可以单独重启候选窗。[实测结果与口径](docs/VERIFICATION.md)

## 日常输入

- 全拼支持混合简拼、单引号分隔和中途改词。试试 `shuruf` → 输入法、`xi'an` → 西安。`srf`、`wjtxy` 等缩写在“个人词库 → 编辑词表”中可修改。
- 中英文混输时能按词表保留技术名词的写法。试试 `jintianxierustdaima`、`anzhuangpython3.13`。回车仍可提交正在组词的原文。
- 每页可选 3 到 9 个候选，默认 5 个。Ctrl + 2、Ctrl + 3 选择第二、第三项。支持配对标点和光标后改词。
- 可选三份专业小词表，合计 70 条。支持合并个人词条 JSON、TSV 和 Rime 明码词表。清理前备份所选词条。Ctrl + Shift + F12 进入或退出临时无痕模式。

## 先体验

如果你已有打包好的 `InkFlow-0.12.0-Ubuntu26.04-x86_64.tar.gz`，完整解压，在解压后的目录执行 `bash start.sh`。打开设置中心。点击“主题工作台”可以独立试打，启动时不会自动安装插件或修改系统输入法。

- **输入与语言** 可选左 Shift、右 Shift、两侧 Shift、Ctrl、录制组合键或禁用。Fcitx5 默认占用左 Shift，建议用右 Shift 体验 InkFlow 内部中英文切换。
- **应用偏好** 记住每个应用上次手动选择的中英文，也可单独指定默认语言。终端、邮箱、网址和数值框默认使用英文，识别取决于应用向 Fcitx5 提供的信息。
- **快捷键** 支持录制、检查重复绑定、禁用和恢复默认。Fcitx5 的全局快捷键优先。
- **个人词库** 支持拼音、英文和快捷短语。添加读音 `mo liu`、内容“墨流”，保存后在系统里输入 `moliu`。短语默认按 Shift + K 后输入缩写。
- **候选与学习** 可调整候选数量、个人词库和自动学习。系统候选条上右键管理词条，支持置顶、固定位置、解除固定、移除和以词定字。
- **外观与主题** 可选择渲染模式，也可打开主题工作台，在不接触个人词库的情况下试打。

试试 `woyonggithub` 或 `nihoa`，分别会看到“我用 GitHub”和“你好”。工作台只预览候选，不读取或更新个人词库。

- 试试 `womingtianzaoshangqugongsi`。水杉的离线组句模型会比较同一读音的整句候选，本例首选“我明天早上去公司”。默认不读取应用正文，使用光标前正文和上屏后联想都需在“候选与学习”里单独开启。
- 英文词排在首位且与原文完整匹配时，可直接接数字。试试 `python3.13`、`192.168.1.1`。如习惯用数字选择英文候选，可在“输入与语言”关闭“英文后接数字”。
- 安装后用 `bash try.sh` 打开系统试写。输入 `wojiaoxiaoming`，按 F2 进入整句编辑，按 5 把“明”改为“铭”，再回车提交“我叫小铭”。左右键可定位其他字，Esc 可退回拼音。
- 设置中心的“候选与学习”页可开启本地词频学习，默认关闭。系统输入中两次选择 `xihu` 的“洗护”，之后会优先显示它。关闭学习停止新增记录，关闭个人词库恢复基础排序，卸载保留个人词库。
- 全拼纠错和中英文混输默认开启。全拼可以夹入词典中的英文单词，例如 `jintianxierustdaima` 的首选是“今天写 Rust 代码”。回车保留普通组词的原文。双拼不使用全拼纠错。
- 可以改颜色和字体，也可以直接编辑 TSX，控制布局、曲线、动画和点击区域。编辑出错时保留上一帧。
- 内置 10 套日常横排和 5 套实验主题。可将主题另存副本、导出、导入和恢复旧版本。
- “AI 设计”可复制提示词或连接兼容 Chat Completions 的接口。只有主动提交设计请求才会调用该接口，打字与选词在本地完成。主题脚本可读取当前拼音，建议仅运行可信代码。

[使用、安装与卸载](docs/GUIDE.md) · [主题开发](sdk/README.md) · [底层架构](source/README.md) · [隔离桌面验证记录](docs/VERIFICATION.md)

## 从源码构建

GitHub 的源码归档不含预编译程序和词库。准备 Python 3.12 以上、C++20、Fcitx5 开发头文件、binutils、Rustup 和 Rust 1.99.1。运行工作台还需要 GTK 4、PyGObject、Pycairo、中文字体及可用的图形后端。系统安装另需 GNOME Shell 50、已配置的 Fcitx5 和 GTK 4 输入模块。

```bash
git clone https://github.com/1797127235/inkflow.git
cd inkflow
rustup toolchain install 1.99.1 --profile minimal --component rustfmt
bash build.sh
tar -xzf build/InkFlow-0.12.0-Ubuntu26.04-x86_64.tar.gz -C build/
cd build/InkFlow-0.12.0-Ubuntu26.04-x86_64
bash start.sh
```

在源码目录完成构建后，也可直接运行 `bash scripts/start.sh` 打开设置中心。安装时请使用解压后的安装包，包内保留 `bash start.sh`、`bash install.sh` 等命令。

首次构建会下载 [水杉原生 Rust 引擎](https://crates.io/crates/msime-engine/0.2.0)、[全拼词库](https://github.com/metasequoiaime/msime/releases/tag/msime-engine-capi-v0.1.2)、[水杉整句排序模型](https://github.com/metasequoiaime/chinese-ime-lm/releases/tag/model-v1)、[Rune](https://github.com/anomalyco/rune)、[PsychoScript](https://github.com/anomalyco/psychoscript) 和 Cargo 依赖。水杉引擎版本和依赖校验值见 [Cargo.lock](source/core/Cargo.lock)，词库、模型和渲染框架版本见 [pins.json](source/pins.json)。构建不需要 sudo，也不会自动安装输入法。

## 开发与验证

在已构建的仓库根目录执行下列命令。测试使用临时数据目录，不安装输入法。TypeScript 检查需要另备 `tsc`。

```bash
bash tests/check.sh
CARGO_TARGET_DIR="$PWD/source/target" cargo +1.99.1 test --locked --profile prototype --manifest-path source/ui/Cargo.toml
python3 source/bindings/generate.py --scan source/rune --check
tsc -p sdk/tsconfig.json
```

| 目录或入口 | 职责 |
| --- | --- |
| [app](app) | GTK 工作台、场景预览和主题编辑，入口为 [studio.py](app/studio.py)，图标及插图位于 [assets](app/assets) |
| [scripts](scripts) | 启动、试打、安装、卸载和主题管理脚本 |
| [source/core](source/core) | 水杉原生会话与平台 C 接口，处理按键、候选页、预编辑和提交 |
| [source/plugin](source/plugin) | Fcitx5 插件与水杉查词进程 |
| [source/ui](source/ui) | Rust 渲染进程、主题热更新和几何命中测试 |
| [extension](extension) | GNOME Shell 候选窗、光标定位和点击转发 |
| [sdk](sdk) 和 [themes](themes) | 主题 SDK、示例和内置主题 |
| [source/bindings](source/bindings) | 绑定生成器、导出策略和上游 API 检查 |

## 第三方组件

框架、引擎、词库、字体及依赖各自遵循其原有许可。渲染器和 Fcitx5 的声明见 [licenses](licenses/)，构建脚本会将水杉的许可和来源说明随对应组件放进安装包。本仓库尚未为 InkFlow 自有代码指定开源许可证。
