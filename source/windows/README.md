# InkFlow · Windows 11 x64 开发预览

第五阶段修复部分 TSF 实现中配置未启用的问题，改进编辑器滚动、不可见光标和粘贴后的处理，提供签名及发布核验流程。支持全拼、五种双拼、鼠标选词、Rune 候选窗、Rune 设置中心、功能插件、CLI 和本地 MCP 服务。**默认预览包未签名，尚未通过 Windows 11 实机验收。** 建议在可还原的测试环境中使用。

## Language · 语言 · 語言

- 输入习惯 → 界面语言、中文输出。Windows 仍注册在中文（简体，中国）TSF 配置下，输出繁体无需更换键盘。
- 輸入習慣 → 介面語言、中文輸出。選擇「繁體」後重新輸入拼音即可看到繁體候選。
- Input → Interface language or Chinese output. Select Traditional to show and commit traditional characters. English mode is unchanged.

## 安装与启动

系统需要 Windows 11 x64 和中文（简体，中国）语言。安装需要管理员权限。先卸载旧版，两种安装方式任选其一。安装位置为 `%ProgramFiles%\InkFlow-Preview`，不会更改默认输入法。

1. 双击 `InkFlow-Windows11-x64-Setup.exe`，完成安装后从开始菜单打开 **InkFlow**。托盘和输入服务由普通用户运行。
2. 按 Win + 空格选择 InkFlow。若未列出，可在“时间和语言 → 语言和区域 → 中文（简体，中国）→ 语言选项 → 添加键盘”中查找，必要时注销后重新登录。
3. 在 64 位桌面编辑器内输入 `nihao`，按空格确认“你好”。左击托盘打开设置中心，右击可设置登录时自动启动、重启输入服务或退出。
4. 如需开机后自动运行，在托盘菜单勾选“登录时自动启动”。默认关闭，只为当前用户写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `InkFlow Preview`，再次点击可取消。退出托盘会结束本会话由它启动的输入和渲染进程，保留登录启动选择。

也可解压 `InkFlow-Windows11-x64-Preview.zip`，在管理员 PowerShell 中执行 `./Install.ps1`，再从普通用户会话执行 `./Start.ps1` 或使用开始菜单。

### 状态提示

托盘图标用“中”和“A”表示前台输入服务的中英文模式，紫色表示临时无痕，应用图标表示待命，红色感叹号表示输入服务已退出。切换模式时在当前显示器下方短暂提示，不激活窗口。托盘收到的状态消息只有线程编号、模式和提示标志，不含输入文本。输入服务异常退出后会有限次重试，持续失败时可从托盘重启。

### 卸载

切换到其他输入法，关闭相关应用、设置中心和 MCP 客户端。建议各使用者先在自己的会话关闭登录启动并退出托盘，尤其是用其他管理员账户卸载时。安装程序版从“设置 → 应用 → 已安装的应用”卸载。脚本版从解压目录用管理员 PowerShell 执行 `./Uninstall.ps1`。两种方式都保留 `%LOCALAPPDATA%\InkFlow` 下的词库、主题和偏好。DLL 被占用时按提示重启或注销后重试。

## 设置中心与输入偏好

按住右 Ctrl 约 0.35 秒，看到「正在聆听」后说话，松开上屏。也可按 Ctrl + Alt + V 开始免提输入，再按一次上屏，Esc 或切换输入框取消。「功能插件 → 听写」可以改键、选择麦克风、设置标点和录音行为。按住说话和免提输入都能单独绑定左、右 Ctrl、Alt 或 Shift。密码框、无痕模式和选中文字时不启动。首次使用请允许桌面应用访问默认麦克风。随包的 `InkFlow-Plugins.exe` 运行功能插件，`workers/InkFlow-Voice.exe` 负责采集，`workers/InkFlow-Worker-asr.exe` 负责离线解码。默认听写项目在本机用 X-ASR 识别中英文，也可由项目选择 HTTP 服务。设置页可分别启停各插件。开启松开后编辑确认时，用回车提交草稿，Esc 取消。

普通用户运行 `./Settings.ps1`，或双击已安装的 `InkFlow-Settings.exe`。脚本优先打开安装目录中的版本。解压目录中的设置中心也能独立运行，两个副本共享当前 Windows 用户的配置。无需管理员权限。修改输入偏好后，完成或取消当前拼音，再开始下一次输入。

| 页面 | 可以做什么 |
| --- | --- |
| 输入习惯 → Rime 个人方案 | [双拼键位、拼写规则、词典和 Lua](../../docs/GUIDE.md#rime-个人方案)共用方案编辑和切换入口 |
| 输入习惯 | 全拼、小鹤双拼、自然码双拼、微软双拼、首道双拼、智能 ABC 双拼，中英文混输、中文标点和自动配对 |
| 输入习惯 → 管理应用 | 为应用指定中英文或系统候选。应用标识使用小写程序名，如 `notepad` 或 `code` |
| 快捷键 | 录制组合键和功能键，配置切换输入语言、翻页、音节编辑、快捷工具和无痕模式 |
| 词库管理与快捷短语 | 导入、启停独立词库，限定应用，添加自定义短语和模板 |
| 个性化 → 视觉主题 | 每页 1 至 32 个候选，主题切换、导入导出和渲染方式。字号和序号由主题源码控制 |
| 个性化 → 打字音效 | 试听轻雨、静电容、青轴、薄键和打字机五套音效，单独调节五种操作的音量和开关。MCP 使用「输入设置」权限，详见[打字音效](../../docs/GUIDE.md#打字音效) |
| 隐私与数据 | Rime 本地学习默认关闭。可导出设置、恢复默认或导入配置。导入会替换应用规则，主题代码单独导入 |
| 帮助 → 诊断 | 查看当前 Windows 会话的输入服务、候选窗服务是否可用，以及全局渲染偏好 |

中文模式下直接输入 `dianzan` 可选 👍，输入 `kaixin` 可选「开心」、😄 和 `(*^▽^*)`。输入 `jiantou` 可选 →，输入 `zuojiantou` 可选 ←。Emoji、颜文字和特殊符号均支持全拼和双拼，可离线使用。

设置中心和命令行通过同一个 Store 管理主题。请使用 Windows 版本导出的完整 `inkflow-settings-9` 设置备份。导入时会拒绝不支持的字段。Windows 使用内置简繁转换，暂不提供 Fcitx5 的全半角扩展，也未移植上屏重选、读取光标周边文本、路径及数字连续输入的专用规则。系统占用的快捷键可能无法生效。

## 预编辑位置与应用自绘候选

预编辑指选词前仍在修改的拼音或组合文本。在「个性化 → 视觉主题 → 预编辑位置」选择全局位置，在「输入习惯 → 管理应用」为单个进程选择「跟随全局」「输入框内」或「候选窗内」。修改在下次开始输入时生效。

- **输入框内**（默认）将组合文字写入 TSF 组合范围，确认后上屏。
- **候选窗内**保留 TSF 组合范围作为定位锚点，选词前不把拼音写入正文。Rune 主题旁显示预编辑条，原生候选条将拼音与候选放在一起。使用此模式时，应用需要提供可定位的光标。
- **应用接管**由 [TSF UIElement 协议](https://learn.microsoft.com/en-us/windows/win32/tsf/uiless-mode-overview)自动协商。如果应用要求自己绘制候选，InkFlow 隐藏本地候选窗，组合文字在输入框内显示。应用允许 InkFlow 绘制时，才使用上面的预编辑位置与渲染偏好。「系统候选」控制 InkFlow 自己的原生候选条，不能强制应用接管。

安装程序注册 TIP 的 UIElement 能力，更新时须重新注册新版 DLL。候选接口按 Rime 当前可见页提供文字和高亮位置，索引从 0 开始。翻页后更新同一个元素的快照，继续由 Rime 处理翻页和选词。提交、取消、焦点切换或候选消失时结束元素。仅允许 TSF 元素的线程不启动依赖独立任务视图的交互操作。应用是否支持第三方输入法以及是否使用自己的界面，取决于应用本身。

### 通过 MCP 或 CLI 设置

MCP 调用 `config_describe`，CLI 使用 `InkFlow-CLI.exe config describe`。查看 `runtime.tsf`、`settings.preedit`、`policies` 和 `applications`。全局设置需要「输入设置」授权，按程序设置需要「应用偏好」授权。

例如，给一个原有规则为 `remember` 的编辑器指定候选窗预编辑，其他应用默认行内显示。以下内容可以直接作为 MCP 的 `config_apply` 参数，也可以保存为 UTF-8 文件 `request.json`。

```json
{
  "settings": { "preedit": "inline" },
  "applications": { "editor": "remember:panel" },
  "preview": true
}
```

```powershell
.\InkFlow-CLI.exe config apply --input request.json
```

确认预览后将 `preview` 改为 `false` 再提交。程序标识使用不带 `.exe` 的小写进程名。单条规则按完整值写入，保留原有的语言与渲染前缀。例如 `zh-native:inline` 表示中文、系统候选、行内预编辑。去掉位置后缀即可恢复跟随全局，`null` 会删除整条应用规则。MCP 的 `undo_last` 和 CLI 的 `undo last` 共用撤销记录。

## 插件与自动化

[功能插件](../../plugins/README.md)由 `InkFlow-Plugins.exe` 运行。默认听写调用 `workers/InkFlow-Worker-asr.exe`。自带程序的项目需要声明 `windows-x86_64` 目标及对应的 EXE 和依赖。启用的插件可直接以当前系统账户运行程序，更新后无需重新批准。Linux 程序不能直接作为 Windows 目标。

`InkFlow-CLI.exe` 与 `InkFlow-MCP.exe` 使用相同的 AI 管理开关、项目目录和撤销记录。关闭 AI 管理不改变插件启用范围。Windows 图形后端与 TSF 行为仍需 Windows 11 实机验收。

## 连接 MCP 客户端

1. 在「AI 连接」中打开「AI 管理（MCP 和 CLI）」，按需授予「输入设置」「主题设计」等权限。初次使用时总开关和各项授权均为关闭状态。
2. 点击「复制配置」，把 JSON 合并进支持 stdio 的客户端配置。客户端按需启动 `InkFlow-MCP.exe`。安装后请重新复制配置，以免客户端指向已删除的解压目录。
3. 先调用 `config_describe` 查看已授权的选项。可让客户端预览“把每页候选改成 7 个”，确认后再应用。用 `undo_last` 或设置中心中的「撤销」恢复最近一次 AI 修改。手动修改过的值会受到冲突保护。

MCP 通过本地标准输入输出通信，无需启动网络监听。每次调用重新读取权限。关闭任一授权后，已有连接下一次调用也会受限。工具覆盖配置、Rime 方案、Rune 界面、功能插件、项目包、撤销和运行诊断。授权按当前 Windows 用户保存，所有调用此程序的本地客户端共用这组权限。请只连接可信客户端。

| 相对 `%LOCALAPPDATA%\InkFlow` 的路径 | 用途 |
| --- | --- |
| `studio` | 设置、应用规则、独立词库、短语、按键映射、权限与撤销历史 |
| `studio/extensions.json`、`studio/objects` | 功能插件目录、启用范围与资源对象 |
| `work/input.conf` | 共用核心读取的运行配置 |
| `user/rime`、`user/rime-learning/<learning_id>` | Rime 管理的内置方案与个人方案学习数据 |
| `themes`、`active` | 自定义主题与当前全局主题 |

## 切换和编辑主题

打开「个性化 → 视觉主题 → 自定义主题 → 管理」可选择、导入和导出主题。也可在解压目录或安装目录中用普通用户 PowerShell 执行以下命令。预览包附带 16 套内置主题和「月岭」示例，默认使用 `nocturne`。

```powershell
./InkFlow-CLI.exe project list
./InkFlow-CLI.exe project select --kind ui --id moonrise
./InkFlow-Config.exe import my_moon ./examples/moonrise.json
```

最后一条命令导入并启用一份可编辑的副本。也可以使用 Windows 或 Linux 设置中心导出的主题 JSON，包含 `manifest`、`files` 和可选的 `assets`。使用未占用的 ID，长度 1 至 48 个字符，限英文字母、数字、下划线和连字符。仅加载可信的主题。预览版没有为脚本进程配置操作系统级沙箱。

- 在 `%LOCALAPPDATA%\InkFlow\themes\my_moon` 编辑 UTF-8 编码的 `index.tsx`、`manifest.json` 或附加模块。也可以直接把完整的主题目录放到 `themes` 下，再按目录名选择。用户目录优先于同名的内置主题。
- 主题使用共用的 Rune API 4。解压目录内的 `sdk` 提供类型和示例，运行库已编入渲染程序。候选窗显示期间自动检查更新。当前主题的代码有语法错误时保留上次成功的版本。运行 `./InkFlow-Panel.exe --check my_moon` 查看校验结果。选择记录保存在 `%LOCALAPPDATA%\InkFlow\active`。
- 默认使用 CPU 绘制静态主题，对动画或声明需要 GPU 的主题尝试 GPU。用 `./InkFlow-Panel.exe --check-gpu cyber` 单独检查 GPU 绘制。如遇驱动问题，先退出托盘和当前会话的 InkFlow-Host，再设置 `$env:INKFLOW_RENDERER = 'cpu'` 并执行 `./Start.ps1`。渲染进程异常时临时显示原生候选条，仍可用键盘选词。服务自动尝试以 CPU 模式恢复。

## 键盘、鼠标与实机验收

| 操作 | 应有结果 |
| --- | --- |
| 输入 nihao，按空格或 1 | 提交“你好”，候选窗关闭 |
| 点击「月岭」的候选词，再试斜边外的空白 | 点中候选才提交，候选窗不抢走编辑焦点 |
| 在不同缩放比例的屏幕边缘输入，切换「星轨」 | 候选窗限制在当前工作区，底部空间不足时向上显示，点击位置与标签对应 |
| 输入 `jinx`，第二项显示「进行」时按 2 | 上屏「进行」。即使首项是英文，数字也优先选择当前页对应的候选 |
| 输入 ni，按住 ↑ 或 ↓ | 逐项跨页移动高亮，到首尾停止。数字键仍按本页序号选词 |
| Page Up / Page Down，或减号 / 等号 | 上一页或下一页，可在「快捷键 → 候选与翻页」修改 |
| 主题翻页 | 主题可用 ime.page 提供翻页控件，滚动列表使用 Rune 的原生滚动 |
| 输入 niho，按左方向键，再输入 a 和空格 | 在拼音中间完成修改，提交“你好” |
| Backspace、Delete、Home、End | 编辑正在输入的拼音 |
| Enter / Esc | 原样提交拼音 / 取消 |
| Ctrl + Shift + F12 | 切换当前输入服务实例的临时无痕模式，取消正在编辑的拼音，停用个人词库、学习和自定义短语 |
| Ctrl + 空格 | 在当前输入服务实例中切换中英文，系统或应用可能占用此快捷键 |
| 切换输入框、停用输入法、退出输入服务 | 不把上一处未完成的拼音提交到新输入框。服务不可用时回到应用原有按键处理 |
| 在密码框、只读框试用无敏感内容的样例 | 不显示拼音或候选。不同应用的字段标识仍需逐项验证 |

### 在真实应用中复测

在普通用户会话中启动 InkFlow，切换到中文全拼。繁体输出可在设置中心选择「中文输出 → 繁体」。

| 环境 | 通过条件 |
| --- | --- |
| 记事本、VS Code | 连续输入 `nihao` 空格和 `zhongguo` 数字 1，按所选模式严格匹配“你好中国”或“你好中國”。撤销、复制、粘贴仍由编辑器处理 |
| Edge、Chrome | 检查输入框、多行文本和富文本组合事件与结果。另行观察密码和只读框，勿用真实密码 |
| Word x64 | 在空白文档选中一段文字，用“你好”替换。滚动、切换文档和移走光标时不遗留候选或误提交 |
| 多屏、系统会话 | 在不同 DPI 屏幕间移动编辑器，检查候选锚点。开启登录启动后重新登录确认只有一个托盘，关闭后再登录确认未自动启动 |

## 从源码构建

使用 Windows 11 x64、Visual Studio 2022 的“使用 C++ 的桌面开发”及 Windows 11 SDK、CMake 3.21+、Rustup、Python 3.12+ 和 NSIS 3.10+（含英文、简体中文和繁体中文语言包）。确保 `python`、`cmake`、`cargo` 在 PATH 中，`makensis.exe` 在 PATH 或 NSIS 默认安装目录。从仓库根目录执行以下命令。

```powershell
$rust = (Get-Content source/pins.json -Raw | ConvertFrom-Json).rust
rustup toolchain install "$rust-x86_64-pc-windows-msvc" --profile minimal
./build.ps1
```

如果默认 Rust 主机为 GNU，请在使用 MSVC 主机工具链的终端运行。首次构建会下载锁定的 Cargo 依赖、Rune、PsychoScript、词库及模型。产物为 `build/InkFlow-Windows11-x64-Setup.exe` 和 `build/InkFlow-Windows11-x64-Preview.zip`。构建过程不注册 DLL。

Windows 构建使用 Release 优化，另生成 SHA-256 和逐文件清单。在仓库根目录运行 `python -B source/windows/release/verify.py build` 核对打包结果。签名机用 `./build.ps1 -Sign`，需要指定证书和时间戳服务。完整步骤见仓库中的 `source/windows/release/README.md`。

## 平台边界

- `tray/` 通过 Windows 作业对象管理本会话的输入服务，恢复资源管理器重启后的图标。`installer/` 提供 NSIS 和 PowerShell 两套入口。
- `tsf/` 实现 COM 工厂、系统注册、按键映射、编辑会话与组合文本。只有拿到同步写权限后才向引擎请求按键处理，选词结果通过 TSF 写回。遇到只读、禁用输入或已识别的敏感字段时放行。
- `host/` 是普通用户进程，每个连接持有单独的 Rust 会话。`resources/rime/bin/inkflow-rime.exe` 以匿名管道处理输入，使用随包的 `rime.dll`。构建时通过 CMake 和 MSVC 编译工作进程，在 Windows 本地生成词库与拼写索引。不能复制 Linux 编译出的 Rime 数据。
- `ipc/` 使用按 Windows 会话命名的本机管道，限当前用户访问。客户端核对服务程序路径。输入管道使用 v7。TSF 用 IFC7 前导消息绑定应用标识（去掉 .exe 的小写进程名，长度 0 至 128 字节），连接关闭即释放会话。未知应用不使用限定词库。候选窗管道独立。IF07 输入请求包含按键、候选页令牌、选词索引、无痕、Shift 和配对标记。回复携带当前候选操作、工具和网址状态，TSF 从实际显示的候选页读取选中行和令牌。服务、客户端和诊断使用[同一份协议定义](../bindings/spec/protocol.json)。鼠标提交前再次核对输入上下文和候选页，丢弃过期点击。
- `panel/` 的 InkFlow-Panel 独立进程复用 `source/ui`。TSF DLL 通过异步管道发送当前拼音和候选页，接收预乘 BGRA 像素和点击区域，用 Win32 分层窗口显示。脚本编译和绘制在应用进程外完成。
- Windows 版暂未支持 x86、ARM64、受限应用容器、安全桌面及沉浸式激活模式。仍需在 Windows 11 的记事本、浏览器、Office 和多屏缩放场景逐项验证。
