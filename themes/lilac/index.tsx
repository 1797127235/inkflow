import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#6251C9"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 26)
  let x = 3
  for (const width of widths) x += width + 5
  const W = x - 5 + 3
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
  x = 3
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 4, H = 42
    x += w + 5
    box(left,y+3,w,H,21,"#35286721")
    box(left,y,w,H,21,c.selected ? accent : "#BDB8DF")
    box(left+1,y+1,w-2,H-2,20,c.selected ? accent : "#F8F7FF")
    if(c.selected) {
      box(left+5,y+2,w-10,14,7,"#FFFFFF1B")
      line([left+17,y+3],[mid+4,y+3],1.2,"#FFFFFF73")
    } else line([left+12,y+5],[left+w-12,y+5],1.3,"#FFFFFF")
    return chip(c, left,y,w,H,rounded(w,H,21),"#FFFFFF00",
      c.selected ? "#FFFFFF" : "#312B56", c.selected ? "#EDE5FF" : "#78719B")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
