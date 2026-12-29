-- Add whole-span candidates. Rime still owns segmentation, selection and commit.
local terms = require("inkflow_terms")
local max_length = {}
for code in pairs(terms) do
    local prefix = code:sub(1, 3)
    max_length[prefix] = math.max(max_length[prefix] or 0, #code)
end
local M = {}

function M.init(env)
    local config = env.engine.schema.config
    env.mixed = config:get_bool("inkflow/mixed")
    env.full = config:get_bool("inkflow/full")
end

-- Query the active scheme, including its prism and read-only/learning policy.
-- Never splice a partial result into a candidate that consumes the entire input.
local function decode(code, env)
    if not env.script then
        env.script = Component.Translator(env.engine, "translator", "script_translator")
    end
    local seg = Segment(0, #code)
    seg.tags = Set{"abc"}
    local result = env.script:query(code, seg)
    if not result then return end
    for c in result:iter() do
        if c._end == #code then return c end
        return
    end
end

-- Prefer the longest known name at a boundary (Dockerfile before Docker).
-- Two-letter acronyms require explicit capitals, so ai still means 爱.
local function find_term(input)
    local lower = input:lower()
    for i = 1, #input - 1 do
        local size = max_length[lower:sub(i, i + 2)]
        if size then
            for j = math.min(i + size - 1, #input), i + 2, -1 do
                local word = terms[lower:sub(i, j)]
                if word and (#word > 3 or j == #input or input:sub(i, j):match("%u")) then
                    return i, j, word
                end
            end
        end
        if input:match("^%u%u", i) then
            local _, stop = input:find("%u+", i)
            return i, stop, input:sub(i, stop)
        end
    end
end

-- Only prefer the progressive reading before a known ongoing action.
-- Keep 再 for repetitions like "我再试一次", and respect learned phrases.
local progressive = Set{"用", "学", "学习", "写", "看", "开发", "安装", "下载", "研究", "使用", "配置", "测试"}
local subjects = Set{"我", "你", "他", "她", "我们", "你们", "他们", "她们"}

local function mixed(input, env)
    local first, last, word = find_term(input)
    if not word then return end
    local left, right = input:sub(1, first - 1), input:sub(last + 1)
    if #word == 3 and input:sub(first, last):match("^%l+$") then
        -- Lowercase short codes can cross a pinyin boundary (e.g. da pi).
        if #left < 2 or right ~= "" then return end
        local original = decode(input, env)
        if original and original.type ~= "sentence" then return end
    end
    if left == "" and right == "" then return word, input end
    if not env.full and (#left % 2 ~= 0 or #right % 2 ~= 0) then return end

    -- Keep the Chinese context on both sides for disambiguation. An explicit
    -- syllable boundary prevents a syllable from spanning the English word.
    local both = left ~= "" and right ~= ""
    local code = both and left .. "'" .. right or left .. right
    local c = decode(code, env)
    if not c or c.text:find("%a") then return end
    -- Don't turn a substring of an English word into a mixed sentence
    -- by expanding arbitrary consonants, e.g. "trust" into "他 Rust".
    if env.full then
        for syllable in c.preedit:gmatch("[a-z]+") do
            if not syllable:find("[aeiouv]") or syllable:match("^[iuv]$") then return end
        end
    end
    local raw = input:sub(first, last)
    if left == "" then return word .. " " .. c.text, raw .. " " .. c.preedit end
    if right == "" then
        local text, preedit = c.text .. " " .. word, c.preedit .. " " .. raw
        local subject, verb = c.text:match("^(.-)再(.+)$")
        if c.type == "sentence" and subjects[subject] and progressive[verb] then
            return subject .. "在" .. verb .. " " .. word, preedit, text
        end
        return text, preedit
    end

    local before, after = c.preedit:match("^([^']+)'([^']+)$")
    if not before then return end
    local _, n = before:gsub(" ", "")
    local _, m = after:gsub(" ", "")
    if utf8.len(c.text) ~= n + m + 2 then return end
    local cut = utf8.offset(c.text, n + 2)
    return c.text:sub(1, cut - 1) .. " " .. word .. " " .. c.text:sub(cut),
           before .. " " .. raw .. " " .. after
end

-- A held final key can create an extra syllable. Keep actual dictionary
-- matches (e.g. xie e) and offer only complete multi-character corrections.
local function repeated(input, env)
    if #input < 5 or not input:match("([aeioung])%1$") then return end
    local original = decode(input, env)
    if original and original.type ~= "sentence" and not original.preedit:match(" [ng]$") then return end
    local c = decode(input:sub(1, -2), env)
    if c and c.type == "phrase" and utf8.len(c.text) >= 2 then
        return c.text, c.preedit .. input:sub(-1)
    end
end

-- Interpret a complete reading, never partial syllables. Ask the active
-- translator for double-pinyin preedit so custom layouts need no key table.
local days = {jintian="今天", mingtian="明天", houtian="后天", zuotian="昨天"}
local parts = {zaoshang="早上", shangwu="上午", xiawu="下午", wanshang="晚上"}
local hours = {yi="一", liang="两", san="三", si="四", wu="五", liu="六",
               qi="七", ba="八", jiu="九", shi="十", shiyi="十一", shier="十二"}
local minutes = {[""]="", ban="半", yike="一刻", sanke="三刻"}

local function consume(code, words)
    for key, label in pairs(words) do
        if code:sub(1, #key) == key then return code:sub(#key+1), label end
    end
    return code, ""
end

local function clock(input, env)
    local code = input
    if env.full then
        if not input:find("dian", 1, true) then return end
    else
        if #input < 8 or #input > 18 or #input % 2 ~= 0 then return end
        local c = decode(input, env)
        if not c then return end
        code = c.preedit:gsub("[ ']", "")
    end
    local rest, day = consume(code, days)
    local tail, part = consume(rest, parts)
    if day == "" and part == "" then return end
    local hour, minute = tail:match("^([a-z]+)dian([a-z]*)$")
    if hours[hour] and minutes[minute] then
        return day .. part .. hours[hour] .. "点" .. minutes[minute], code
    end
end

function M.func(input, seg, env)
    if not seg:has_tag("abc") or #input < 2 or not input:match("^[A-Za-z;]+$") then return end
    local text, preedit, alternative = clock(input, env)
    if not text and env.mixed then text, preedit, alternative = mixed(input, env) end
    if not text and env.full then text, preedit = repeated(input, env) end
    if text then
        local c = Candidate("inkflow", seg.start, seg._end, text, "")
        c.preedit = preedit
        c.quality = 3
        yield(c)
        if alternative then
            local other = Candidate("inkflow", seg.start, seg._end, alternative, "")
            other.preedit = preedit
            other.quality = 2.9
            yield(other)
        end
    end
end

return M
