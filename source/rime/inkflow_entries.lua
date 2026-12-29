-- Loaded once per Rime worker. Each session receives its own scope mask.
local decode = require("inkflow_decode")
local index = {}
local file = os.getenv("INKFLOW_ENTRIES")
if file then
    for line in io.lines(file) do
        local source, key, text = line:match("^(%d+)\t([a-z]+)\t(.+)$")
        if key then
            local list = index[key] or {}
            list[#list + 1] = {mask=tonumber(source), text=text}
            index[key] = list
        end
    end
end

local formats = {date="%Y-%m-%d", time="%H:%M", year="%Y", month="%m", day="%d"}
local days = {"星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"}
local function expand(text)
    return (text:gsub("{{(%a+)}}", function(name)
        if name == "nl" then return "\n" end
        if name == "weekday" then return days[os.date("*t").wday] end
        if formats[name] then return os.date(formats[name]) end
    end))
end

local function translate(input, seg, env)
    local ctx = env.engine.context
    if not next(index) or seg.start ~= 0 or seg._end ~= #ctx.input or
       ctx.caret_pos ~= seg._end or not seg:has_tag("abc") then return end
    local mask = tonumber(ctx:get_property("inkflow_sources")) or 0
    local phrases = ctx:get_option("inkflow_phrases")
    if mask == 0 and not phrases then return end
    local raw = input:lower()
    local function emit(key, preedit)
        for _, item in ipairs(index[key] or {}) do
            local phrase = item.mask == 0
            if (phrase and phrases) or (item.mask & mask) ~= 0 then
                local kind = phrase and "phrase" or "pack"
                local c = Candidate(kind, 0, seg._end, phrase and expand(item.text) or item.text, "\31" .. kind)
                c.quality = phrase and 1000001 or 1000000
                c.preedit = preedit
                yield(c)
            end
        end
    end
    local reading = input
    if not env.full then
        local c = decode(input, env)
        if c and c.preedit ~= "" then reading = c.preedit end
    end
    emit(raw, reading)
    local code = reading:gsub("[ ']", ""):lower()
    if code ~= raw then emit(code, reading) end
end

return {
    init=function(env)
        local cfg = env.engine.schema.config
        env.full = cfg:get_bool("inkflow/full") or not cfg:get_string("translator/dictionary")
    end,
    func=translate
}
