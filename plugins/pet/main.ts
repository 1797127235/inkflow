export default e => {
  if (e.type === "activate") return {window:{total:e.state.total || 0}}
  if (e.type === "window.message" && e.body === "pet") return {window:{total:e.state.total || 0,added:1}}
  if (e.type === "input.committed") {
    const total = (e.state.total || 0) + e.count
    return {state:{total}, window:{total, added:e.count}}
  }
}
