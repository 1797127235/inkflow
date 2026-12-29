// One closure per recording. No audio is retained for a meter or a local transducer.
let settings, prompt, partial
function format(text) {
  let result = "", gap = false
  text = text.trim()
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    const mark = "，。？！、；：…,.?!;:".includes(c)
    const decimal = ".,:".includes(c) && i > 0 && i+1 < text.length &&
      "0123456789".includes(text[i-1]) && "0123456789".includes(text[i+1])
    if (settings.punctuation === "space" && (c === " " || (mark && !decimal))) {
      gap = result.length > 0
      continue
    }
    if (c === " " && result.length && "，。！？、：；".includes(result[result.length-1])) continue
    if (gap) result += " "
    gap = false
    result += c
  }
  if (settings.punctuation === "trim") {
    while (result.length && " ，。？！、；：…,.?!;:".includes(result[result.length-1]))
      result = result.slice(0,-1)
  }
  return result
}
export default e => {
  if (e.type === "action") {
    if (e.edge === "release") return
    settings = e.settings
    prompt = e.trigger === "toggle" ? "正在聆听 · 再按一次结束" : "正在聆听 · 松开结束"
    return {view:"task",text:prompt,capture:{
      device:settings.device, mute:settings.mute, cue:settings.cue,
      audio:settings.backend === "local" ? {format:"float32",sampleRate:16000,chunks:{ms:160}}
        : settings.backend === "service" ? {format:settings.format,sampleRate:settings.sampleRate} : null
    }}
  }
  if (e.type === "audio.level") return {text:(settings.preview && partial) || prompt,level:e.level}
  if (settings.backend === "local") {
    if (e.type === "audio.block" || e.type === "audio.end")
      return {job:{name:"local",input:JSON.stringify({model:settings.model,finish:e.type==="audio.end"})}}
    if (e.type === "job.done" && e.index !== null) {
      partial = format(e.body)
      return settings.preview && partial ? {text:partial} : {}
    }
  }
  if (e.type === "audio.block") return {job:{name:"recognize", input:settings.service}, text:"正在转写…"}
  if (e.type === "audio.end" && settings.backend === "service") return {edit:"cancel"}
  if (e.type === "job.failed" || settings.backend === "meter") return {edit:"cancel"}
  if (e.type !== "job.done") return
  const text = format(e.body)
  return {edit:text ? (settings.review ? "review" : "commit") : "cancel", text,
          hint:"回车确认 · Esc 取消"}
}
