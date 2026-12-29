import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#AA365B"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 21)
  let x = 33
  for (const width of widths) x += width + 2
  const W = x - 2 + 10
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
  box(1,5,W-2,50,18,"#6E233E1F")
  box(1,2,W-2,50,18,"#E3AFBC")
  box(2,3,W-4,48,17,"#FFF6F7")
  function bloom(x:number,y:number,r:number){
    for(let j=0;j<5;j++){
      const a=j*1.2566-1.57
      dot(x+r*Math.cos(a),y+r*Math.sin(a),r*.78,"#F08AA8")
    }
    dot(x,y,r*.47,"#AD4162")
    dot(x-.3,y-1,r*.25,"#FCE7A3")
  }
  ops.push(draw.stroke([[5,41],[14,31],[20,14]],1.4,"#AA795D"))
  line([13,32],[24,29],1.2,"#AA795D")
  bloom(17,19,5.8)
  bloom(24,29,3.9)
  dot(25,10,2,"#E8A7B9")
  dot(10,31,1.9,"#F4BECE")
  x = 33
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 8, H = 38
    x += w + 2
    if(c.selected){
      box(left,y,w,H,12,accent)
      dot(left+w-6,14,1.4,"#FFBBD0")
      dot(left+w-9,12,1,"#FFD1E0")
    } else if (i>0 && !s.items[i-1].selected) dot(left-1,27,1.6,"#E0B4BF")
    return chip(c, left,y,w,H,rounded(w,H,12),"#FFFFFF00",
      c.selected ? "#FFFFFF" : "#52263B", c.selected ? "#FFE1EE" : "#91556B")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
