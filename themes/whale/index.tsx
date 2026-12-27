import {theme,art,draw,rounded,tile,animation} from "../../sdk/sdk"

// Dejavu Moe, DeepSeek Whale Girl #076. Source and MIT notice in manifest.json.
const poses=[
  "watch-0.png","watch-1.png","watch-2.png","watch-3.png",
  "watch-4.png","watch-5.png","watch-6.png","watch-7.png"
]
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
  return <box w={width} h={s.height}>
    <imeFrame frameWidth={width}/>
    {art(width,s.height,[
      draw.roundedRect([1,top+2,width-2,46],10,"#364C782C"),
      draw.roundedRect([0,top,width,46],10,"#B5C9E5"),
      draw.roundedRect([1,top+1,width-2,44],9,"#F8FBFF"),
      draw.roundedRect([width-68,top,48,2],1,"#7BAAF0")
    ])}
    {animation(s.seconds,poses,11,width-90,1,86,61)}
    {tiles}
  </box>
})
