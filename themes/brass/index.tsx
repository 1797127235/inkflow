import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#F2D392"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 23)
  let x = 8
  for (const width of widths) x += width + 4
  const W = x - 4 + 8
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
  box(2,5,W-4,46,10,"#130D0740")
  box(1,2,W-2,47,10,"#151412")
  box(3,4,W-6,43,8,"#AD915A")
  box(4,5,W-8,41,7,"#24221F")
  x = 8
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 7, H = 36
    x += w + 4
    if(c.selected) {
      box(left,y+1,w,H-2,5,accent)
      box(left+2,y+2,w-4,12,4,"#FFFFFF30")
    } else if(i>0 && !s.items[i-1].selected){
      const m=left-2
      ops.push(draw.fill([[m,22],[m+2.2,25],[m,28],[m-2.2,25]],"#AA8C58"))
    }
    return chip(c, left,y,w,H,rounded(w,H,5),"#FFFFFF00",
      c.selected ? "#241F1B" : "#FAF1DD", c.selected ? "#634527" : "#C9B78F")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
