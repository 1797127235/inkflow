const config = JSON.parse(input)
const recognizer = await job.native.open("recognizer")
const model = config.model
for (const key of Object.keys(model)) {
  if (model[key].startsWith("resource:")) model[key] = await job.native.path(model[key].slice(9))
}
const result = await recognizer.call(config.finish ? "finish" : "feed", {model,rate:16000},
    config.finish ? undefined : audio.bytes)
if (config.finish) await recognizer.close()
return result
