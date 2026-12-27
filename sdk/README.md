# InkFlow UI SDK · 主题协议 API 2（InkFlow 0.18.0）

一个主题由可编辑的 TSX 入口、manifest.json、可选的本地 TypeScript 模块和 PNG 贴图组成。每次刷新都在单独的渲染进程中创建新的 PsychoScript 实例，由 Rune 完成实际布局、绘制和文字测量。应用只加载选定的本地主题。这个 SDK 是为输入法打包的一部分 Rune API，未覆盖整个框架。

## 日常横排

可选字段 `maxTextWidth` 限制文字宽度，取值为 80～1152 逻辑像素，默认 1152。日常主题通常设为 170。宿主先应用 `maxChars`，再按实际字体测量，超出宽度时用二分查找确定保留的前缀并加省略号。编号和内边距另计。省略只影响显示，上屏仍提交完整文字。

设置 `"longLead": true` 可将**当前页第一项**的字符上限放宽到至少 28，文字宽度上限放宽到至少 360 逻辑像素。整行仍受 1152 像素限制。`false` 保留原上限。自定义主题建议显式配置此项。

拼音预编辑由输入法和应用处理，主题只需绘制候选条。当前默认主题的入口是 [nocturne/index.tsx](../themes/nocturne/index.tsx)。

可导入的 [六套横排示例](../docs/GUIDE.md#切换主题) 使用同一套宽度计算逻辑。以 [水墨](../docs/themes/sumi.json) 为例，先按 `s.items` 的实测宽度安排文字和间距，剩余空间足够时才在右侧画山景。图案使用画布，文字与点击区域由 `tile` 生成。六套的 `fps` 均为 0，流光用分层色带模拟高光。

## 第一个主题

在「个性化 → 视觉主题 → 自定义主题 → 管理 → 导入主题」选择含 `manifest` 对象和 `tsx` 字符串的 JSON。通过隔离校验后应用为副本。渲染方式选择「自动」「Rune 静态」或「Rune 动画」。

通过 MCP 开发时，调用 `theme_sdk` 获取 SDK 与示例，调用 `theme_read` 获取当前主题。保留所需的 modules 和 assets，编辑 manifest 和 TSX。先传 `validate_only: true` 调用 `theme_apply`，再提交相同内容并去掉该选项。用 `theme_list` 与 `theme_select` 切换，或用 `undo_last` 回到之前的主题。

自动模式下，`fps` 大于 0 时使用 Rune GPU。静态主题默认用 Rune CPU，依赖 GPU 特效的主题可在 manifest.json 中设置 `"requiresGpu": true`。手动模式优先。

使用外部编辑器时，先安装同版本输入法。在解压后的安装包目录运行以下命令。

```bash
bash theme.sh new my-theme
bash theme.sh my-theme
```

编辑 **安装目录** 下的 themes/my-theme/index.tsx。默认路径为 ~/.local/share/inkflow/themes/my-theme/index.tsx。将 `#1D6254` 改为 `#A03468`，再把 `Math.ceil(c.width)+30` 改成 `Math.ceil(c.width)+48`。保存后无需重编译。可以在另一个编辑器里改好文件，用定时保存或自动化脚本观察组词期间的热更新。切换到另一个应用时，输入法会按正常焦点规则收起候选窗。

```bash
bash theme.sh list
bash theme.sh check my-theme
bash theme.sh minimal
```

`new` 从已安装的 minimal 复制入口和清单。新目录名可使用 1 至 48 个英文字母、数字、短横线和下划线，请避开命令名 list、new 和 check。自建主题可以用命令选择。使用 Rune 候选窗且场景未指定主题时，组词中按 F6 可循环切换 12 套内置横排主题。不能直接编辑解压目录并期待已安装的实例跟着刷新。

## 清单与入口

```json
{"api":2,"name":"我的主题","height":60,"fontSize":18,"weight":500,"maxChars":8,"center":false,"fps":0}
```

- `api` 必须为 2。高度 32 至 384，字号 12 至 27，字重 300 至 800，可见标签 2 至 12 个 Unicode 标量。超长标签省略显示，输入引擎提交完整原词。
- 可选 `fontFamily` 指定系统已安装的字体名称，最多 160 字节，如 Noto Serif CJK SC。Rune 会在字体缺失时尝试备用字体。可选 `tracking` 取 -1 至 4。
- `center` 决定窗口左边或水平中心跟随插入点。宽度由每次渲染的 imeFrame 声明，最大 1152 逻辑像素。窗口接近边缘时会横移或翻到光标上方。
- `fps` 为 0 至 24 的整数。0 只在输入或主题变化时绘制。正值为有候选时的目标刷新率，实际帧率受图形负载影响。动画时建议只变装饰，保持命中区域稳定。
- 入口文件必须叫 index.tsx。同目录允许导入独立的 .ts 和 .tsx 源文件，含入口共最多 24 个，每个 64 KiB，合计 192 KiB。文件名主干与主题目录同一命名规则。清单最大 4 KiB。SDK 是宿主预置模块，修改 SDK 实现本身需要重建渲染器。

下面是一个使用上述清单、可直接替换入口的最小示例。

```tsx
import {theme, tile, rounded} from "../../sdk/sdk"
export default theme(s => {
  let x = 5
  const tiles = s.items.map(c => {
    const left = x, w = Math.ceil(c.width) + 28
    x += w + 5
    return tile(c, left, 6, w, 46, rounded(w,46,14),
      c.selected ? "#6938AF" : "#253146", "#FFFFFF", "#DDD2FA")
  })
  return <box w={x} h={s.height}>
    <imeFrame frameWidth={x}/>
    {tiles}
  </box>
})
```

## 透明 PNG 和帧动画

[鲸鱼娘](../themes/whale/index.tsx) 用 20 张贴图表现跟打、快速连打、发呆、托腮打盹、选词思考和上屏比心。所有姿势都使用 64 × 64 的绘制区域，左上角为 `(width - 74, 0)`，与宿主的上屏动画对齐。贴图跟随 JSX 的绘制顺序，不产生候选点击区域。

跟打动画用 `s.seconds` 和拼音长度变化估算节奏，不保存拼音正文。连打至少 4 次、平滑后的间隔不超过 125 毫秒时，鲸鱼娘会手忙脚乱。间隔回升到 165 毫秒以上或单次间隔超过 220 毫秒时恢复普通跟打。退格不加速，选词和翻页切换到思考动作，普通重绘不重置停顿计时。

这组贴图以 Dejavu Moe 的 [DeepSeek 鲸鱼娘表情包](https://github.com/DejavuMoe/deepseek_wale_girl) 为原型重新生成。原作来源、改编说明和 MIT 许可见[清单](../themes/whale/manifest.json)。

把静态 PNG 放入主题目录下的 `assets/`，在 `manifest.json` 声明文件名，如 `"assets":["idle.png","blink.png"]`。从 `../../sdk/sdk` 导入 `sticker` 或 `animation`，在 `<box>` 内按需要选择一种写法。

```tsx
{sticker("idle.png", width-82, 3, 80, 60)}
{animation(s.seconds, ["idle.png","idle.png","idle.png","blink.png"], 4, width-82, 3, 80, 60)}
```

- `sticker(name,x,y,w,h,opacity=1)` 按逻辑像素指定左上角和绘制尺寸，透明度取 0 至 1。图像会缩放到给定尺寸，请保持原图宽高比。
- `animation(seconds,frames,fps,x,y,w,h,loop=true)` 按时间选帧。重复文件名可延长停留时间，末尾传 `false` 可停在最后一帧。建议清单的刷新率与帧序列的播放速率一致，最高 24 帧/秒。清单 `fps:0` 不连续刷新，Linux 强制静态模式显示首帧。
- 每个主题最多 32 张静态 PNG，文件合计上限 512 KiB，单张不超过 1024 × 1024，合计不超过 2,097,152 像素。每帧最多绘制 16 个贴图。使用分开的 PNG 帧，不支持 APNG。主题加载时解码，逐帧复用。
- 只填文件名，主干限 1 至 48 个英文字母、数字、下划线或短横线，后缀为小写 `.png`。避开 Windows 保留设备名，不允许仅大小写不同的重名、子目录或符号链接。
- 设置中心导出的 JSON 和 MCP 的 `theme_read`、`theme_apply` 使用顶层 `assets` 对象，键为清单中的文件名，值为 PNG 字节的标准 Base64 字符串，无数据 URI 前缀。普通主题可省略此字段。JSON 文件导入上限为 2,000,000 字节。

### 按输入状态切换表情

动画主题读取 `s.activity`。新一轮组词和拼音变更触发 `"typing"`，保持 650 毫秒。拼音不变时，切换高亮、翻页或改变候选数触发 `"selecting"`，保持 820 毫秒。期间再次操作会重新计时，普通重绘不会续期，超时回到 `"idle"`。用 `s.seconds` 连续播放，避免连打时反复停在第一帧。

在清单中可选填 `"commitFrames":["heart-0.png","heart-1.png"]`。每张图也要在 `assets` 声明，固定为 64 × 64 像素，最多 8 张，计入原贴图限额。整段上屏后系统立即移除候选和点击区域，在原面板右上角向左留 10 像素，逐张显示 65 毫秒。仅使用已缓存的图像，不向脚本传递上屏文本。需要已显示的 Rune 候选页、至少 74 × 64 的面板及足够的帧缓冲空间。取消、失焦和新输入会收起动画。Linux 强制静态模式不播放，升级后请重新登录以加载新版 GNOME 扩展。

## 接口

| 名称 | 作用 |
| --- | --- |
| theme(view) | 将接受 Frame 的函数包装成 PsychoScript 的 update 和 render 入口 |
| Frame.items | 当前页的只读候选列表。实际页有 1～9 项。默认页长 5，Tab 可临时展开到 9 项 |
| Frame.preedit / page | 未分词的当前拼音和从 1 开始的页码 |
| Frame.height / maxWidth | 主题高度与宿主允许的最大宽度 |
| Frame.activity | 当前状态，typing、selecting 或 idle |
| Frame.seconds | 本主题启用后经过的秒数，供动画计算使用 |
| Candidate.id / ordinal / selected | 页内标识、从 1 起的快捷键编号、高亮状态 |
| Candidate.width / textWidth / height / baseline | 包含编号与间距的宽度、纯文字宽度、文字高度、首行基线 |
| imeFrame | 每帧必须出现一次，声明最终裁剪宽度 |
| tile / imeCandidate | 原生候选词绘制与命中区。必须为每个 id 渲染且只渲染一次 |
| art / imeCanvas | 绘制装饰性图形。每个画布最多 128 条绘图命令、256 条路径命令和 1024 个点 |
| path / draw | 直线、二次和三次贝塞尔、闭合多边形、描边、填充、圆角矩形等。参数见 graphics.ts |
| rounded / arc / point | 圆角路径、弧线采样点与极坐标换算 |
| imePathText | 沿曲线布置装饰性文字。使用 value、size、ink 与 curve 属性 |
| @ime/metrics | measureText(text, size) 返回默认字重下的宽高。候选字体以宿主传入的测量数据为准 |

所有位置按窗口逻辑像素计算。颜色支持 #RRGGBB 和 #RRGGBBAA。tile 的参数依次为候选对象、左上角 x/y、宽高、局部轮廓、底色、字色、序号色、可选文字中心 x/y。可传多条闭合轮廓，按奇偶规则形成孔洞。画布装饰不参与点击。候选轮廓内部即使填充颜色透明，也会响应点击。每帧最多 1200 个合并后的水平命中条。候选应完全可见、避免互相遮挡。主题不能直接调用 Fcitx5 提交任意文本。

## 故障处理和边界

Rune 通过 inotify 监听安装目录、主题目录和当前生效的主题子目录。约 50 毫秒内的文件变更会合并处理，无法订阅时约每秒检查一次。选择「系统候选」时不启动 Rune 候选进程。

加载新实例时，先试排五项和一项，再试排已有的当前页。[加载与回退逻辑](../source/ui/src/theme.rs) 按主题 ID 区分两种情况。

- **编辑同一主题**。校验失败时继续使用当前实例，修正文件并保存后重试。运行中绘制失败时，优先尝试同一 ID 的上一版，再回退到内置素笺。重启后不保留内存中的上一版。
- **切到另一个主题**。若新 ID 加载失败，使用内置素笺，避免把新场景的输入交给旧场景脚本。

排查时看安装目录的 `state/ui.json`。`requested` 是请求的主题 ID，`active` 是渲染器当前使用的 ID，`error` 记录错误。场景覆盖期间，渲染器使用的 ID 可能与安装目录中 `active` 文件记录的全局选择不同。

| 错误码 | 应检查 |
| --- | --- |
| E_COMPILE / E_RENDER / E_UPDATE | TSX 语法、导入路径、运行时异常与属性名称 |
| E_MANIFEST_HEIGHT / E_TRACKING / E_FAMILY | 清单的尺寸与字体参数 |
| E_FRAME / E_FRAME_WIDTH | 最终宽度声明是否存在并在限额内 |
| E_INCOMPLETE / E_COUNT / E_REPEAT | 每项是否恰好渲染一次 |
| E_LAYOUT / E_SHAPE / E_LABEL_BOUNDS | 布局是否越界，轮廓能否容纳文字中心与尺寸 |

宿主在主题画布外提供翻页按钮，并处理候选词上的滚轮事件和方向键跨页。主题只需绘制当前页，沿用原有的候选编号和命中区域，无需给按钮留白。

推荐用 `s.items.map` 动态排布，为长词保留宽度。`bash theme.sh check my-theme` 对 1～5 项逐项切换高亮，核对命中条中心与 Rune 几何结果。**6～9 项需要另外检查**。可在编辑器中输入 `shuru` 后按 Tab，检查末项是否可见、可选，长词是否溢出。

开发环境有 TypeScript 时，可在包含 sdk 和 themes 的目录运行 `tsc -p sdk/tsconfig.json` 检查类型。PsychoScript 的支持范围仍需运行时验证。

主题能够读取正在输入的拼音。当前宿主保留候选词的显示与提交，限制脚本单次运行时间（35 毫秒）和可达堆内存（24 MiB）。通过设置或 MCP 导入时，校验进程使用 bubblewrap 隔离和资源限制。正式运行时仍使用现有的 PsychoScript 宿主，不能视为完整的系统沙箱。只使用可信主题。候选窗脚本没有模型接口。
