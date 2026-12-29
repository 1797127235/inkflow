import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#C9BCFF"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 22)
  let x = 33
  for (const width of widths) x += width + 2
  const W = x - 2 + 9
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
  box(1,5,W-2,50,22,"#22164732")
  box(1,2,W-2,50,22,"#777AB8")
  box(2,3,W-4,48,21,"#222345")
  dot(19,27,8.5,"#FFE6A8")
  dot(22,24,7.5,"#222345")
  for (let i=0;i<6;i++){
    const px=i===0?26:35+i*(W-48)/6, py=i===0?20:i%2===0?6:48
    const r=1.35+.65*Math.sin(i*2+s.seconds*2.4)
    line([px-r,py],[px+r,py],1,"#CABEF5")
    line([px,py-r],[px,py+r],1,"#F7E8FC")
  }
  x = 33
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 8, H = 38
    x += w + 2
    if(c.selected) {
      box(left,y,w,H,19,accent)
      box(left+6,y+2,w-12,12,6,"#FFFFFF26")
    } else if(i && !s.items[i-1].selected) dot(left-1,27,1.3,"#79799E")
    return chip(c, left,y,w,H,rounded(w,H,19),"#FFFFFF00",
      c.selected ? "#211945" : "#F6F3FF", c.selected ? "#473779" : "#B8B9E4")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
