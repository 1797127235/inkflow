import { collection,pager, chip, art, draw, rounded, arc } from "../../sdk/sdk"
import type { Ink, DrawOp, Point } from "../../sdk/sdk"

const accent: Ink = "#146454"
export default collection(s => {
  const h = s.height
  const widths = s.items.map(c => Math.ceil(c.width) + 23)
  let x = 8
  for (const width of widths) x += width + 2
  const W = x - 2 + 46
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
  box(2,5,W-4,48,15,"#13392E1F")
  box(1,2,W-2,49,15,"#ADCEC0")
  box(2,3,W-4,47,14,"#F4FCF7")
  dot(W-22,17,6,"#E8AA67")
  line([W-40,16],[W-28,16],1.3,"#C7DED5")
  ops.push(draw.fill([[W-54,38],[W-33,19],[W-24,28],[W-13,21],[W-4,31],[W-5,41],[W-51,42]],"#C7E5D8"))
  ops.push(draw.fill([[W-59,45],[W-41,28],[W-29,38],[W-17,30],[W-4,38],[W-10,46]],"#92CABA"))
  ops.push(draw.fill([[W-63,46],[W-43,39],[W-36,42],[W-23,35],[W-8,44],[W-15,47]],"#509987"))
  line([W-45,46],[W-29,46],1,"#D9F4EC")
  x = 8
  const row = s.items.map((c,i) => {
    const w = widths[i], left = x, mid = left + w/2
    const y = 7, H = 38
    x += w + 2
    if (c.selected) box(left,y,w,H,10,accent)
    else if(i>0 && !s.items[i-1].selected) line([left-1,20],[left-1,32],1,"#CEE4D9")
    return chip(c, left,y,w,H,rounded(w,H,10),"#FFFFFF00",
      c.selected ? "#FFFFFF" : "#183D36", c.selected ? "#CBF2DE" : "#538275")
  })
  return <box w={W} h={h}>
    {pager(s,W)}
    {art(W,h,ops)}
    {row}
  </box>
})
