import {message,post} from "@inkflow"
let total = 0
let active = false
message.Connect(body => {
  const event = JSON.parse(body)
  total = event.total
  active = !!event.added
  if (active) task.delay(0.45, () => {active = false})
})
export default {
  render: () => <box/>,
  cat: () => <col onPress={() => post("pet")} fill="#152329" center gap={8} w={240} h={144}>
    <text color="#FFCF91" size={28}>{active ? "ฅ(•ω•)ฅ" : "ᓚᘏᗢ"}</text>
    <text color="#A3E7D1" size={15}>{"已输入  "+total+"  字"}</text>
  </col>
}
