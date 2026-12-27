import {theme,tile,art,draw,rounded} from "../../sdk/sdk"
import type {DrawOp} from "../../sdk/sdk"
const accent="#1D6254"
export default theme(s=>{
  let x=10
  const lines:DrawOp[]=[]
  const tiles=s.items.map((c,i)=>{
    const w=Math.ceil(c.width)+30, left=x
    x+=w+4
    if(i>0&&!c.selected&&!s.items[i-1].selected)
      lines.push(draw.rect([left-2,21,1,16],"#E4E7E3"))
    return tile(c,left,9,w,38,rounded(w,38,10),c.selected?accent:"#FFFFFF00",
       c.selected?"#FFFFFF":"#17282A",c.selected?"#B9F4D9":"#778985")
  })
  const width=x+6
  return <box w={width} h={s.height}>
    <imeFrame frameWidth={width}/>
    {art(width,s.height,[draw.roundedRect([3,5,width-6,54],15,"#10221D15"),
       draw.roundedRect([2,2,width-4,53],15,"#CFD8D5"),
       draw.roundedRect([3,3,width-6,51],14,"#FFFFFF"),...lines])}
    {tiles}
  </box>
})
