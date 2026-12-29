import {theme, ime} from "../../sdk/sdk"

export default theme(s => {
  const width = Math.min(s.maxWidth, 372)
  const level = s.level / 100
  const pos = s.preedit.indexOf("│")
  const start = pos < 0 ? Math.max(0,s.preedit.length-15) : Math.max(0,pos-10)
  return <box w={s.maxWidth} h={s.height}>
    <imeRegion w={width} h={s.height}>
      <row w={width} h={s.height} center gap={12} radius={18} fill="#10262D" clip>
        <row center gap={3} w={68} h={44}>
          {[3,5,7,4,9,6,8,5,7,3,5].map((v,i) =>
            <box key={"bar"+i} w={3} radius={2} fill="#67F5C6"
              h={3+level*v*(2.6+Math.sin(s.seconds*13+i))}/>)}
        </row>
        <col w={width-104} clip>
          <text size={16} color="#E9FFF9">{s.preedit.slice(start,start+15)}</text>
          {s.status && <box onPress={()=>ime.dispatch("confirm")}>
            <text size={12} color="#96C5C0">{s.status}</text>
          </box>}
        </col>
      </row>
    </imeRegion>
  </box>
})
