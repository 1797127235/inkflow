-- Personal modules get a separate environment. Never expose the worker's
-- standard streams, native module loader, filesystem or process API.
local modules, loading, resources = {}, {}, {}
local function fail() os.exit(7) end
local function resolve(name)
    if not modules[name] or loading[name] then fail() end
    if package.loaded[name] then return package.loaded[name] end
    loading[name] = true
    local ok, value = pcall(modules[name])
    if not ok or (type(value) ~= "function" and type(value) ~= "table") then fail() end
    package.loaded[name] = value
    loading[name] = nil
    return value
end
local function interface()
    return {
        data=function(id) return resources[id] end,
        actions=function(env, items)
            local lines, seen = {}, {}
            for i, item in ipairs(items) do
                local id, label = item.id, item.label
                assert(#id <= 48 and id:match("^[a-z0-9_]+$") and not seen[id])
                assert(#label > 0 and not label:find("[%c]"))
                seen[id] = true
                lines[i] = id .. "\t" .. label
            end
            local value = table.concat(lines,"\n")
            assert(#value < 8192)
            env.engine.context:set_property("inkflow_actions",value)
        end,
        status=function(env, text)
            assert(#text<=2048 and not text:find("%z"))
            env.engine.context:set_property("inkflow_status",text)
        end,
        on_action=function(env, handler)
            return env.engine.context.property_update_notifier:connect(function(c, key)
                if key ~= "inkflow_action" then return end
                local value = c:get_property(key)
                if value == "" then return end
                local name, body = value:match("^([a-z0-9_]+)\n(.*)$")
                if name then handler(name, body, env) end
            end)
        end,
        watch=function(env)
            if env.inkflow_watch then return end
            env.inkflow_watch=env.engine.context.property_update_notifier:connect(function(c,key)
                if key=="inkflow_result" and c.input~="" and c:get_property(key)~="" then
                    c:refresh_non_confirmed_composition()
                end
            end)
        end,
        unwatch=function(env)
            if env.inkflow_watch then env.inkflow_watch:disconnect(); env.inkflow_watch=nil end
        end,
        request=function(env,id,body)
            assert(id:match("^[a-z0-9_]+$") and #id<=48 and #body<=8000 and not body:find("%z"))
            local ctx=env.engine.context
            local req=id.."\n"..body
            local result=ctx:get_property("inkflow_result") or ""
            local prefix=req.."\n"
            if result:sub(1,#prefix)==prefix then
                local state,value=result:sub(#prefix+1):match("^(%a+)\n(.*)$")
                if state=="ok" or state=="error" then return state,value end
            end
            ctx:set_property("inkflow_request",req)
            return "pending",""
        end
    }
end
local function add(name, source)
    local env = {
        inkflow=interface(),
        assert=assert, error=error, ipairs=ipairs, pairs=pairs, next=next,
        tonumber=tonumber, tostring=tostring, type=type, select=select, pcall=pcall,
        setmetatable=setmetatable, require=resolve, yield=yield,
        os={date=os.date, time=os.time, difftime=os.difftime, clock=os.clock},
        Candidate=Candidate, ShadowCandidate=ShadowCandidate, Phrase=Phrase,
        KeyEvent=KeyEvent, Segment=Segment, Set=Set, Component=Component,
        Schema=Schema, Translation=Translation, ReverseLookup=ReverseLookup
    }
    for key, lib in pairs({math=math, string=string, table=table, utf8=utf8}) do
        env[key] = {}
        for k,v in pairs(lib) do env[key][k] = v end
    end
    modules[name] = load(source, name, "t", env) or fail()
end
local function finish()
    for name in pairs(modules) do resolve(name) end
end
