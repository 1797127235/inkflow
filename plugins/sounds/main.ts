export default e => {
  const kind = e.type === "mode.changed" ? "switch" : e.category === "enter" ? "typing" : e.category === "enter_commit" ? "commit" : e.category
  if (e.type === "activate" || !kind || !e.settings[kind]) return
  return {play:{sample:e.category, pack:e.settings.pack,
    volume:Math.round(e.settings.volume * e.settings[kind+"_volume"] / 100)}}
}
