# InkFlow 功能插件 SDK

一个插件可以只订阅事件、只声明快捷动作，或同时提供两者。录音和窗口都是可选资源。拼音、候选排序、组句、词典和候选动作使用 [Rime 方案](../source/rime/SDK.md)。纯候选界面使用 [Rune 项目](../sdk/README.md)。

## CLI 与 MCP

两者使用相同的请求字段、授权、版本检查和撤销记录。Linux 安装目录入口为 `~/.local/share/inkflow/inkflow`（自定义数据目录时使用 $XDG_DATA_HOME），Windows 使用 InkFlow-CLI.exe。启用「AI 连接 → AI 管理（MCP 和 CLI）」。CLI 直接启动，不需要同时运行 MCP。命令的 `--help` 返回请求结构，`--input` 接受 JSON 文件或标准输入 `-`。标准输出只含 JSON，错误写入标准错误并返回非零退出码。

以下示例假定 `inkflow` 已在 PATH 中。在 Linux 安装目录中可直接使用 `./inkflow`。

~~~sh
inkflow project list
inkflow project sdk --kind plugin
inkflow project sdk --kind plugin --part example/dictation
inkflow project read --kind plugin --id dictation
inkflow project package stage --file ./dist/processor
inkflow project apply --input ./apply.json
inkflow diagnostics read
~~~

apply.json 与 project_apply 参数相同，包含非空 `plugins` 数组、最新 `plugins.revision` 对应的 `revision` 和可选 `activate`。每项都是完整源码，单个项目也放在数组里。CLI 的 --file 打开本地文件，stage 可传 - 读标准输入。无需复制到交换目录。构建仍交给 SDK 自带的工具链。没有可执行产物时，上传库文件本身不会让脚本直接获得库函数。

## 原生程序

普通项目可增加 workers，非必需。已有 HTTP 或 WebSocket 服务直接走 services 或 sockets。只能通过 SDK 调用的库由独立适配程序加载，各平台使用对应构建产物。Rime 组件仍由 Rime 管理。

~~~json
{
  "workers": {
    "processor": {
      "mode": "session",
      "targets": {
        "linux-x86_64": {"entry":"bin/processor","files":{"bin/processor":"app_linux","lib/libmodel.so":"model_linux"}},
        "windows-x86_64": {"entry":"processor.exe","files":{"processor.exe":"app_windows","model.dll":"model_windows"}}
      }
    }
  }
}
~~~

文件表从相对路径映射到 resources 的 ID。入口必须在表内，依赖查找路径由产物自身配置。使用当前 capabilities.native.target，缺少匹配平台时报告 worker_platform。路径每段只使用英文字母、数字、点、下划线、加减号，禁止越界和重复。每次启动在私有临时目录还原文件，Linux 只给声明的入口执行权限。不会自动运行安装脚本、启动 shell 或继承所有环境变量。程序不能依赖系统 PATH 来寻找自己的运行库。

**原生程序执行。** 启用插件后，首次运行和更新程序都无需批准。MCP 与 CLI 共用项目发布和启停操作。原生程序以当前系统账户运行，独立进程不提供沙箱。只应启用来源可靠的项目。列出项目、检查包和准备发布均不启动程序。使用 `project_list` 的 `plugins.items[].runtime.native` 或 `project_read` 的 `native` 查看当前平台、入口及错误信息。官方随包的 `bundled` 程序（如 `asr`）由安装目录提供。

**一次执行。** 将 mode 写为 exec。在 jobs 异步脚本里传字符串数组和可选二进制，返回 code 和 stdout、stderr 两个字节数组，每路至多 4 MiB。只在声明了 workers 的插件工作进程中使用 job.native。不要从界面脚本直接启动程序。

~~~js
const r = await job.native.exec("converter", {args:["--raw"], stdin:audio.bytes})
if (r.code !== 0) throw new Error("conversion failed")
return new TextDecoder().decode(r.stdout)
~~~

**常驻会话。** mode 为 session。第一次 open 拉起子进程，当前实例后续任务复用它。进程随所属实例退出，close 主动结束该实例上这个程序的会话。请求按序执行，任务取消使未完成的调用失效。程序可通过通知主动回传事件。跨项目导出任务只返回执行结果。实时协作也不转交原生句柄。

~~~js
const engine = await job.native.open("processor")
const result = await engine.call("transform", {format:"float32"}, audio.bytes)
return result
~~~

- 双方使用 UTF-8，每行一个 JSON-RPC 2.0 控制对象，程序每次写完立即 flush，stdout 禁止混入日志。宿主请求带整数 id 和 bytes。读完换行后精确读取 bytes 个原始字节，再读下一行。没有二进制时 bytes 为 0。参数与消息行上限 1 MiB，调用附带的数据至多 64 MiB。结果使用 JSON，图像流走外部画面。
- 首条请求为 initialize，params 为 {"protocol":1}。返回 {"jsonrpc":"2.0","id":0,"result":{"protocol":1}}。后续响应带原请求 id 和 result 或 error。不要占用 $open、$close、$exec、$path。一次交换限时 12 秒，脚本任务总时限 15 秒，常驻会话可以跨多个任务。只处理单次任务的工具使用 exec。
- 不含 id 的通知 {"jsonrpc":"2.0","method":"progress","params":{"value":0.5}} 交给入口事件 native.event，带 name、method、params。native.ready、native.called、native.failed 分别表示握手成功、首次调用成功和程序故障。任务本身沿用 job.done 和 job.failed。
- 通过 await job.native.path("resource_id") 获取已校验资源文件路径。大模型无需传入 VM。默认听写的 [local.ts](dictation/local.ts) 和[随包程序](../source/voice/src/asr.rs)展示如何发送采样和结束流。更换供应商无需修改设备进程。

### 外部画面

在所属插件的独立窗口或任务视图中写 `<imeSurface worker="processor" output="main" fit="contain" w={240} h={160}/>`。output 默认为 main，fit 可选 contain、cover、stretch。图像和输入分开，点击、拖动与布局用 Rune。纯主题、静态校验、没有会话的视图只占位。独立窗口内多个组件可引用同一输出。

有视图的项目在启动会话时向程序提供 INKFLOW_SURFACES 目录。每个输出选用下列一种方式。尺寸 1 至 16384，面积至多 32 Mi 像素。output 只用小写字母、数字、下划线，最长 48 字符。视图绑定后读取 main.capabilities.json 选择通道。Linux 的 dma_buf.formats 每项为 fourcc 和十进制字符串 modifier，发送前按无符号 64 位整数解析。Windows 的 d3d12.luid 标识适配器。缺少对应能力时不要提交该类型纹理。

- **BGRA 字节帧**。写入临时文件并原子替换 main.frame。头部是小端 u64 帧号、u32 宽、u32 高，随后是紧密排列的 BGRA8。帧号变化才消费，旧帧可以被覆盖。Linux 优先使用 /dev/shm。实际合成与透明度取决于 Rune 和图形后端。
- **Linux DMA-BUF**。等 main.sock 出现后以 Unix 数据报发送 JSON，字段为 id、width、height、fourcc、modifier、offset、stride。SCM_RIGHTS 携带单平面 DMA-BUF 文件描述符和可选的完成栅栏描述符。需要显式 DRM modifier，不能发送 DRM_FORMAT_MOD_INVALID。发送前绑定同目录 main.release 接收小端 u64 的帧号，收到后才复用缓冲。至少双缓冲。视图关闭时放弃旧通道，重建时重新连接。依赖 Vulkan 设备、格式和 modifier 支持。
- **Windows D3D12**。用目录末段、输出名组成前缀 inkflow-目录末段-main。创建三个具名共享 BGRA 纹理，名称为前缀加 -0、-1、-2。就绪及释放栅栏用前缀加 -ready 和 -done。正帧号对 3 取余选槽，生产者发出对应就绪值后只写 16 字节头。复用前核对释放值，未被消费的帧不能假设已经绘制。
- 从 diagnostics_read 的插件实例 surfaces 读取 bound、received、drawn 或导入错误。用 runtime.native.items 中的 surfaceKey 对应程序。drawn 表示 Rune 完成绘制，不能证明系统已合成到可见桌面。

## 修改已安装的插件

以下使用 MCP 工具名。CLI 采用相同参数，例如 `project_read` 对应 `inkflow project read`。总开关允许读取、发布、启停和移除插件，包括携带原生程序的插件。关闭总开关后，本地插件仍按启用范围运行。

| 操作 | 额外需要开启的 AI 管理范围 |
| --- | --- |
| `project_bind` 按应用覆盖开关 | 应用偏好 |
| `config_apply` 修改插件选项 | 输入设置 |
| `config_apply` 覆盖插件动作键位 | 输入设置、快捷键 |
| `diagnostics_read` 读取完整诊断 | 运行诊断 |

1. 从 `project_list` 读取 `plugins.items`、`plugins.bindings`、`plugins.revision`。用 `project_sdk({kind:"plugin"})` 取得 capabilities、examples 和 connection_file。examples 列出可选的 part。用 `project_sdk({kind:"plugin",part:"example/dictation"})` 单独取回听写示例。修改已安装作品先调用 `project_read({kind:"plugin",id:"dictation"})`，保留其余文件。
2. `project_apply({plugins:[plugin],revision,activate:true})` 发布并启用数组内所有项目。省略 activate 时新项目不启用，已有项目保持开关。复制项目要修改 ID，并避免与已启用动作抢占相同快捷键。无需先预览。插件与 Rime、UI 分开发布。
3. `project_select({kind:"plugin",id:"sounds",enabled:true,revision})` 单独启停。用 `project_bind({plugin_id:"sounds",application:"code",enabled:false,revision})` 覆盖指定应用，省略 enabled 恢复继承。应用覆盖优先于全局开关。
4. 修改选项和键位前先读 config_describe。用 `config_apply({plugin:{id:"dictation",options:{review:true},keys:{speak:"F8"}},revision,preview:true})` 预览，确认后改为 false。不要混入其他配置。按字段合并，单项 null 清除覆盖。更新源码时保留用户已配置的值，删除或改型前先重置相应覆盖。
5. `project_remove({kind:"plugin",id,revision})` 移除项目及其绑定，私有状态文件保留。undo_last 可撤销最近一次符合条件的发布。所有插件写操作使用最新的插件目录 revision，冲突时重读再修改。关闭 AI 管理不会停用已发布的项目。

## 项目源码

`project_read` 默认把每个插件视图的素材表表示为 `"assets":{"reuse":"摘要"}`。仅改代码时，保留这个对象，连同项目其他字段一起交给 `project_apply`。发布时会核对目录版本、插件 ID、视图名称和素材摘要。删除该字段代表该视图不再声明素材，不能用来表示沿用。

复制到新 ID、修改图片或保存独立源码时，用 `project_read({kind:"plugin",id:"pet",include_assets:true})` 或 `inkflow project read --kind plugin --id pet --include-assets true` 取完整素材表。表中 `resource:` 项仍引用项目资源。跨设备分享用 `project_package` 导出，资源能否随包取决于各自的分发声明。

下面的完整项目按 F8 生成一份可编辑草稿，无需录音、模型、服务或视图。

```json
{
  "id": "greeting",
  "name": "问候草稿",
  "entry": "main.ts",
  "actions": {"hello": {"trigger": "press", "key": "F8", "title": "写问候"}},
  "files": {"main.ts": "export default e => e.type === 'action' && e.edge === 'press' ? {edit:'review',text:'你好！'} : {}"}
}
```

- 项目、动作、选项、服务和任务 ID 使用 1 至 48 位小写英文字母、数字或下划线。files 是项目相对路径到源码的映射，入口为 JS 或 TS 模块，可相对导入其他模块。默认导出同步事件函数，返回对象或不返回值。耗时工作放入 jobs。
- settings 存项目默认参数。options 以选项 ID 为键，每项声明 title、type、default。可用 boolean、带 minimum 和 maximum 的 integer、带 enum 和可选 labels 的 string、device。设置中心按声明生成控件。[听写选项](dictation/options.json)和[音效项目](sounds/project.json)可供参考。
- 事件函数收到 type、合并后的 settings 和上次保存的 state。返回 `{state:{...}}` 替换整个状态对象。订阅实例与各快捷动作分别存储，内存变量仅在本实例内共享。订阅状态约每半秒写盘，正常停用时保存，强行结束可能丢失最近的更新。目录中的源码不包含状态、用户覆盖和凭据。
- 运行时按输入宿主启动订阅进程，每个订阅项目独立执行。触发快捷动作时另启私有任务进程。同一编辑目标同时只有一项任务。短回调使用 PsychoScript LiveSession，预算为 100 ms、200 万步、16 MiB 堆，返回 JSON 最多 64 KiB。慢订阅的有界队列可能丢事件，统计适合交互反馈。

## 事件订阅与独立窗口

`project_sdk({kind:"plugin"})` 返回 `capabilities.nativeWindows`。传 `part:"types"` 取 `windowTypes`，传 `part:"native"` 取完整原生窗口示例。把 Rune 项目放在 `views.window`，在其 manifest.windows 中声明主窗和附窗。插件的业务脚本通过快照驱动视图，视图用 `@inkflow` 的 `window` 和 `windowEvent` 操作本项目的原生窗口。无需为每种窗口单独安装插件。发布继续用 `project_apply`，只更新窗口时保留其余插件源码。

例如 `{"surface":"tools","width":300,"height":160,"transparent":true,"borderless":true,"openInactive":true,"alwaysOnTop":true}`。根节点不要填满不透明背景。用 `<imeWindowRegion mode="drag">` 提供原生拖动区。Wayland 的 `inputRegions` 可指定接收指针的局部矩形。GNOME 扩展代办的操作通过 `window("tools","state").desktop` 返回结果，禁止激活仅在 Windows 上有硬保证。见 [原生窗口配置与操作](../sdk/README.md#原生窗口配置)。

events 填写事件名数组。启用时收到 activate，正常停止时收到 deactivate。输入事件携带 application 和 sequence。订阅者没有编辑权。

| 事件 | 数据 |
| --- | --- |
| key.handled | category 为 typing、delete、select、commit、enter 或 enter_commit |
| mode.changed | category 为 english 或 chinese |
| input.committed | count 为平台提交文字的 Unicode 标量数。草稿里的补字不计入 |
| focus.changed | 焦点变化通知 |
| composition.changed | version 为组合版本标识 |
| candidates.changed | page 为页标识，selected 为选中位置，count 为页内数量 |

[音效](sounds/main.ts)返回 `{play:{pack:"paw",sample:"typing",volume:50}}` 请求播放随包样本。可用音色及各类开关见 sounds 项目。事件不携带按键原值或提交正文。

[打字鲸鱼](pet/main.ts)用 views.window 携带普通 Rune 项目，manifest.windows 定义窗口。返回 `{window:{total:5}}` 打开窗口并发送快照，后续返回相同字段更新，null 关闭。视图从 @inkflow 导入 message 和 post，`message.Connect(body => JSON.parse(body))` 接收序列化数据，`post("audition")` 发回 window.message 事件，入口从 body 读取字符串。窗口不能直接向编辑器写字。

## 快捷动作与草稿

actions 中的 trigger 支持 press（按一次）、hold（按住到松开）、toggle（再次触发结束）。单独修饰键只用于 hold 和 toggle。动作收到 `{type:"action",edge:"press",name,trigger,application,target}`。结束时若尚未决定结果会收到 edge 为 release 的事件。press 立即结束按键阶段，异步工作可以继续。

### 判断当前输入框的能力

设置中心、MCP 和 CLI 使用同一份安装能力描述。通过 `project_sdk({kind:"plugin"})` 查看 `capabilities.frontend`、`features`、`views.task` 和 `target`。管理端的 `target.current` 是 `unknown`。只有动作真正触发时，原生入口才知道当前输入框提供的条件。

| 动作事件字段 | 取值和用法 |
| --- | --- |
| `e.target` | 键盘触发的动作在按下和松开时收到启动快照。其他插件发起的具名调用收到 `null`，结果返回调用方 |
| `e.target.view` | `rune` 表示启动时允许请求自定义任务视图，`auxiliary` 表示使用系统辅助文字。两者都能接收 `overlay` |
| `e.target.preedit` | 布尔值，表示能否请求编辑器行内预编辑。未提供该能力时请选用浮层 |
| `e.target.position` | `verified` 表示启动时取得并核对了位置，`unknown` 表示客户端没有给出可核对的位置。两者都不会把选区、坐标或编辑权限交给脚本 |

快照不保证稍后能写入。焦点、编辑权限和已知位置由平台在交付前再次核对。未提供位置的客户端仍可在连续焦点下插入，无法检测同一输入框内所有光标变化。

```ts
export default e => {
  if (e.type !== "action") return
  if (e.edge === "release") return {edit:"commit", text:"完成"}
  if (!e.target) return {edit:"commit", text:"调用结果"}
  if (e.target.view === "rune") return {view:"task", overlay:"准备中"}
  return {overlay:"准备中"}
}
```

上例需要提供 `views.task`。仅能使用自定义视图的项目可声明 `requires:["task_view"]`，支持系统文字的项目可声明 `optional:["task_view"]`。启动时缺少必需的任务视图、预编辑能力，或脚本请求不可用的非空行内预编辑时，工作进程在项目诊断中记录 `target_unavailable` 并结束任务。独立窗口的能力单独查询 `nativeWindows`。

### 选择文字显示位置

编辑任务可以分别更新浮层和输入框。省略字段会保留该处上一条内容，传空字符串只清空该处。任务结束或取消后两处一起清除。

| 入口返回值 | 显示效果 |
| --- | --- |
| `{overlay:"正在处理"}` | 只更新浮层，不创建编辑器预编辑 |
| `{preedit:"临时文字"}` | 只更新输入框的预编辑，不提交 |
| `{overlay:"译文",preedit:"原文"}` | 在两处显示不同内容。传入相同字符串即可同时显示同一份文字 |
| `{preedit:"",overlay:"已就绪"}` | 清除预编辑，保留浮层提示 |
| `{edit:"commit",text:result}` | 动作结束且焦点有效时提交一次最终结果 |

返回 `view:"task"` 可选用 `views.task` 的 Rune 界面。此时 `s.task` 为真，`s.items` 为空，`s.overlay` 提供浮层文字，`s.level` 提供电平，`s.status` 提供确认提示。只更新 `level` 不会改动文字。自定义界面需要自己绘制 `s.overlay`。Fcitx5 和 Windows 支持 Rune 视图。未选用自绘视图时使用平台浮层，IBus 使用辅助文本。浮层内容不会自动写进输入框。

例如[听写入口](dictation/main.ts)把中间结果放进 `overlay`，松开后用 `edit:"commit"` 提交最终结果。`text` 只用于终态提交和确认草稿。通过 MCP 或 CLI 查看 `capabilities.features` 中的 `overlay`、`preedit` 和 `task_view`。每个文本字段最多 8192 个 UTF-8 字节，不允许控制字符。

### 草稿和录音
- 返回 `{edit:"review",text,hint}` 打开草稿，或用 commit 直接上屏、cancel 放弃。上屏和确认等到动作结束才执行。左右键移动、退格或 Delete 删除。中文模式使用当前 Rime 方案补字，完成组词后按回车确认，Esc 放弃。失焦、取消、停用或替换项目时丢弃未提交结果。
- 仅在需要设备时返回 `{capture:{device:"auto",cue:true,mute:false,audio:{format:"wav",sampleRate:16000}}}`。仅需电平时省略 audio。收到 audio.level（level）、audio.block（index、format、samples、sampleRate）、audio.end。以 [默认听写](dictation/main.ts) 为例，识别结果由任务返回。设备独占。

## 异步任务

声明 `jobs: {recognize:"recognize.ts"}`，异步文件内容是函数体。入口返回 `{job:{name:"recognize",input:"asr"}}`，任务结束后收到 job.done（name、body）或 job.failed（name、reason）。字符串结果原样传回，其他 JSON 值序列化。订阅实例新任务替换上一个，编辑实例同一时刻只接受一个任务。音频字节只供相应任务使用。

## 读取和编码音频

在 capture 对象中声明 `audio: {format:"wav", sampleRate:16000}`。省略 audio 或设为 null 时不额外缓存录音。省略 sampleRate 时沿用设备采样率，指定时接受 8000 至 192000 Hz 整数。宿主在分块之前连续重采样。在 audio.block 事件返回 job，对应脚本可以直接使用全局对象 `audio`。

| 字段 | 含义 |
| --- | --- |
| `bytes` | PsychoScript 原生 Uint8Array，可切片、读取、重新组装 |
| `format` | wav 为带文件头的 PCM16 WAV，pcm16 为有符号 16 位小端裸数据，float32 为小端 32 位浮点裸数据 |
| `sampleRate`、`channels` | 实际输出采样率和声道数，当前为单声道 |
| `samples`、`durationMs` | 当前段的采样点数和时长，不含文件头 |
| `index` | 从 0 开始的块号，整段为 0 |

直接使用 PsychoScript 的 `audio.bytes.toBase64()`、`audio.bytes.toBase64({alphabet:"base64url", omitPadding:true})`、`audio.bytes.toHex()` 和 `Uint8Array.fromBase64(...)`。float32 可用 `new Float32Array(audio.bytes.buffer)` 读取采样。自定义二进制协议可以用 TextEncoder 编码文本头，再用 Uint8Array 的 set、subarray 组包。宿主没有内置 MP3、Opus 编码器。

## 接入本地或云端 HTTP 服务

以 `project_sdk({kind:"plugin",part:"example/dictation"})` 的返回值为起点，修改项目 settings 中的 `backend` 为 `"service"`，`service` 为 `"asr"`。按服务要求填写 format、sampleRate。在项目 services 中声明端点，下面的 URL 需要换成真实地址。

```json
{"asr":{"url":"https://example.invalid/transcribe","method":"POST","timeout_ms":15000}}
```

服务和脚本使用不同的 ID。若需要固定鉴权头，可在 SDK 返回的 connection_file（services.json）中按项目和服务设置 `{"plugins":{"dictation":{"asr":{"url":"https://example.invalid/transcribe","headers":{"Authorization":"Bearer ..."}}}}}`。服务 ID 和 URL 同时匹配才会附加请求头。

官方 [recognize.ts](dictation/recognize.ts) 作为 `jobs.recognize` 指向的文件 随项目返回。它直接发送二进制并从响应中取 text。若服务需要 JSON，在该文件写入这样的函数体，按服务协议调整模型名、字段和返回路径。

```ts
const body = JSON.stringify({
  model: "your-model",
  audio: audio.bytes.toBase64(),
  sample_rate: audio.sampleRate
})
const response = await http(input, body, "application/json")
return (await response.json()).text
```

若服务需要 WAV 数据 URL，选择 wav 并把上述 audio 值改为 `"data:audio/wav;base64," + audio.bytes.toBase64()`。如果服务返回纯文本，使用 `return await response.text()`。用 project_apply 发布修改后的完整项目。

`http(serviceId, body, contentType?)` 支持字符串、Uint8Array、其他 TypedArray、ArrayBuffer、DataView。POST、PUT、PATCH 优先使用第三个参数，其次使用服务声明的 content_type，默认文本为 application/json，二进制为 application/octet-stream。GET 只接受不超过 64 KiB 的文本，放入查询参数 q。编辑任务的异步脚本调用 `preview("正在处理")` 时，入口收到 `job.progress` 事件（含 name、index、body）。入口返回 `{overlay:e.body}` 或 `{preedit:e.body}` 决定进度显示位置，也可忽略。

## 分块处理

若服务能独立处理每块音频，设置 `capture.audio = {format:"pcm16",sampleRate:16000,chunks:{ms:500}}`。在每次 audio.block 事件返回 job，按 job.done 的 index 汇总结果，等 audio.end 再提交。需要连续双向会话时直接使用下文的 WebSocket 通道。

录音最长 120 秒。整段或每块编码后最多 48 MiB。带音频的脚本每次 HTTP 请求体最多 64 MiB，其他脚本最多 64 KiB。Base64 约会增加三分之一体积，PsychoScript 单个 ASCII 字符串上限为 16 MiB，长录音应优先直传二进制、降低采样率或分块。每个异步任务最多 8 次请求、共 15 秒，单个响应最多 64 KiB，脚本结果最多 56000 字节。松键后整项处理最长 25 秒。显示正文与提示按单行 UTF-8 传递，每条最多 8192 字节。

## 插件实时协作

[打字鲸鱼](pet/#插件联动)是随包的完整示例。听写插件分享录音状态和音量事件，鲸鱼据此改变表情和声波。点击鲸鱼桌上的显示器，鲸鱼会调用音效插件的试听动作。

用 `project_list` 查看插件的 `channels` 和 `actions`，用 `project_read` 查看具体实现。用 `project_sdk({kind:"plugin"})` 检查 capabilities.channels。CLI 使用对应的 project 子命令。把下列字段放进各自的完整 plugin，回调放进对应入口文件。发布后插件直接协作，关闭 AI 连接不影响运行。

例如，计数器 `counter` 公开一个事件、一项状态和一个动作。顶层 events 仍用于订阅输入法事件。channels.events 列出插件自己发出的事件。

~~~json
{"events":["key.handled"],"channels":{"events":["milestone"],"states":["total"],"commands":["reset"]}}
~~~

~~~ts
let total = 0
export default e => {
  if (e.type === "activate") return {share:{total}}
  if (e.type === "key.handled") {
    total += 1
    if (total % 100 === 0) return {share:{total},emit:{name:"milestone",value:total}}
    return {share:{total}}
  }
  if (e.type === "action.call" && e.name === "reset") {
    total = 0
    return {share:{total},reply:{request:e.request,value:total}}
  }
}
~~~

另一个插件 `board` 订阅它，并把清零操作接到自己的快捷动作上。示例将 key 留空，使用前为 clear 绑定快捷键。示例用私有 state 记录结果，实际项目也可以直接更新 Rune 视图。

~~~json
{"channels":{"listen":[{"plugin":"counter","event":"milestone"},{"plugin":"counter","state":"total"}]},"actions":{"clear":{"trigger":"press","key":""}}}
~~~

~~~ts
export default e => {
  if (e.type === "plugin.state") return {state:{...e.state,total:e.value}}
  if (e.type === "plugin.event") return {state:{...e.state,last:e.value}}
  if (e.type === "action" && e.edge === "press")
    return {invoke:{id:"clear",plugin:"counter",action:"reset",input:null}}
  if (["action.done", "action.failed", "channel.failed"].includes(e.type)) return {edit:"cancel"}
}
~~~

- **声明与发现**　名称使用 1 至 48 个小写英文字母、数字或下划线。每组最多 128 项，不能重复。listen 每项指定一个来源和一个 event 或 state。listen、commands 或顶层 events 非空时启动常驻实例。只有快捷动作需要发起调用时也要声明 `channels:{}`。两端可分开安装，按当前应用的启用范围连接。
- **通知**　emit 只投递给当时在线的订阅者。plugin.event 和 plugin.state 均携带 from、scope、name、value。scope 为常驻实例 events 或快捷动作 action-动作名。队列满时可能丢事件，示例计数适合交互反馈。
- **状态**　share 只更新给出的公开项。按来源、实例和名称保存最新值，重复值不通知，新订阅者自动收到快照。null 撤销该项，实例退出或切换应用也会清除并通知。私有 state 的保存规则不变，插件自行决定是否持久化收到的内容。
- **常驻动作**　invoke 发起异步请求。id 在当前实例未完成的调用中唯一。目标收到 action.call，含 request、from、name、input。可立即 reply，也可留存 request，等异步任务完成再回复。调用方收到 action.done 的 value 或 action.failed 的 reason，并可用 id、from、name 匹配。目标不可用时处理 dependency_disabled、action_unavailable 等错误。用 `{cancelCall:"clear"}` 取消，常驻处理方收到 action.cancelled 和 request 后应停止对应工作。
- **快捷动作**　公开已有动作时在 actions 的对应项声明 `"callable":true`，不可与 commands 重名。程序调用复用 action 的 press 和 release，press 多出 from 和 input。按住或切换型用 `{finishCall:"clear"}` 触发松开。被调动作无编辑目标，commit 或 review 的文本只返回调用方。只有原本持有编辑目标的任务可以决定上屏。
- **限制**　使用小型 JSON 值，沿用入口返回大小预算。每个订阅进程最多 64 个在途调用，120 秒超时。处理过慢时合并状态，过载或协议错误可收到 channel.failed。避免相互触发的循环。音频、视频和大文件继续使用已有资源、连接和原生程序接口。

## 跨插件异步任务

用 `project_read({kind:"plugin",id:"formatter"})` 获取提供方的 `logicVersion`。提供方公开的是命名异步任务。它可以没有窗口、快捷键和事件订阅，任务按需执行。

```json
{
  "id":"formatter","name":"文本处理","entry":"main.ts",
  "files":{"main.ts":"export default e => ({})","upper.ts":"return input.toUpperCase()"},
  "jobs":{"capitalize":"upper.ts"},"exports":{"upper":"capitalize"}
}
```

使用方在项目里声明 `imports`。将下例中的版本替换成上一步读到的 64 位摘要。

```json
{"convert":{"plugin":"formatter","export":"upper","version":"填入 logicVersion","optional":false}}
```

入口返回 `{job:{name:"convert",input:"hello"}}`，结果由同一实例的 `job.done` 或 `job.failed` 接收。事件的 name 是 convert。结构化数据用 JSON 字符串传递。每次调用有独立的异步脚本环境，沿用提供方的资源和服务凭据，超时和取消沿用调用方的任务生命周期。调用不会传递音频、编辑权、状态对象或设备句柄。只有编辑动作能决定是否将结果上屏。

全局和每个应用分别检查必需依赖。启用使用方前先启用提供方。移除提供方前解除必需导入。升级时可将提供方和使用方一起提交。只改 views 不影响 logicVersion。可选导入缺失时可继续运行，调用返回 dependency_missing、dependency_disabled、dependency_version 或 export_missing。禁止循环依赖和导入名与本地任务名冲突。

### 一起更新提供方和调用方

用 `project_read` 分别取出两个项目返回的 `plugin` 对象。下例用 `provider` 和 `consumer` 表示这两份已编辑的完整源码。

~~~js
consumer.imports.convert.version = "batch"
project_apply({plugins: [provider, consumer], revision})
~~~

`"batch"` 只在本次提交内引用排在前面的提供方。Store 会先替换为精确的逻辑摘要，再校验整批项目。读取和导出的项目始终包含实际摘要。没有同批更新的提供方继续用已有的 `logicVersion`。重复 ID、缺失必需依赖、版本不符或快捷键冲突会阻止整批发布。依赖问题的 `affected` 列出调用方、导入名、提供方和应用范围，空应用名表示全局。

`undo_last` 一次撤销同一批项目和关联快捷键。仅改音量时只记录该选项的前后值。之后在设置中心修改其他插件不影响这次撤销。如果同一字段已被改动，撤销停止，历史保留。私有存档不参与源码撤销。

## 随包项目

[stock.json](stock.json) 只指定项目 ID 和初始开关。各项目的 `bundle.json` 声明 `files`、各视图 `views` 所需的文件名，以及要填入项目的 `json` 字段。路径相对本项目，`themes/` 引用随包主题目录，`#` 后为 JSON Pointer。参见[听写](dictation/bundle.json)和[打字鲸鱼](pet/bundle.json)。构建时解析声明并生成默认项目，安装后主题和插件可分别修改。通过 CLI 或 MCP 发布时直接提交完整源码，无需提供构建清单。

## 资源和 ZIP 包

`project_sdk({kind:"plugin"})` 返回本机目录 exchange。`project_package` 通过 file 操作交换目录时使用单个文件名，只用字母、数字、点、减号和下划线，不以点开头。没有这个目录时可先创建。不会读取任意主机路径。也可直接提交以下独立请求，不要求本地预放文件。

- `project_package({operation:"upload",sha256,size,offset:0,data})`。data 是标准 Base64，每次编码后不超过 2 MiB。继续提交时带上返回的 upload_id 和 offset，并保持 sha256、size 不变。最后一块校验总长度和内容摘要，返回资源引用。
- `project_package({operation:"fetch",url,sha256,size})`。使用 HTTPS 直链和预期的长度、摘要，不跟随重定向，不上传凭据。

使用本地交换目录时按以下顺序操作。

1. 将资源文件放入 exchange。调用 `project_package({operation:"stage",file:"vocab.bin"})`，得到 sha256 和 size。同一份文件只存一份，重新提交原件可修复损坏的对象。
2. 将这两个值与 type、version、source、license、redistribute 一起放入项目的 resources，以自定 ID 命名。type、version、source、license 都是非空字符串。redistribute 是布尔值，只有明确允许分享时才填 true。
3. 用 project_apply 发布项目。发布检查长度和摘要。异步任务用 `const data = await resource("vocab")` 取得 Uint8Array，单次读取上限 4 MiB。默认听写的 settings.model 文件位置可填 `"resource:encoder"`，由 local.ts 解析为文件路径。Rune 插件视图的 assets 中也可用 `"resource:logo"` 引用 PNG。文件格式仍需符合实际解码器的要求。
4. 调用 `project_package({operation:"export",id:"formatter",file:"formatter.zip"})` 导出项目及允许分发的对象。文件名不得已存在。导出保留作者写在源码里的内容，连接头请放在 connection_file。用户开关、覆盖、运行状态和本地连接文件不随包导出。
5. `project_package({operation:"inspect",file:"formatter.zip"})` 返回项目 ID、版本、所需导入和外部资源。按 source 获取未随包提供的文件，先 stage 完成核对。`project_package({operation:"import",file:"formatter.zip",revision,activate:false})` 导入为新项目。同名拒绝覆盖。导入可以 undo_last，导入的资源仍可供其他项目和撤销使用。

压缩包使用 PsychoScript 标准库 ZIP。仅接受 project.json 和 objects/摘要，拒绝重复条目、未声明对象和摘要不一致。包文件与解压内容分别上限 1 GiB。更大的文件通过 stage 单独存放，导出时将 redistribute 设为 false。对象目录不会因停用、撤销或卸载项目自动清空。

## 持久双向连接

在项目中声明 `sockets: {stream:{url:"wss://example.invalid/asr",timeout_ms:10000,requiresConnection:true}}`。连接头沿用上文 services.json 的项目 ID 和准确 URL 匹配规则。requiresConnection 同样可用于 HTTP。开启后本机没有匹配配置会收到 connection_missing。timeout_ms 是握手和单次发送时限，范围 100 至 30000 毫秒。项目自己决定服务握手、音频编码、结束标记和终态。下面是一个自定义协议示意，服务端约定结束后只返回一次最终文本。

```ts
export default e => {
  if (e.type === "action" && e.edge === "press")
    return {socket:{open:"stream"},capture:{audio:{format:"pcm16",sampleRate:16000,chunks:{ms:200}}}}
  if (e.type === "audio.block") return {socket:{audio:true}}
  if (e.type === "audio.end") return {socket:{text:"end"}}
  if (e.type === "socket.text") return {edit:"review",text:e.body}
  if (e.type === "socket.failed" || e.type === "socket.closed") return {edit:"cancel"}
}
```

- 每个订阅实例或编辑动作各自拥有一条连接。open 发起异步握手，成功收到 socket.open。需要先发配置的协议可以在 socket.open 发送文本，服务确认后再启动 capture。握手前发送的帧进入有界队列。
- 每次回调返回一个 socket 指令。text 发送字符串，base64 发送解码后的二进制，audio 为 true 直接转发当前音频块，close 为 true 关闭连接。一个音频块只交给一个消费者。接收 socket.text 的 body 或 socket.binary 的 base64，协议自行解析。与普通 HTTP 分块任务不同，同一条连接跨越多个音频块。
- 接收消息和直传音频帧上限 1 MiB，双向队列各 8 条，脚本返回对象仍受 64 KiB 限制。发送积压触发 backpressure 并结束连接。编辑任务结束、取消或插件停用会释放连接。socket.failed 给出 reason，不会自动重发请求。每个工作进程内 HTTP 和 WebSocket 共用 8 个并发名额。

## 独立更新界面

只更新 views 时，插件保留逻辑实例、录音、异步任务和连接。独立窗口的脚本改动调用 Rune Script.reload，支持 Rune 的 saveHotState 和 loadHotState，成功后重新发送最近一份窗口快照。窗口声明、图像、着色器变化时单独重建窗口。任务视图通过平台的当前动作通道更新。发布前模块初始化或视图检查失败不会替换已发布版本。

## 运行诊断

- 状态文件只有在不存在时才初始化。`state_read`、`state_invalid`、`state_write` 分别表示读取、格式和保存错误。修复原件或权限后重新启用。脚本或状态错误不自动循环重启。临时无法取得实例锁时最多重试三次。
- `observerFailures` 按项目记录常驻实例退出原因和版本。`upstreamDropped` 是输入端队列溢出的总次数，不能归到某个插件。订阅者过载单独计数。事件可丢弃，持续值优先使用 `share`。

先用 `project_read` 获取实际安装的源码和 `native.items`。其中的 `entry` 是当前平台的程序入口，随包程序由 `bundled` 标识定位。`error` 为空只表示发现阶段没有报告缺项。判断实际调用或绘制是否成功，还需要看当前实例的事件和画面状态。SDK 的 `example/<id>` 只提供随包源码，不能用来判断用户已安装的修改。


- `project_sdk` 返回 capabilities.features。项目可声明 `requires:["websocket"]` 或 `optional:["task_view"]`。缺少必需接口会拒绝发布。可选项在诊断中单列。接口存在不能证明某台设备、凭据或模型能实际使用。
- `project_list` 给出已安装项目、全局开关、逻辑版本、用户配置和轻量状态。`diagnostics_read` 的 plugin 部分给出应用命中、运行实例、导入状态、资源引用者和完整性、连接配置、错误归属及 guidance。深度诊断会读取并计算资源摘要。matched 为 null 表示当前没有订阅进程报告作用域。
- `diagnostics_read` 的 `panelMemorySample` 和 `plugin.items[].runtime.windowMemorySample` 分别记录候选窗和插件窗口最近一次采样。`sampledAt` 为 Unix 秒，`pid` 标识采样进程。窗口关闭后仍可能读到上次记录。事件实例在空闲回收时更新 `runtime.instances.events.scriptAllocatedBytes`。
- `scriptLiveBytes` 记录脚本存活堆大小，`scriptAllocatedBytes` 是虚拟机分配估算，`scriptHostBytes` 是脚本宿主持有的内存，`rendererBytes` 是 Rune 统计的 GPU 资源。持续动画中只取轻量指标。没有采样或后端不支持时会返回空值或省略字段。这些数值有重叠，不能相加当作进程占用。
- instances 分 events 和 action-动作名。running 由实例锁和当前阶段共同判定，currentVersion 表示诊断是否属于当前源码，phase 记录阶段，lastError 包含 code、subject、time。dropped 表示项目订阅队列溢出的事件数，viewLoads 是已成功装载的独立窗口版本次数。异常进程退出或平台强制终止时可能显示 disconnected。连接 configured 只表示本机地址匹配。服务真实结果由任务或 socket 事件报告。
