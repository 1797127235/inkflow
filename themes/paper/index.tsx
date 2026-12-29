import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#185AC9"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 19)
  let x = 6
  for (const width of widths) x += width + 1
  const W = x - 1 + 6
  const ops: DrawOp[] = []
  function box(x:number,y:number,w:number,h:number,r:number,col:Ink) {
    ops.push(draw.roundedRect([x,y,w,h],r,col))
  }
  function dot(x:number,y:number,r:number,col:Ink) {
    box(x-r,y-r,r*2,r*2,r,col)
  }
  function line(a:Point,b:Point,t:number,col:Ink) {
    ops.push(draw.line(a,b,t,"round",col))
  }
  box(1,3,W-2,42,9,"#1930581A")
  box(1,1,W-2,42,9,"#C6CFDD")
  box(2,2,W-4,40,8,"#FFFFFF")
  x = 6
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 3, H = 38
    x += w + 1
    if (c.selected) {
      box(left,5,w,34,6,"#ECF3FF")
      box(left+10,39,w-20,3,1.5,accent)
    }
    return chip(c, left,y,w,H,rounded(w,H,5),"#FFFFFF00",
      c.selected ? accent : "#1E2735", c.selected ? accent : "#657082")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
