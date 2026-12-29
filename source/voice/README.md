# InkFlow 离线语音输入

默认按住右 Ctrl 350 毫秒启动听写，松开上屏。两种语音模式都可绑定左、右 Ctrl、Alt 或 Shift。单独绑定修饰键时，免提在松开时切换，组合键不会触发免提。按 Ctrl + Alt + V 开始免提输入，再按一次提交，Esc 取消。设置中心的「语音输入」可以改键、选择设备并试说，测试结果只在页面内显示。麦克风只在听写时打开，录音和转写均不保存。输入宿主只接收当前会话的预览和最终文字。模型、运行库随安装包提供，普通拼音输入不加载模型。

- [X-ASR-zh-en](https://huggingface.co/GilgameshWind/X-ASR-zh-en)，Apache-2.0。使用 sherpa-onnx 发布的 480 ms INT8 中英流式 Zipformer 模型和标点。随源码保存的 [bpe.vocab](bpe.vocab) 来自 [MSIME](https://github.com/metasequoiaime/msime/tree/5f7301e765ca39b7a7fabddf1beda985139dded6/resources/voice-models) 的 X-ASR 配套资源。
- [sherpa-onnx 1.13.8](https://github.com/k2-fsa/sherpa-onnx/releases/tag/v1.13.8)，Apache-2.0。采用无 TTS 的 x64 CPU 共享库，随附 ONNX Runtime（MIT）。许可证及第三方声明在 resources/licenses/voice 下。
- 默认输入设备使用 CPAL。Linux 通过系统的 pulseaudio-utils 选择 PulseAudio / PipeWire 音源、播放提示音和控制音频流。Windows 使用 CPAL 选择设备，使用 Core Audio 调整播放会话。随包分发的识别运行库和模型由构建脚本按 source/pins.json 校验。
