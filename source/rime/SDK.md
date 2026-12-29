# 个人 Rime 方案

通过 `project_sdk({"kind":"rime"})` 读取安装清单，传入 `part:"guide"` 获取本文。用 `project_list` 取得 revision。`project_read` 传入 kind 为 rime 及 id，个人方案返回可编辑的 source 和合并后的 effective_yaml。发布时将完整 source 放到 `project_apply` 的 rime 字段，并在顶层传 revision。省略的模块、服务和数据会被移除。activate 为 true 时选择该方案。部署不要求预览或试打。

## 文件和版本

主 YAML 中可以用 `__include: part_rules:/section` 引用 `rime.fragments.part_rules` 的 YAML 片段。由 Rime 部署器展开。片段名必须以 `part_` 开头，片段不能再引入外部文件。主词典 `dict_yaml` 的 `import_tables` 只引用 `rime.dict_tables` 中提供的 Rime 词典文本。附表不能继续导入。片段、附表分别最多 24 份，完整源码合计上限 512000 字节。

`project_read` 返回的 `versions` 包括当前和撤销记录保留的作品版本。传 `version` 读取指定作品，`revision` 始终表示当前目录，`engine_revision` 表示 Rime 运行目录。还原时用当前目录版本和指定作品的完整 source 再次发布。内置模板不支持个人版本参数。

## 组合、开关和动作

- 已装组件见 installed。通过 engine 列表注册随包组件或个人模块。rime.lua 中的名字使用 1 到 48 个小写字母、数字或下划线，避开系统库和随包模块名。require 只解析本方案的模块。最多 24 个模块。rime.data 保存同样命名的文本，可用 inkflow.data(id) 读取。
- 使用 env.engine.context 的 get_option、set_option、get_property、set_property 和原生通知。inkflow.status(env, text) 设置 Frame.status。
- inkflow.actions(env, items) 发布具名动作，传空表清除。每项有唯一 id 和可见 label。id 用小写英文字母、数字、下划线，最多 48 字节。标签不能含控制字符。动作列表按每行 id、制表符、标签编码，合计最多 8191 字节。前八项按顺序分配 F1 至 F8，宿主快捷键优先。主题也能直接用 ime.dispatch(id, body) 调用对应处理函数。只在当前组合有效。

~~~lua
-- 放入已有 Lua 组件，保留它自己的 func
local function init(env)
  env.action_connection = inkflow.on_action(env, function(id, body, current)
    local ctx = current.engine.context
    if id == "hint" then
      ctx:set_option("show_hint", not ctx:get_option("show_hint"))
      ctx:refresh_non_confirmed_composition()
    end
  end)
end
local function fini(env)
  env.action_connection:disconnect()
end
-- 在组件处理当前组合时发布
-- inkflow.actions(env, {{id="hint", label="切换提示"}})
~~~

- 模板的 inkflow/tools 用已有快捷键编号引用组件和前缀。要换成固定前缀，可以将该条的 component、path、extract 清空并设置 prefix。

## 服务和异步脚本

界面调用 `@inkflow.call(id, body)` 或 `services.call(id, body)`。每次调用返回独立 Promise，允许并行，页面变化时取消。界面和 Lua 复用同一个服务执行库，各自拥有任务。要让结果参与组词、排序和键盘选词，请通过以下 Lua 接口发起。

rime.services 的键是服务 ID，值为 {"url":"http://127.0.0.1:8080/lookup","method":"GET","timeout_ms":3000}。需自行提供可用端点。GET 将正文编码为查询参数 q。POST、PUT、PATCH 默认发送 UTF-8 文本，默认 POST 和 application/json，可设 content_type。异步脚本的 `http(id, body, contentType?)` 也接受 Uint8Array、ArrayBuffer 与其他二进制视图，默认使用 application/octet-stream。Rime 与界面脚本不接收录音数据。禁止重定向。超时为 100 至 15000 毫秒，默认 5000。可在 installed.connection_file 按服务名保存本地连接参数，例如 {"lookup":{"url":"http://127.0.0.1:8080/lookup","headers":{"Authorization":"Bearer ..."}}}。服务 ID 与 URL 同时匹配才附加请求头。

以下示例要求服务返回可直接使用的单行文本。将组件注册到 engine/translators。watch 在结果到达时请求 Rime 刷新未确认的组合，加载期间不阻塞其余候选。相同组合中只应有一个组件发起请求，当前帧最后一个请求生效。

~~~lua
return {
  init = inkflow.watch,
  fini = inkflow.unwatch,
  func = function(input, seg, env)
    if input:sub(1,2) ~= "vv" or #input < 3 then return end
    local state, value = inkflow.request(env, "lookup", input:sub(3))
    inkflow.status(env, state == "ok" and "" or state)
    if state == "ok" and #value > 0 and #value < 512 then
      yield(Candidate("lookup", seg.start, seg._end, value, "查询"))
    end
  end
}
~~~

返回状态为 pending、ok 或 error。错误正文是 transport、timeout、http、script、limit 等原因。请求正文最多 8000 字节。输入变化会取消旧任务。100 毫秒防抖，任务总时限 15 秒。一个服务直接调用无需脚本。

多步请求写在 rime.scripts 中，每个入口用独立 ID，Lua 以同样的方式调用该 ID。PsychoScript 顶层可用 input 字符串、返回 PsychoScript StreamingResponse 的 http(id, body) 异步函数和 preview(text)。返回字符串或可序列化的 JSON。失败的 HTTP 调用会拒绝 Promise。

~~~ts
const first = await (await http("lookup", input)).json()
preview(first.label)
const more = await http("detail", JSON.stringify({ id: first.id }))
return (await more.json()).text
~~~

一次任务最多 8 次 HTTP 调用。每个响应为 UTF-8 文本，最多 65536 字节。最终结果最多 56000 字节。preview 仅更新等待中的状态，可通过响应的 body 逐块读取，取消读取会释放连接。网络分块与 SSE 事件边界不同，宿主不解释厂商事件格式。服务声明与脚本总共最多 64 KiB，随方案版本保存，单独修改不重建词典。

## 发布

在 `project_apply` 顶层可同时提交 rime、revision、activate、ui 和 shortcuts。ui 采用 [Rune 项目格式](../../sdk/README.md)，传入 ui.theme_id 和 ui.revision 可更新个人界面，省略两者创建副本。联合发布会选中该界面。shortcuts 使用 config_describe 的按键格式。联合变更由 Store 发布并可用 undo_last 一次撤销。

## 菜单和转换

Rime 负责当前页、高亮、数字选词、空格确认、候选注释及提交。宿主配置决定页长，方向和翻页操作调用 librime。方案自定义选择键和标签会传给 Rune。宿主根据应用给出可用词库范围。随包 Lua 译码器按完整输入匹配词条，双拼通过方案本身取得读音。将 rime.use_entries 设为 false 可停用这些词条。

默认由 Rime 的 simplifier@traditionalize 使用随包 OpenCC 数据，traditionalization 对应中文输出偏好。要完全控制输出，请配置 inkflow 下的 output_script 为 rime，并自行提供需要的过滤器。继承模板时注意同时覆盖不需要的 filters。Rust 不再次转换提交文本。
