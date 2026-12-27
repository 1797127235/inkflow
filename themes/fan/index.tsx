import {theme,tile,art,draw,path,point,arc} from "../../sdk/sdk"
import type {DrawOp,Point} from "../../sdk/sdk"
export default theme(s=>{
  const w=510,h=s.height,x=255,y=249,n=s.items.length
  const delta=Math.PI*0.163
  const ops:DrawOp[]=[]
  const start=-Math.PI/2-delta*n/2,end=start+delta*n
  const strip=(a:number,b:number,inner:number,outer:number):Point[]=>[
    ...arc(x,y,outer,a,b,17),...arc(x,y,inner,b,a,17)]
  ops.push(draw.fill(strip(start,end,54,239),"#B0905B"))
  for(let i=0;i<=n;i++){
    const a=start+i*delta
    ops.push(draw.line([x,y],point(x,y,239,a),i===0||i===n?6:3.4,"round","#553324"))
    ops.push(draw.line([x,y],point(x,y,237,a),1,"round","#E7BC78"))
  }
  const tiles=s.items.map((c,i)=>{
    const a=start+delta*i+.01,b=start+delta*(i+1)-.01,mid=(a+b)/2
    const outer=c.selected?245:235,anchor=point(x,y,180,mid)
    const region=strip(a,b,57,outer)
    ops.push(draw.fill(region,c.selected?"#AB392C":i%2===0?"#F7EACF":"#FFF4DD"))
    ops.push(draw.fill(strip(a,mid,57,outer),c.selected?"#601F243B":"#CAA56626"))
    ops.push(draw.stroke(arc(x,y,outer-8,a,b,14),2,"#D1A05A"))
    ops.push(draw.stroke(arc(x,y,outer-13,a,b,14),.8,"#D1A05A"))
    ops.push(draw.stroke(arc(x,y,71,a,b,14),1.2,"#CB975E"))
    const flower=point(x,y,111,mid)
    for(let j=0;j<5;j++){
      const p=point(flower[0],flower[1],5.4,j*2*Math.PI/5)
      ops.push(draw.roundedRect([p[0]-3.5,p[1]-3.5,7,7],3.5,c.selected?"#FFE7AD":"#AD6146"))
    }
    ops.push(draw.roundedRect([flower[0]-2,flower[1]-2,4,4],2,"#DFAB5D"))
    return tile(c,0,0,w,h,[path.polygon(region)],"#FFFFFF00",c.selected?"#FFFAE5":"#42291D",
      c.selected?"#FFE6A5":"#9B4D34",anchor[0],anchor[1])
  })
  ops.push(draw.roundedRect([x-14,y-14,28,28],14,"#5F3226"))
  ops.push(draw.roundedRect([x-9,y-9,18,18],9,"#DDAD61"))
  ops.push(draw.roundedRect([x-4,y-4,8,8],4,"#7C392A"))
  return <box w={w} h={h}><imeFrame frameWidth={w}/>{art(w,h,ops)}{tiles}</box>
})
