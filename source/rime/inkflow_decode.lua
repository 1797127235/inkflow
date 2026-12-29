-- Query the active scheme, including its prism and read-only/learning policy.
-- Never splice a partial result into a candidate that consumes the entire input.
return function(code, env)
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
