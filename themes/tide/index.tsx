import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#1268AC"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 22)
  let x = 8
  for (const width of widths) x += width + 2
  const W = x - 2 + 8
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
  box(2,6,W-4,47,14,"#12386922")
  box(1,2,W-2,48,14,"#8AB7DE")
  box(2,3,W-4,46,13,"#E9F6FF")
  for(let j=0;j<2;j++){
    const a:Point[]=[]
    for(let t=0;t<=60;t++){
      const px=8+(W-16)*t/60
      a.push([px,44+1.9*Math.sin(px*.054+j*2)+j])
    }
    ops.push(draw.stroke(a,1.4,j==0?"#AED7F5":"#78BAEA"))
  }
  x = 8
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 6, H = 38
    x += w + 2
    if (c.selected) {
      box(left,y,w,H,8,accent)
      box(left+1,y+1,w-2,15,7,"#FFFFFF19")
      line([left+7,y+2],[left+w-7,y+2],1,"#BAE6FF75")
    } else if (i) line([left-2,20],[left-2,30],1,"#B4D6EF")
    return chip(c, left,y,w,H,rounded(w,H,8),"#FFFFFF00",
      c.selected ? "#FFFFFF" : "#174061", c.selected ? "#C3E6FF" : "#49708C")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
