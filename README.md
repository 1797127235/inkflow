<p align="center">
  <img src="app/assets/inkflow.svg" width="72" height="72" alt="">
</p>
<h1 align="center">InkFlow</h1>
<p align="center"><strong>一款可以让 AI 为你开发新功能的中文输入法</strong></p>
<p align="center">
  <a href="#安装与试用">安装与试用</a> ·
  <a href="#让-ai-动手">让 AI 动手</a> ·
  <a href="#开发自己的扩展">开发自己的扩展</a> ·
  <a href="docs/GUIDE.md">使用指南</a>
</p>

InkFlow 支持全拼和五种双拼，装好就能离线打字。想换个键位、重新设计候选窗，甚至做一个设置里找不到的功能，都可以直接告诉 Codex、Claude Code 等 AI 工具。

> 我写小说时，想在桌面上养一片星空。每打满 500 字就点亮一颗星。点一下星空，就能看到距离下一颗星还差多少字。保留我的小鹤双拼和候选窗。

通过 MCP 或 CLI，AI 可以读取你正在用的方案、主题和插件源码，写一个独立插件，直接装到你的输入法里。以后想把星空换成花园，只改画面就行。**关掉 AI，已经装好的本地功能照常运行。**

「写作星空」是一个[定制示例](#从写作星空开始)。随包的[听写](plugins/dictation/)、[打字音效](plugins/sounds/)和[打字鲸鱼](plugins/pet/)也是独立插件。打开听写，鲸鱼娘会戴上耳机，声波随音量跳动。点她桌上的显示器，还能试听当前的打字音效。[看看这三个插件如何配合](plugins/pet/#插件联动)

## 先挑一套喜欢的候选窗

在设置中心打开「个性化 → 视觉主题 → 候选样式」。喜欢横排可以试试「工坊」的机械键帽、「山眠」的纸雕山水和「蛾月」的彩色珐琅。喜欢竖排可以选「末班车」，亮起的站点会跟随选词移动。

<p align="center">
  <img src="docs/themes/collection.png" width="720" alt="工坊、山眠、蛾月的横排候选窗，以及末班车的竖排车票">
</p>

喜欢简约排版，可以选「白昼」的红色下划线、「夜航」的深色横条、「浮岛」的独立胶囊，或「页边」的竖排书签。

<p align="center">
  <img src="docs/themes/simple.png" width="660" alt="左侧从上到下为白昼、夜航、浮岛，右侧为竖排的页边">
</p>

「凝露」用一颗蓝色水珠包住选中的词。「深海」把候选词排在鲸鱼游过的海面下，金色流星标出当前选词。

<p align="center">
  <img src="docs/themes/water.png" width="660" alt="上方是凝露的浅蓝玻璃候选窗，下方是深海的鲸鱼与珊瑚">
</p>

随包还有会跟着打字敲键的「鲸鱼娘」。喜欢日食动画，可以单独导入[日冕](docs/themes/eclipse.json)。[主题使用指南](docs/GUIDE.md#切换主题)

## 让 AI 动手

打开设置中心的「AI 连接」，启用默认关闭的「AI 管理（MCP 和 CLI）」。点击「复制配置」，把配置加入支持本地 MCP 的 AI 客户端，重新连接后就能提出要求。也可以让有终端访问能力的 AI [直接使用 CLI](docs/GUIDE.md#通过命令行管理-inkflow)。

**想试试？挑一句发给 AI。**

| 你可以这样说 | AI 会改哪里 |
| --- | --- |
| 从小鹤双拼复制一份个人方案，交换第二键 K 和 L，原方案留着。 | [Rime 个人方案](docs/GUIDE.md#rime-个人方案) |
| 把我这份小说人物表做成词库，只在写作软件里用，聊天时别推荐这些名字。 | [独立词库和应用范围](docs/GUIDE.md#限定词库使用范围) |
| 把「水墨」改成夜景。选中哪个词，月亮就移到它上方。 | [Rune 候选窗](sdk/README.md) |
| 保留按住右 Ctrl 说话的习惯，松开后先让我改字，按回车再上屏。 | [听写插件](plugins/dictation/) |
| 给 InkFlow 写一个独立插件。在写作软件里每打满 500 字，桌面上就亮一颗星。点击星空查看进度。 | [功能插件和独立窗口](plugins/README.md#事件订阅与独立窗口) |

AI 管理开启后即可发布个人方案和功能插件。修改主题、词库或应用偏好时，按需打开对应范围。MCP 和 CLI 共用项目和撤销记录，可以在「AI 连接」里撤销上一次 AI 改动。[连接与授权指南](docs/GUIDE.md#自己创作或交给-ai)

> [!IMPORTANT]
> 方案和主题脚本可以接触输入内容。插件可以携带原生程序，启用后及后续更新均直接以当前系统账户运行，无需逐次批准。请只连接可信客户端、安装可信项目。

## 开发自己的扩展

InkFlow 负责接收系统按键、管理输入焦点和提交文字。开发者可以分别发布输入方案、界面和功能插件。用户能单独替换其中一项，无需重新编译整个输入法。

| 想做什么 | 从这里开始 | 可以直接看的代码 |
| --- | --- | --- |
| 改变拼写、纠错、组词或候选顺序 | [Rime 方案 SDK](source/rime/SDK.md) · YAML、词典、Lua | [内置方案](source/rime/) |
| 设计候选窗、动画、独立窗口或 GPU 着色器 | [Rune 界面 SDK](sdk/README.md) · JS、JSX、TS、TSX、WGSL | [内置主题](themes/) · [着色器示例](sdk/shader.json) |
| 响应输入事件、定义快捷动作、接入设备和服务 | [PsychoScript 插件 SDK](plugins/README.md) · 事件、异步任务、原生程序 | [音效](plugins/sounds/) · [听写](plugins/dictation/) · [打字鲸鱼](plugins/pet/) |

### 从写作星空开始

随包的[打字鲸鱼](plugins/pet/main.ts)已经会统计上屏字数。参照它的[项目清单](plugins/pet/project.json)订阅 `input.committed`，就能复用同一套事件来点亮星星。

```ts
export default e => {
  if (e.type !== "activate" && e.type !== "input.committed") return

  const total = (e.state.total || 0) + (e.count || 0)
  return {
    state: { total },
    window: { stars: Math.floor(total / 500), remaining: 500 - total % 500 }
  }
}
```

这段脚本保存累计值，把星星数量和下一颗星所需的字数发给窗口。参考[打字鲸鱼的 Rune 视图](plugins/pet/whale.tsx)绘制星星、响应点击，再把插件的启用范围限定到写作软件。这里统计的是 InkFlow 提交的字符数，删除文档里的文字不会倒扣。上屏事件提供数量，不包含正文。

**不同作者的插件也可以配合。** 计数插件可以公开当前进度，让后来打开的桌面角色立即读到。每满 500 字发一次通知，角色就庆祝一次。角色还可以调用计数插件公开的清零动作。[查看两个插件如何订阅状态、发送事件和调用动作](plugins/README.md#插件实时协作)

需要换语音识别模型或接入第三方 SDK 时，插件可以通过 HTTP、WebSocket 连接服务，也可以携带[为目标平台编译的原生程序](plugins/README.md#原生程序)，由 Rune [显示程序输出的画面](plugins/README.md#外部画面)。第三方模型、依赖和适配程序由插件作者提供。

### 用 CLI 或 MCP 读写同一份项目

在 Linux 安装目录里，可以直接查看打字鲸鱼的完整源码和当前版本。

```bash
cd "${XDG_DATA_HOME:-$HOME/.local/share}/inkflow"
./inkflow project list
./inkflow project sdk --kind plugin
./inkflow project read --kind plugin --id pet
```

Windows 使用 `InkFlow-CLI.exe`。MCP 的对应工具是 `project_list`、`project_sdk` 和 `project_read`。修改后用 `project_apply` 提交完整项目和当前版本。CLI 使用 `project apply --input 文件名`，无需同时运行 MCP 服务。[发布与分享](docs/GUIDE.md#功能插件和分享)

## 安装与试用

| 平台 | 当前支持 | 安装入口 |
| --- | --- | --- |
| Ubuntu 26.04 x86_64 · GNOME Shell 50 · Wayland | 推荐 Fcitx5 ≥ 5.1.19，支持 Rune 候选窗、主题和鼠标点选 | [安装步骤](docs/GUIDE.md#fcitx5-安装) · [源码构建](source/linux/README.md#从源码重新构建) |
| Linux · IBus 预览 | 系统候选窗和键盘选词，与 Fcitx5 版二选一 | [IBus 指南](docs/GUIDE.md#ibus-预览) |
| Windows 11 x64 · 开发预览 | 默认安装包未签名，尚未通过 Windows 11 实机验收 | [安装与构建](source/windows/README.md) · [签名与验收](source/windows/release/README.md) |

<details>
<summary><strong>Ubuntu 上从源码构建安装包</strong></summary>

GitHub 的 **Download ZIP** 只提供源码。首次构建会联网下载 Rime、雾凇拼音词库、语音模型、Rune 和编译依赖。

```bash
sudo apt install git curl build-essential binutils pkg-config libasound2-dev libxkbcommon-dev libfcitx5core-dev fcitx5-modules-dev libibus-1.0-dev
command -v rustup >/dev/null || sudo apt install rustup

git clone https://github.com/1797127235/inkflow.git
cd inkflow
rust=$(python3 -c 'import json; print(json.load(open("source/pins.json"))["rust"])')
rustup toolchain install "$rust" --profile minimal --component rustfmt
bash build.sh
cd build
```

安装包位于仓库的 `build/` 目录。[构建说明](source/linux/README.md#从源码重新构建) · [缓存管理](source/linux/README.md#构建缓存)

</details>

<details>
<summary><strong>Ubuntu 上安装 Fcitx5 版</strong></summary>

先安装运行依赖。

```bash
sudo apt install fcitx5 fcitx5-config-qt fcitx5-frontend-gtk4 \
  python3-gi libsnappy1v5 libunwind8 liblzma5 libxkbcommon0 libasound2t64 pulseaudio-utils fonts-noto-cjk bubblewrap util-linux
```

首次使用 Fcitx5，请先启动它，运行 `fcitx5-configtool`，在当前分组添加常用键盘或输入法并应用。

在仅有一个 InkFlow 安装包的目录执行以下命令。如果已经解压，在解压目录运行 `bash start.sh` 即可。

```bash
packages=(InkFlow-*-Ubuntu26.04-x86_64.tar.gz)
tar -xzf "${packages[0]}"
cd "${packages[0]%.tar.gz}"
bash start.sh
```

保存工作后，以普通用户点击「安装输入法」。安装器会备份配置并短暂重启 Fcitx5。注销桌面再登录，从 Fcitx5 菜单选择 InkFlow。使用 Rune 主题时，将「个性化 → 视觉主题 → 渲染方式」设为「自动」，并[确认 GNOME 扩展已加载](docs/GUIDE.md#确认-gnome-扩展已更新)。

</details>

<details>
<summary><strong>Windows 11 上试用开发预览版</strong></summary>

运行 `InkFlow-Windows11-x64-Setup.exe`，从开始菜单打开 InkFlow，按 Win + 空格切换输入法。左击托盘图标打开设置中心。也可使用 [ZIP 和 PowerShell 安装脚本](source/windows/README.md#安装与启动)。

</details>

第一次试用时，在编辑器中输入 `nihao`，按空格确认「你好」。默认按住右 Ctrl 可本地听写。打字音效和打字鲸鱼可在「功能插件」中分别开启。

[使用指南](docs/GUIDE.md) · [默认按键](docs/GUIDE.md#默认按键) · [候选窗排查](docs/GUIDE.md#如果没看到候选窗) · [卸载与恢复](docs/GUIDE.md#卸载与恢复) · [反馈问题](https://github.com/1797127235/inkflow/issues)

[产品定位](docs/PRODUCT.md) · [架构与构建](source/README.md) · [当前进展](tasks/plan.md) · [验证记录](docs/VERIFICATION.md)

第三方组件的许可见 [licenses](licenses/)。InkFlow 自有代码尚未指定开源许可证。
