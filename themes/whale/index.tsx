import {theme,art,draw,rounded,tile,animation} from "../../sdk/sdk"

// Dejavu Moe, DeepSeek Whale Girl. Sources and MIT notice in manifest.json.
function poses(name:string){
  const frames:string[]=[]
  for(let i=0;i<8;i++)frames.push(name+"-"+i+".png")
  return frames
}
const watch=poses("watch"), wag=poses("wag"), think=poses("think")
export default theme(s=>{
  const top=59
  let x=6
  const tiles=s.items.map(c=>{
    const left=x, w=Math.ceil(c.width)+22
    x+=w+1
    return tile(c,left,top+5,w,36,rounded(w,36,7),
      c.selected?"#DBEBFF":"#00000000",c.selected?"#163D95":"#172442",
      c.selected?"#205ED0":"#587DB6")
  })
  const width=Math.max(96,x+5)
  // Keep the same anchor, even when the candidate row changes width.
  const pose=s.activity==="typing"?wag:s.activity==="selecting"?think:watch
  const mascot=pose===watch
    ?animation(s.seconds,watch,11,width-90,1,86,61)
    :animation(s.seconds,pose,11,width-70,0,60,60)
  return <box w={width} h={s.height}>
    <imeFrame frameWidth={width}/>
    {art(width,s.height,[
      draw.roundedRect([1,top+2,width-2,46],10,"#364C782C"),
      draw.roundedRect([0,top,width,46],10,"#B5C9E5"),
      draw.roundedRect([1,top+1,width-2,44],9,"#F8FBFF"),
      draw.roundedRect([width-68,top,48,2],1,"#7BAAF0")
    ])}
    {mascot}
    {tiles}
  </box>
})
