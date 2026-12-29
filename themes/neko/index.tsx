import {collection,pager,chip,art,draw,rounded,arc,path} from "../../sdk/sdk"
import type {DrawOp,Point} from "../../sdk/sdk"

// 墨猫：候选条右端住着一只猫。
// 打字快→兴奋摇尾；退格→受惊；上屏→扑跳并记连击；
// 组词中停手 5 秒→打盹，14 秒→睡着。状态保存在主题实例内，切换主题即重置。

const bg="#1D1D1D", edge="#424242", fg="#F2F2EF"
const fur="#E8E4DA", shade="#B9B4A8", pink="#E8A0A8", dark="#1D1D1D"
const gold="#E8C98A", grey="#8A8A8A"

let lastPre=""
let lastChange=0
let speed=0
let startleUntil=-1
let pounceUntil=-1
let combo=0
let clean=true
let typing=false

export default collection(s=>{
  const t=s.seconds, h=s.height
  const pre=s.preedit
  if(pre!==lastPre){
    const dt=Math.max(0.03,t-lastChange)
    if(pre.length>lastPre.length){
      speed=speed*0.6+((pre.length-lastPre.length)/dt)*0.4
      if(!typing){typing=true;clean=true}
    }else if(pre.length>0){
      startleUntil=t+0.7
      clean=false
      speed=0
    }else{
      pounceUntil=t+0.9
      if(clean&&lastPre.length>0)combo++
      typing=false
      speed=0
    }
    lastPre=pre
    lastChange=t
  }
  const idle=t-lastChange
  const startled=t<startleUntil
  const happy=t<pounceUntil
  const sleeping=typing&&idle>14
  const dozing=typing&&idle>5
  const excited=typing&&idle<1.5&&speed>5
  const blink=(t%3.7)<0.12

  let x=7
  const tiles=s.items.map(c=>{
    const w=Math.ceil(c.width)+22, left=x
    x+=w+1
    const invert=c.selected
    return chip(c,left,7,w,h-14,rounded(w,h-14,7),
      invert?"#F1F1ED":"#00000000",invert?bg:fg,
      invert?"#525252":"#AAAAAA",w/2)
  })
  const width=x+88
  const cx=width-46, gy=h-9
  const bob=sleeping?0:Math.sin(t*2.2)*0.7
  const hy=gy-30+bob
  const wag=sleeping?0:Math.sin(t*(excited?9:dozing?1.2:3.5))*(excited?5:3)
  const ops:DrawOp[]=[
    draw.roundedRect([1,1,width-2,h-2],12,edge),
    draw.roundedRect([2,2,width-4,h-4],11,bg),
    draw.line([width-86,10],[width-86,h-10],1,"butt","#333333"),
    draw.strokePath([path.moveTo([cx+16,gy-8]),
      path.cubicTo([cx+32,gy-10+wag],[cx+34,gy-28+wag*0.5],[cx+23,gy-33+wag*0.3])],5,"round",fur),
    draw.roundedRect([cx-18,gy-24,38,24],11,fur),
    draw.fill(arc(cx-10,hy,11,0,Math.PI*2,22),fur)
  ]
  const lift=startled?4:0
  ops.push(draw.fill([[cx-19,hy-4],[cx-17,hy-15+lift],[cx-9,hy-8]],fur))
  ops.push(draw.fill([[cx-6,hy-8],[cx-2,hy-17+lift],[cx+2,hy-5]],fur))
  ops.push(draw.fill([[cx-17,hy-6],[cx-16,hy-12+lift],[cx-12,hy-8]],pink))
  ops.push(draw.fill([[cx-4,hy-8],[cx-2,hy-14+lift],[cx,hy-6]],pink))
  const eyes:Point[]=[[cx-15,hy-1],[cx-5,hy-1]]
  for(const e of eyes){
    if(startled)ops.push(draw.fill(arc(e[0],e[1],2.6,0,Math.PI*2,12),dark))
    else if(happy)ops.push(draw.strokeWith(arc(e[0],e[1],2.5,Math.PI,Math.PI*2,8),false,1.5,"round",dark))
    else if(sleeping||dozing||blink)ops.push(draw.line([e[0]-2,e[1]],[e[0]+2,e[1]],1.5,"round",dark))
    else ops.push(draw.fill(arc(e[0],e[1],1.8,0,Math.PI*2,10),dark))
  }
  ops.push(draw.fill([[cx-12,hy+3],[cx-9,hy+3],[cx-10.5,hy+5]],pink))
  ops.push(draw.strokeWith(arc(cx-12,hy+5,1.6,0,Math.PI,6),false,1,"round",dark))
  ops.push(draw.strokeWith(arc(cx-9,hy+5,1.6,0,Math.PI,6),false,1,"round",dark))
  ops.push(draw.roundedRect([cx-16,gy-5,8,5],2,shade))
  ops.push(draw.roundedRect([cx-6,gy-5,8,5],2,shade))
  if(excited){
    const spark=(sx:number,sy:number)=>ops.push(draw.fill([[sx,sy-3],[sx+2,sy],[sx,sy+3],[sx-2,sy]],gold))
    spark(cx+30,gy-38)
    spark(cx+12,gy-44)
  }
  if(happy){
    const px=cx+6, py=hy-14
    ops.push(draw.fillPath([path.moveTo([px,py+4]),
      path.cubicTo([px-6,py-2],[px-3,py-7],[px,py-3]),
      path.cubicTo([px+3,py-7],[px+6,py-2],[px,py+4]),path.close()],pink))
  }
  const float=Math.sin(t*1.5)*1.5
  const zz=sleeping?2:dozing?1:0
  return <box w={width} h={h}>
    {pager(s,width)}
    {art(width,h,ops)}
    {zz>0&&<box pin={{left:cx+4,top:gy-46+float}} w={12} h={12}><text size={10} color={grey}>z</text></box>}
    {zz>1&&<box pin={{left:cx+14,top:gy-53+float}} w={14} h={14}><text size={13} color={grey}>Z</text></box>}
    {startled&&<box pin={{left:cx+5,top:hy-13}} w={10} h={14}><text size={13} color={gold}>!</text></box>}
    {combo>1&&<box pin={{left:cx-38,top:gy-40}} w={30} h={14}><text size={11} color={gold}>×{combo}</text></box>}
    {tiles}
  </box>
})