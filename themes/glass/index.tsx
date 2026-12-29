import {collection,pager,chip,art,draw,rounded,path} from "../../sdk/sdk"
import type {DrawOp} from "../../sdk/sdk"
import {crystal,text} from "./palette"
export default collection(s=>{
  let x=15
  const rims:DrawOp[]=[]
  const tiles=s.items.map((c,i)=>{
    const w=c.width+39, left=x
    x+=w+7
    const y=c.selected?11:15
    rims.push(draw.roundedRect([left-1,y+3,w+2,47],24,"#273E8525"))
    rims.push(draw.roundedRect([left-1,y-1,w+2,49],24,"#FFFFFFDC"))
    rims.push(draw.roundedRect([left,y,w,47],24,c.selected?crystal:"#BDDCFF98"))
    rims.push(draw.roundedRect([left+4,y+2,w-8,21],12,c.selected?"#A5D9FF42":"#FFFFFF8C"))
    rims.push(draw.line([left+19,y+3],[left+w-19,y+3],1,"round","#FFFFFFA0"))
    return chip(c,left,y,w,47,rounded(w,47,23),"#FFFFFF00",c.selected?"#FFFFFF":text,
      c.selected?"#B0F7FF":"#46629C")
  })
  const w=x+8
  const ops:DrawOp[]=[
    draw.roundedRect([8,12,w-16,70],34,"#27469314"),
    draw.roundedRect([5,8,w-10,70],34,"#334F9822"),
    draw.roundedRect([2,2,w-4,72],36,"#7399E89F"),
    draw.roundedRect([4,3,w-8,69],34,"#D6F4FFBA"),
    draw.roundedRect([6,5,w-12,65],32,"#A6BCFF70"),
    draw.roundedRect([10,6,w-20,38],23,"#FFFFFF6F"),
    draw.fillPath([path.moveTo([w*.13,65]),path.cubicTo([w*.4,62],[w*.46,5],[w-34,6]),
      path.quadTo([w-1,11],[w-9,40]),path.quadTo([w-12,69],[w-43,69]),path.close()],"#C1FFF9A5"),
    draw.line([34,5],[w-35,5],1.5,"round","#FFFFFFFF"),...rims]
  return <box w={w} h={s.height}>{pager(s,w)}{art(w,s.height,ops)}{tiles}</box>
})
