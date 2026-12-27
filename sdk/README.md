# InkFlow UI SDK 0.4 · 主题协议 API 2

一个主题由可编辑的 TSX 入口、可选的本地 TypeScript 模块和 manifest.json 组成。每次刷新都在单独的渲染进程中创建新的 PsychoScript 实例，由 Rune 完成实际布局、绘制和文字测量。应用只加载选定的本地主题。这个 SDK 是为输入法打包的一部分 Rune API，未覆盖整个框架。

## 日常横排

本版增加可选数值字段 maxTextWidth，范围 80 到 1152，代表候选词文字宽度上限，单位为逻辑像素。日常主题设为 170。宿主先应用 maxChars，再按实际字体测量，过长时逐步截短并加省略号。候选编号和内边距由主题额外计算。只影响显示，提交内容不变。studioAccent、studioBase 和 description 分别用于工作台强调色、缩略图底色和对比页说明。

工作台正文跟踪 GTK 预编辑文本起点。主题只绘制横排候选，不需要重复绘制正文拼音。十套示例位于 themes 目录，均为可独立编辑的 TSX 文件。

## 第一个主题

可以直接运行 `bash start.sh`，点“源码”，选素笺，修改颜色和布局，对照中央预览，再按 Ctrl + S。也可以通过“AI 设计”体验随包示例，源码位于 sdk/celadon。导出的 .inkflow.json 使用 manifest 对象、tsx 字符串和可选的 modules 文件名到源码映射。在工作台导入前请审阅代码。

使用外部编辑器时，先安装同版本输入法。在解压后的安装包目录运行以下命令。

```bash
bash theme.sh new my-theme
bash theme.sh my-theme
bash try.sh
```

编辑 **安装目录** 下的 themes/my-theme/index.tsx。默认路径为 ~/.local/share/inkflow/themes/my-theme/index.tsx。将 `#1D6254` 改为 `#A03468`，再把 `Math.ceil(c.width)+30` 改成 `Math.ceil(c.width)+48`。保存后无需重编译。可以在另一个编辑器里改好文件，用定时保存或自动化脚本观察组词期间的热更新。切换到另一个应用时，输入法会按正常焦点规则收起候选窗。

```bash
bash theme.sh list
bash theme.sh check my-theme
bash theme.sh minimal
```

`new` 从已安装的 minimal 复制入口和清单。新目录名可使用 1 至 48 个英文字母、数字、短横线和下划线，请避开命令名 list、new 和 check。自建主题可以用命令选择，试写窗口的十个按钮和 F6 对应十个日常主题。不能直接编辑解压目录并期待已安装的实例跟着刷新。

## 清单与入口

```json
{"api":2,"name":"我的主题","height":60,"fontSize":18,"weight":500,"maxChars":8,"center":false,"fps":0}
```

- `api` 必须为 2。高度 32 至 384，字号 12 至 27，字重 300 至 800，可见标签 2 至 12 个 Unicode 标量。超长标签省略显示，输入引擎提交完整原词。
- 可选 `fontFamily` 指定系统已安装的字体名称，最多 160 字节，如 Noto Serif CJK SC。Rune 会在字体缺失时尝试备用字体。可选 `tracking` 取 -1 至 4。
- `center` 决定窗口左边或水平中心跟随插入点。宽度由每次渲染的 imeFrame 声明，最大 1152 逻辑像素。窗口接近边缘时会横移或翻到光标上方。
- `fps` 为 0 至 24 的整数。0 只在输入或主题变化时绘制。正值为有候选时的目标刷新率，实际帧率受图形负载影响。动画时建议只变装饰，保持命中区域稳定。
- 入口文件必须叫 index.tsx。同目录允许导入独立的 .ts 和 .tsx 源文件，最多 24 个，每个 64 KiB，合计 192 KiB。文件名主干与主题目录同一命名规则。清单最大 4 KiB。SDK 是宿主预置模块，修改 SDK 实现本身需要重建渲染器。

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

## 接口

| 名称 | 作用 |
| --- | --- |
| theme(view) | 将接受 Frame 的函数包装成 PsychoScript 的 update 和 render 入口 |
| Frame.items | 当前页的只读候选列表。本版宿主最多给 5 项 |
| Frame.preedit / page | 未分词的当前拼音和从 1 开始的页码 |
| Frame.height / maxWidth | 主题高度与宿主允许的最大宽度 |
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

渲染器在有候选时约每 180 毫秒检查一次变更，空闲时约 400 毫秒。发现变化后在新实例中先试排五项和一项，再试排当前页。检查失败保留最后可用实例，修复文件后自动重试。试写窗口显示错误代码。最近一次结果见安装目录 state/ui.json。若开始运行后主题失效，会尝试前一个可用版本和内置素笺。进程重启后内存中保存的旧版本不再保留。

| 错误码 | 应检查 |
| --- | --- |
| E_COMPILE / E_RENDER / E_UPDATE | TSX 语法、导入路径、运行时异常与属性名称 |
| E_MANIFEST_HEIGHT / E_TRACKING / E_FAMILY | 清单的尺寸与字体参数 |
| E_FRAME / E_FRAME_WIDTH | 最终宽度声明是否存在并在限额内 |
| E_INCOMPLETE / E_COUNT / E_REPEAT | 每项是否恰好渲染一次 |
| E_LAYOUT / E_SHAPE / E_LABEL_BOUNDS | 布局是否越界，轮廓能否容纳文字中心与尺寸 |

系统候选页支持 1 至 9 个实际词条。推荐用 `s.items.map` 动态排布，保留长词宽度。命令行检查会为 1 至 5 个候选逐项切换高亮，核对命中条中心与 Rune 几何结果。开发环境有 TypeScript 时，可在包含 sdk 和 themes 的目录运行 `tsc -p sdk/tsconfig.json` 检查类型。PsychoScript 的支持范围仍需运行时验证。

主题能够读取正在输入的拼音。当前宿主保留候选词的显示与提交，限制脚本单次运行时间（35 毫秒）和可达堆内存（24 MiB）。此原型没有为第三方不可信代码建立完整的系统沙箱，只使用自己编写或已审阅的主题。模型服务只在工作台主动发起，候选窗脚本没有模型接口。
