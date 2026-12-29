<p align="center">
  <img src="app/assets/inkflow.svg" width="72" height="72" alt="">
</p>
<h1 align="center">InkFlow</h1>
<p align="center"><strong>基于 Rune 的中文拼音输入法</strong></p>
<p align="center">
  <a href="#安装与试用">安装</a> ·
  <a href="#六套横排主题">主题</a> ·
  <a href="#连接-ai">连接 AI</a> ·
  <a href="sdk/README.md">Rune UI SDK</a> ·
  <a href="docs/GUIDE.md">使用指南</a>
</p>

> 把候选条改成深蓝色，右边画一轮山间的月亮。选中的词用浅金色斜切标签，点击范围也跟着斜边走。另存为「月岭」。

<p align="center">
  <img src="docs/moonrise.png" width="700" alt="输入 yue'liang 时，月岭主题用浅金色斜切标签突出「月亮」，右侧是夜空和山脊">
</p>

<details>
<summary>对照同一输入框里的默认主题「墨黑」</summary>

<p align="center">
  <img src="docs/nocturne.png" width="700" alt="同样输入 yue'liang，墨黑主题使用紧凑的黑白横排与圆角高亮">
</p>

</details>

这两张图截自同一个 GTK 4 文本框。「月岭」由 AI 用 TSX 编写，通过 InkFlow 的 MCP 服务校验并应用。日常输入在本机完成，断开 AI 后主题照常工作。

**试用「月岭」**　保存 [moonrise.json](docs/moonrise.json) 原文件，在「个性化 → 视觉主题 → 自定义主题 → 管理 → 导入主题」中打开。主题脚本能读取正在输入的拼音，请只导入可信代码。

## 日常输入

全拼和五种双拼都可离线使用。全拼输入 `nihao` 后按空格上屏「你好」，数字键选择当前页对应的候选，Tab 临时展开到 9 项。

InkFlow 随包提供 librime 和雾凇拼音，不依赖系统安装的其他输入法。独立词库和快捷短语默认留空，可按需[导入词库或添加自己的写法](docs/GUIDE.md#独立词库与快捷短语)。[引擎架构与边界](tasks/plan.md)说明了学习数据和原有功能的变化。

## 六套横排主题

在同一个 GTK 4 编辑器里输入「今晚去山顶看」和 `liuxingyu`，比较五个候选的字距、高亮和插画位置。

<p align="center">
  <img src="docs/themes/dark.png" width="850" alt="深色编辑器中，黑曜、流光、水墨、极光、留白和像素六套主题都高亮第一项「流星雨」">
</p>

[浅色背景对照](docs/themes/light.png) · [黑曜](docs/themes/obsidian.json) · [流光](docs/themes/liquid.json) · [水墨](docs/themes/sumi.json) · [极光](docs/themes/aurora.json) · [留白](docs/themes/mono.json) · [像素](docs/themes/retro.json)

这六套是可选的静态主题。点名称保存 JSON 原文件，按「月岭」的方式导入即可。[切换主题](docs/GUIDE.md#切换主题)

## 让 AI 按应用调整输入习惯

> 只在 VS Code 里用系统候选窗，记住我上次用的是中文还是英文。其他应用继续用「月岭」。先给我看改动，等我确认。

假设全局主题已选「月岭」，只需改动 VS Code 的一条规则。切回聊天窗口，光标旁依然是「月岭」。你可以让 AI 在写入前列出改动，也可以在「AI 连接」里撤销上一次 AI 改动。

<details>
<summary>查看这次请求的实际配置差异</summary>

以应用标识 `code` 为例，`config_apply` 在预览时返回以下结果。

```json
{
  "applied": false,
  "changes": {
    "applications": { "code": "remember-native" }
  }
}
```

`remember-native` 表示记住该应用的输入语言，并交给 Fcitx5 显示候选窗。实际标识可在「输入习惯 → 管理应用」里核对。设置中心与 MCP 共用[同一套配置](source/README.md#配置与-mcp)。

</details>

在「词库管理 → 使用范围」中，可以让项目词库只在编辑器里参与候选。关闭「仅指定应用」后，该词库可用于所有普通应用。全拼和五种双拼都遵守同一范围。写周报时还可以用 [`weekly` 模板](docs/GUIDE.md#独立词库与快捷短语)插入当天日期和换行。

## 让 AI 编写输入方案

授权「Rime 个人方案与 Lua 脚本」后，AI 可以修改随包方案的副本，或使用 YAML、Lua 和内嵌词典创建独立方案。提交完整源码即可直接部署，支持切换和撤销。脚本会接触输入内容，只授权可信客户端。详见 [Rime 个人方案](docs/GUIDE.md#rime-个人方案)。

## 连接 AI

在「AI 连接」开启 MCP 服务，点击「复制配置」，将配置加入支持本地 stdio 的 AI 客户端。复现上面的两个例子，只需授权「主题设计」和「应用偏好」。

MCP 默认关闭。它不提供实时输入、Rime 用户词库或学习记录。独立词库和快捷短语分别授权，客户端可能把获准读取的内容发送给模型提供方。[连接与授权指南](docs/GUIDE.md#自己创作或交给-ai)

## 用 TSX 设计候选窗

「月岭」用**同一条路径**定义标签的形状和点击区域。把下面两处 `9` 改成 `0`，斜切标签就会变成矩形，原来切掉的两个角也能点了。

```tsx
function tag(w: number, h: number) {
  return [
    path.moveTo([9, 0]), path.lineTo([w, 0]),
    path.lineTo([w - 9, h]), path.lineTo([0, h]), path.close()
  ]
}
```

SDK 的 `tile` 接收这条路径。主题可以按 Rune 测出的文字宽度排布候选，也可以随时间绘制动画。修改已安装主题的 `index.tsx`，保存即可热更新。输入核心和平台输入服务负责选词与上屏。Linux 的 IBus 预览使用系统候选窗。

[写第一个主题](sdk/README.md#第一个主题) · [内置主题源码](themes/) · [可用的 Rune 绘图接口](source/bindings/generated/API.md)

## 安装与试用

| 平台 | 状态 | 构建与安装 |
| --- | --- | --- |
| Linux x86_64 | Fcitx5 桌面版，另有 IBus 系统候选窗预览 | [Linux 指南](source/linux/README.md) · `bash build.sh` |
| Windows 11 x64 | 开发预览，含安装程序、托盘、Rune 设置、TSX 主题和 MCP，待实机验收 | [Windows 指南](source/windows/README.md) · [签名与验收](source/windows/release/README.md) · `./build.ps1` |

### Windows 11 x64 预览版

运行 `InkFlow-Windows11-x64-Setup.exe`，从开始菜单打开 InkFlow，按 Win + 空格切换输入法。左击托盘打开 Rune 设置中心，右击可开启登录启动。另提供 ZIP 和 PowerShell 安装脚本。预览版尚未签名，实机验证步骤见 [Windows 指南](source/windows/README.md)。可配置输入偏好、快捷键、词库与主题，也可在「AI 连接」中授权本地 MCP 客户端。MCP 默认关闭。

### Linux 桌面版

目标环境为 **Ubuntu 26.04 x86_64、GNOME Shell 50、Wayland**。Fcitx5 和 IBus 共用同一个用户安装目录，请任选一种。切换框架前先卸载已安装的版本。

- **IBus 预览**　先确认解压目录中有 `lib/inkflow-ibus`。运行 `bash start.sh`，点「安装输入法 → 改用 IBus」，或执行 `bash install.sh --ibus`。注销再登录，在系统键盘设置中添加中文输入源 InkFlow。使用系统候选窗和键盘选词。[支持范围与依赖](docs/GUIDE.md#ibus-预览)
- **Fcitx5 ≥ 5.1.19**　支持 Rune 自绘候选、鼠标点选和主题。以下为这条路径的安装步骤。

<details>
<summary>安装 Ubuntu 运行依赖</summary>

```bash
sudo apt install fcitx5 fcitx5-config-qt fcitx5-frontend-gtk4 \
  python3-gi libsnappy1v5 libunwind8 liblzma5 libxkbcommon0 libasound2t64 pulseaudio-utils fonts-noto-cjk bubblewrap util-linux
```

</details>

首次使用 Fcitx5，请先启动它，运行 `fcitx5-configtool`，在当前分组添加常用键盘或输入法并应用。

<details>
<summary>从 GitHub 获取源码并构建安装包</summary>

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

在仅有一个 InkFlow 安装包的目录执行以下命令。已经解压的用户可以直接在解压目录运行 `bash start.sh`。

```bash
packages=(InkFlow-*-Ubuntu26.04-x86_64.tar.gz)
tar -xzf "${packages[0]}"
cd "${packages[0]%.tar.gz}"
bash start.sh
```

保存工作后，以普通用户点击「安装输入法」。安装器会备份配置并短暂重启 Fcitx5。注销桌面再登录，从 Fcitx5 菜单选择 **InkFlow**。要显示「月岭」，请在「个性化 → 视觉主题 → 渲染方式」选择「自动」，并确保 GNOME 扩展已连接。

[重装](docs/GUIDE.md#安装与试写) · [卸载](docs/GUIDE.md#卸载与恢复) · [候选窗排查](docs/GUIDE.md#如果没看到候选窗) · [架构与构建](source/README.md) · [实测记录](docs/VERIFICATION.md) · [反馈问题](https://github.com/1797127235/inkflow/issues)

第三方组件的许可见 [licenses](licenses/)。InkFlow 自有代码尚未指定开源许可证。
