<p align="center">
  <img src="app/assets/inkflow.svg" width="88" height="88" alt="InkFlow 黑白 iF 标志">
</p>
<h1 align="center">InkFlow</h1>
<p align="center">
  <strong>一款为 Linux 桌面设计的中文拼音输入法</strong><br>
  全拼与双拼 · 中英文混输 · 离线组句 · 可定制的候选条
</p>
<p align="center">
  <a href="#实际输入">实际输入</a> ·
  <a href="#安装与试用">安装与试用</a> ·
  <a href="#日常操作">日常操作</a> ·
  <a href="#设置中心">设置中心</a> ·
  <a href="#主题工作台">主题工作台</a> ·
  <a href="docs/GUIDE.md">完整指南</a>
</p>

![在 GTK 文本框里连续输入 bangwoxiegedockerfile，按空格确认“帮我写个 Dockerfile”，再输入中文句号](docs/input.gif)

<p align="center"><sub>v0.12.0 试用版 · Ubuntu 26.04 x86_64 · GNOME 50 / Wayland · Fcitx5 5.1.19</sub></p>

## 实际输入

在中文模式下直接打 `bangwoxiegedockerfile`，按空格就能写出「帮我写个 Dockerfile」。英文单词的大小写和前面的空格会一起补上，中途不用切换输入法。

下表和动图来自隔离桌面的实际试打。候选顺序会随个人词库、固定位置和学习记录变化。

| 试着输入 | 实际效果 | 用到的功能 |
| --- | --- | --- |
| `nihap` | 确认「你好」，末尾不会多出一个 `p` | 全拼邻键纠错 |
| `mingtianjiudian` | 「明天九点」排在「明天酒店」前，两项都能选 | 时间短语优先 |
| `wjtxqcs` | 我今天想去超市 | 内置简拼，可在词表里修改 |
| `xihu` | 把学习阈值设为一次，选过「洗护」后，再打就能直接按空格选中 | 本地词频学习 |

输入 `shuru` 时，按一次 <kbd>Tab</kbd> 把默认的五个候选展开到九个。按数字或点击选词，下一次组词会恢复原来的数量。

![输入 shuru 后展开九项候选，首选为“输入”，第九项为“述”](docs/candidates.png)

[查看试打环境与记录](docs/VERIFICATION.md) · [了解组句与排序](docs/GUIDE.md#组句与联想)

## 安装与试用

当前版本面向 **Ubuntu 26.04 x86_64、GNOME Shell 50、Wayland**。系统输入需要 **Fcitx5 5.1.19 或更新版本**。Windows 和 macOS 暂无安装版。

### 1. 准备环境

在 Ubuntu 上可用以下命令安装运行依赖。已有相应组件可以跳过。

```bash
sudo apt install fcitx5 fcitx5-config-qt fcitx5-frontend-gtk4 \
  gir1.2-gtk-4.0 python3-gi python3-cairo fonts-noto-cjk
```

首次使用 Fcitx5 时，请先启动它，运行 `fcitx5-configtool`，把常用键盘或输入法加入当前分组并应用。能在输入框里切换到这个分组后，再安装 InkFlow。只体验工作台可以跳过分组配置。

### 2. 获取程序

**从 GitHub 构建**　仓库的「Download ZIP」只包含源码。v0.12.0 尚未在 GitHub Releases 提供预编译包。构建需要 Python 3.12 以上和 Rustup，首次运行会联网下载词库、整句模型、Rune 和编译依赖。已有安装包可以直接跳到[解压与启动](#解压与启动)。

```bash
sudo apt install git build-essential binutils pkg-config libfcitx5core-dev fcitx5-modules-dev
command -v rustup >/dev/null || sudo apt install rustup
rustup toolchain install 1.99.1 --profile minimal --component rustfmt

git clone https://github.com/1797127235/inkflow.git
cd inkflow
bash build.sh
cd build
```

#### 解压与启动

在压缩包所在目录执行以下命令。刚完成构建时，当前位置就是仓库的 `build/` 目录。

```bash
tar -xzf InkFlow-0.12.0-Ubuntu26.04-x86_64.tar.gz
cd InkFlow-0.12.0-Ubuntu26.04-x86_64
bash start.sh
```

### 3. 先试打，或安装到系统

- **只想试试**　打开左下角的「主题工作台」，在文档、聊天或代码场景中直接输入。预览不会更改 Fcitx5 配置，也不会读写个人词库。
- **在其他应用中使用**　保存手头的文档，在设置中心点「安装输入法」，或在解压目录运行 `bash install.sh`。用普通用户安装，无需 sudo。安装器会备份 Fcitx5 配置，保留原有输入法，并短暂重启正在运行的 Fcitx5。
- **安装完成后**　注销桌面再登录一次，让 GNOME 加载「InkFlow 候选窗」扩展。点击正文输入框，从 Fcitx5 菜单选择 **InkFlow**。打开应用菜单里的 **InkFlow → 系统试打**，也可以在解压目录运行 `bash try.sh`。

试着输入 `nihao`，按空格，再输入 `,shijie1.`，看看能否得到「你好，世界。」。想切回原来的拼音，直接从 Fcitx5 菜单选择即可。

<details>
<summary><strong>升级、卸载和候选窗排查</strong></summary>

- **升级**　从 v0.10 或 v0.11 升级时，先关闭旧版设置中心和工作台。在新版解压目录运行 `bash start.sh`，点击「升级至 0.12」。个人词库、应用规则、快捷键和已应用的主题会保留。[更早版本的升级方法](docs/GUIDE.md#安装与试写)
- **卸载**　在解压目录运行 `bash uninstall.sh`。如果已经删了解压目录，默认安装位置也可运行 `bash ~/.local/share/inkflow/uninstall.sh`。卸载会保留个人词库和工作台设置。[卸载与恢复](docs/GUIDE.md#卸载与恢复)
- **只看到普通候选**　先确认「外观与主题」选择了标准或高级模式，再检查 GNOME 扩展是否启用。扩展没连上时会使用原生候选。可在「运行状态」查看连接、延迟、内存和回退次数，单独重启候选窗。[排查步骤](docs/GUIDE.md#如果没看到候选窗)

</details>

## 日常操作

| 想做什么 | 默认操作 |
| --- | --- |
| 切换中英文 | 轻按 <kbd>Shift</kbd>。如果左 Shift 已被 Fcitx5 占用，可以试右 Shift |
| 选词或翻页 | <kbd>↑</kbd> <kbd>↓</kbd> 移动高亮，空格确认。用 <kbd>-</kbd> 和 <kbd>=</kbd> 翻页 |
| 修改一段拼音 | <kbd>Shift</kbd> + <kbd>←</kbd> 或 <kbd>→</kbd> 按音节移动 |
| 修改整句中的一个字 | <kbd>F2</kbd> 进入改句，左右键定位，选字后按回车提交 |
| 查看读音和释义 | <kbd>F8</kbd> 展开或收起当前候选的拼音和可用的离线释义 |
| 保留拼音原文或取消 | 普通组词时按回车提交原文，按 <kbd>Esc</kbd> 取消 |
| 切换临时无痕模式 | <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>F12</kbd> |

例如，输入 `wojiaoxiaoming` 后先别按空格。按 **F2**，把「我叫小明」的末字换成「铭」，再按回车提交「我叫小铭」。

在「快捷键」中可以录制、禁用或恢复绑定，Fcitx5 全局按键优先。中文模式还支持配对标点、金额大写、计算、日期、拆字和表情。[完整按键表](docs/GUIDE.md#默认按键) · [日常工具示例](docs/GUIDE.md#日常工具)

## 设置中心

在应用菜单搜索 **InkFlow** 打开设置中心，左上角可以搜索设置。

- **输入与语言**　选择全拼，或小鹤、自然码、微软、手道、智能 ABC 五种双拼。全拼支持混合简拼、字母错序和邻键纠错。
- **应用偏好**　可以让编辑器记住上次的语言，让终端默认英文。识别到邮箱、网址和数字输入框时会临时切到英文。遇到候选窗定位不准的应用，可以单独指定原生候选。
- **个人词库**　添加人名、英文写法和快捷短语，或导入 JSON、TSV 和 Rime 明码词表。可在候选条上右键置顶、固定位置或移除词条。
- **候选与学习**　设置每页 3～9 项。开启本地词频学习后，可选择 1、2、3、5 或 10 次作为调频阈值。在「个人词库」中可以查看和调整已学习的词频。

![设置中心的候选与学习页，可调候选数量、时间表达优先级和本地词频学习](docs/settings.png)

**数据与备份**　拼音转换和整句排序在本机完成。自动学习、读取光标前正文和上屏后联想默认关闭，可分别开启。「入门与备份」可以导出输入选项、快捷键和应用规则。个人词条需单独备份，自动学习记录不随设置导出。[个人词库与无痕模式](docs/GUIDE.md#个人词条与无痕模式)

## 主题工作台

在「外观与主题」中选择 **轻量**（Fcitx5 原生候选）、**标准**（默认，Rune 静态绘制）或 **高级**（Rune GPU 动画）。内置 10 套日常横排主题和 5 套实验主题。组词时按 <kbd>F6</kbd> 可轮换日常主题。

![主题工作台的文档场景，在“第一站”后输入 xihu，青岚主题显示“西湖”等候选](docs/preview.png)

工作台可以直接调整颜色、字体和间距，也可以用 TSX 编写布局、动画和点击区域，边改边预览。支持导入、导出和恢复历史版本。

「AI 设计」可以复制提示词，也可连接兼容 Chat Completions 的接口。只有主动提交设计请求时才会调用模型，发送设计描述、SDK 和固定示例，不附带试打内容或个人词库。主题脚本能读取当前拼音，请只加载可信代码。

[浏览内置主题](themes/) · [主题开发 SDK](sdk/README.md) · [AI 设计与导入](docs/GUIDE.md#自己创作或交给-ai)

## 开发与反馈

[水杉输入核心](source/core/) 负责拼音转换、排序和学习。[Fcitx5 插件](source/plugin/) 处理按键和上屏，[Rune 渲染进程](source/ui/) 绘制候选条，[GNOME Shell 扩展](extension/) 负责光标定位和点击。详见[架构与构建说明](source/README.md)和[依赖版本](source/pins.json)。

<details>
<summary>从源码验证修改</summary>

在完成构建的仓库根目录运行。检查脚本使用临时数据目录，TypeScript 检查另需安装 `tsc`。

```bash
bash tests/check.sh
CARGO_TARGET_DIR="$PWD/source/target" cargo +1.99.1 test --locked --profile prototype --manifest-path source/ui/Cargo.toml
python3 source/bindings/generate.py --scan source/rune --check
tsc -p sdk/tsconfig.json
```

[设置中心与工作台](app/) · [启动与安装脚本](scripts/) · [Rune 绑定生成器](source/bindings/)

</details>

[报告问题](https://github.com/1797127235/inkflow/issues)时，请写明桌面环境、应用名称、输入的拼音、期望结果和实际候选。可用虚构的人名或句子复现，避免公开个人词库和私人文本。

第三方组件各自遵循原有许可，详见 [licenses](licenses/)。构建时会附上水杉及相关数据的许可和来源说明。InkFlow 自有代码尚未指定开源许可证。
