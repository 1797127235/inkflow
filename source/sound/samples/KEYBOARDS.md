# InkFlow 键盘录音来源

以下录音来自 Freesound，作者均采用 [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)。型号仅用于说明录音来源。

| 样本文件 | 原作者 | 原录音 |
| --- | --- | --- |
| rainy75.wav | Techrul | [Typing on a rainy 75](https://freesound.org/people/Techrul/sounds/815614/) |
| hhkb.wav | grcekh | [Keyboard Typing 2 (HHKB, Topre)](https://freesound.org/people/grcekh/sounds/546033/) |
| blue.wav | EricsSoundschmiede | [Mechanical Keyboard 'Cherry Blue Switches'](https://freesound.org/people/EricsSoundschmiede/sounds/382057/) |
| laptop.wav | khenshom | [Computer keyboard typing and keystrokes - Apple MacBook Pro 2018](https://freesound.org/people/khenshom/sounds/565645/) |

InkFlow 从每份高质量 MP3 预览里截取 14 次独立敲击，做了高低频过滤、响度调整、峰值限制和首尾淡化。各操作按听感分配样本，不代表录音者按下的具体键位。

## 打字机

`typewriter.wav` 来自用户提供的同名音频，未声明采用上述 CC0 许可。按音效包的播放顺序，14 次敲击在原音频中的起点（毫秒）为 1044、2458、416、1230、1813、3253、3772、1607、3015、6319、4428、5299、4883、5682。提取后混为单声道，滤除低频噪声、调整响度并淡化首尾。

`typewriter-enter.wav` 取自同一音频 6.064 秒处的机械击打和随后的金属共振。分离共振分量后降低音高，重塑衰减，再与击打声混合。回车使用这段独立的 560 毫秒样本。

## 样本格式

每个 WAV 采用 32 kHz、单声道、16 位小端 PCM，文件头 44 字节。常规音效包每段 3072 帧，含静音尾部。第 1 至 8 段用于普通按键，第 9、10 段用于删除，随后依次是翻选、上屏、切到中文、切到英文。
