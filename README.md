<p align="center">
  <img src="app/assets/inkflow.svg" width="88" height="88" alt="InkFlow 黑白 iF 标志">
</p>
<h1 align="center">InkFlow</h1>
<p align="center">
  <strong>InkFlow</strong><br>
  全拼与双拼 · 中英文混输 · 离线组句 · 可定制的候选条
</p>
<p align="center">
  <a href="#实际输入">实际输入</a> ·
  <a href="#安装与试用">安装与试用</a> ·
  <a href="#日常操作">日常操作</a> ·
  <a href="#设置中心">设置中心</a> ·
  <a href="#候选外观">候选外观</a> ·
  <a href="docs/GUIDE.md">完整指南</a>
</p>

![在 GTK 文本框里连续输入 bangwoxiegedockerfile，按空格确认“帮我写个 Dockerfile”，再输入中文句号](docs/input.gif)

## 实际输入

**v0.17** 改进长句切分与同音词排序。输入 `ninkanzheyanganpaikeyima` 可以得到「您看这样安排可以吗」。F2 改句时用 Home 和 End 定位首尾。个人词库新增「办公与协作」，默认英文写法新增 PyTorch、FastAPI 和 DeepSeek 等。

**v0.16** 加快全拼组句，参考前文区分“九点”和“酒店”。选错字词时，可按 **Ctrl + Shift + 退格** 调回候选。此功能默认关闭，需在「隐私与数据」开启，详见[系统输入和改字](docs/GUIDE.md#系统输入和改字)。

**v0.15** 改善了中文简拼与短英文片段的排序。例如 `zhongguorm` 可优先显示「中国人民」，`beijign` 可直接选「北京」。组词时按 **Shift + 退格** 删除光标左侧的一个音节。个人词库新增[恢复默认权重和词频备份](docs/GUIDE.md#个人词条与无痕模式)。

在中文模式下直接打 `bangwoxiegedockerfile`，按空格就能写出「帮我写个 Dockerfile」。InkFlow 会按词典补全英文大小写和空格，中途不用切换输入法。

动图录自 GNOME Wayland 桌面上的 GTK 4 文本框。候选顺序会随个人词库、固定位置和学习记录变化。

| 试着输入 | 实际效果 | 用到的功能 |
| --- | --- | --- |
| `nihap` | 确认「你好」，末尾不会多出一个 `p` | 全拼邻键纠错 |
| `mingtianjiudian` | 「明天九点」排在「明天酒店」前，两项都能选 | 时间短语优先 |
| `wjtxqcs` | 我今天想去超市 | 内置简拼，可在词表里修改 |
| `xihu` | 启用学习后，连续两次选择「洗护」，再次输入时可升至首选 | 本地词频学习，默认阈值 2 次 |

全拼下默认开启错序和邻键纠错。英文写法、简拼和整点短语会用到[内置词表](app/vocabulary.txt)或预设规则。[查看哪些输入需要词表](docs/GUIDE.md#全拼与双拼)

输入 `shuru` 时，按一次 <kbd>Tab</kbd> 把默认的五个候选展开到最多九个。按数字或点击选词，下一次组词会恢复原来的数量。

![输入 shuru 后展开九项候选，首选为“输入”，第九项为“述”](docs/candidates.png)

[查看试打环境与记录](docs/VERIFICATION.md) · [了解组句与排序](docs/GUIDE.md#组句与联想)

## 安装与试用

当前版本面向 **Ubuntu 26.04 x86_64、GNOME Shell 50、Wayland**。系统输入需要 **Fcitx5 5.1.19 或更新版本**。Windows 和 macOS 暂无安装版。

### 1. 准备环境

在 Ubuntu 上可用以下命令安装运行依赖。已有相应组件可以跳过。

```bash
sudo apt install fcitx5 fcitx5-config-qt fcitx5-frontend-gtk4 \
  python3-gi libxkbcommon0 fonts-noto-cjk bubblewrap util-linux
```

首次使用 Fcitx5 时，请先启动它，运行 `fcitx5-configtool`，把常用键盘或输入法加入当前分组并应用。能在输入框里切换到这个分组后，再安装 InkFlow。

### 2. 获取程序

要使用图中的新版设置中心，请从 `main` 分支构建。GitHub 的「Download ZIP」只包含源码。构建需要 Ubuntu 26.04 自带的 Python 3 和 Rustup，首次运行会联网下载词库、整句模型、Rune 和编译依赖。已有构建好的安装包可以直接[解压与启动](#解压与启动)。

```bash
sudo apt install git curl build-essential binutils pkg-config libxkbcommon-dev libfcitx5core-dev fcitx5-modules-dev
command -v rustup >/dev/null || sudo apt install rustup
rustup toolchain install 1.99.1 --profile minimal --component rustfmt

git clone https://github.com/1797127235/inkflow.git
cd inkflow
bash source/cache.sh install  # 可选，安装项目专用的 Kache 和 cargo-sweep
bash build.sh
cd build
```

构建缓存默认在 `~/.cache/inkflow-build`。运行 `bash source/cache.sh status` 查看占用，运行 `bash source/cache.sh plan` 预览回收。详见[构建缓存与隔离测试](source/README.md#构建缓存与隔离测试)。

#### 解压与启动

在压缩包所在目录执行以下命令。刚完成构建时，当前位置就是仓库的 `build/` 目录。

```bash
tar -xzf InkFlow-0.17.0-Ubuntu26.04-x86_64.tar.gz
cd InkFlow-0.17.0-Ubuntu26.04-x86_64
bash start.sh
```

### 3. 安装到系统

- **在其他应用中使用**　保存手头的文档，在设置中心点「安装输入法」，或在解压目录运行 `bash install.sh`。用普通用户安装，无需 sudo。安装器会备份 Fcitx5 配置，保留原有输入法，并短暂重启正在运行的 Fcitx5。
- **安装完成后**　注销桌面再登录一次，让 GNOME 加载「InkFlow 候选窗」扩展。点击正文输入框，从 Fcitx5 菜单选择 **InkFlow**。

试着输入 `nihao`，按空格，再输入 `,shijie1.`，看看能否得到「你好，世界。」。想切回原来的拼音，直接从 Fcitx5 菜单选择即可。

<details>
<summary><strong>升级、卸载和候选窗排查</strong></summary>

- **更新已有安装**　关闭旧版设置窗口，在新构建的解压目录运行 `bash install.sh`。支持 v0.10 至 v0.16 升级和 v0.17 同版本重装。安装器会保留个人词库、应用规则、快捷键和已应用的主题。[安装与升级说明](docs/GUIDE.md#安装与试写)
- **卸载**　在解压目录运行 `bash uninstall.sh`。如果已经删了解压目录，默认安装位置也可运行 `bash ~/.local/share/inkflow/uninstall.sh`。卸载会保留个人词库和偏好设置。[卸载与恢复](docs/GUIDE.md#卸载与恢复)
- **只看到普通候选**　先确认「外观 → 渲染方式」没有选择「系统候选」，再检查 GNOME 扩展是否启用。扩展没连上时会使用原生候选。可在「帮助 → 诊断」查看连接、延迟、内存和回退次数，单独重启候选窗。[排查步骤](docs/GUIDE.md#如果没看到候选窗)

</details>

## 日常操作

| 想做什么 | 默认操作 |
| --- | --- |
| 切换中英文 | 轻按左或右 <kbd>Shift</kbd>，组词时默认提交原始拼音。左 Shift 被 Fcitx5 占用时可用右 Shift |
| 选词或翻页 | <kbd>↑</kbd> <kbd>↓</kbd> 移动高亮，空格确认。用 <kbd>-</kbd> 和 <kbd>=</kbd> 翻页 |
| 修改一段拼音 | <kbd>Shift</kbd> + <kbd>←</kbd> 或 <kbd>→</kbd> 按音节移动 |
| 修改整句中的一个字 | <kbd>F2</kbd> 进入改句，左右键逐字定位，Home / End 跳到首字或末字，选字后按回车提交 |
| 查看读音和释义 | <kbd>F8</kbd> 展开或收起当前候选的拼音和可用的离线释义 |
| 保留拼音原文或取消 | 普通组词时按回车提交原文，按 <kbd>Esc</kbd> 取消 |
| 切换临时无痕模式 | <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>F12</kbd> |

例如，输入 `wojiaoxiaoming` 后先别按空格。高亮普通中文整句后按 **F2**，把「我叫小明」的末字换成「铭」，再按回车提交「我叫小铭」。

Fcitx5 全局按键优先。中文模式还支持配对标点、金额大写、计算、日期、拆字和表情。[完整按键表](docs/GUIDE.md#默认按键) · [日常工具示例](docs/GUIDE.md#日常工具)

## 设置中心

设置窗口由 Rune 绘制，和 MCP 服务共用 Rust 配置层。从 v0.13、v0.14、v0.15 或 v0.16 升级会沿用原来的设置、授权和 MCP 启动路径。

从应用菜单打开 **InkFlow**，直接进入「输入习惯」。更改会自动保存，拼音和词库设置在下次组词时生效。

![InkFlow 输入习惯，包含拼音方案、中英文切换、应用语言记忆、智能纠错和中英文混输](docs/settings.png)

| 页面 | 可以做什么 |
| --- | --- |
| 输入习惯 | 选择全拼或小鹤、自然码、微软、手道、智能 ABC 双拼。通过「管理应用」让编辑器记住上次的语言，让终端默认英文 |
| 快捷键 | 录制、禁用或重置按键。轻按 Shift 切换中英文的行为也可以更改或关闭 |
| 个人词库 | 添加人名、英文写法和快捷短语，导入 JSON、TSV 或 Rime 明码词表，查看和调整已学习的词频 |
| 外观 | 切换候选样式、每页候选数和渲染方式 |
| 隐私与数据 | 开启本地词频学习，设置选中多少次后调高词频，备份输入选项、快捷键和应用规则 |

想固定某个词的位置，可以在 Rune 候选条上右键选择置顶或固定位置。若某个应用的候选窗定位不准，可以在「输入习惯 → 管理应用 → 添加应用」中把该应用的「候选窗」设为「系统候选」。

**本地数据**　拼音转换和整句排序在本机完成。自动学习、读取光标前正文和上屏后联想默认关闭。换电脑时，在「个人词库」中单独备份词条，自动学习记录不会随设置导出。[备份与迁移](docs/GUIDE.md#备份与迁移) · [个人词库与无痕模式](docs/GUIDE.md#个人词条与无痕模式)

## 候选外观

新安装默认使用「墨黑」。在「外观」中可以把每页候选数设为 3 至 9 个。「墨黑」「细线」「白瓷」支持调整文字大小和隐藏序号。其他主题沿用各自的排版。

![InkFlow 外观设置，当前使用墨黑、每页五项、字号 17、显示序号和自动渲染](docs/appearance.png)

- **渲染方式**　默认「自动」。静态主题用 Rune CPU 绘制，动画或需要 GPU 的特效用 Rune GPU 绘制。也可手动指定「Rune 静态」「Rune 动画」或使用 Fcitx5 的「系统候选」。
- **切换主题**　组词时按 <kbd>F6</kbd> 循环切换 11 套内置横排主题，也可以直接在「候选样式」中选择。
- **自定义主题**　在「外观 → 自定义主题 → 管理」导入、切换主题或导出当前设计。原主题会保留。

### AI 连接

安装后打开「AI 连接」，开启默认关闭的 MCP 服务，按需授权。点击「复制配置」即可在支持本地 stdio 的客户端添加 InkFlow。模型和账户由客户端管理。

![AI 连接与独立权限开关](docs/ai.png)

可以让 AI 把当前候选条改成深蓝色、每页显示七项，再把编辑器的默认输入语言设为英文。需要恢复时，在「AI 连接」点「撤销」。只有已授权的设置和主题能通过 MCP 读取或修改。实时输入、个人词条和学习记录不通过 MCP 提供。

[浏览内置主题](themes/) · [主题开发 SDK](sdk/README.md) · [AI 设计与导入](docs/GUIDE.md#自己创作或交给-ai)

## 开发与反馈

[水杉输入核心](source/core/) 负责拼音转换、排序和学习。[Fcitx5 插件](source/plugin/) 处理按键和上屏，[Rune 渲染进程](source/ui/) 绘制候选条，[GNOME Shell 扩展](extension/) 负责光标定位和点击。详见[架构与构建说明](source/README.md)和[依赖版本](source/pins.json)。

<details>
<summary>从源码验证修改</summary>

在仓库根目录执行以下命令。第一步同步 `lib/` 和 `resources/`。`tests/check.sh` 已包含设置中心和候选窗的 Rust 库测试、主题检查、六种拼音方案的查词检查及输入核心回放。具体条件见[验证范围](docs/VERIFICATION.md#如何复查当前版本)。

```bash
bash build.sh
bash tests/check.sh
bash tests/quality.sh  # 可选，对比水杉原始候选和实际显示的候选
# 修改主题或 SDK 后可另做以下检查
( source source/cache.sh && inkflow_lock_cache && python3 source/bindings/generate.py --scan source/rune --check )
tsc -p sdk/tsconfig.json  # 需另装 TypeScript
```

[Rune 设置中心](source/desktop/src/settings/) · [配置定义](source/desktop/src/registry.json) · [默认快捷键](app/shortcuts.conf) · [启动与安装脚本](scripts/) · [Rune 绑定生成器](source/bindings/)

</details>

[报告问题](https://github.com/1797127235/inkflow/issues)时，请写明桌面环境、应用名称、输入的拼音、期望结果和实际候选。可用虚构的人名或句子复现，避免公开个人词库和私人文本。

第三方组件各自遵循原有许可，详见 [licenses](licenses/)。构建时会附上水杉及相关数据的许可和来源说明。InkFlow 自有代码尚未指定开源许可证。
