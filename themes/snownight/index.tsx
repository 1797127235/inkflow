import {collection,pager,chip,art,draw,rounded,arc} from "../../sdk/sdk"
import type {DrawOp} from "../../sdk/sdk"

// 雪夜：深蓝夜空、飘雪、积雪的松树与小雪人。
// 选中的候选词顶着一小条雪。装饰只随时间变化，命中区域保持稳定。

const edge="#3A5A8C", bg="#0E1A2E", snow="#F4F8FC"
const fg="#DCE8F5", num="#7E93AD", selNum="#C9DCF2"
const pine="#1E3A34", trunk="#3A2E28"

const rnd=(i:number,k:number)=>{const v=Math.sin(i*127.1+k*311.7)*43758.5453;return v-Math.floor(v)}

export default collection(s=>{
  const t=s.seconds, h=s.height
  let x=7, selLeft=-1, selW=0
  const tiles=s.items.map(c=>{
    const w=Math.ceil(c.width)+22, left=x
    x+=w+1
    if(c.selected){selLeft=left;selW=w}
    return chip(c,left,7,w,h-14,rounded(w,h-14,7),
      c.selected?"#3D6EA8":"#00000000",
      c.selected?"#FFFFFF":fg,
      c.selected?selNum:num,w/2)
  })
  const width=x+100
  const gy=h-7
  const ops:DrawOp[]=[
    draw.roundedRect([1,1,width-2,h-2],12,edge),
    draw.roundedRect([2,2,width-4,h-4],11,bg),
    draw.roundedRectCorners([3,Math.round(h*0.5),width-6,h-3-Math.round(h*0.5)],[0,0,10,10],"#13233B"),
    draw.roundedRectCorners([3,Math.round(h*0.72),width-6,h-3-Math.round(h*0.72)],[0,0,10,10],"#182C47"),
    draw.fill(arc(width-26,13,8,0,Math.PI*2,18),"#F2E3B322"),
    draw.fill(arc(width-26,13,5,0,Math.PI*2,18),"#F2E3B3")
  ]
  const tree=(tx:number,k:number)=>{
    ops.push(draw.rect([tx-2*k,gy-6*k,4*k,6*k],trunk))
    const layers=[[13,4,20],[10,14,28],[7,23,34]]
    for(const L of layers){
      const hw=L[0]*k, by=gy-L[1]*k, ay=gy-L[2]*k
      ops.push(draw.fill([[tx-hw,by],[tx+hw,by],[tx,ay]],pine))
      const cy=ay+(by-ay)*0.35, cw=hw*0.45
      ops.push(draw.fill([[tx-cw,cy],[tx+cw,cy],[tx,ay]],snow))
    }
  }
  tree(width-62,0.7)
  tree(width-34,1)
  const sx=width-84
  ops.push(draw.fill(arc(sx,gy-6,6,0,Math.PI*2,18),"#F7FAFD"))
  ops.push(draw.fill(arc(sx,gy-15,4.5,0,Math.PI*2,18),"#F7FAFD"))
  ops.push(draw.fill(arc(sx-1.5,gy-16,0.7,0,Math.PI*2,6),"#222222"))
  ops.push(draw.fill(arc(sx+1.5,gy-16,0.7,0,Math.PI*2,6),"#222222"))
  ops.push(draw.fill([[sx,gy-14.5],[sx+4,gy-13.5],[sx,gy-13]],"#E8923A"))
  ops.push(draw.rect([sx-4,gy-12,8,2],"#C4453C"))
  ops.push(draw.rect([sx+2,gy-11,2,4],"#C4453C"))
  for(let i=0;i<6;i++){
    const bx=width*(i+0.5)/6
    ops.push(draw.fill(arc(bx,gy-2,3+rnd(i,9)*3,Math.PI,Math.PI*2,10),snow))
  }
  ops.push(draw.roundedRect([3,gy-2,width-6,6],3,snow))
  const nIc=Math.max(0,Math.floor((width-110)/56))
  for(let i=0;i<nIc;i++){
    const ix=26+i*56+rnd(i,7)*18, len=4+rnd(i,8)*6
    ops.push(draw.fill([[ix-2.5,3],[ix+2.5,3],[ix,3+len]],"#BFE0F5B3"))
  }
  for(let i=0;i<16;i++){
    const r=0.8+rnd(i,1)*1.6
    const sp=7+rnd(i,2)*9
    const drift=(rnd(i,3)-0.5)*6
    const fx=(((rnd(i,4)*width+t*drift+Math.sin(t*0.6+i)*5)%width)+width)%width
    const fy=(rnd(i,5)*h+t*sp)%h
    ops.push(draw.fill(arc(fx,fy,r,0,Math.PI*2,8),r>1.8?"#FFFFFFE6":"#FFFFFF99"))
  }
  const capW=Math.max(8,selW-8)
  return <box w={width} h={h}>
    {pager(s,width)}
    {art(width,h,ops)}
    {selLeft>=0&&<imeCanvas key="snowcap" pin={{left:selLeft+4,top:5}} w={capW} h={7}
      ops={[draw.roundedRect([0,3,capW,4],2,snow),
        draw.fill(arc(capW*0.3,3,2.5,Math.PI,Math.PI*2,8),snow),
        draw.fill(arc(capW*0.7,3,2,Math.PI,Math.PI*2,8),snow)]}/>}
    {tiles}
  </box>
})