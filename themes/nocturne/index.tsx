import {collection,pager,chip,art,draw,rounded} from "../../sdk/sdk"
import type {DrawOp} from "../../sdk/sdk"

const mode:string="ink"
const numbers=true
export default collection(s=>{
  const light=mode==="white", line=mode==="line"
  const bg=light?"#F1F1EF":line?"#101010":"#1D1D1D"
  const fg=light?"#171717":"#F2F2EF"
  const hi=light?"#171717":"#F1F1ED"
  const edge=light?"#CACAC8":"#424242"
  const h=s.height, under:DrawOp[]=[]
  let x=7
  const tiles=s.items.map(c=>{
    const w=Math.ceil(c.width)+22, left=x
    x+=w+1
    const invert=c.selected&&!line
    if(line&&c.selected)
      under.push(draw.roundedRect([left+9,h-9,w-18,2],1,fg))
    return chip(c,left,7,w,h-14,rounded(w,h-14,7),
      invert?hi:"#00000000",invert?bg:line&&!c.selected?"#ADADAD":fg,
      !numbers?"#00000000":invert?(light?"#CBCBCB":"#525252"):(light?"#696969":"#AAAAAA"),
      w/2-(numbers?0:7))
  })
  const width=x+6
  return <box w={width} h={h}>
    {pager(s,width)}
    {art(width,h,[draw.roundedRect([1,1,width-2,h-2],12,edge),
      draw.roundedRect([2,2,width-4,h-4],11,bg),...under])}
    {tiles}
  </box>
})
