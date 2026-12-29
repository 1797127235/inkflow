import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#B64213"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 25)
  let x = 7
  for (const width of widths) x += width + 3
  const W = x - 3 + 8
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
  box(2,5,W-4,44,10,"#AC672B26")
  box(1,2,W-2,44,10,"#E2AC69")
  box(2,3,W-4,42,9,"#FFF4DF")
  x = 7
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 6, H = 36
    x += w + 3
    if(c.selected) {
      const r=left+w
      ops.push(draw.fill([[left+1,y+2],[r-6,y+2],[r,y+8],[r,y+H-3],[left+6,y+H-3],[left+1,y+H-8]],accent))
      dot(r-5,y+7,1.45,"#FFE7B1")
    } else if (i && !s.items[i-1].selected) {
      for(let j=0;j<4;j++) box(left-2,15+5*j,1.4,2.8,.6,"#DAA86F")
    }
    return chip(c, left,y,w,H,rounded(w,H,7),"#FFFFFF00",
      c.selected ? "#FFFFFF" : "#49290F", c.selected ? "#FFEAD0" : "#905329")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
