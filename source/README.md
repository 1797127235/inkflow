# InkFlow 源码与构建

两个平台分别维护系统输入接口、窗口、构建和安装流程，使用同一份 Rust 输入核心、词库、Rune 渲染器和 TSX 主题。

| 平台 | 源码与说明 | 根目录构建入口 | 输入路径 |
| --- | --- | --- | --- |
| Linux x86_64 | [linux/](linux/README.md) | `bash build.sh` | Fcitx5 → 核心 → Rune 与 GNOME 扩展或系统候选窗。另有 IBus → 核心 → 系统候选窗预览 |
| Windows 11 x64 开发预览 | [windows/](windows/README.md) | `./build.ps1 -Test` | TSF → 命名管道 → 输入服务与核心 → Rune 离屏绘制与 Win32 分层窗口 |

## 共用代码

- [core/](core/src/session.rs) 负责拼音解码会话、纠错、排序和上屏结果。Linux 的 Fcitx5 插件和 [IBus 引擎](linux/ibus/engine.cpp) 调用 [C ABI](core/input.h)，Windows 输入服务直接调用 Rust API。
- [engine.py](engine.py) 按 [pins.json](pins.json) 下载并校验词库与模型，两端使用相同数据。[prepare.py](prepare.py) 为两端准备同一版本的 Rune 和 PsychoScript。
- [ui/](ui/src/) 的库提供两端共用的 TSX 编译、布局、命中区域和 CPU/GPU 绘制。Linux 入口在 [ui/src/main.rs](ui/src/main.rs)，Windows 入口在 [windows/panel/main.rs](windows/panel/main.rs)。[desktop/](desktop/src/) 提供共用的 Rune 设置中心、配置和 MCP 工具。Windows 本地目录、快捷键和诊断适配位于 [windows/desktop/](windows/desktop/)。
- [主题](../themes/) 和 [SDK](../sdk/README.md) 与平台目录分开维护。

以下文件表使用 Linux 的路径。Windows 用户数据与命令见 [Windows 指南](windows/README.md#设置中心与输入偏好)。Linux 的编译步骤见[源码构建](linux/README.md#从源码重新构建)和[缓存管理](linux/README.md#构建缓存与隔离测试)。

## 界面语言与中文输出

在设置中心第一项「输入习惯 / 輸入習慣 / Input」中可分别设置以下两项。Linux 和 Windows 使用同一份设置。

- **界面语言 / 介面語言 / Interface language** 可选跟随系统、简体中文、繁體中文或 English。默认跟随系统，繁体中文地区使用繁体，其余中文地区使用简体，其他语言回退到英文。它只控制界面，不改变中英文输入模式。此项仅允许本地修改。
- **中文输出 / 中文輸出 / Chinese output** 默认简体。选择繁体后从下一次拼音输入生效。例如输入 `zhongguo`，首选和上屏均为「中國」。英文输入方式不变，Unicode 指定码位、网址、符号和计算工具保留原样。Linux 下 Fcitx5 的简繁转换是另一层全局过滤器，使用内置转换时建议关闭该过滤器。

Choose **Input → Interface language** to change the UI. **Chinese output → Traditional** converts Pinyin candidates and committed text without changing English mode. This setting does not add a new keyboard layout.

在「輸入習慣」選擇「介面語言」與「中文輸出」。繁體輸出沿用現有拼音方案，切換後從下一次輸入生效。

`ui_language`（`auto`、`zh-CN`、`zh-TW`、`en`）和 `output_script`（`simplified`、`traditional`）由共用 Store 校验。设置中心的 [文案表](desktop/src/locale.json) 以简体原文为键，值依次为繁体与英文。用户创建的场景、词库和主题名称保持原样。

共享输入核心在展示和提交时用 `zhhz` 内嵌的 OpenCC S2T 词典离线转换，保留引擎内部的原始词条、学习键、拼音和选词下标。标准繁体转换不做港台地区词汇改写，简繁多义词仍可能出现歧义。两端打包时一并收录 Apache-2.0 许可和数据来源。

## 打字音效

[音效模块](sound/src/lib.rs) 通过 CPAL 0.18.2（Apache-2.0）连接 Linux ALSA 或 Windows WASAPI。Rune 设置中心和输入宿主共用编译时嵌入的[实录音效](sound/samples/KEYBOARDS.md)，播放时直接读取 PCM 样本并按设备采样率插值。`Session::live_key` 在解码前触发按键声，可能选词的按键根据上屏结果只播放一次。英文等直接交给应用的按键通过 `Runtime::text_press` 区分敲击和删除，音效模块不接收键值。预热、重选时的内部回放和词库预览沿用静音的 `Session::key`。Linux 插件和 Windows 输入服务各自复用后台播放器，最多混合三个声音，空闲四秒释放音频设备。设备不可用时继续接收按键。

## 配置与 MCP

Rune 设置中心和 MCP 共用 `Store`。Linux 默认配置在 `${XDG_DATA_HOME:-$HOME/.local/share}/inkflow-studio/`。配置层将运行文件写入安装目录 `inkflow/` 和设置目录 `inkflow-studio/`。

| 数据 | 保存位置（相对于 `inkflow-studio/`） | 使用方式 |
| --- | --- | --- |
| 输入偏好、快捷键 | `settings.json`、`keymap.json` | 发布到安装目录的 `input.conf`、`keymap.conf` |
| 应用规则与语言记忆 | `applications.json`、`modes.conf` | 规则和部分输入偏好写入 `inkflow-studio/applications.conf`，插件单独维护语言记忆 |
| 场景与词库 | `scenes.json`、`packs.json` | 由 [collections.rs](desktop/src/collections.rs) 校验。应用绑定写入 `applications.conf`，引擎读取 `input.conf` 中的场景与独立词库 |
| 快捷短语与模板 | `vocabulary.txt` | 只保存用户自定义的短语和写法，默认空表 |
| MCP 授权、撤销记录 | `ai.json`、`ai-history.json` | 每次调用检查权限，最多保留最近 20 次 AI 修改，合计上限 8 MB |

设置中心导入 `inkflow-settings-1` 文件会替换应用规则。MCP 的 `config_apply` 按提供的字段合并，省略的规则保留。两条路径的差异见[备份与迁移](../docs/GUIDE.md#备份与迁移)。

- [registry.json](desktop/src/registry.json) 记录字段名、类型、默认值、取值范围及权限。设置 `application: true` 可向 applications.conf 发布。新字段编译后自动参与发现、校验、导出、修改和撤销。学习和隐私选项使用 `privacy` 权限，仅限本地的选项使用 `local`。输入引擎负责实现行为，界面按需增加控件。
- [Store](desktop/src/lib.rs) 为 Rune 和 MCP 提供稀疏修改、冲突检查、权限校验、变更记录与重新加载。通过 `config_describe` 获取可用字段，`config_apply` 的 `preview=true` 只返回差异。`config_export` 结果可传回 `config_apply` 合并，应用规则值为 null 时移除。仅同步授权字段，不复制用户词典。使用 `undo_last` 回退上次 AI 修改。

### 按场景配置

授权「场景与应用绑定」「独立词库与词条」「快捷短语与模板」后，向 `config_apply` 提交下面的预览请求。确认后把 `preview` 改成 `false`。省略 `preview` 会直接尝试写入。同一请求里的三个分组一起校验，可以一起撤销。示例中 `weekly` 是全局短语，只有「开发」词库和场景内的输入偏好限制在 `code`。

```json
{
  "preview": true,
  "scenes": {
    "编程": {
      "apps": ["code"],
      "language": "en",
      "settings": {"correct": false, "chinese": false, "learning": false},
      "packs": ["开发"],
      "theme": "nocturne"
    }
  },
  "packs": {"开发": {"enabled": false, "entries": [["xiangmuzhoubao", "项目周报"]]}},
  "phrases": {"weekly": "{{date}} 周报{{nl}}本周进展"}
}
```

每个场景或词库按名称整体替换，短语按编码替换。未提及的项目不变，传 `null` 删除指定项目。先从 `config_describe` 读取已有定义和 `schema`。词库需要 `enabled` 开关和非空 `entries` 列表，每项依次填写小写编码和词条。移除仍被引用的词库时需在同一请求中解除引用。场景的 `packs` 省略时继承全局，空数组表示不用独立词库。手动模式在一个场景上设 `manual: true`，切换时要取消上一个场景的手动标记。

### 场景如何生效

| 位置 | 处理规则 |
| --- | --- |
| [配置发布](desktop/src/collections.rs) | `applications.conf` 提供应用绑定、场景语言、主题和配对开关。`input.conf` 提供短语、场景和词库数据。 |
| [Linux 应用规则](linux/plugin/applications.h) | 手动场景优先于应用绑定。场景明确指定语言时覆盖应用语言规则，`default` 沿用应用规则。应用的系统候选偏好独立保留。开启智能场景识别时，数值、网址等专用字段优先使用英文。 |
| [输入核心](core/src/config.rs) | Linux 通过 `ink_scene` 传入场景名，Windows 输入服务通过 Rust 的 `Session::set_scene` 传入。核心按配置文件变化重新解析，在每次组词开始时选用对应设置。`packs` 决定全拼时加载哪些独立 QuickPhrase 词条，`inline` 控制快捷短语混排。 |
| [Rune](ui/src/main.rs) | 使用 Rune 候选窗时，每个候选页携带场景指定的主题 ID。IBus 使用系统候选窗，不加载候选主题。ID 为空时读取全局选择。切换场景不会重写全局 `active`。MCP 的 `theme_list.active` 和默认 `theme_read` 读取全局选择，运行时渲染状态见 [SDK 排查说明](../sdk/README.md#故障处理和边界)。 |

`phrases` 与设置中心「快捷短语」共用用户数据目录里的 `vocabulary.txt`。新安装没有预置短语或独立词库。升级保留用户保存的文件。模板在[首次展开](core/src/session.rs)时读取水杉 `Clock`，同一次组词内复用该值。[英文写法](core/src/config.rs)只允许自定义大小写和空格。没有指定写法时沿用水杉的英文候选。若某个编码对应邮箱等普通短语，仅由 QuickPhrase 按完整编码匹配，混输中的英文分段不受影响。

[短语保存](desktop/src/lexicon.rs)以打开编辑框时的快照为基准，按编码计算变更，再持锁与当前值比较。若有同一编码发生不同修改，整次保存返回冲突，界面保留草稿。未改动的编码不写回。MCP 的 `config_apply` 仍按请求里指定的编码写入，预览不会锁定后续版本。[回归验证](../docs/VERIFICATION.md#短语与场景复查)

场景的 `theme` 保存 ID。通过界面或 `theme_apply` 导入主题会创建 `studio-` 开头的新 ID。配置备份不内嵌主题代码，迁移时应先确认目标机器上的 ID，再导入场景。[备份与迁移](../docs/GUIDE.md#备份与迁移)

### 修改单项设置

例如，授权「输入设置」后，向 `config_apply` 传入以下参数可先查看将每页候选数改成 7 的差异。确认后将 `preview` 改为 `false` 再调用一次。

```json
{"settings": {"count": 7}, "preview": true}
```

- `linux/installer/mcp.sh` 启动 [inkflow-mcp](desktop/src/bin/inkflow-mcp.rs)。它使用官方 [MCP Rust SDK](https://github.com/modelcontextprotocol/rust-sdk) 和 stdio 通信。客户端按需启动服务，每次调用检查本地授权。依赖版本记录在 Cargo.lock。
- 主题接口支持 `theme_sdk`、`theme_list`、`theme_read`、`theme_style`、`theme_apply`、`theme_select`。Linux 检查器只挂载系统运行库、字体、候选窗程序和临时主题目录，不挂载用户目录或继承宿主网络。授权诊断时，`diagnostics_read` 只提供汇总性能数据和渲染连接状态。
