import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#A13224"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 24)
  let x = 10
  for (const width of widths) x += width + 3
  const W = x - 3 + 33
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
  box(2,6,W-4,49,6,"#422F1C20")
  box(1,2,W-2,50,6,"#C4B99B")
  box(2,3,W-4,48,5,"#FBF7E9")
  line([7,6],[W-7,6],.65,"#DFD5B9")
  line([7,48],[W-7,48],.65,"#DFD5B9")
  line([W-13,45],[W-18,9],1.2,"#79907A")
  ops.push(draw.fill([[W-16,26],[W-11,17],[W-7,14],[W-10,22]],"#41634B"))
  ops.push(draw.fill([[W-15,33],[W-22,24],[W-31,22],[W-22,29]],"#527755"))
  ops.push(draw.fill([[W-17,20],[W-24,16],[W-28,9],[W-22,12]],"#91A578"))
  box(W-27,35,9,9,1,accent)
  box(W-25,36,1,6,.4,"#FFF6E7")
  line([W-22,38],[W-20,38],.9,"#FFF6E7")
  box(W-21,36,1,6,.4,"#FFF6E7")
  x = 10
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 7, H = 38
    x += w + 3
    if(c.selected) {
      box(left,9,w,34,5,"#F7E6D7")
      ops.push(draw.fill([[left+2,44],[mid,41.7],[left+w-3,43],[mid,45]],accent))
    } else if (i && !s.items[i-1].selected) line([left-1,15],[left-1,37],.9,"#D8D0B5")
    return chip(c, left,y,w,H,rounded(w,H,4),"#FFFFFF00",
      c.selected ? accent : "#282F25", c.selected ? accent : "#565D4B")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
