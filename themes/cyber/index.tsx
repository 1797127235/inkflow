import {collection,pager,chip,art,draw,path} from "../../sdk/sdk"
import type {DrawOp,Point} from "../../sdk/sdk"
function cut(x:number,y:number,w:number,h:number,d:number):Point[]{
  return [[x,y+d],[x+d,y],[x+w,y],[x+w,y+h-d],[x+w-d,y+h],[x,y+h]]
}
export default collection(s=>{
  let x=14
  const accents:DrawOp[]=[]
  const tiles=s.items.map((c,i)=>{
    const left=x,w=c.width+32
    x+=w+6
    if(c.selected)accents.push(draw.fill(cut(left-2,31,w+4,45,9),"#45F2E858"))
    return chip(c,left,33,w,41,[path.polygon(cut(0,0,w,41,8))],
      c.selected?"#4DF6DE":"#1B2749",c.selected?"#0C1735":"#F6F8FF",c.selected?"#124C5D":"#65EAE9")
  })
  const w=Math.max(238,x+8)
  const ops:DrawOp[]=[
    draw.fill(cut(6,8,w-8,84,15),"#EE3F89B0"),
    draw.fill(cut(1,2,w-6,84,14),"#193355"),
    draw.fill(cut(2,3,w-8,82,14),"#0B112AFF"),
    draw.line([17,3],[w*.56,3],2,"butt","#49FFF1"),
    draw.line([w-84,85],[w-22,85],2,"butt","#FF448D"),
    draw.rect([15,15,5,9],"#FF599D"),
    draw.rect([24,15,2,9],"#FF599D"),...accents]
  for(let i=0;i<12;i++){
    const h=2+Math.round(10*(1+Math.sin(i*1.4+s.seconds*6))/2)
    ops.push(draw.rect([w-79+5*i,25-h,3,h],i<8?"#72FAE5":"#FF579E"))
  }
  const px=18+(s.seconds*.46%1)*(w-60)
  for(let i=0;i<6;i++)ops.push(draw.rect([px-3*i,79,3,2],
      i<2?"#E4FFFF":i<4?"#32FFF7":"#16677E"))
  return <box w={w} h={s.height}>{pager(s,w)}
    {art(w,s.height,ops)}
    <box pin={{left:35,top:10}} h={17} w={122} center><text size={11} color="#80FFF0">R U N E   /   P Y   0 2</text></box>
    {tiles}
  </box>
})
