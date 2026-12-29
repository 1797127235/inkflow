// The service protocol belongs to this project. input is the configured endpoint ID.
const response = await http(input, audio.bytes, audio.format === "wav" ? "audio/wav" : "application/octet-stream")
const result = await response.json()
return result.text
