// Only totals persist. Each window snapshot is sufficient after a Rune view reload.
let listening = false
let level = 0
let strokes = 0
let audition = false

export default e => {
  const options = e.settings
  let total = e.state.total || 0
  function frame(cue) {
    return {window:{options, total, strokes, listening, level, cue}}
  }

  switch (e.type) {
    case "activate":
      return frame("ready")
    case "key.handled":
      strokes++
      return frame(e.category === "delete" ? "erase" : e.category === "select" ? "select" : "tap")
    case "input.committed":
      total += e.count
      return {...frame("commit"), state:{total}}
    case "mode.changed":
      return frame(e.category)
    case "plugin.state":
      if (!options.links || e.from !== "dictation" || e.name !== "listening") return
      listening = !!e.value
      level = 0
      return frame(listening ? "listen" : "stop")
    case "plugin.event":
      if (!listening || e.from !== "dictation" || e.name !== "level") return
      level = Math.min(100, Math.max(0, Number(e.value) || 0))
      return frame("level")
    case "action.call":
      if (e.name === "celebrate")
        return {...frame("celebrate"), reply:{request:e.request, value:total}}
      return
    case "window.message":
      if (e.body !== "audition" || !options.links || audition) return
      audition = true
      return {invoke:{plugin:"sounds", action:"audition", id:"sample"}}
    case "action.done":
    case "action.failed":
      if (e.id !== "sample") return
      audition = false
      return frame(e.type === "action.done" ? (e.value ? "music" : "muted") : "offline")
    case "channel.failed":
      audition = false
      return frame("offline")
  }
}
