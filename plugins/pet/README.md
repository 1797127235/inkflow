# 打字鲸鱼

在 **设置中心 → 功能插件 → 打字鲸鱼** 开启。她住在独立的透明窗口里，换候选窗主题也能继续陪你打字。随包默认关闭。

| 敲键 | 连打 | 摸头 | 听写 | 入睡 |
| :---: | :---: | :---: | :---: | :---: |
| ![敲键](../../docs/whale/typing.png) | ![连打](../../docs/whale/rush.png) | ![摸头](../../docs/whale/pat.png) | ![听写](../../docs/whale/listening.png) | ![入睡](../../docs/whale/sleep.png) |

慢打时左右手交替敲键，快速连打时切换到四帧快敲。选词或删除时她会思考，上屏后轻轻弹起。空闲时她会眨眼、打哈欠，默认一分钟后睡着。输入或点击就能叫醒她。

- **拖住脸部**移动窗口。摸头冒爱心，点尾巴看一段快敲。
- **点键盘**查看累计上屏字数。只累计收到的上屏数量，删除不倒扣。
- **点显示器**试听当前的打字音效。音效插件关闭或静音时会有提示。
- **按住听写键**看耳机和声波。需要同时启用听写，默认按键是右 Ctrl。

设置里可以改大小、初始位置、耳机和键光颜色、入睡时间，也可以常显字数、关闭星光或关闭听写和音效联动。窗口位置和置顶效果由桌面环境决定。

## 插件联动

[清单](project.json)声明接口，[PsychoScript 入口](main.ts)处理事件并把当前状态发给 [Rune 窗口](whale.tsx)。三个插件可以分别启用，鲸鱼单独运行时仍会响应打字和点击。

| 来源 | 接口 | 用途 |
| --- | --- | --- |
| [听写](../dictation/main.ts) | 状态 `listening` | 开始录音时戴耳机，停止时摘下。中途打开鲸鱼也能读到当前状态 |
| 听写 | 事件 `level` | 用音量驱动声波，联动不传录音或识别文本 |
| [打字音效](../sounds/main.ts) | 动作 `audition` | 按当前音色和音量请求播放一次，回复是否已请求播放 |
| 打字鲸鱼 | 动作 `celebrate` | 应其他插件请求庆祝，返回累计字数 |

其他插件可在自己的事件回调中发起庆祝，例如达到写作目标时返回下面的对象。

```ts
return {invoke:{plugin:"pet", action:"celebrate", id:"writing-goal"}}
```

通过 `action.done` 读取返回值，鲸鱼未启用时处理 `action.failed`。完整约定见[插件实时协作](../README.md#插件实时协作)。

## 画面和素材

动作节奏参考 [BongoWhale](https://github.com/oyuovo/BongoWhale) 和 [BlueWhalePet](https://github.com/2404376192/BlueWhalePet)。InkFlow 的 `key.handled` 只提供事件类别，左右手和键光按输入节奏交替，不对应具体物理键。

角色使用[鲸鱼娘主题](../../themes/whale/manifest.json)的 18 张 PNG，原角色作者为 Dejavu Moe。随包登记保留原署名和 MIT 许可。[着色器](whale.wgsl)负责放大时的线条细节，耳机、气泡、星光和爱心由 Rune 绘制。

[随包登记](../../source/plugins/project.rs)从主题清单引用图片列表和署名，`frames.json` 保存插件发布格式所需的 Base64 原图。更换主题原图后，在仓库根目录同步资源。

```sh
python3 - <<'PY'
import base64, json
from pathlib import Path

theme = Path("themes/whale")
names = json.loads((theme / "manifest.json").read_text())["assets"]
frames = {name: base64.b64encode((theme / "assets" / name).read_bytes()).decode() for name in names}
Path("plugins/pet/frames.json").write_text(json.dumps(frames, indent=2) + "\n")
PY
```

已保存的插件目录不会被新的随包示例覆盖。需要取新版源码时，用 `project_sdk({kind:"plugin",part:"example/pet"})` 读取随包项目。替换前先用 `project_read({kind:"plugin",id:"pet",include_assets:true})` 保存个人版本，联动还需要听写和音效项目提供上表接口。
