import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#64E6BD"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 24)
  let x = 7
  for (const width of widths) x += width + 4
  const W = x - 4 + 7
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
  box(1,3,W-2,42,7,"#00000042")
  box(1,1,W-2,42,7,"#394B5C")
  box(2,2,W-4,40,6,"#17212D")
  x = 7
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 3, H = 38
    x += w + 4
    if (c.selected) {
      box(left,y+2,w,H-4,4,"#203D40")
      for (let n=0;n<2;n++){
        const px=n===0?left+3:left+w-3, dx=n===0?4:-4
        ops.push(draw.stroke([[px+dx,12],[px,12],[px,32],[px+dx,32]],1.8,accent))
      }
    } else if(i>0 && !s.items[i-1].selected) line([left-4,28],[left,16],1,"#445565")
    return chip(c, left,y,w,H,rounded(w,H,3),"#FFFFFF00",
      c.selected ? accent : "#D9E3F1", c.selected ? accent : "#8CA6BE")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
