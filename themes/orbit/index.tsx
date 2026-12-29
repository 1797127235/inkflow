import {collection,pager,chip,draw,rounded,art,point,arc} from "../../sdk/sdk"
import type {DrawOp,Point} from "../../sdk/sdk"
export default collection(s=>{
  const w=412,cx=206,cy=153,r=117, tau=2*Math.PI
  const ops:DrawOp[]=[]
  // An empty center between the hub and each item lets ordinary clicks reach the app.
  const disc=(x:number,y:number,r:number,color:`#${string}`)=>{
    ops.push(draw.roundedRect([x-r,y-r,2*r,2*r],r,color))
  }
  disc(cx,cy,140,"#132A5A17")
  disc(cx,cy,137,"#121E3CF6")
  disc(cx,cy,130,"#1D315B")
  disc(cx,cy,108,"#172949")
  ops.push(draw.stroke(arc(cx,cy,r,0,tau,72),1,"#7690C1"))
  ops.push(draw.stroke(arc(cx,cy,74,-2.1,2.7,55),1.3,"#718ADA"))
  ops.push(draw.stroke(arc(cx,cy,82,1,3.8,40),1,"#426899"))
  for(let i=0;i<30;i++){
    const a=tau*i/30
    ops.push(draw.line(point(cx,cy,94,a),point(cx,cy,i%3?96:100,a),1,"round","#7799DA"))
  }
  for(const a of [0.48,2.75,4.06]){
    const p=point(cx,cy,82,a)
    disc(p[0],p[1],2.5,"#ACDCF6")
  }
  disc(cx,cy,54,"#5A75A9")
  disc(cx,cy,53,"#1E3157")
  disc(cx,cy,46,"#2D4674")
  const tiles=s.items.map((c,i)=>{
    const a=tau*i/s.items.length-Math.PI/2,p=point(cx,cy,r,a)
    const width=Math.max(86,c.width+31),x=Math.round(p[0]-width/2),y=Math.round(p[1]-21)
    ops.push(draw.roundedRect([x-3,y-3,width+6,48],24,"#101E3F88"))
    ops.push(draw.roundedRect([x-1,y-1,width+2,44],22,c.selected?"#FFFAD1":"#94ACDE"))
    return chip(c,x,y,width,42,rounded(width,42,21),c.selected?"#FFDA80":"#284273",
      c.selected?"#342415":"#FFFFFF",c.selected?"#805219":"#B2D4FF")
  })
  const raw=s.preedit.length<=9?s.preedit:s.preedit.slice(0,8)+"…"
  return <box w={w} h={s.height}>{pager(s,w)}
    {art(w,s.height,ops)}
    <box pin={{left:165,top:127}} w={82} h={28} center><text color="#FFFFFF" size={14}>{raw}</text></box>
    <box pin={{left:165,top:156}} w={82} h={20} center><text color="#FFD986" size={11}>P  {s.page}</text></box>
    {tiles}
  </box>
})
