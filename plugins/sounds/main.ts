export default e => {
  // An explicit preview uses the current pack and respects the typing volume.
  const preview = e.type === "action.call" && e.name === "audition"
  if (!preview && e.type !== "key.handled" && e.type !== "mode.changed") return
  const sample = preview ? "typing" : e.category
  const kind = e.type === "mode.changed" ? "switch" : sample === "enter" ? "typing" : sample === "enter_commit" ? "commit" : sample
  const volume = e.settings[kind] ? Math.round(e.settings.volume * e.settings[kind+"_volume"] / 100) : 0
  const result = volume > 0 ? {play:{sample, pack:e.settings.pack, volume}} : {}
  if (preview) return {...result, reply:{request:e.request, value:volume > 0}}
  return result
}
